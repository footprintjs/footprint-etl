//! Who had no number at the end of what is told, and since when? The notebook next to the book knows it, too, and besides
//! it knows who heard of it. But a notebook can get lost. The answer here is what it would say, as far as the saved looks tell.
use super::Book;
use super::sums::Said;
use super::tree::{self, PROGRAM, Tree};
use crate::door::sqlite::{Db, Result};
use crate::reasons::{Kind, Trouble, why_of};
use std::sync::Arc;

/// Somebody who had no number, and that was not over.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Still {
    /// The source, then the thing, then the value, as far as it goes.
    pub who: Vec<Arc<str>>,
    /// The newest one. The reason can have changed in between.
    pub trouble: Trouble,
    /// The first moment without a number: on our own line, and as the clock on the wall showed it.
    pub since: i64,
    pub wall: i64,
}

impl Book {
    /// Whatever stands above another one comes before it. A source can be here twice: it did not answer, and when it did, its
    /// rows could not be kept. Only a number ends the one and the other.
    pub fn still(&mut self) -> Result<Vec<Still>> {
        self.tree()?;
        let past = Past { db: &self.db, tree: self.tree.as_ref().expect("it is there now") };
        let mut found = vec![];
        for (place, source) in past.tree.sources.iter().zip(&self.shape.sources) {
            for (since, trouble) in past.of_a_source(place.at)? {
                found.push(past.still(place.at, since, trouble)?);
            }
            for thing in place.order.iter().map(|name| place.things[name]) {
                for at in thing..=thing + source.values.len() {
                    let last = past.tree.all[at].last.as_ref();
                    if let Some(Said::Gap(trouble)) = last.filter(|_| !tree::is_off(last)).map(|l| &l.state)
                        && let Some(since) = past.since(at, i64::MAX)?
                    {
                        found.push(past.still(at, since, *trouble)?);
                    }
                }
            }
        }
        Ok(found)
    }
}

const NUMBER: &str = "number IS NOT NULL";
const OFF: &str = "why = 'nobody_asked'";
const ANY: &str = "TRUE";
/// A gap that nobody misses.
fn calm() -> String {
    let those = Kind::ALL.iter().filter(|kind| kind.is_calm()).map(|kind| format!("seen LIKE '%\"kind\":\"{}\"%'", kind.word()));
    those.collect::<Vec<_>>().join(" OR ")
}

/// Questions about the rows of single series. `at` is always a place in the tree, and every other number is a moment.
struct Past<'a> {
    db: &'a Db,
    tree: &'a Tree,
}
impl Past<'_> {
    /// The first row like this between two moments, or the last one.
    fn row(&self, at: usize, like: &str, (after, before): (i64, i64), order: &str) -> Result<Option<i64>> {
        let sql = format!("SELECT at FROM said WHERE series = ? AND at > ? AND at < ? AND ({like}) ORDER BY at {order} LIMIT 1");
        self.db.one(&sql, &[self.tree.all[at].id.into(), after.into(), before.into()], |row| row.number(0))
    }
    fn first(&self, at: usize, like: &str, after: i64, before: i64) -> Result<Option<i64>> {
        self.row(at, like, (after, before), "ASC")
    }
    fn last(&self, at: usize, like: &str, before: i64) -> Result<Option<i64>> {
        self.row(at, like, (i64::MIN, before), "DESC")
    }
    /// The last word before the gap that goes on until `end`: a number, or that nobody asks for it. Or that nobody missed it, when now
    /// somebody does, or the other way round: that was another trouble. `like`: which gaps are meant.
    fn before(&self, at: usize, like: &str, end: i64) -> Result<i64> {
        let turned = match self.is_calm(at, like, end)? {
            Some(true) => format!("({like}) AND why IS NOT NULL AND NOT ({})", calm()),
            Some(false) => format!("({like}) AND why IS NOT NULL AND ({})", calm()),
            None => "FALSE".into(),
        };
        Ok(self.last(at, &format!("{NUMBER} OR {OFF} OR {turned}"), end)?.unwrap_or(i64::MIN))
    }
    /// The last gap like this before `end`: did somebody miss it? Nothing: there is none.
    fn is_calm(&self, at: usize, like: &str, end: i64) -> Result<Option<bool>> {
        let Some(last) = self.last(at, &format!("({like}) AND why IS NOT NULL"), end)? else { return Ok(None) };
        Ok(Some(self.trouble(at, last)?.kind.is_calm()))
    }
    fn trouble(&self, at: usize, moment: i64) -> Result<Trouble> {
        let seen = self.db.one("SELECT seen FROM said WHERE series = ? AND at = ?", &[self.tree.all[at].id.into(), moment.into()], |row| row.text(0))?;
        tree::trouble(&seen.unwrap_or_default())
    }
    /// Everything above it, the nearest one first. Our program is not among them.
    fn above(&self, at: usize) -> Vec<usize> {
        let up = |at: &usize| Some(self.tree.all[*at].above).filter(|above| *above != PROGRAM);
        std::iter::successors(up(&at), up).collect()
    }

    /// It was missing right before `end`: since when? Nothing: it was not, or nobody can have noticed.
    fn since(&self, at: usize, end: i64) -> Result<Option<i64>> {
        let Some(mut since) = self.first(at, ANY, self.before(at, ANY, end)?, end)? else { return Ok(None) };
        let above = self.above(at);
        // While something further up was on no list, nobody asked for this one either.
        for up in &above {
            if let Some(off) = self.last(*up, OFF, end)? {
                let Some(on_again) = self.first(*up, ANY, off, end)? else { return Ok(None) };
                since = since.max(on_again);
            }
        }
        // While something further up is missing, nobody sees that this one is, too.
        while let Some(up) = self.is_missing(&above, since)? {
            let Some(back) = self.first(up, NUMBER, since, end)? else { return Ok(None) };
            since = back;
        }
        // Was something further up back at this very moment? Then this one has been missing just as long as that, if somebody missed both.
        let is_calm = self.is_calm(at, ANY, end)?;
        for up in above {
            if self.first(up, NUMBER, since - 1, since + 1)?.is_some()
                && self.is_calm(up, ANY, since)? == is_calm
                && let Some(longer) = self.since(up, since)?
            {
                return Ok(Some(longer));
            }
        }
        Ok(Some(since))
    }
    /// The highest one that has no number at this moment.
    fn is_missing(&self, all: &[usize], moment: i64) -> Result<Option<usize>> {
        for at in all.iter().rev() {
            if self.last(*at, ANY, moment + 1)? != self.last(*at, NUMBER, moment + 1)? {
                return Ok(Some(*at));
            }
        }
        Ok(None)
    }
    /// For its numbers and for its rows: since when, and what was the last trouble?
    fn of_a_source(&self, at: usize) -> Result<Vec<(i64, Trouble)>> {
        let mut found = vec![];
        for its in ["<>", "="] {
            let like = format!("why {its} '{}'", why_of(Kind::Disk).word());
            let before = self.before(at, &like, i64::MAX)?;
            if let (Some(since), Some(last)) = (self.first(at, &like, before, i64::MAX)?, self.last(at, &like, i64::MAX)?) {
                found.push((since, self.trouble(at, last)?));
            }
        }
        Ok(found)
    }
    fn still(&self, at: usize, since: i64, trouble: Trouble) -> Result<Still> {
        let who = self.above(at).into_iter().rev().chain([at]).map(|at| self.tree.all[at].name.clone()).collect();
        let shift = self.db.one("SELECT shift FROM clock WHERE at <= ? ORDER BY at DESC LIMIT 1", &[since.into()], |row| row.number(0))?.unwrap_or(0);
        Ok(Still { who, trouble, since, wall: since - shift })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::book::tests::{numbers, open, save, shape};
    use crate::facts::{Reading, State, Thing};
    use crate::reasons::Gap;
    use crate::scratch::Scratch;

    /// For each thing: its number, or why it has none.
    fn look(list: &[(&str, std::result::Result<i64, Kind>)]) -> Vec<Reading> {
        let thing = |(name, n): &(&str, std::result::Result<i64, Kind>)| Thing { name: (*name).into(), state: State::Number(1), values: vec![n.map_or_else(|kind| State::Gap(kind.into()), State::Number)] };
        vec![Reading { things: list.iter().map(thing).collect(), ..numbers(&[("a", 1), ("b", 1), ("c", 1)]) }]
    }
    fn silent(kind: Kind) -> Vec<Reading> {
        vec![Gap::from(kind).into()]
    }
    fn still(book: &mut Book) -> Vec<(String, Kind, i64)> {
        book.still().unwrap().iter().map(|s| (s.who[1..].join("/"), s.trouble.kind, s.since)).collect()
    }
    fn missing(who: &str, kind: Kind, since: i64) -> (String, Kind, i64) {
        (who.into(), kind, since)
    }

    /// Finding: with a lost notebook a trouble that went on seemed to begin at the new start.
    #[test]
    fn whatever_had_no_number_at_the_end_is_told_with_its_true_beginning() {
        let folder = Scratch::new("still");
        let mut book = open(&folder, shape(&["a", "b", "c"]));
        assert_eq!(book.still(), Ok(vec![]), "an empty book");
        let looks = [
            look(&[("a", Ok(1)), ("b", Err(Kind::NoValue)), ("c", Ok(1))]),
            look(&[("a", Ok(1)), ("b", Err(Kind::Old)), ("c", Ok(1))]),
            // From 1020 on the whole source is silent. When it is back, "a" is missing, and nobody saw it in between.
            silent(Kind::Limit),
            silent(Kind::SaidRefused),
            look(&[("a", Err(Kind::NoNumber)), ("b", Err(Kind::Old)), ("c", Ok(1))]),
            look(&[("a", Err(Kind::NoNumber)), ("b", Err(Kind::Old)), ("c", Err(Kind::NoTime))]),
        ];
        for (n, readings) in (100..).zip(looks) {
            save(&mut book, n * 10, vec![], readings).unwrap();
        }
        assert_eq!(still(&mut book), [missing("a/v", Kind::NoNumber, 1020), missing("b/v", Kind::Old, 1000), missing("c/v", Kind::NoTime, 1050)]);
        // Once more silence, and somebody took "b" off the list.
        let mut book = open(&folder, shape(&["a", "c"]));
        save(&mut book, 1060, vec![], silent(Kind::Limit)).unwrap();
        save(&mut book, 1070, vec![], silent(Kind::SaidBusy)).unwrap();
        assert_eq!(still(&mut book), [missing("", Kind::SaidBusy, 1060), missing("a/v", Kind::NoNumber, 1020), missing("c/v", Kind::NoTime, 1050)]);
        // It is on the list again. Nobody has asked for it so far, so nobody can miss it.
        assert_eq!(still(&mut open(&folder, shape(&["a", "b", "c"]))).len(), 3);
    }

    /// What nobody missed and what somebody misses are two troubles, here as in the notebook.
    #[test]
    fn a_trouble_begins_when_somebody_misses_it() {
        let folder = Scratch::new("still-calm");
        let mut book = open(&folder, shape(&["a", "b"]));
        let all = |a, b| look(&[("a", Err(a)), ("b", Err(b))]);
        for (at, readings) in [(1000, all(Kind::NeverHad, Kind::NoValue)), (1010, all(Kind::NoNumber, Kind::NoNumber)), (1020, all(Kind::NoValue, Kind::NeverHad))] {
            save(&mut book, at, vec![], readings).unwrap();
        }
        assert_eq!(still(&mut book), [missing("a/v", Kind::NoValue, 1010), missing("b/v", Kind::NeverHad, 1020)]);
        // The whole source was silent, and then only what is missed has been missing just as long.
        save(&mut book, 1030, vec![], silent(Kind::Limit)).unwrap();
        save(&mut book, 1040, vec![], all(Kind::NeverHad, Kind::NoNumber)).unwrap();
        assert_eq!(still(&mut book), [missing("a/v", Kind::NeverHad, 1040), missing("b/v", Kind::NoNumber, 1030)]);
        // Nothing came so far, and nobody missed that.
        let folder = Scratch::new("still-nothing-yet");
        let mut book = open(&folder, shape(&["a"]));
        save(&mut book, 1000, vec![], silent(Kind::NothingYet)).unwrap();
        save(&mut book, 1010, vec![], look(&[("a", Err(Kind::NoNumber))])).unwrap();
        assert_eq!(still(&mut book), [missing("a/v", Kind::NoNumber, 1010)]);
        for (at, kind) in [(1020, Kind::NothingYet), (1030, Kind::Limit), (1040, Kind::Disk), (1050, Kind::SaidBusy), (1060, Kind::Disk)] {
            save(&mut book, at, vec![], silent(kind)).unwrap();
        }
        assert_eq!(still(&mut book)[..2], [missing("", Kind::SaidBusy, 1030), missing("", Kind::Disk, 1040)]);
        // Whether somebody missed the source says nothing about the full disk. That one goes on.
        for (at, kind) in [(1070, Kind::NothingYet), (1080, Kind::Disk)] {
            save(&mut book, at, vec![], silent(kind)).unwrap();
        }
        assert_eq!(still(&mut book)[..2], [missing("", Kind::NothingYet, 1070), missing("", Kind::Disk, 1040)]);
    }

    /// While something is on no list, nobody misses it. So a trouble from before that time does not go on after it.
    #[test]
    fn whoever_is_on_the_list_again_is_missing_only_since_then() {
        let folder = Scratch::new("still-off");
        let save = |names: &[&str], at: i64, readings: Vec<Reading>| save(&mut open(&folder, shape(names)), at, vec![], readings).unwrap();
        save(&["a", "b"], 1000, look(&[("a", Ok(1)), ("b", Err(Kind::Old))]));
        save(&["a"], 1010, look(&[("a", Ok(1))]));
        // The first answer after that comes only later.
        save(&["a", "b"], 1020, silent(Kind::Limit));
        assert_eq!(still(&mut open(&folder, shape(&["a", "b"]))), [missing("", Kind::Limit, 1020)]);
        save(&["a", "b"], 1030, look(&[("a", Ok(1)), ("b", Err(Kind::Old))]));
        assert_eq!(still(&mut open(&folder, shape(&["a", "b"]))), [missing("b/v", Kind::Old, 1020)]);
    }

    /// The same for a single number that the settings did not ask for during a while.
    #[test]
    fn a_number_that_nobody_asked_for_is_missed_by_nobody() {
        let folder = Scratch::new("still-value");
        let shape = |values: &[&str]| {
            let mut shape = shape(&["a"]);
            let v = shape.sources[0].values.remove(0);
            shape.sources[0].values = values.iter().map(|name| crate::shape::Value { name: (*name).into(), ..v.clone() }).collect();
            shape
        };
        let save = |names: &[&str], at: i64, state: State, values: Vec<State>| {
            let reading = Reading { things: vec![Thing { name: "a".into(), state, values }], ..numbers(&[("a", 1)]) };
            save(&mut open(&folder, shape(names)), at, vec![], vec![reading]).unwrap();
            still(&mut open(&folder, shape(names)))
        };
        let gap = |kind: Kind| State::Gap(kind.into());
        assert_eq!(save(&["v", "w"], 1000, State::Number(1), vec![State::Number(5), gap(Kind::Old)]), [missing("a/w", Kind::Old, 1000)]);
        assert_eq!(save(&["v"], 1010, State::Number(1), vec![State::Number(5)]), []);
        // It is asked for again, but now "a" itself is away. When "a" is back, its number is missing since then, and not since 1000.
        assert_eq!(save(&["v", "w"], 1020, gap(Kind::NotThere), vec![]), [missing("a", Kind::NotThere, 1020)]);
        assert_eq!(save(&["v", "w"], 1030, State::Number(1), vec![State::Number(5), gap(Kind::Old)]), [missing("a/w", Kind::Old, 1020)]);
    }

    /// Both are open then: nobody knows whether it would answer now, and its rows could not be kept.
    #[test]
    fn a_source_can_have_two_troubles() {
        let folder = Scratch::new("still-rows");
        let mut book = open(&folder, shape(&["a"]));
        for (at, kind) in [(1000, Kind::Limit), (1010, Kind::Disk), (1020, Kind::SaidBusy), (1030, Kind::Disk)] {
            save(&mut book, at, vec![], silent(kind)).unwrap();
        }
        assert_eq!(still(&mut book), [missing("", Kind::SaidBusy, 1000), missing("", Kind::Disk, 1010)]);
        // As the clock on the wall showed it, not as our own line did.
        book.db.run("UPDATE clock SET shift = 400", &[]).unwrap();
        assert_eq!(book.still().unwrap().iter().map(|s| s.wall).collect::<Vec<_>>(), [600, 610]);
    }
}
