//! The rows of those who come and go, in a database file of their own. An app that keeps such
//! rows already can use its own place instead, and needs none of this.
use crate::door::sqlite::{Cell, Db, How, Refused, Result, WRONG_CELL};
use crate::door::system::{FileId, file_at};
use crate::facts::Crowd;
use crate::look::{Rows, When};
use crate::shape::Source;
use serde_json::{Map, Value};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Duration;

const VERSION: i64 = 1;
const TABLES: &[&str] = &[
    // One row for each look, also when nobody was there.
    "CREATE TABLE looks (source TEXT NOT NULL, at INTEGER NOT NULL, until INTEGER NOT NULL, wall INTEGER NOT NULL,
       came INTEGER NOT NULL, left_out INTEGER NOT NULL, not_used INTEGER NOT NULL, names TEXT NOT NULL, PRIMARY KEY (source, at)) STRICT, WITHOUT ROWID",
    // `numbers`: in the order of `names` of that look, each a number, or the word for what was wrong with it.
    "CREATE TABLE came (source TEXT NOT NULL, at INTEGER NOT NULL, name TEXT NOT NULL, numbers TEXT NOT NULL,
       PRIMARY KEY (source, at, name)) STRICT, WITHOUT ROWID",
];

pub struct RowsFile {
    path: PathBuf,
    wait: Duration,
    open: Mutex<Option<(Db, FileId)>>,
}
impl RowsFile {
    /// Begin a new one. Whatever is at this place already stays as it is, and then this is refused.
    pub fn create(path: &Path) -> Result<()> {
        if path.exists() {
            return Err(Refused(14));
        }
        let db = Db::open(path, How::Create, Duration::ZERO)?;
        db.get_ready()?;
        let all = db.begin()?;
        all.script(TABLES)?;
        all.run(&format!("PRAGMA user_version = {VERSION}"), &[])?;
        all.commit()
    }
    pub fn new(path: PathBuf, wait: Duration) -> Self {
        Self { path, wait, open: Mutex::default() }
    }
    /// Nothing from before this moment. The answer: how many rows went.
    pub fn forget(&self, before: i64) -> Result<usize> {
        let mut open = self.open.lock().unwrap_or_else(|e| e.into_inner());
        let db = self.db(&mut open)?;
        // Sources by name, each with its own few steps, so the loop gets its turn in between.
        let mut sources = vec![];
        db.each("SELECT DISTINCT source FROM looks", &[], |row| sources.push(row.text(0)))?;
        let mut gone = 0;
        for source in sources {
            loop {
                let cells = [source.as_str().into(), before.into()];
                let Some(at) = db.one("SELECT at FROM looks WHERE source = ? AND at < ? ORDER BY at LIMIT 1", &cells, |row| row.number(0))? else { break };
                let all = db.begin()?;
                for sql in ["DELETE FROM came WHERE source = ? AND at = ?", "DELETE FROM looks WHERE source = ? AND at = ?"] {
                    gone += all.run(sql, &[source.as_str().into(), at.into()])?;
                }
                all.commit()?;
            }
        }
        Ok(gone)
    }

    /// The file at this place, if it is still the one that we opened. Otherwise the one that is there now.
    fn db<'a>(&self, open: &'a mut Option<(Db, FileId)>) -> Result<&'a Db> {
        let now = file_at(&self.path);
        if open.as_ref().is_some_and(|(_, opened)| Some(*opened) != now) {
            *open = None;
        }
        if open.is_none() {
            let db = Db::open(&self.path, How::Write, self.wait)?;
            check(&db)?;
            *open = Some((db, now.ok_or(Refused(14))?));
        }
        let db = &open.as_ref().expect("it is open now").0;
        db.get_ready()?;
        Ok(db)
    }
}
fn check(db: &Db) -> Result<()> {
    let version = db.one("PRAGMA user_version", &[], |row| row.number(0))?;
    // 26: this is not such a file.
    if version == Some(VERSION) { Ok(()) } else { Err(Refused(26)) }
}

impl Rows for RowsFile {
    fn keep(&self, source: &Source, When { at, until, wall }: When, crowd: &Crowd, not_used: i64) -> std::result::Result<(), i64> {
        let mut open = self.open.lock().unwrap_or_else(|e| e.into_inner());
        let write = |db: &Db| {
            let all = db.begin()?;
            let name = Cell::from(source.name.as_str());
            all.run("DELETE FROM came WHERE source = ? AND at = ?", &[name, at.into()])?;
            let count = [crowd.members.len() as i64, crowd.left_out(), not_used].map(Cell::from);
            // The settings may change later, so each look says itself what its numbers are.
            let names = serde_json::to_string(&source.values.iter().map(|v| &v.name).collect::<Vec<_>>()).map_err(|_| Refused(WRONG_CELL))?;
            all.run("INSERT OR REPLACE INTO looks VALUES (?, ?, ?, ?, ?, ?, ?, ?)", &[name, at.into(), until.into(), wall.into(), count[0], count[1], count[2], Cell::Text(&names)])?;
            let mut numbers = String::new();
            for member in crowd.kept() {
                numbers.clear();
                numbers.push('[');
                for value in &member.values {
                    if numbers.len() > 1 {
                        numbers.push(',');
                    }
                    match value {
                        Ok(n) => numbers.push_str(&n.to_string()),
                        Err(kind) => numbers.extend(["\"", kind.word(), "\""]),
                    }
                }
                numbers.push(']');
                all.run("INSERT INTO came VALUES (?, ?, ?, ?)", &[name, at.into(), Cell::Text(&member.name), Cell::Text(&numbers)])?;
            }
            all.commit()
        };
        self.db(&mut open).and_then(write).map_err(|refused| refused.0.into())
    }
}

/// For everybody who only reads.
pub struct RowsReader(Db);
/// One look, and what it knows about one name.
#[derive(Clone, PartialEq, Debug)]
pub struct Then {
    pub at: i64,
    pub until: i64,
    pub came: i64,
    pub left_out: i64,
    pub not_used: i64,
    /// Its numbers by their names. Nothing: it has no row.
    pub numbers: Option<Map<String, Value>>,
}
impl RowsReader {
    pub fn open(path: &Path, wait: Duration) -> Result<Self> {
        let db = Db::open(path, How::Read, wait)?;
        check(&db)?;
        Ok(Self(db))
    }
    /// The look that this moment belongs to. Nothing: there was none, or its rows are not here.
    pub fn then(&self, source: &str, name: &str, at: i64) -> Result<Option<Then>> {
        let db = self.0.look()?;
        let then = db.one("SELECT at, until, came, left_out, not_used, names FROM looks WHERE source = ? AND at <= ? ORDER BY at DESC LIMIT 1", &[source.into(), at.into()], |row| {
            (Then { at: row.number(0), until: row.number(1), came: row.number(2), left_out: row.number(3), not_used: row.number(4), numbers: None }, row.text(5))
        })?;
        let Some((mut then, names)) = then.filter(|(then, _)| at < then.until) else { return Ok(None) };
        let numbers = db.one("SELECT numbers FROM came WHERE source = ? AND at = ? AND name = ?", &[source.into(), then.at.into(), name.into()], |row| row.text(0))?;
        if let Some(numbers) = numbers {
            let (names, numbers): (Vec<String>, Vec<Value>) = (read(&names)?, read(&numbers)?);
            then.numbers = Some(names.into_iter().zip(numbers).collect());
        }
        Ok(Some(then))
    }
}

fn read<T: serde::de::DeserializeOwned>(text: &str) -> Result<T> {
    serde_json::from_str(text).map_err(|_| Refused(WRONG_CELL))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::facts::Member;
    use crate::reasons::Kind;
    use crate::scratch::Scratch;
    use crate::shape::{Keep, Things};
    use serde_json::json;

    const WHEN: When = When { at: 10, until: 20, wall: 10 };
    fn source() -> Source {
        let value = |name: &str| crate::shape::Value { name: name.into(), what: String::new(), unit: String::new(), decimals: 0 };
        Source { name: "clients".into(), things: Things::ComeAndGo(Keep::default()), values: vec![value("in"), value("out")] }
    }
    fn crowd(names: &[(&str, i64, bool)]) -> Crowd {
        let member = |(name, n, kept): &(&str, i64, bool)| Member { name: (*name).into(), values: vec![Ok(*n), Err(Kind::NoNumber)], kept: *kept };
        Crowd { members: names.iter().map(member).collect() }
    }

    #[test]
    fn a_look_written_twice_is_there_once_and_an_empty_one_is_there_too() {
        let folder = Scratch::new("rows");
        let path = folder.path("rows.db");
        let file = RowsFile::new(path.clone(), Duration::ZERO);
        assert_eq!(file.keep(&source(), WHEN, &crowd(&[]), 1), Err(14), "it never begins a new file by itself");
        RowsFile::create(&path).unwrap();
        assert_eq!(RowsFile::create(&path), Err(Refused(14)));
        file.keep(&source(), WHEN, &crowd(&[("a", 1, true), ("b", 2, true)]), 1).unwrap();
        file.keep(&source(), WHEN, &crowd(&[("b", 3, true), ("c", 4, false)]), 1).unwrap();
        file.keep(&source(), When { at: 20, until: 30, ..WHEN }, &crowd(&[]), 1).unwrap();
        let reader = RowsReader::open(&path, Duration::ZERO).unwrap();
        let then = |name: &str, at: i64| reader.then("clients", name, at).unwrap().map(|t| (t.at, t.came, t.left_out, t.numbers.map(Value::Object)));
        assert_eq!(then("b", 19), Some((10, 2, 1, Some(json!({"in": 3, "out": "no_number"})))));
        assert_eq!((then("a", 10), then("a", 25), then("a", 9)), (Some((10, 2, 1, None)), Some((20, 0, 0, None)), None));
        assert_eq!(then("a", 30), None, "no look counts for longer than it said");
        assert_eq!(file.forget(20).unwrap(), 2);
        assert_eq!((then("b", 19), then("b", 20)), (None, Some((20, 0, 0, None))));
    }

    /// Finding: a copy that was put back stayed as copies are. Then each reader kept the loop from writing.
    #[test]
    fn also_in_a_copy_that_was_put_back_readers_do_not_disturb_the_loop() {
        let folder = Scratch::new("rows-copy");
        let [path, copy] = ["rows.db", "copy.db"].map(|name| folder.path(name));
        RowsFile::create(&path).unwrap();
        Db::open(&path, How::Write, Duration::ZERO).unwrap().run("VACUUM INTO ?", &[copy.to_str().unwrap().into()]).unwrap();
        for end in ["-wal", "-shm"] {
            let _ = std::fs::remove_file(folder.path(&format!("rows.db{end}")));
        }
        std::fs::rename(&copy, &path).unwrap();
        let file = RowsFile::new(path.clone(), Duration::ZERO);
        file.keep(&source(), WHEN, &crowd(&[]), 1).unwrap();
        let reader = Db::open(&path, How::Read, Duration::ZERO).unwrap();
        let reads = reader.look().unwrap();
        assert_eq!(reads.one("SELECT count(*) FROM looks", &[], |row| row.number(0)), Ok(Some(1)));
        file.keep(&source(), When { at: 20, until: 30, ..WHEN }, &crowd(&[]), 1).unwrap();
    }

    #[test]
    fn a_file_that_was_taken_away_or_is_another_one_is_refused() {
        let folder = Scratch::new("rows-gone");
        let path = folder.path("rows.db");
        RowsFile::create(&path).unwrap();
        let file = RowsFile::new(path.clone(), Duration::ZERO);
        file.keep(&source(), WHEN, &crowd(&[]), 1).unwrap();
        std::fs::rename(&path, folder.path("away.db")).unwrap();
        assert_eq!(file.keep(&source(), WHEN, &crowd(&[]), 1), Err(14));
        std::fs::write(&path, "no database at all, but long enough to be looked at, and that takes some more words than one would think").unwrap();
        assert_eq!(file.keep(&source(), WHEN, &crowd(&[]), 1), Err(26));
    }
}
