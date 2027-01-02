//! What the book said last about each series. The loop keeps this in its memory, so a quiet look
//! reads nothing from the disk. It changes only together with the book: after a refused save it
//! is thrown away and read again.
use super::sums::{Last, Said, join};
use super::totals::Totals;
use crate::ask::Expected;
use crate::door::sqlite::{Db, Refused, Result, WRONG_CELL};
use crate::names::plain;
use crate::reasons::{Kind, Trouble};
use crate::shape::{Shape, Things, Value};
use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;

pub const PROGRAM: usize = 0;
/// The counts of a source: how many were there and got no row, only where things come and go, and how many
/// lines of its answer were not used.
pub const LEFT_OUT: &str = "left out";
pub const NOT_USED: &str = "not used";

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Level {
    Program,
    Source,
    Count,
    Thing,
    Value,
}
impl Level {
    const ALL: [Self; 5] = [Self::Program, Self::Source, Self::Count, Self::Thing, Self::Value];
    pub fn word(self) -> &'static str {
        match self {
            Self::Program => "program",
            Self::Source => "source",
            Self::Count => "count",
            Self::Thing => "thing",
            Self::Value => "value",
        }
    }
    pub fn from_word(word: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|level| level.word() == word)
    }
    /// Our program and a thing are there or not, so their number is always 1. The lowest and the highest one
    /// are kept only for the others.
    pub fn can_change(self) -> bool {
        matches!(self, Self::Source | Self::Count | Self::Value)
    }
}

pub struct Series {
    /// 0 as long as the book does not know it.
    pub id: i64,
    pub above: usize,
    pub level: Level,
    pub name: Arc<str>,
    pub last: Option<Last>,
    /// Is it on a list now?
    listed: bool,
}
impl Series {
    fn has_had_a_number(&self) -> bool {
        self.last.as_ref().is_some_and(|last| matches!(last.state, Said::Number(_)) || last.good > 0)
    }
}
/// Its last word is that nobody asks for it, or it never had one.
pub fn is_off(last: Option<&Last>) -> bool {
    matches!(last, Some(Last { state: Said::Gap(Trouble { kind: Kind::OffTheList, .. }), .. }) | None)
}
pub struct Place {
    pub at: usize,
    /// Only where things come and go.
    pub left_out: Option<usize>,
    pub not_used: usize,
    /// Each thing that has to come. Its values follow right after it, in the order of the settings.
    pub things: HashMap<Arc<str>, usize>,
    /// The same in the order of their names.
    pub order: Vec<Arc<str>>,
    /// For each value: has anybody ever had this number? Also somebody who is on no list any more.
    anybody: Vec<bool>,
    /// How to add up, once its table is there.
    pub totals: Option<Totals>,
}
pub struct Tree {
    pub all: Vec<Series>,
    pub sources: Vec<Place>,
    /// What is on no list any more, but its last row does not say so yet.
    pub gone: Vec<usize>,
    /// All things and values that are on no list, by what stands above them. Some of them may come back.
    away: HashMap<usize, HashMap<Arc<str>, usize>>,
    /// The end of what is told. Nothing as long as the book is empty.
    pub covered: Option<i64>,
    /// The newest row about the clock on the wall: since when, the era, and how far it is behind.
    pub clock: Option<(i64, i64, i64)>,
}

impl Tree {
    pub fn load(db: &Db, shape: &Shape) -> Result<Self> {
        let covered = db.one("SELECT covered FROM alive", &[], |row| row.number(0))?;
        let clock = db.one("SELECT at, era, shift FROM clock ORDER BY at DESC LIMIT 1", &[], |row| (row.number(0), row.number(1), row.number(2)))?;
        let mut tree = Self { all: vec![], sources: vec![], gone: vec![], away: HashMap::new(), covered, clock };
        tree.all.push(Series { id: 1, above: PROGRAM, level: Level::Program, name: "our program".into(), last: last(db, 1)?, listed: true });
        let mut book = Names::read(db)?;
        for source in &shape.sources {
            let at = tree.take(db, &mut book, PROGRAM, Level::Source, source.name.as_str().into())?;
            let left_out = source.crowd().map(|_| tree.take(db, &mut book, at, Level::Count, LEFT_OUT.into())).transpose()?;
            let not_used = tree.take(db, &mut book, at, Level::Count, NOT_USED.into())?;
            let mut place = Place { at, left_out, not_used, things: HashMap::new(), order: vec![], anybody: vec![false; source.values.len()], totals: None };
            place.order = match &source.things {
                Things::Listed(names) => names.iter().map(|n| n.as_str().into()).collect(),
                Things::Learned { gone } => {
                    let mut all = vec![];
                    for (name, id) in book.under(tree.all[at].id, Level::Thing) {
                        // Whoever was taken off is expected again only when it came again. Nobody missed it until then.
                        if !gone.iter().any(|g| **g == *name) && !is_off(last(db, id)?.as_ref()) {
                            all.push(name);
                        }
                    }
                    all
                }
                Things::ComeAndGo(_) => vec![],
            };
            place.order.sort();
            for name in &place.order {
                let thing = tree.take(db, &mut book, at, Level::Thing, name.clone())?;
                for value in &source.values {
                    tree.take(db, &mut book, thing, Level::Value, value.name.as_str().into())?;
                }
                place.things.insert(name.clone(), thing);
            }
            tree.sources.push(place);
        }
        tree.see_who_is_gone(db, book)?;
        for (place, source) in shape.sources.iter().enumerate() {
            let at = tree.sources[place].at;
            let had: BTreeSet<&str> = tree.all.iter().filter(|s| s.level == Level::Value && tree.all[s.above].above == at && s.has_had_a_number()).map(|s| &*s.name).collect();
            let anybody = source.values.iter().map(|value| had.contains(value.name.as_str())).collect();
            tree.sources[place].anybody = anybody;
        }
        Ok(tree)
    }

    fn take(&mut self, db: &Db, book: &mut Names, above: usize, level: Level, name: Arc<str>) -> Result<usize> {
        let id = book.take(self.all[above].id, level, &name);
        let last = if id == 0 { None } else { last(db, id)? };
        self.all.push(Series { id, above, level, name, last, listed: true });
        Ok(self.all.len() - 1)
    }

    /// Whatever is left in the book is on no list any more. Its last row has to say so. What hangs
    /// under something that is gone itself has nothing to say.
    fn see_who_is_gone(&mut self, db: &Db, book: Names) -> Result<()> {
        let mut places: HashMap<i64, usize> = self.all.iter().enumerate().filter(|(_, s)| s.id != 0).map(|(at, s)| (s.id, at)).collect();
        for (id, above, level, name) in book.rest() {
            let Some(&above) = places.get(&above) else { continue };
            let series = Series { id, above, level, name, last: last(db, id)?, listed: false };
            places.insert(id, self.all.len());
            if self.all[above].listed && !is_off(series.last.as_ref()) {
                self.gone.push(self.all.len());
            }
            if matches!(level, Level::Thing | Level::Value) {
                self.away.entry(above).or_default().insert(series.name.clone(), self.all.len());
            }
            self.all.push(series);
        }
        Ok(())
    }

    /// A thing that came for the first time, or for the first time since it was taken off. The book hears of it with the next save.
    pub fn learn<'a>(&mut self, source: usize, name: &Arc<str>, values: impl Iterator<Item = &'a str>) -> usize {
        let (above, at) = (self.sources[source].at, self.all.len());
        let before = self.away.get_mut(&above).and_then(|things| things.remove(name));
        let mut its_values = before.and_then(|thing| self.away.remove(&thing)).unwrap_or_default();
        self.back(before, above, Level::Thing, name.clone());
        for value in values {
            self.back(its_values.remove(value), at, Level::Value, value.into());
        }
        // Nobody asks for these any more. Without a word their old numbers would hold again.
        for (value, before) in its_values {
            self.back(Some(before), at, Level::Value, value);
            if !is_off(self.all[before].last.as_ref()) {
                self.gone.push(self.all.len() - 1);
            }
        }
        let place = &mut self.sources[source];
        place.things.insert(name.clone(), at);
        place.order.insert(place.order.partition_point(|n| n < name), name.clone());
        at
    }

    /// `before`: where its series stood until now, if the book knows it.
    fn back(&mut self, before: Option<usize>, above: usize, level: Level, name: Arc<str>) {
        let (id, last) = before.map_or((0, None), |n| (self.all[n].id, self.all[n].last.clone()));
        self.all.push(Series { id, above, level, name, last, listed: true });
    }

    /// A number of somebody who has to come. From now on somebody has had it.
    pub fn has_a_number(&mut self, at: usize) {
        let thing = self.all[at].above;
        if self.all[at].level == Level::Value
            && let Some(place) = self.sources.iter_mut().find(|place| place.at == self.all[thing].above)
            && let Some(one) = place.anybody.get_mut(at - thing - 1)
        {
            *one = true;
        }
    }
    /// Who has to come from this source, and with which numbers? Nobody has a place here where things come and go.
    pub fn expected(&self, source: usize, names: &[Value]) -> Expected {
        let (place, values) = (&self.sources[source], names.len());
        let never = place.order.iter().enumerate().flat_map(|(n, name)| (0..values).map(move |value| (n, value, place.things[name] + 1 + value)));
        let said = |at: usize| match &self.all[at].last {
            last @ Some(Last { state: Said::Gap(trouble), .. }) if !is_off(last.as_ref()) => Some(trouble.kind),
            _ => None,
        };
        let never = never.filter(|(.., at)| !self.all[*at].has_had_a_number()).map(|(n, value, at)| ((n, value), said(at))).collect();
        let away = self.away.get(&place.at).into_iter().flatten().flat_map(|(name, thing)| self.away.get(thing).into_iter().flatten().map(move |(value, at)| (name, value, *at)));
        let before = away.filter(|(.., at)| self.all[*at].has_had_a_number());
        let before = before.filter_map(|(name, value, _)| Some((name.clone(), names.iter().position(|one| *one.name == **value)?))).collect();
        Expected::learned(place.order.clone(), never, place.anybody.clone(), before)
    }

    /// Up to this moment, in how many seconds had this series a number, and everything above it, too?
    pub fn good(&self, at: usize, moment: i64) -> i64 {
        let above = self.good_above(at, moment);
        self.all[at].last.as_ref().map_or(0, |l| l.good_at(above))
    }
    pub fn good_above(&self, at: usize, moment: i64) -> i64 {
        if at == PROGRAM { moment } else { self.good(self.all[at].above, moment) }
    }

    /// Give something new its number in the book. What stands above it comes first.
    pub fn enter(&mut self, db: &Db, at: usize) -> Result<i64> {
        if self.all[at].id == 0 {
            let above = self.enter(db, self.all[at].above)?;
            let s = &self.all[at];
            let plain = plain(&s.name);
            db.run("INSERT INTO series (above, kind, name, plain) VALUES (?, ?, ?, ?)", &[above.into(), s.level.word().into(), (&*s.name).into(), plain.as_str().into()])?;
            self.all[at].id = db.newest();
        }
        Ok(self.all[at].id)
    }
}

/// All series that the book knows, until somebody takes them.
struct Names(HashMap<(i64, Level), HashMap<Arc<str>, i64>>);
impl Names {
    fn read(db: &Db) -> Result<Self> {
        let (mut names, mut wrong) = (Self(HashMap::new()), false);
        db.each("SELECT id, above, kind, name FROM series WHERE id > 1", &[], |row| {
            match Level::from_word(&row.text(2)) {
                Some(level) => _ = names.0.entry((row.number(1), level)).or_default().insert(row.text(3).into(), row.number(0)),
                None => wrong = true,
            }
        })?;
        if wrong { Err(Refused(WRONG_CELL)) } else { Ok(names) }
    }
    fn take(&mut self, above: i64, level: Level, name: &str) -> i64 {
        self.0.get_mut(&(above, level)).and_then(|n| n.remove(name)).unwrap_or(0)
    }
    fn under(&self, above: i64, level: Level) -> impl Iterator<Item = (Arc<str>, i64)> {
        self.0.get(&(above, level)).into_iter().flat_map(|names| names.iter().map(|(name, id)| (name.clone(), *id)))
    }
    /// In the order of their numbers, so what stands above comes first.
    fn rest(self) -> Vec<(i64, i64, Level, Arc<str>)> {
        let mut rest: Vec<_> = self.0.into_iter().flat_map(|((above, level), names)| names.into_iter().map(move |(name, id)| (id, above, level, name))).collect();
        rest.sort_by_key(|(id, ..)| *id);
        rest
    }
}

/// The newest row of a series.
fn last(db: &Db, id: i64) -> Result<Option<Last>> {
    let row = db.one(
        "SELECT at, number, seen, above, good, total, over FROM said WHERE series = ? ORDER BY at DESC LIMIT 1",
        &[id.into()],
        |row| (row.number(0), row.maybe(1), row.maybe_text(2), row.number(3), row.number(4), join(row.number(5), row.number(6))),
    )?;
    let Some((at, number, seen, above, good, total)) = row else { return Ok(None) };
    let state = match number {
        Some(n) => Said::Number(n),
        None => Said::Gap(trouble(&seen.unwrap_or_default())?),
    };
    Ok(Some(Last { at, state, above, good, total }))
}
/// What was seen, as it stands in a row of a gap.
pub fn trouble(seen: &str) -> Result<Trouble> {
    serde_json::from_str(seen).ok().and_then(|seen| Trouble::from_seen(&seen)).ok_or(Refused(WRONG_CELL))
}
