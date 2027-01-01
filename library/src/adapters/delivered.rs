//! How it went with the database: a source like any other, one for each script that comes through our door. So a hole in the
//! database has a reason in our facts, too, with the moment from which on it was so.
use crate::ask::{Answer, Failure, Field, Line, Source, Stamp};
use crate::pass::{Done, Notes, Rhythm, Took};
use crate::shape::{self, Things, Value};
use std::path::Path;
use std::sync::Mutex;
use std::time::Duration;

pub struct Delivered {
    script: String,
    rhythm: Rhythm,
    known: Mutex<Known>,
}
struct Known {
    notes: Notes,
    /// The last round, as far as it is noted.
    round: Vec<Done>,
}
impl Delivered {
    /// `folder`: where the door writes its notes.
    pub fn new(folder: &Path, script: &str, rhythm: Rhythm) -> Self {
        Self { script: script.into(), rhythm, known: Mutex::new(Known { notes: Notes::of(folder), round: vec![] }) }
    }
    /// What it counts, for the settings.
    pub fn shape(script: &str) -> shape::Source {
        let value = |name: &str, what: &str, unit: &str| Value { name: name.into(), what: what.into(), unit: unit.into(), decimals: 0 };
        shape::Source {
            name: format!("database takes {script}"),
            things: Things::Listed(vec![script.into()]),
            values: vec![
                value("lines", "how many lines of this script the database took at its last round", "lines"),
                value("not_taken", "how many times at its last round the database did not take what this script sent", "times"),
                value("slowest", "how long the database needed at most for one answer at its last round", "ms"),
            ],
        }
    }
}
impl Source for Delivered {
    fn ask(&self, _: Duration) -> Result<Answer, Failure> {
        let mut known = self.known.lock().unwrap_or_else(|e| e.into_inner());
        let news = known.notes.news().into_iter().filter(|done| done.begun.from.as_ref() == Some(&self.script));
        // A look can come in the middle of a round. And after a new start all that is noted is new to us, but only the last round counts.
        known.round.extend(news);
        let last = known.round.iter().map(ended).max();
        known.round.retain(|done| last.is_some_and(|last| last - ended(done) <= self.rhythm.together()));
        known.round.sort_by_key(ended);
        Ok(Answer { lines: last.map(|last| line(&self.script, &known.round, last)).into_iter().collect() })
    }
}
fn ended(done: &Done) -> i64 {
    done.begun.at + done.ms
}
fn line(script: &str, round: &[Done], at: i64) -> Line {
    let (good, bad): (Vec<&Done>, Vec<&Done>) = round.iter().partition(|done| done.took == Took::Yes);
    let count = |n: usize| Field::Number(n as i64);
    // What was packed cannot be counted.
    let lines = good.iter().map(|done| done.begun.lines).sum::<Option<usize>>().map_or(Field::NotThere, count);
    Line {
        thing: script.into(),
        series: None,
        time: Stamp::At(at),
        // When it took at least a part, the numbers say how much.
        why: if good.is_empty() { bad.last().and_then(|done| done.took.kind()) } else { None },
        values: vec![lines, count(bad.len()), Field::Number(round.iter().map(|done| done.ms).max().unwrap_or(0))],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pass::{Begun, Entry, Journal};
    use crate::reasons::Kind;
    use crate::scratch::Scratch;

    #[test]
    fn each_round_says_how_much_of_it_the_database_took() {
        let folder = Scratch::new("delivered");
        let journal = Journal::open(&folder.path(""), 1000).unwrap();
        let note = |from: &str, at: i64, lines: Option<usize>, took| {
            let begun = Begun { id: format!("{at}-0"), from: Some(from.into()), at, lines, bytes: 1 };
            journal.note(&Entry::Done(Done { begun, took, code: None, ms: at % 100, copy: true })).unwrap();
        };
        let source = Delivered::new(&folder.path(""), "disks", Rhythm(300_000));
        let says = || {
            let of = |source: &Delivered| source.ask(Duration::ZERO).unwrap().lines.iter().map(|l| (l.why, l.values.clone(), l.time)).collect::<Vec<_>>();
            let now = of(&source);
            assert_eq!(of(&source), now, "nothing new changes nothing");
            assert_eq!(of(&Delivered::new(&folder.path(""), "disks", Rhythm(300_000))), now, "a new start says the same");
            now
        };
        let number = Field::Number;
        assert_eq!(says(), []);
        note("disks", 1_000_005, Some(5000), Took::Yes);
        assert_eq!(says(), [(None, vec![number(5000), number(0), number(5)], Stamp::At(1_000_010))]);
        // The same round goes on.
        note("disks", 1_000_107, Some(20), Took::Yes);
        note("other", 1_000_200, Some(9), Took::Busy);
        assert_eq!(says(), [(None, vec![number(5020), number(0), number(7)], Stamp::At(1_000_114))]);
        // One part was not understood, and its halves were.
        note("disks", 1_300_001, Some(20), Took::NotUnderstood);
        note("disks", 1_300_002, Some(10), Took::Yes);
        assert_eq!(says(), [(None, vec![number(10), number(1), number(2)], Stamp::At(1_300_004))]);
        note("disks", 1_600_000, Some(20), Took::NoConnection);
        assert_eq!(says(), [(Some(Kind::SaidNoConnection), vec![number(0), number(1), number(0)], Stamp::At(1_600_000))]);
        note("disks", 1_900_000, None, Took::Yes);
        assert_eq!(says(), [(None, vec![Field::NotThere, number(0), number(0)], Stamp::At(1_900_000))]);
    }
}
