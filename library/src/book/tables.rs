//! The tables. One of them holds everything that was found out, and one rule holds for all of
//! it: a row says what holds from its moment on, until the next row of the same series.
use crate::door::sqlite::{Db, Result};

pub const VERSION: i64 = 1;

const TABLES: &[&str] = &[
    // A name for this book, so that its little companion file can be recognised.
    "CREATE TABLE book (one INTEGER PRIMARY KEY CHECK (one = 1), born TEXT NOT NULL) STRICT",
    // The sign of life: everything before `covered` is told, and nothing before `kept_from` is kept. `goodbye`: 1 when somebody
    // stopped the program there. The clocks as they were at the last look, or at that goodbye.
    "CREATE TABLE alive (one INTEGER PRIMARY KEY CHECK (one = 1),
       first INTEGER NOT NULL, covered INTEGER NOT NULL, kept_from INTEGER NOT NULL, goodbye INTEGER NOT NULL,
       wall INTEGER NOT NULL, steady INTEGER NOT NULL, awake INTEGER NOT NULL, boot TEXT NOT NULL,
       CHECK (first <= kept_from AND kept_from <= covered)) STRICT",
    // How far the clock on the wall was behind our own line, and since when. A new row only when it was set.
    "CREATE TABLE clock (at INTEGER PRIMARY KEY, era INTEGER NOT NULL, shift INTEGER NOT NULL) STRICT",
    // Our program looks at sources, in their answers are things, and things have values. Each of
    // them is a series, and `above` is the one it hangs under. `plain` is the name without what
    // does not matter in a name.
    "CREATE TABLE series (id INTEGER PRIMARY KEY, above INTEGER, kind TEXT NOT NULL, name TEXT NOT NULL, plain TEXT NOT NULL,
       UNIQUE (above, kind, name), CHECK ((above IS NULL) = (id = 1))) STRICT",
    "CREATE INDEX by_plain_name ON series (above, kind, plain)",
    // What the values of a source mean.
    "CREATE TABLE meaning (source TEXT NOT NULL, name TEXT NOT NULL, what TEXT NOT NULL, unit TEXT NOT NULL, decimals INTEGER NOT NULL,
       PRIMARY KEY (source, name)) STRICT, WITHOUT ROWID",
    // A number, or a reason with its evidence. Never both, never nothing. The rest are sums up to this moment:
    //   above  seconds in which everything above had a number (for the program: the moment itself)
    //   good   seconds in which this one had a number, too
    //   total  number times seconds, in two parts: over * 2^62 + total
    //   same   seconds with this same reason, and `nth`: the how manieth gap with it this is. Those that nobody can
    //          see, because something further up was missing all the time, do not count.
    "CREATE TABLE said (series INTEGER NOT NULL, at INTEGER NOT NULL, number INTEGER, why TEXT, place TEXT, seen TEXT,
       above INTEGER NOT NULL, good INTEGER NOT NULL, total INTEGER NOT NULL, over INTEGER NOT NULL, same INTEGER, nth INTEGER,
       PRIMARY KEY (series, at),
       CHECK ((number IS NULL) <> (why IS NULL)),
       CHECK ((why IS NULL) = (seen IS NULL) AND (why IS NULL) = (place IS NULL) AND (why IS NULL) = (same IS NULL) AND (why IS NULL) = (nth IS NULL)))
       STRICT, WITHOUT ROWID",
    "CREATE INDEX gaps_by_reason ON said (series, why, at) WHERE why IS NOT NULL",
    "CREATE INDEX gaps_in_time ON said (series, at) WHERE why IS NOT NULL",
    "CREATE INDEX all_in_time ON said (at)",
    // The lowest and the highest number that came in each piece of time. `size` in seconds.
    "CREATE TABLE pieces (series INTEGER NOT NULL, size INTEGER NOT NULL, piece INTEGER NOT NULL, low INTEGER NOT NULL, high INTEGER NOT NULL,
       PRIMARY KEY (series, size, piece)) STRICT, WITHOUT ROWID",
    // Where things come and go: which value is added up in which column of its table of totals.
    "CREATE TABLE added (source INTEGER NOT NULL, place INTEGER NOT NULL, name TEXT NOT NULL,
       PRIMARY KEY (source, place), UNIQUE (source, name)) STRICT, WITHOUT ROWID",
    // And who was in the newest answer, until when that look speaks, and which values were added up. Two lists as JSON.
    "CREATE TABLE newest (source INTEGER PRIMARY KEY, until INTEGER NOT NULL, names TEXT NOT NULL, came TEXT NOT NULL) STRICT",
    // The database itself refuses to lose what still counts. A row still counts as long as no later
    // row of its series holds at the moment from which on everything is kept.
    "CREATE TRIGGER a_moment_is_written_once BEFORE UPDATE ON said BEGIN SELECT RAISE(ABORT, 'a moment is written only once'); END",
    "CREATE TRIGGER what_still_holds_stays BEFORE DELETE ON said
       WHEN NOT EXISTS (SELECT 1 FROM said later WHERE later.series = old.series AND later.at > old.at AND later.at <= (SELECT kept_from FROM alive))
       BEGIN SELECT RAISE(ABORT, 'this row still holds'); END",
    "CREATE TRIGGER pieces_stay_too BEFORE DELETE ON pieces
       WHEN (old.piece + 1) * old.size > (SELECT kept_from FROM alive)
       BEGIN SELECT RAISE(ABORT, 'this piece still counts'); END",
];

/// Make the tables in an empty file. The number is the version of what is there instead.
pub fn prepare(db: &Db) -> Result<std::result::Result<(), i64>> {
    let tables = db.one("SELECT count(*) FROM sqlite_master", &[], |row| row.number(0))?.unwrap_or(0);
    let version = version(db)?;
    if version != 0 || tables != 0 {
        return Ok(Err(version));
    }
    db.get_ready()?;
    let all = db.begin()?;
    all.script(TABLES)?;
    all.run("INSERT INTO book VALUES (1, lower(hex(randomblob(16))))", &[])?;
    all.run("INSERT INTO series VALUES (1, NULL, 'program', 'our program', '')", &[])?;
    all.run(&format!("PRAGMA user_version = {VERSION}"), &[])?;
    all.commit()?;
    Ok(Ok(()))
}
/// Are they the tables that we know?
pub fn check(db: &Db) -> Result<std::result::Result<(), i64>> {
    let version = version(db)?;
    Ok(if version == VERSION { Ok(()) } else { Err(version) })
}
pub fn version(db: &Db) -> Result<i64> {
    Ok(db.one("PRAGMA user_version", &[], |row| row.number(0))?.unwrap_or(0))
}
