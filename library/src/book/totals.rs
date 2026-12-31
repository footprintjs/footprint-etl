//! Where things come and go, everybody gets a total for each hour, also those who are left out.
//! Nobody could add that up later, because who is left out has no row.
//!
//! Next to them stands everybody's name once, with the newest hour. So who has a name is one look into a
//! short table, however many hours there are.
//!
//! A look is added up with all of its time as soon as it is saved, and it speaks until the next one is due. So everybody
//! in the newest answer stands in one more row, and whoever reads can take away what has not come yet.
use super::hours::Total;
use super::sums::split;
use crate::door::sqlite::{Cell, Db, Refused, Result, WRONG_CELL};
use crate::facts::Crowd;
use serde::{Serialize, de::DeserializeOwned};
use std::collections::HashMap;

/// The table of one source and how to add to it.
pub struct Totals {
    source: i64,
    add: String,
    /// The places of the values, in the order of the columns, and their names as one text.
    values: Vec<usize>,
    names: String,
}
/// One in the newest answer: its name, whether it got a row of its own, and its numbers. `null`: it had none.
type OneOfThem<Name> = (Name, bool, Vec<Option<i64>>);

fn as_text(list: &impl Serialize) -> Result<String> {
    serde_json::to_string(list).map_err(|_| Refused(WRONG_CELL))
}
fn from_text<List: DeserializeOwned>(text: &str) -> Result<List> {
    serde_json::from_str(text).map_err(|_| Refused(WRONG_CELL))
}
/// What one second of the newest look adds to the total of this name, and until when that look speaks. Nothing is
/// ahead when all of it has come.
pub(super) fn newest(db: &Db, source: i64, known: i64, name: &str, value: Option<&str>) -> Result<(Total, i64)> {
    let found = db.one("SELECT until, names, came FROM newest WHERE source = ? AND until > ?", &[source.into(), known.into()], |row| (row.number(0), row.text(1), row.text(2)))?;
    let Some((until, names, came)) = found else { return Ok((Total::default(), known)) };
    let (names, came): (Vec<String>, Vec<OneOfThem<String>>) = (from_text(&names)?, from_text(&came)?);
    let Some((_, kept, numbers)) = came.into_iter().find(|(one, ..)| one == name) else { return Ok((Total::default(), known)) };
    let number = value.and_then(|value| numbers.get(names.iter().position(|name| name == value)?).copied());
    let (good, none) = (matches!(number, Some(Some(_))), matches!(number, Some(None)));
    Ok((Total { there: 1, kept: kept.into(), good: good.into(), none: none.into(), total: number.flatten().unwrap_or(0).into() }, until))
}

pub fn table(source: i64) -> String {
    format!("totals_{source}")
}
/// The table with everybody's name.
pub fn names(source: i64) -> String {
    format!("names_{source}")
}
/// Nothing from the hours that began before this moment, one hour after the other, so the loop gets its turn in
/// between. The answer: how many totals went.
pub fn forget(db: &Db, limit: i64) -> Result<usize> {
    let (mut sources, mut gone) = (vec![], 0);
    db.each("SELECT name FROM sqlite_master WHERE type = 'table' AND name GLOB 'totals_*' ORDER BY name", &[], |row| sources.push(row.text(0)))?;
    for source in sources.iter().filter_map(|table| table.strip_prefix("totals_")?.parse().ok()) {
        let (totals, names) = (table(source), names(source));
        while let Some(hour) = db.one(&format!("SELECT hour FROM {totals} WHERE hour < ? ORDER BY hour LIMIT 1"), &[limit.into()], |row| row.number(0))? {
            gone += db.run(&format!("DELETE FROM {totals} WHERE hour = ?"), &[hour.into()])?;
        }
        db.run(&format!("DELETE FROM {names} WHERE last < ?"), &[limit.into()])?;
        // A source that has been silent for that long keeps nobody's name either.
        db.run("DELETE FROM newest WHERE source = ? AND until <= ?", &[source.into(), limit.into()])?;
    }
    Ok(gone)
}
/// The parts of one value: `total` is number times seconds, and what is too much for one cell goes `over`.
/// `good` are the seconds with a number, and `none` those in which it was there without one. What is left of
/// the time in which it was there: nobody added this value up then.
const PARTS: [&str; 4] = ["total", "over", "good", "none"];
pub fn part(name: &str, place: i64) -> String {
    format!("{name}{place}")
}

impl Totals {
    /// Make the tables, or the columns that are missing. `values`: what to add up, places and names.
    pub fn prepare(db: &Db, source: i64, values: &[(usize, &str)]) -> Result<Self> {
        let table = table(source);
        // `there` and `kept` are seconds: in the answer, and with a row of its own.
        db.run(&format!("CREATE TABLE IF NOT EXISTS {table} (hour INTEGER NOT NULL, name TEXT NOT NULL, there INTEGER NOT NULL, kept INTEGER NOT NULL, PRIMARY KEY (hour, name)) STRICT, WITHOUT ROWID"), &[])?;
        // Only the first look of each hour makes a new total for somebody. So the trigger costs nothing in all others.
        let names = names(source);
        db.run(&format!("CREATE TABLE IF NOT EXISTS {names} (name TEXT PRIMARY KEY, last INTEGER NOT NULL) STRICT, WITHOUT ROWID"), &[])?;
        db.run(&format!("CREATE TRIGGER IF NOT EXISTS who_came_{source} AFTER INSERT ON {table} BEGIN INSERT INTO {names} VALUES (new.name, new.hour) ON CONFLICT (name) DO UPDATE SET last = max(last, excluded.last); END"), &[])?;
        let mut places = HashMap::new();
        db.each("SELECT name, place FROM added WHERE source = ?", &[source.into()], |row| _ = places.insert(row.text(0), row.number(1)))?;
        let mut columns = vec![];
        for (_, name) in values {
            let place = match places.get(*name) {
                Some(place) => *place,
                None => {
                    let place = places.len() as i64;
                    for name in PARTS {
                        db.run(&format!("ALTER TABLE {table} ADD COLUMN {} INTEGER NOT NULL DEFAULT 0", part(name, place)), &[])?;
                    }
                    db.run("INSERT INTO added VALUES (?, ?, ?)", &[source.into(), place.into(), (*name).into()])?;
                    places.insert((*name).into(), place);
                    place
                }
            };
            columns.push(place);
        }
        let list: String = columns.iter().flat_map(|n| PARTS.map(|name| format!(", {}", part(name, *n)))).collect();
        let marks = ", ?".repeat(3 + PARTS.len() * columns.len());
        // Both parts stay below 2^62, so their sum always fits. What is too much goes over.
        let sums: String = columns
            .iter()
            .map(|n| format!(", total{n} = (total{n} + excluded.total{n}) & 4611686018427387903, over{n} = over{n} + excluded.over{n} + ((total{n} + excluded.total{n}) >> 62), good{n} = good{n} + excluded.good{n}, none{n} = none{n} + excluded.none{n}"))
            .collect();
        let add = format!("INSERT INTO {table} (hour, name, there, kept{list}) VALUES (?{marks}) ON CONFLICT (hour, name) DO UPDATE SET there = there + excluded.there, kept = kept + excluded.kept{sums}");
        let (values, names): (Vec<usize>, Vec<&str>) = values.iter().copied().unzip();
        Ok(Self { source, add, values, names: as_text(&names)? })
    }

    /// `hours`: in which hours this look lies, and with how many seconds of it. `until`: the end of its time.
    pub fn add(&self, db: &Db, hours: &[(i64, i64)], until: i64, crowd: &Crowd) -> Result<()> {
        let came: Vec<OneOfThem<&str>> = crowd.members.iter().map(|m| (&*m.name, m.kept, self.values.iter().map(|value| m.values[*value].ok()).collect())).collect();
        db.run("INSERT OR REPLACE INTO newest VALUES (?, ?, ?, ?)", &[self.source.into(), until.into(), self.names.as_str().into(), as_text(&came)?.as_str().into()])?;
        let mut cells: Vec<Cell> = Vec::with_capacity(4 + PARTS.len() * self.values.len());
        for (hour, seconds) in hours {
            for member in &crowd.members {
                cells.clear();
                cells.extend([Cell::from(*hour), (&*member.name).into(), (*seconds).into(), if member.kept { *seconds } else { 0 }.into()]);
                for value in &self.values {
                    let (number, good, none) = member.values[*value].map_or((0, 0, *seconds), |n| (n, *seconds, 0));
                    let (total, over) = split(i128::from(number) * i128::from(good));
                    cells.extend([Cell::from(total), over.into(), good.into(), none.into()]);
                }
                db.run(&self.add, &cells)?;
            }
        }
        Ok(())
    }
}
