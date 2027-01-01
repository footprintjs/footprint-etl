//! The lines that a script sent through our door, as an answer. Nobody asks the script: it comes when its own timer says so.
//!
//! So the answer at each look is the newest line of everybody, with its own time. When the script stops coming, the lines get old, and
//! then the reason is that, with the age as evidence. Unless it is our own door that was closed: that is asked first. The answer depends
//! only on the files that are there, so a new start of our program changes nothing.
use super::influx::Format;
use crate::ask::{Answer, Failure, Field, Line, Source, Stamp};
use crate::pass::{AtTheDoor, Copy, Rhythm};
use std::collections::BTreeMap;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

pub struct Arrived {
    from: AtTheDoor,
    format: Format,
    known: Mutex<Known>,
}
#[derive(Default)]
struct Known {
    /// Each copy that is read, with its round. A round has the name of the time at which it began.
    read: BTreeMap<PathBuf, i64>,
    /// The one that is read last.
    newest: Option<Copy>,
    /// The newest round, and when its last part came.
    last: Option<(i64, i64)>,
    /// For each thing what its newest lines say.
    things: BTreeMap<Arc<str>, Vec<One>>,
    /// In which copies were lines that nobody can use, and how many.
    unusable: BTreeMap<PathBuf, usize>,
}
struct One {
    line: Line,
    round: i64,
    copy: PathBuf,
}

impl Arrived {
    pub fn new(from: AtTheDoor, format: Format) -> Self {
        Self { from, format, known: Mutex::default() }
    }
}
impl Source for Arrived {
    fn ask(&self, _: Duration) -> Result<Answer, Failure> {
        let code = |error: std::io::Error| Failure::NotNoted { code: error.raw_os_error().unwrap_or(0).into() };
        let copies = self.from.copies().map_err(code)?;
        let Some(last) = copies.last() else { return Err(self.from.never_came()) };
        if let Some(ours) = self.from.is_our_doing(last.came) {
            return Err(ours);
        }
        let mut known = self.known.lock().unwrap_or_else(|e| e.into_inner());
        // A copy can be written later than one that came after it, and a wrong clock can be set right. The order decides what counts, so
        // then all of them are read again.
        let is_before = |copy: &&Copy| !known.read.contains_key(&copy.path) && known.newest.as_ref() > Some(*copy);
        if copies.iter().any(|copy| is_before(&copy)) {
            *known = Known::default();
        }
        for copy in &copies {
            if known.read.contains_key(&copy.path) {
                continue;
            }
            let answer = match std::fs::read(&copy.path) {
                Ok(_) if copy.is_packed => Ok(Answer::default()),
                Ok(text) => self.format.read_in(&text, copy.unit),
                // It was so old that it has just been removed.
                Err(error) if error.kind() == ErrorKind::NotFound => continue,
                Err(error) => return Err(code(error)),
            };
            let round = known.round_of(copy.came, self.from.rhythm);
            known.take(answer, copy, round);
        }
        known.forget(|copy| copies.iter().any(|there| there.path == *copy));
        // What is packed hides everything that came before it.
        let newest = known.last.map(|(round, _)| round);
        let mut its = copies.iter().filter(|copy| known.read.get(&copy.path).copied() == newest).peekable();
        if its.peek().is_some() && its.all(|copy| copy.is_packed) {
            return Err(Failure::Packed);
        }
        let unusable = known.unusable.iter().filter(|(copy, _)| known.read.get(*copy).copied() == newest).map(|(_, count)| count).sum();
        let lines = known.things.values().flatten().map(|one| one.line.clone());
        Ok(Answer { lines: lines.chain((0..unusable).map(|_| self.format.unusable())).collect() })
    }
}
impl Known {
    /// They come here in the order in which they came to the door.
    fn round_of(&mut self, came: i64, rhythm: Rhythm) -> i64 {
        let round = self.last.filter(|last| rhythm.belongs(*last, (came, came))).map_or(came, |(round, _)| round);
        self.last = Some((round, came));
        round
    }
    fn take(&mut self, answer: Result<Answer, Failure>, copy: &Copy, round: i64) {
        // Without any text in it nobody knows how many lines it should have been.
        let lines = answer.map_or_else(|_| vec![None], |answer| answer.lines.into_iter().map(Some).collect());
        let mut unusable = 0;
        for line in lines {
            let Some(mut line) = line.filter(|line| !line.thing.is_empty()) else {
                unusable += 1;
                continue;
            };
            if line.time == Stamp::None {
                line.time = Stamp::At(copy.came);
            }
            let all = self.things.entry(line.thing.clone()).or_default();
            // Whatever it said at an earlier round does not count any more, also when it called itself something else then.
            all.retain(|one| one.round == round);
            add(all, One { line, round, copy: copy.path.clone() });
        }
        if unusable > 0 {
            self.unusable.insert(copy.path.clone(), unusable);
        }
        self.read.insert(copy.path.clone(), round);
        self.newest = Some(copy.clone());
    }
    /// Only what is still there counts.
    fn forget(&mut self, is_there: impl Fn(&PathBuf) -> bool) {
        let gone: Vec<PathBuf> = self.read.keys().filter(|copy| !is_there(copy)).cloned().collect();
        if gone.is_empty() {
            return;
        }
        let is_gone = |copy: &Path| gone.binary_search_by(|one| one.as_path().cmp(copy)).is_ok();
        self.things.retain(|_, all| {
            all.retain(|one| !is_gone(&one.copy));
            !all.is_empty()
        });
        self.unusable.retain(|copy, _| !is_gone(copy));
        self.read.retain(|copy, _| !is_gone(copy));
    }
}
/// As in the database: what has the same name, the same labels and the same time is one point, and each of its fields counts for itself.
/// Many scripts send one line for each field. So of each field the newest stays, and when two are from the same time, the one that came
/// later.
fn add(all: &mut Vec<One>, mut new: One) {
    for old in all.iter_mut() {
        if old.line.series != new.line.series {
            continue;
        }
        // A word about why there is nothing is about all of it.
        let is_all = old.line.why.is_some() || new.line.why.is_some();
        if time(&old.line) == time(&new.line) && !is_all {
            for (field, before) in new.line.values.iter_mut().zip(&mut old.line.values) {
                let before = std::mem::replace(before, Field::NotThere);
                if *field == Field::NotThere {
                    *field = before;
                }
            }
            continue;
        }
        let (weaker, other) = if time(&old.line) <= time(&new.line) { (&mut old.line, &new.line) } else { (&mut new.line, &old.line) };
        for (field, newer) in weaker.values.iter_mut().zip(&other.values) {
            if is_all || *newer != Field::NotThere {
                *field = Field::NotThere;
            }
        }
        if is_all {
            weaker.why = None;
        }
    }
    all.push(new);
    // Somebody of whom nothing is left still was there, so the newest of these lines stays.
    let says = |one: &One| one.line.why.is_some() || one.line.values.iter().any(|field| *field != Field::NotThere);
    if all.iter().any(says) {
        all.retain(says);
    } else if let Some(newest) = all.iter().map(|one| time(&one.line)).max() {
        all.retain(|one| time(&one.line) == newest);
        all.truncate(1);
    }
}
fn time(line: &Line) -> i64 {
    if let Stamp::At(time) = line.time { time } else { i64::MIN }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pass::{Journal, Unit};
    use crate::scratch::{Scratch, StandsStill};

    struct Stage {
        folder: Scratch,
        journal: Journal,
        clock: Arc<StandsStill>,
        source: Arrived,
    }
    const KEEP: i64 = 3_600_000;
    const RHYTHM: Rhythm = Rhythm(300_000);
    fn source(folder: &Scratch, clock: &Arc<StandsStill>) -> Arrived {
        let format = Format { line: "load".into(), thing_from: vec!["node".into()], fields: vec![("cpu".into(), 0), ("free".into(), 0)], says: None };
        Arrived::new(AtTheDoor { folder: folder.path("p"), script: "disks".into(), rhythm: RHYTHM, time: clock.clone() }, format)
    }
    fn stage() -> Stage {
        let (folder, clock) = (Scratch::new("arrived"), StandsStill::at(T));
        let journal = Journal::open(&folder.path("p"), KEEP, &[("disks".into(), RHYTHM)]).unwrap();
        journal.begin(T - 1);
        Stage { journal, source: source(&folder, &clock), clock, folder }
    }
    impl Stage {
        fn sends(&self, at: i64, text: &str) {
            self.sends_in(Some(Unit::Billionths), at, text);
        }
        fn sends_in(&self, unit: Option<Unit>, at: i64, text: &str) {
            self.clock.set(at);
            self.journal.copy("disks", &format!("{at}-0"), Some((text.as_bytes(), unit)), at).unwrap();
        }
        /// Each line: who, what else it says about itself, its number and its time. A new start says the same.
        fn says(&self) -> Vec<String> {
            let of = |source: &Arrived| -> Vec<String> {
                source.ask(Duration::ZERO).unwrap().lines.iter().map(|l| format!("{} {} {} {}", l.thing, l.series.as_deref().unwrap_or("-"), if let Field::Number(n) = l.values[0] { n } else { -1 }, time(l))).collect()
            };
            let now = of(&self.source);
            assert_eq!(now, of(&source(&self.folder, &self.clock)), "a new start says something else");
            now
        }
        fn has_no_answer(&self) -> Failure {
            let why = self.source.ask(Duration::ZERO).unwrap_err();
            assert_eq!(source(&self.folder, &self.clock).ask(Duration::ZERO).unwrap_err(), why);
            why
        }
    }
    const T: i64 = 1_798_621_200_000;

    #[test]
    fn the_newest_line_of_everybody_counts_until_it_comes_again() {
        let stage = stage();
        assert_eq!(stage.has_no_answer(), Failure::NothingYet);
        stage.sends_in(None, T, &format!("load,node=a cpu=1 {T}\nload,node=b cpu=2 {T}\nother,node=a cpu=7 {T}"));
        assert_eq!(stage.says(), [format!("a - 1 {T}"), format!("b - 2 {T}")]);
        // The same one again changes nothing. `b` does not come any more, and its time says how old it is.
        let later = T + 300_000;
        stage.sends_in(Some(Unit::Thousandths), later, &format!("load,node=a cpu=3 {later}"));
        assert_eq!(stage.says(), [format!("a - 3 {later}"), format!("b - 2 {T}")]);
        // A line without a time is from when it came.
        stage.sends(later + 300_000, "load,node=a cpu=4");
        assert_eq!(stage.says()[0], format!("a - 4 {}", later + 300_000));
        stage.sends(T + KEEP + 1, "other,node=a cpu=7");
        assert_eq!(stage.says(), [format!("a - 4 {}", later + 300_000)]);
    }

    /// One round can come in several parts, and a part that the database did not take is sent again in halves.
    #[test]
    fn the_parts_of_one_round_belong_together() {
        let stage = stage();
        let sends = |at, text| stage.sends_in(Some(Unit::Seconds), at, text);
        sends(T, "load,node=a,disk=x cpu=1 1798621200\nload,node=b cpu=2 1798621200");
        sends(T + 1000, "load,node=a,disk=y cpu=5 1798621200");
        sends(T + 2000, "load,node=b cpu=2 1798621200");
        assert_eq!(stage.says(), [format!("a disk=x 1 {T}"), format!("a disk=y 5 {T}"), format!("b - 2 {T}")]);
        // At the next round it has another label. Together with the old one it would look like two numbers for one thing.
        sends(T + 300_000, "load,node=a,disk=z cpu=9 1798621500");
        assert_eq!(stage.says()[0], format!("a disk=z 9 {}", T + 300_000));
        assert_eq!(stage.says().len(), 2);
    }

    #[test]
    fn an_older_line_that_comes_later_does_not_count() {
        let stage = stage();
        stage.sends_in(None, T, &format!("load,node=a cpu=2 {}\nload,node=a cpu=1 {}", T - 1000, T - 2000));
        stage.sends_in(None, T + 1000, &format!("load,node=a cpu=0 {}", T - 3000));
        assert_eq!(stage.says(), [format!("a - 2 {}", T - 1000)]);
    }

    #[test]
    fn lines_that_nobody_can_use_are_counted_in_their_own_round() {
        let stage = stage();
        stage.sends(T, "load,node= cpu=1\nload,node=a cpu=1\n\u{1}\0");
        stage.journal.copy("disks", &format!("{}-0", T + 1000), Some((b"\xff\xfe", None)), T + 1000).unwrap();
        let empty = |all: Vec<String>| all.iter().filter(|line| line.starts_with(' ')).count();
        assert_eq!(empty(stage.says()), 3);
        stage.sends(T + 300_000, "load,node=a cpu=1");
        assert_eq!(empty(stage.says()), 0);
    }

    /// In the database this is one point with two fields. And some scripts give each field its own time.
    #[test]
    fn a_line_for_each_field_is_one_thing_with_all_of_them() {
        let stage = stage();
        let both = |stage: &Stage| -> Vec<(String, [Field; 2])> {
            stage.says();
            let lines = stage.source.ask(Duration::ZERO).unwrap().lines;
            lines.iter().map(|line| (line.thing.to_string(), [line.values[0], line.values[1]])).collect()
        };
        let (one, two, none) = (Field::Number(1), Field::Number(2), Field::NotThere);
        stage.sends_in(None, T, &format!("load,node=a cpu=1 {T}\nload,node=a free=2 {T}"));
        assert_eq!(both(&stage), [("a".into(), [one, two])]);
        // The next round, with a time of its own for each. And what comes twice counts once, the last time.
        let later = T + 300_000;
        stage.sends_in(None, later, &format!("load,node=a cpu=7 {later}\nload,node=a free=2 {}\nload,node=a cpu=1 {later}", later + 1));
        assert_eq!(both(&stage), [("a".into(), [none, two]), ("a".into(), [one, none])]);
        // It is there, but it says nothing that we know.
        stage.sends_in(None, later + 300_000, &format!("load,node=a x=7 {0}\nload,node=a x=8 {0}", later + 300_000));
        assert_eq!(both(&stage), [("a".into(), [none, none])]);
    }

    #[test]
    fn a_time_is_what_the_address_says() {
        let stage = stage();
        // Seconds, and the address does not say so. The database puts them into 1970.
        stage.sends(T, "load,node=a cpu=1 1798621200");
        assert_eq!(stage.says(), ["a - 1 1798"]);
        stage.sends_in(Some(Unit::Minutes), T + 300_000, "load,node=a cpu=1 29977020");
        assert_eq!(stage.says(), [format!("a - 1 {T}")]);
    }

    /// Once the clock was two hours ahead. Since then it is right.
    #[test]
    fn a_round_from_a_wrong_clock_is_over_with_the_next_one() {
        let stage = stage();
        let wrong = T + 7_200_000;
        stage.sends_in(None, wrong, &format!("load,node=a cpu=1 {wrong}"));
        stage.sends_in(None, T, &format!("load,node=a cpu=2 {T}"));
        assert_eq!(stage.says(), [format!("a - 2 {T}")]);
    }

    /// The database let the first one wait, so its copy was written after that of the second one.
    #[test]
    fn what_came_first_counts_as_first_however_late_it_is_written() {
        let stage = stage();
        stage.sends_in(None, T, &format!("load,node=b cpu=5 {T}"));
        let second = T + 300_000;
        stage.sends_in(None, second, &format!("load,node=a cpu=2 {second}"));
        assert_eq!(stage.says(), [format!("a - 2 {second}"), format!("b - 5 {T}")]);
        let first = format!("load,node=a cpu=1 {}", T + 100);
        stage.journal.copy("disks", &format!("{}-0", T + 100), Some((first.as_bytes(), None)), second).unwrap();
        assert_eq!(stage.says(), [format!("a - 2 {second}"), format!("b - 5 {T}")]);
    }

    #[test]
    fn when_nothing_comes_our_own_door_is_asked_first() {
        let stage = stage();
        stage.sends_in(None, T, &format!("load,node=a cpu=1 {T}"));
        stage.clock.set(T + RHYTHM.oldest() + 1);
        assert_eq!(stage.says(), [format!("a - 1 {T}")], "the door is open, so its age says it");
        drop(stage.journal);
        assert_eq!(stage.source.ask(Duration::ZERO), Err(Failure::DoorClosed));
        stage.clock.set(T + RHYTHM.oldest());
        assert!(stage.source.ask(Duration::ZERO).is_ok(), "it is not late at all");
    }

    #[test]
    fn what_is_packed_is_told_and_not_taken_for_silence() {
        let stage = stage();
        stage.sends_in(None, T, &format!("load,node=a cpu=1 {T}"));
        stage.clock.set(T + 300_000);
        stage.journal.copy("disks", &format!("{}-1", T + 300_000), None, T + 300_000).unwrap();
        assert_eq!(stage.has_no_answer(), Failure::Packed);
        stage.sends_in(None, T + 600_000, "load,node=a cpu=4");
        assert_eq!(stage.says(), [format!("a - 4 {}", T + 600_000)]);
    }
}
