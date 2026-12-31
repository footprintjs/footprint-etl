//! The computer's own SQLite, through a small door.
//!
//! It makes four mistakes impossible. No answer of the database can be overlooked: the
//! compiler complains. No transaction can stay open: the guard ends it, also when something
//! breaks in the middle. No number can turn into a fraction: there is no way to save or to
//! read one. And no text can run off its end.
use std::cell::{Cell as Slot, RefCell};
use std::collections::HashMap;
use std::ffi::{CString, c_char, c_int, c_void};
use std::marker::PhantomData;
use std::os::unix::ffi::OsStrExt;
use std::path::Path;
use std::ptr::{null, null_mut};
use std::time::Duration;

#[repr(C)]
struct Raw([u8; 0]);
#[repr(C)]
struct RawStatement([u8; 0]);

#[link(name = "sqlite3")]
unsafe extern "C" {
    fn sqlite3_open_v2(name: *const c_char, db: *mut *mut Raw, flags: c_int, vfs: *const c_char) -> c_int;
    fn sqlite3_close_v2(db: *mut Raw) -> c_int;
    fn sqlite3_busy_timeout(db: *mut Raw, milliseconds: c_int) -> c_int;
    fn sqlite3_prepare_v2(db: *mut Raw, sql: *const c_char, bytes: c_int, out: *mut *mut RawStatement, rest: *mut *const c_char) -> c_int;
    fn sqlite3_step(s: *mut RawStatement) -> c_int;
    fn sqlite3_reset(s: *mut RawStatement) -> c_int;
    fn sqlite3_finalize(s: *mut RawStatement) -> c_int;
    fn sqlite3_bind_int64(s: *mut RawStatement, at: c_int, value: i64) -> c_int;
    fn sqlite3_bind_null(s: *mut RawStatement, at: c_int) -> c_int;
    fn sqlite3_bind_text(s: *mut RawStatement, at: c_int, text: *const c_char, bytes: c_int, free: *const c_void) -> c_int;
    fn sqlite3_bind_parameter_count(s: *mut RawStatement) -> c_int;
    fn sqlite3_column_type(s: *mut RawStatement, at: c_int) -> c_int;
    fn sqlite3_column_int64(s: *mut RawStatement, at: c_int) -> i64;
    fn sqlite3_column_text(s: *mut RawStatement, at: c_int) -> *const u8;
    fn sqlite3_column_bytes(s: *mut RawStatement, at: c_int) -> c_int;
    fn sqlite3_changes(db: *mut Raw) -> c_int;
    fn sqlite3_last_insert_rowid(db: *mut Raw) -> i64;
    fn sqlite3_get_autocommit(db: *mut Raw) -> c_int;
    fn sqlite3_stmt_status(s: *mut RawStatement, what: c_int, reset: c_int) -> c_int;
}
const OK: c_int = 0;
const ROW: c_int = 100;
const DONE: c_int = 101;
const INTEGER: c_int = 1;
const TEXT: c_int = 3;
const EMPTY: c_int = 5;
/// Not from SQLite: a cell held something else than the table promises.
pub const WRONG_CELL: i32 = -1;
/// Not from SQLite: more or fewer values than question marks.
const WRONG_COUNT: i32 = -2;

/// The database said no. The number is its own error code.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[must_use]
pub struct Refused(pub i32);
impl Refused {
    /// Is the place where the file lives in trouble: full, busy, read only, gone? Then the next
    /// look can go well again. Anything else is a mistake of ours, and must not be waited out.
    pub fn is_the_place(self) -> bool {
        // busy, locked, read only, input or output, full, cannot open
        self.0 > 0 && matches!(self.0 & 0xff, 5 | 6 | 8 | 10 | 13 | 14)
    }
}
impl std::fmt::Display for Refused {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "the database refused, error {}", self.0)
    }
}
impl std::error::Error for Refused {}
pub type Result<T> = std::result::Result<T, Refused>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cell<'a> {
    Nothing,
    Number(i64),
    Text(&'a str),
}
impl From<i64> for Cell<'_> {
    fn from(n: i64) -> Self {
        Self::Number(n)
    }
}
impl From<Option<i64>> for Cell<'_> {
    fn from(n: Option<i64>) -> Self {
        n.map_or(Self::Nothing, Self::Number)
    }
}
impl<'a> From<&'a str> for Cell<'a> {
    fn from(t: &'a str) -> Self {
        Self::Text(t)
    }
}
impl<'a> From<Option<&'a str>> for Cell<'a> {
    fn from(t: Option<&'a str>) -> Self {
        t.map_or(Self::Nothing, Self::Text)
    }
}

/// One row of an answer. It lives only until the next one is read.
pub struct Row<'a> {
    statement: *mut RawStatement,
    wrong: &'a Slot<bool>,
}
impl Row<'_> {
    fn is(&self, at: usize) -> c_int {
        // SAFETY: the statement has just stepped to this row. SQLite allows any column number.
        unsafe { sqlite3_column_type(self.statement, at as c_int) }
    }
    pub fn maybe(&self, at: usize) -> Option<i64> {
        match self.is(at) {
            // SAFETY: as above.
            INTEGER => Some(unsafe { sqlite3_column_int64(self.statement, at as c_int) }),
            EMPTY => None,
            _ => {
                self.wrong.set(true);
                None
            }
        }
    }
    pub fn number(&self, at: usize) -> i64 {
        self.maybe(at).unwrap_or_else(|| {
            self.wrong.set(true);
            0
        })
    }
    pub fn maybe_text(&self, at: usize) -> Option<String> {
        match self.is(at) {
            TEXT => {
                // SAFETY: the text belongs to SQLite until the next step. It is copied before that,
                // and its length is asked after its address, as the manual wants it.
                let bytes = unsafe {
                    let begin = sqlite3_column_text(self.statement, at as c_int);
                    let length = sqlite3_column_bytes(self.statement, at as c_int);
                    if begin.is_null() { &[][..] } else { std::slice::from_raw_parts(begin, length as usize) }
                };
                Some(String::from_utf8_lossy(bytes).into_owned())
            }
            EMPTY => None,
            _ => {
                self.wrong.set(true);
                None
            }
        }
    }
    pub fn text(&self, at: usize) -> String {
        self.maybe_text(at).unwrap_or_else(|| {
            self.wrong.set(true);
            String::new()
        })
    }
}

/// One connection. It may move to another thread, but only one thread may use it at a time,
/// so whoever shares it needs a lock around it.
pub struct Db {
    raw: *mut Raw,
    /// Prepared once, used again and again. Nothing (a zero address) stands for one that is in use.
    ready: RefCell<HashMap<Box<str>, *mut RawStatement>>,
    steps: Slot<u64>,
    /// So long it waits for a file that another program holds, in thousandths of a second.
    wait: c_int,
    side_by_side: Slot<bool>,
    marker: PhantomData<*mut Raw>,
}
// SAFETY: SQLite is built for several threads here ("threadsafe 2"): a connection may be used by
// one thread after the other. `Db` is not `Sync`, so two at the same time cannot happen.
unsafe impl Send for Db {}

pub enum How {
    /// Make the file if there is none.
    Create,
    /// It must be there already. A misspelled path is refused and leaves no empty file.
    Write,
    /// The same, and nothing can be changed through this connection.
    Read,
}

impl Db {
    /// `wait`: how long a file that another program holds is waited for.
    pub fn open(path: &Path, how: How, wait: Duration) -> Result<Self> {
        let name = CString::new(path.as_os_str().as_bytes()).map_err(|_| Refused(14))?;
        // read and write, no lock of its own, exact error codes; and maybe: create
        let flags = 0x2 | 0x8000 | 0x0200_0000 | if matches!(how, How::Create) { 0x4 } else { 0 };
        let mut raw = null_mut();
        // SAFETY: the name ends with a zero, `raw` is ours, and the database is closed by `Drop` even after a refusal.
        let code = unsafe { sqlite3_open_v2(name.as_ptr(), &mut raw, flags, null()) };
        let wait = c_int::try_from(wait.as_millis()).unwrap_or(c_int::MAX);
        let db = Self { raw, ready: RefCell::default(), steps: Slot::new(0), wait, side_by_side: Slot::new(false), marker: PhantomData };
        if code != OK {
            return Err(Refused(code));
        }
        db.wait_for_others(wait);
        // So much of the file it may keep in memory: two megabytes. Every computer has its own number otherwise, and a program that
        // runs for months seems to grow for the first days.
        db.run("PRAGMA cache_size = -2000", &[])?;
        if matches!(how, How::Read) {
            db.run("PRAGMA query_only = 1", &[])?;
        }
        Ok(db)
    }

    fn wait_for_others(&self, wait: c_int) {
        // SAFETY: the database is open.
        unsafe { sqlite3_busy_timeout(self.raw, wait) };
    }

    /// Get ready to write: readers and the writer work side by side then, and a look does not wait for the disk.
    ///
    /// Some places cannot do that, a network drive for example. And nobody can change it while somebody else holds the file, for
    /// example a copy that was just put back. The file can be used all the same, and each save waits for the disk. So this is no
    /// reason to refuse anything, and nobody waits for it. Once it has worked it costs nothing, so whoever writes says it each time.
    pub fn get_ready(&self) -> Result<()> {
        if self.side_by_side.get() {
            return Ok(());
        }
        self.wait_for_others(0);
        let mode = self.one("PRAGMA journal_mode = WAL", &[], |row| row.text(0));
        self.wait_for_others(self.wait);
        let works = match mode {
            Err(refused) if refused.is_the_place() => false,
            mode => mode?.is_some_and(|mode| mode == "wal"),
        };
        self.run(if works { "PRAGMA synchronous = NORMAL" } else { "PRAGMA synchronous = FULL" }, &[])?;
        self.side_by_side.set(works);
        Ok(())
    }

    /// Change something. The answer is the number of changed rows.
    pub fn run(&self, sql: &str, cells: &[Cell]) -> Result<usize> {
        self.each(sql, cells, |_| ())?;
        // SAFETY: the database is open.
        Ok(unsafe { sqlite3_changes(self.raw) } as usize)
    }

    /// Several commands without values, one after the other.
    pub fn script(&self, commands: &[&str]) -> Result<()> {
        commands.iter().try_for_each(|sql| self.run(sql, &[]).map(|_| ()))
    }

    pub fn one<T>(&self, sql: &str, cells: &[Cell], take: impl FnOnce(&Row) -> T) -> Result<Option<T>> {
        let (mut take, mut found) = (Some(take), None);
        self.each(sql, cells, |row| {
            if let Some(take) = take.take() {
                found = Some(take(row));
            }
        })?;
        Ok(found)
    }

    /// Each row of an answer.
    pub fn each(&self, sql: &str, cells: &[Cell], mut take: impl FnMut(&Row)) -> Result<()> {
        let statement = Busy { db: self, sql, raw: self.prepared(sql)? };
        // SAFETY: from here to its end the statement belongs to nobody else, because it is not among the ready ones.
        unsafe {
            if sqlite3_bind_parameter_count(statement.raw) as usize != cells.len() {
                return Err(Refused(WRONG_COUNT));
            }
            for (i, cell) in cells.iter().enumerate() {
                let at = i as c_int + 1;
                let code = match *cell {
                    Cell::Nothing => sqlite3_bind_null(statement.raw, at),
                    Cell::Number(n) => sqlite3_bind_int64(statement.raw, at, n),
                    // `null` as the last word means: the text stays where it is. It does, because
                    // `cells` lives longer than this function, and the statement forgets it below.
                    Cell::Text(t) => {
                        let bytes = c_int::try_from(t.len()).map_err(|_| Refused(18))?;
                        let begin = if t.is_empty() { c"".as_ptr() } else { t.as_ptr().cast() };
                        sqlite3_bind_text(statement.raw, at, begin, bytes, null())
                    }
                };
                if code != OK {
                    return Err(Refused(code));
                }
            }
            let wrong = Slot::new(false);
            loop {
                match sqlite3_step(statement.raw) {
                    ROW => take(&Row { statement: statement.raw, wrong: &wrong }),
                    DONE => break,
                    code => return Err(Refused(code)),
                }
                if wrong.get() {
                    return Err(Refused(WRONG_CELL));
                }
            }
        }
        Ok(())
    }

    fn prepared(&self, sql: &str) -> Result<*mut RawStatement> {
        if let Some(ready) = self.ready.borrow_mut().get_mut(sql)
            && !ready.is_null()
        {
            return Ok(std::mem::replace(ready, null_mut()));
        }
        let bytes = c_int::try_from(sql.len()).map_err(|_| Refused(18))?;
        let mut raw = null_mut();
        // SAFETY: the text has `bytes` bytes, and `raw` is ours.
        let code = unsafe { sqlite3_prepare_v2(self.raw, sql.as_ptr().cast(), bytes, &mut raw, null_mut()) };
        if code != OK || raw.is_null() { Err(Refused(if code == OK { 1 } else { code })) } else { Ok(raw) }
    }

    /// The number of the row that was put in last.
    pub fn newest(&self) -> i64 {
        // SAFETY: the database is open.
        unsafe { sqlite3_last_insert_rowid(self.raw) }
    }

    /// How many steps the database machine has made so far. This does not depend on how busy
    /// the computer is, so it says more about the work than the time does.
    pub fn steps(&self) -> u64 {
        self.steps.get()
    }

    /// Everything until `commit`, or nothing.
    pub fn begin(&self) -> Result<Transaction<'_>> {
        self.run("BEGIN IMMEDIATE", &[])?;
        Ok(Transaction { db: self })
    }
    /// The database as it is now, for several questions. Others may go on writing.
    pub fn look(&self) -> Result<Reading<'_>> {
        self.run("BEGIN", &[])?;
        Ok(Reading(Transaction { db: self }))
    }
    fn is_inside(&self) -> bool {
        // SAFETY: the database is open.
        unsafe { sqlite3_get_autocommit(self.raw) == 0 }
    }
}
impl Drop for Db {
    fn drop(&mut self) {
        // SAFETY: nobody else has this database or its statements any more.
        unsafe {
            // A zero address is allowed here and does nothing.
            for (_, raw) in self.ready.get_mut().drain() {
                sqlite3_finalize(raw);
            }
            sqlite3_close_v2(self.raw);
        }
    }
}

/// A statement while it is in use. Afterwards it is ready again, whatever happened.
struct Busy<'a> {
    db: &'a Db,
    sql: &'a str,
    raw: *mut RawStatement,
}
impl Drop for Busy<'_> {
    fn drop(&mut self) {
        // SAFETY: the statement is ours. After this it holds on to nothing of its last use: the
        // next use binds every value again, because the count is compared first.
        unsafe {
            sqlite3_reset(self.raw);
            self.db.steps.set(self.db.steps.get() + sqlite3_stmt_status(self.raw, 4, 1) as u64);
        }
        let mut ready = self.db.ready.borrow_mut();
        match ready.get_mut(self.sql) {
            Some(place) if place.is_null() => *place = self.raw,
            // The same words were used inside themselves. One of the two is enough.
            // SAFETY: this one is ours, and nobody hears of it any more.
            Some(_) => _ = unsafe { sqlite3_finalize(self.raw) },
            None => _ = ready.insert(self.sql.into(), self.raw),
        }
    }
}

/// Ends by itself. Whoever does not say `commit` has changed nothing.
#[must_use]
pub struct Transaction<'a> {
    db: &'a Db,
}
impl Transaction<'_> {
    pub fn commit(self) -> Result<()> {
        // If this is refused, the drop right after it takes everything back.
        self.db.run("COMMIT", &[]).map(|_| ())
    }
}
impl std::ops::Deref for Transaction<'_> {
    type Target = Db;
    fn deref(&self) -> &Db {
        self.db
    }
}
/// A transaction that only reads. There is nothing to commit.
pub struct Reading<'a>(Transaction<'a>);
impl std::ops::Deref for Reading<'_> {
    type Target = Db;
    fn deref(&self) -> &Db {
        self.0.db
    }
}
impl Drop for Transaction<'_> {
    fn drop(&mut self) {
        // After a commit there is nothing to end. After some errors the database has ended it itself.
        if self.db.is_inside() {
            let _ = self.db.run("ROLLBACK", &[]);
        }
    }
}

#[cfg(test)]
#[path = "sqlite_tests.rs"]
mod tests;
