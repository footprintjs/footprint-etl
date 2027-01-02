//! Who and what comes each time? Nobody can expect more than that, so a proposal must not either.
//!
//! It goes by the rule by which the looks say that something is missing: at each round of a script everybody has to come, and with all of
//! their numbers. What a round left out at least once is not expected.
use super::format::BETWEEN;
use super::propose::Sent;
use super::{Database, Row};
use crate::ask::number;
use std::collections::{BTreeMap, BTreeSet};

/// What the rounds show about the lines with one name.
#[derive(Default)]
pub(super) struct Habit {
    /// Each thing, and when it came first and last.
    pub things: BTreeMap<String, (i64, i64)>,
    /// For each number: how often a thing came with it in a round.
    with: BTreeMap<String, usize>,
    /// How often a thing came in a round.
    times: usize,
}
impl Habit {
    /// Did everybody have it each time?
    pub fn is_always_there(&self, field: &str) -> bool {
        self.with.get(field) == Some(&self.times)
    }
    /// The names of those for whom this is so: when they came first and last.
    pub fn who(&self, is_one: impl Fn((i64, i64)) -> bool) -> Vec<String> {
        self.things.iter().filter(|(_, came)| is_one(**came)).map(|(name, _)| name.clone()).collect()
    }
}

/// `names`: for the name of a line the labels that say whom it is about.
pub(super) fn habits(database: &dyn Database, rounds: &[Sent], names: &BTreeMap<String, Vec<String>>) -> BTreeMap<String, Habit> {
    let mut all: BTreeMap<String, Habit> = BTreeMap::new();
    for round in rounds {
        // Many scripts send one line for each number, so only the whole round says who had what.
        let mut now: BTreeMap<(String, String), BTreeSet<String>> = BTreeMap::new();
        for text in &round.texts {
            let _ = database.read(text, None, &mut |row| {
                let Some(row) = row.filter(|row| row.is_whole) else { return };
                let Some(thing) = names.get(&*row.name).and_then(|names| thing(&row, names)) else { return };
                let had = now.entry((row.name.into_owned(), thing)).or_default();
                had.extend(row.fields.into_iter().filter(|(_, value)| value.number.as_ref().is_some_and(|text| number(text, 0).is_some())).map(|(field, _)| field.into_owned()));
            });
        }
        for ((line, thing), had) in now {
            let habit = all.entry(line).or_default();
            habit.times += 1;
            habit.things.entry(thing).or_insert((round.came, round.came)).1 = round.came;
            for field in had {
                *habit.with.entry(field).or_default() += 1;
            }
        }
    }
    all
}
fn thing(row: &Row, names: &[String]) -> Option<String> {
    let all: Option<Vec<&str>> = names.iter().map(|name| row.label(name)).collect();
    all.filter(|all| !all.is_empty()).map(|all| all.join(BETWEEN))
}
