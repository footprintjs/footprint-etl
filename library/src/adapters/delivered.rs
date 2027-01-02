//! How it went with the database: a source like any other, one for each script that comes through our door. So a hole in the
//! database has a reason in our facts, too, with the moment from which on it was so.
use crate::ask::{Answer, Failure, Field, Line, Source, Stamp};
use crate::pass::{AtTheDoor, Is, Notes, Opened, Round, Rounds};
use crate::reasons::Kind;
use crate::shape::{self, Things, Value};
use std::sync::Mutex;
use std::time::Duration;

pub struct Delivered {
    of: AtTheDoor,
    known: Mutex<(Notes, Rounds)>,
}
/// The last one that is over, and those after it.
const MOST_ROUNDS: usize = 3;
impl Delivered {
    pub fn new(of: AtTheDoor) -> Self {
        Self { known: Mutex::new((Notes::of(&of.folder), Rounds::new(of.rhythm, MOST_ROUNDS))), of }
    }
    /// What it counts, for the settings.
    pub fn shape(script: &str) -> shape::Source {
        let value = |name: &str, what: &str, unit: &str| Value { name: name.into(), what: what.into(), unit: unit.into(), decimals: 0 };
        shape::Source {
            name: format!("database takes {script}"),
            things: Things::Listed(vec![script.into()]),
            values: vec![
                value("lines", "how many lines of this script the database took at its last whole round", "lines"),
                value("not_taken", "how many times at its last whole round the database did not take what this script sent", "times"),
                value("slowest", "how long the database needed at most for one answer at its last whole round", "ms"),
            ],
        }
    }
}
impl Source for Delivered {
    fn ask(&self, _: Duration) -> Result<Answer, Failure> {
        let mut known = self.known.lock().unwrap_or_else(|e| e.into_inner());
        let (notes, rounds) = &mut *known;
        let is_ours = |from: &Option<String>| from.as_ref() == Some(&self.of.script);
        notes.news().into_iter().filter(|done| is_ours(&done.begun.from)).for_each(|done| rounds.add(done));
        let now = self.of.now();
        // When the door is closed, nobody waits there any more. It only could not write that down.
        let is_open = Opened::of(&self.of.folder).is == Is::Open;
        let waits: Vec<i64> = notes.in_the_middle().filter(|begun| is_open && is_ours(&begun.from)).map(|begun| begun.at).collect();
        if waits.iter().any(|at| now - at > self.of.rhythm.together()) {
            // It may have answered long ago, and we could not write that down.
            if let Some(ours) = self.of.cannot_keep() {
                return Err(ours);
            }
            return Ok(Answer::of(vec![line(&self.of.script, Stamp::None, Some(Kind::NoAnswerYet), vec![Field::NotThere; 3])]));
        }
        let nothing_yet = || if rounds.all.is_empty() && waits.is_empty() { self.of.never_came() } else { Failure::NothingYet };
        let last = rounds.last_over(now, &waits).ok_or_else(nothing_yet)?;
        // It has come again after a pause, and this round goes on. The one from before the pause says nothing about now.
        let goes_on = !waits.is_empty() || rounds.all.back().is_some_and(|newest| newest.until > last.until);
        if goes_on && self.of.is_late(last.until) {
            return Err(Failure::NothingYet);
        }
        match self.of.is_our_doing(last.until) {
            Some(ours) => Err(ours),
            None => Ok(Answer::of(vec![about(&self.of.script, last)])),
        }
    }
}
fn about(script: &str, round: &Round) -> Line {
    let count = |n: usize| Field::Number(n as i64);
    // When it took at least a part, the numbers say how much.
    let why = round.trouble.filter(|_| round.not_taken == round.count).and_then(|took| took.kind());
    // How many lines there were is all that we do not know of these. And nobody has packed them.
    let uncounted = if round.is_unread { Field::NotRead } else { Field::Packed };
    line(script, Stamp::At(round.until), why, vec![round.lines.map_or(uncounted, count), count(round.not_taken), Field::Number(round.slowest)])
}
fn line(script: &str, time: Stamp, why: Option<Kind>, values: Vec<Field>) -> Line {
    Line { thing: script.into(), series: None, time, why, values }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pass::{Begun, Done, Entry, Journal, Rhythm, Took};
    use crate::scratch::{Scratch, StandsStill};
    use std::sync::Arc;

    struct Stage {
        folder: Scratch,
        journal: Option<Journal>,
        clock: Arc<StandsStill>,
        source: Delivered,
    }
    const RHYTHM: Rhythm = Rhythm::every(300_000);
    type Says = (Option<Kind>, Vec<Field>, Stamp);
    impl Stage {
        fn new() -> Self {
            Self::with(RHYTHM)
        }
        fn with(rhythm: Rhythm) -> Self {
            let (folder, clock) = (Scratch::new("delivered"), StandsStill::at(0));
            let journal = Journal::open(&folder.path(""), 1000, &[("disks".into(), rhythm)]).unwrap();
            journal.begin(0);
            Self { source: Delivered::new(Self::door(&folder, &clock, rhythm)), journal: Some(journal), clock, folder }
        }
        fn door(folder: &Scratch, clock: &Arc<StandsStill>, rhythm: Rhythm) -> AtTheDoor {
            AtTheDoor { folder: folder.path(""), script: "disks".into(), rhythm, time: clock.clone() }
        }
        fn begins(&self, from: &str, at: i64, lines: Option<usize>) -> Begun {
            let begun = Begun { id: format!("{at}-0"), from: Some(from.into()), at, lines, bytes: 1, is_unread: false };
            self.journal.as_ref().unwrap().note(&Entry::Begun(begun.clone())).unwrap();
            begun
        }
        fn ends(&self, begun: Begun, took: Took, ms: i64) {
            self.journal.as_ref().unwrap().note(&Entry::Done(Done { begun, took, code: None, ms, copy: true })).unwrap();
        }
        fn note(&self, from: &str, at: i64, lines: Option<usize>, took: Took) {
            self.ends(self.begins(from, at, lines), took, at % 100);
        }
        /// At this time. A new start says the same.
        fn says(&self, now: i64) -> Result<Says, Failure> {
            self.clock.set(now);
            self.journal.iter().for_each(|open| open.stays_open(now));
            let of = |source: &Delivered| source.ask(Duration::ZERO).map(|answer| answer.lines.into_iter().map(|l| (l.why, l.values, l.time)).collect::<Vec<_>>());
            let now = of(&self.source);
            assert_eq!(of(&self.source), now, "nothing new changes nothing");
            assert_eq!(of(&Delivered::new(Self::door(&self.folder, &self.clock, self.source.of.rhythm))), now, "a new start says the same");
            now.map(|mut all| all.remove(0))
        }
    }
    fn numbers(all: [i64; 3]) -> Vec<Field> {
        all.map(Field::Number).into()
    }

    #[test]
    fn each_whole_round_says_how_much_of_it_the_database_took() {
        let stage = Stage::new();
        assert_eq!([stage.says(660_000), stage.says(660_001)], [Err(Failure::NothingYet), Err(Failure::NeverCame)]);
        // Three parts, 40 seconds apart. Until the round is over nobody says how many lines it has.
        stage.note("disks", 1_000_005, Some(5000), Took::Yes);
        assert_eq!(stage.says(1_030_000), Err(Failure::NothingYet));
        stage.note("disks", 1_040_007, Some(5000), Took::Yes);
        stage.note("other", 1_050_000, Some(9), Took::Busy);
        stage.note("disks", 1_080_000, Some(5000), Took::Yes);
        let first = (None, numbers([15_000, 0, 7]), Stamp::At(1_080_000));
        assert_eq!(stage.says(1_140_001), Ok(first.clone()));
        // One part was not understood, and its halves were.
        stage.note("disks", 1_300_001, Some(20), Took::NotUnderstood);
        assert_eq!(stage.says(1_300_002), Ok(first));
        stage.note("disks", 1_300_002, Some(10), Took::Yes);
        assert_eq!(stage.says(1_361_000), Ok((None, numbers([10, 1, 2]), Stamp::At(1_300_004))));
        stage.note("disks", 1_600_000, Some(20), Took::NoConnection);
        assert_eq!(stage.says(1_661_000), Ok((Some(Kind::SaidNoConnection), numbers([0, 1, 0]), Stamp::At(1_600_000))));
        // What was packed cannot be counted, and that is no trouble of the database.
        stage.note("disks", 1_900_000, None, Took::Yes);
        assert_eq!(stage.says(1_961_000), Ok((None, vec![Field::Packed, Field::Number(0), Field::Number(0)], Stamp::At(1_900_000))));
    }

    /// Finding: with a time that was only a little longer than one round, a healthy script had a gap in each of them.
    #[test]
    fn whoever_is_punctual_has_no_gap_however_soon_he_would_be_late() {
        for every in [10_000, 300_000] {
            let soonest = (every..).step_by(1000).find_map(|late| Rhythm::every(every).late_after(late)).unwrap();
            let stage = Stage::with(soonest);
            for round in 1..5 {
                stage.note("disks", round * every, Some(5), Took::Yes);
                for now in (round * every..(round + 1) * every).step_by(1000) {
                    let says = stage.says(now);
                    assert!(says.is_ok() || round == 1, "{every}, at {now}: {says:?}");
                }
            }
            // And then it is really late.
            assert!(stage.source.of.is_late(4 * every) == (5 * every - 1000 - 4 * every > soonest.oldest()));
            stage.clock.set(4 * every + soonest.oldest() + 1);
            assert!(stage.source.of.is_late(4 * every));
        }
    }

    /// The database got everything. Only our own adapter broke, and nobody else is blamed for that.
    #[test]
    fn what_our_adapter_could_not_read_was_not_packed() {
        let stage = Stage::new();
        let note = |at, took| {
            let begun = Begun { id: format!("{at}-0"), from: Some("disks".into()), at, lines: None, bytes: 1, is_unread: true };
            stage.journal.as_ref().unwrap().note(&Entry::Done(Done { begun, took, code: None, ms: 0, copy: false })).unwrap();
        };
        note(1000, Took::Yes);
        assert_eq!(stage.says(62_000), Ok((None, vec![Field::NotRead, Field::Number(0), Field::Number(0)], Stamp::At(1000))));
        // What the database refused is said all the same.
        note(301_000, Took::NoConnection);
        assert_eq!(stage.says(362_000).unwrap().0, Some(Kind::SaidNoConnection));
    }

    #[test]
    fn who_waits_for_the_database_is_not_late() {
        let stage = Stage::new();
        stage.note("disks", 1000, Some(5), Took::Yes);
        let begun = stage.begins("disks", 300_000, Some(5));
        let before = Ok((None, numbers([5, 0, 0]), Stamp::At(1000)));
        assert_eq!(stage.says(360_000), before);
        let waits = Ok((Some(Kind::NoAnswerYet), vec![Field::NotThere; 3], Stamp::None));
        assert_eq!([stage.says(360_001), stage.says(5_000_000)], [waits.clone(), waits]);
        stage.ends(begun, Took::Yes, 4_700_000);
        assert_eq!(stage.says(5_060_001), Ok((None, numbers([5, 0, 4_700_000]), Stamp::At(5_000_000))));
    }

    /// Finding: a script came again after a pause, and until its round was over our facts blamed the database for the time of the last one.
    #[test]
    fn whoever_came_just_now_is_not_late() {
        let mut stage = Stage::new();
        stage.note("disks", 1000, Some(5), Took::Yes);
        stage.note("disks", 640_000, Some(5), Took::Yes);
        (0..133).for_each(|n| stage.journal.as_ref().unwrap().tend(n * 5000, false));
        assert_eq!(stage.says(661_000), Ok((None, numbers([5, 0, 0]), Stamp::At(1000))));
        // Now the door is closed. The round before would be late by that, and the newest one is not.
        stage.journal = None;
        assert_eq!(stage.says(690_000), Err(Failure::NothingYet));
        // The same while the door is open, until the round is over. And when the database has not answered it so far.
        let stage = Stage::new();
        stage.note("disks", 1000, Some(5), Took::Yes);
        assert_eq!(stage.says(900_000), Ok((None, numbers([5, 0, 0]), Stamp::At(1000))), "nobody has come, and that is its own doing");
        let begun = stage.begins("disks", 901_000, Some(6));
        assert_eq!(stage.says(902_000), Err(Failure::NothingYet));
        stage.ends(begun, Took::Yes, 2000);
        assert_eq!([stage.says(903_001), stage.says(963_000)], [Err(Failure::NothingYet), Err(Failure::NothingYet)]);
        assert_eq!(stage.says(963_001), Ok((None, numbers([6, 0, 2000]), Stamp::At(903_000))));
    }

    /// It may have answered long ago, and we could not write that down.
    #[test]
    fn nobody_waits_for_the_database_while_we_cannot_write() {
        let stage = Stage::new();
        stage.begins("disks", 1000, Some(5));
        let copies = stage.folder.path("copies");
        let mode = |mode| std::fs::set_permissions(&copies, std::os::unix::fs::PermissionsExt::from_mode(mode)).unwrap();
        mode(0o500);
        let says = stage.says(400_000);
        mode(0o700);
        assert_eq!(says, Err(Failure::NotNoted { code: Some(13) }));
        assert_eq!(stage.says(400_000).unwrap().0, Some(Kind::NoAnswerYet));
    }

    #[test]
    fn what_we_did_ourselves_is_not_the_fault_of_the_database() {
        let mut stage = Stage::new();
        stage.begins("disks", 1000, Some(5));
        // The door dies in the middle, and another one opens.
        stage.journal = None;
        assert_eq!(stage.says(700_000), Err(Failure::DoorClosed));
        let journal = Journal::open(&stage.folder.path(""), 1000, &[]).unwrap();
        journal.begin(700_000);
        stage.journal = Some(journal);
        assert_eq!(stage.says(700_001), Err(Failure::DoorClosed));
        stage.note("disks", 800_000, Some(5), Took::NotSent);
        assert_eq!(stage.says(861_000).unwrap().0, Some(Kind::NotSentOn));
        stage.begins("disks", 1_100_000, Some(5));
        stage.journal.as_ref().unwrap().begin(1_100_500);
        assert_eq!(stage.says(1_161_000).unwrap().0, Some(Kind::DoorEnded));
        // Nothing comes any more, and the door stands open.
        assert_eq!(stage.says(3_000_000).unwrap().2, Stamp::At(1_100_000));
        stage.journal = None;
        assert_eq!(stage.says(3_700_000).unwrap().2, Stamp::At(1_100_000), "it was late before the door closed");
        let mut stage = Stage::new();
        stage.note("disks", 1000, Some(5), Took::Yes);
        stage.journal = None;
        assert_eq!(stage.says(700_000), Err(Failure::DoorClosed));
    }
}
