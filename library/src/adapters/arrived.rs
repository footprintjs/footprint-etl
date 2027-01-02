//! The lines that a script sent through our door, as an answer. Nobody asks the script: it comes when its own timer says so.
//!
//! So the answer at each look is the newest line of everybody, with its own time. As long as a round goes on, the one before it still speaks
//! for what has not come again: only when a round is over, somebody can know what was not in it. When the script stops coming, the lines get old, and
//! then the reason is that, with the age as evidence. Unless it is our own door that was closed: that is asked first. The answer depends
//! only on the files that are there, so a new start of our program changes nothing.
use crate::ask::{Answer, Failure, Field, Line, Source, Stamp, Whole};
use crate::database::Format;
use crate::pass::{AtTheDoor, Copy, Its, Noted, Rhythm, in_rounds};
use crate::reasons::Kind;
use std::collections::{BTreeMap, HashSet};
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

pub struct Arrived {
    from: AtTheDoor,
    format: Format,
    noted: Mutex<Noted>,
    known: Mutex<Known>,
}
#[derive(Default)]
struct Known {
    /// Each copy that is read, with its round. A round has the name of the time at which its first copy came.
    read: BTreeMap<PathBuf, i64>,
    /// The one that is read last.
    newest: Option<Copy>,
    things: BTreeMap<Arc<str>, Said>,
    /// In which copies were lines that nobody can use, and how many.
    unusable: BTreeMap<PathBuf, usize>,
}
/// What the newest lines of one thing say: those of the last round in which it was, and those of its round before that.
#[derive(Default)]
struct Said {
    now: Vec<One>,
    before: Vec<One>,
}
struct One {
    line: Line,
    round: i64,
    came: i64,
    copy: PathBuf,
}

impl Arrived {
    pub fn new(from: AtTheDoor, format: Format) -> Self {
        Self { noted: Mutex::new(Noted::of(&from)), from, format, known: Mutex::default() }
    }
}
impl Source for Arrived {
    fn ask(&self, _: Duration) -> Result<Answer, Failure> {
        let code = |error: std::io::Error| Failure::NotNoted { code: Some(error.raw_os_error().unwrap_or(0).into()) };
        let (from, now) = (&self.from, self.from.now());
        let mut noted = self.noted.lock().unwrap_or_else(|e| e.into_inner());
        let copies = noted.copies(from).map_err(code)?;
        let Some(last) = copies.last() else { return noted.missed(from, i64::MIN).or_else(|| noted.nothing(from)).map_or_else(|| Ok(Answer::default()), Err) };
        // Its own times can be a little older than its copy, so they are too old before it is late.
        let waits = from.is_late(last.came - from.rhythm.together()) && noted.waits_long(from);
        let waits = waits.then_some(Failure::NoAnswerYet);
        if from.is_late(last.came)
            && let Some(ours) = noted.missed(from, last.came).or(waits).or_else(|| from.is_our_doing(last.came))
        {
            return Err(ours);
        }
        let rounds = in_rounds(&copies, from.rhythm, |copy| noted.until(copy, now));
        let mut known = self.known.lock().unwrap_or_else(|e| e.into_inner());
        // A copy can be written later than one that came after it, and a wrong clock can be set right. And the end of a sending can show
        // that the next one belongs to it. The order and the rounds decide what counts, so then all of them are read again.
        let is_before = |copy: &Copy| !known.read.contains_key(&copy.path) && known.newest.as_ref() > Some(copy);
        if copies.iter().any(is_before) || !known.has_these(&copies, &rounds) {
            *known = Known::default();
        }
        // The name of the newest round, as long as it goes on. And for each name when that round began, as far as its copies still tell.
        let (mut going, mut begins) = (None, BTreeMap::new());
        for (its, newest) in &rounds {
            let begun = &newest.0;
            let round = copies[its.clone()].iter().find_map(|copy| known.read.get(&copy.path).copied()).unwrap_or(*begun);
            for copy in &copies[its.clone()] {
                if known.read.contains_key(&copy.path) {
                    continue;
                }
                let answer = match std::fs::read(&copy.path) {
                    Ok(_) if copy.is_packed => Ok(Answer::default()),
                    Ok(text) => self.format.read(&text, Some(&copy.times)),
                    // It was so old that it has just been removed.
                    Err(error) if error.kind() == ErrorKind::NotFound => continue,
                    Err(error) => return Err(code(error)),
                };
                known.take(answer, copy, round);
            }
            going = goes_on(*newest, now, from.rhythm).then_some(round);
            begins.insert(round, *begun);
        }
        let there: HashSet<&PathBuf> = copies.iter().map(|copy| &copy.path).collect();
        known.forget(|copy| there.contains(copy));
        // What is packed hides everything that came before it.
        let newest = rounds.last().map_or(&[][..], |(its, _)| &copies[its.clone()]);
        if newest.iter().all(|copy| copy.is_packed) {
            return Err(Failure::Packed);
        }
        let unusable = newest.iter().filter_map(|copy| known.unusable.get(&copy.path)).sum();
        let lines = known.things.values().flat_map(|said| said.lines(going));
        let counts_from = counts_from(&rounds, now, from.rhythm);
        let sent = known.things.iter().filter(|(_, said)| said.now.iter().any(|one| one.came >= counts_from)).map(|(name, _)| name.clone()).collect();
        let missed = noted.missed(from, counts_from).or(waits).map(Failure::kind);
        let packed = copies.iter().rev().find(|copy| copy.is_packed).map(|copy| (copy.came, Kind::Packed));
        // Its first parts can be among those that we lack.
        let since = |round: i64| begins.get(&round).map_or(round, |begun| *begun) - from.rhythm.together();
        let whole = Whole {
            since: known.things.iter().map(|(name, said)| (name.clone(), said.over(going).map(since))).collect(),
            lacks: noted.lacks().into_iter().chain(packed).collect(),
        };
        Ok(Answer { lines: lines.chain((0..unusable).map(|_| self.format.unusable())).collect(), missed, whole, sent })
    }
}
/// Can more of this round still come?
fn goes_on(round: (i64, i64), now: i64, rhythm: Rhythm) -> bool {
    rhythm.belongs(round, (now, now))
}
/// What came before this does not count any more. As long as the newest round goes on, the one before it still does.
fn counts_from(rounds: &[Its], now: i64, rhythm: Rhythm) -> i64 {
    let goes_on = rounds.last().is_some_and(|(_, newest)| goes_on(*newest, now, rhythm));
    // Its first parts can be among those that are gone.
    rounds.iter().rev().nth(usize::from(goes_on)).map_or(i64::MIN, |(_, (begun, _))| begun - rhythm.together())
}
impl Known {
    /// Are those that are read in the same rounds as now?
    fn has_these(&self, copies: &[Copy], rounds: &[Its]) -> bool {
        let mut before = None;
        rounds.iter().all(|(its, _)| {
            let mut names = copies[its.clone()].iter().filter_map(|copy| self.read.get(&copy.path).copied());
            let Some(name) = names.next() else { return true };
            names.all(|other| other == name) && before.replace(name) != Some(name)
        })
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
            let said = self.things.entry(line.thing.clone()).or_default();
            if said.now.first().is_some_and(|one| one.round != round) {
                said.before = std::mem::take(&mut said.now);
            }
            add(&mut said.now, One { line, round, came: copy.came, copy: copy.path.clone() });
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
        self.things.retain(|_, said| {
            said.now.retain(|one| !is_gone(&one.copy));
            said.before.retain(|one| !is_gone(&one.copy));
            if said.now.is_empty() {
                said.now = std::mem::take(&mut said.before);
            }
            !said.now.is_empty()
        });
        self.unusable.retain(|copy, _| !is_gone(copy));
        self.read.retain(|copy, _| !is_gone(copy));
    }
}
impl Said {
    /// Is its newest round the one that goes on?
    fn goes_on(&self, going: Option<i64>) -> bool {
        going.is_some() && self.now.first().map(|one| one.round) == going
    }
    /// The name of the last of its rounds that is over.
    fn over(&self, going: Option<i64>) -> Option<i64> {
        if self.goes_on(going) { &self.before } else { &self.now }.first().map(|one| one.round)
    }
    /// Whatever it said at an earlier round does not count any more, also when it called itself something else then. But as long as a round
    /// goes on, what is not there can still come.
    fn lines(&self, going: Option<i64>) -> impl Iterator<Item = Line> {
        let is_all = self.now.iter().any(|one| one.line.why.is_some());
        let before = if self.goes_on(going) && !is_all { &self.before[..] } else { &[] };
        // Once for each number, and not for each line: one thing can have thousands of them.
        let count = before.iter().map(|one| one.line.values.len()).max().unwrap_or(0);
        let has_come: Vec<bool> = (0..count).map(|n| self.now.iter().any(|one| one.line.values[n] != Field::NotThere)).collect();
        let still = before.iter().filter(|one| one.line.why.is_none()).filter_map(move |one| {
            let mut line = one.line.clone();
            for (field, _) in line.values.iter_mut().zip(&has_come).filter(|(_, has_come)| **has_come) {
                *field = Field::NotThere;
            }
            line.values.iter().any(|field| *field != Field::NotThere).then_some(line)
        });
        self.now.iter().map(|one| one.line.clone()).chain(still)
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
    use crate::pass::{Begun, Done, Entry, Journal, Took};
    use crate::scratch::{Scratch, StandsStill};

    struct Stage {
        folder: Scratch,
        journal: Journal,
        clock: Arc<StandsStill>,
        source: Arrived,
    }
    const KEEP: i64 = 3_600_000;
    const RHYTHM: Rhythm = Rhythm::every(300_000);
    fn source(folder: &Scratch, clock: &Arc<StandsStill>) -> Arrived {
        let format = Format { database: Arc::new(crate::adapters::Influx), line: "load".into(), thing_from: vec!["node".into()], fields: vec![("cpu".into(), 0), ("free".into(), 0)], says: None };
        Arrived::new(AtTheDoor { folder: folder.path("p"), script: "disks".into(), rhythm: RHYTHM, time: clock.clone() }, format)
    }
    fn stage() -> Stage {
        let (folder, clock) = (Scratch::new("arrived"), StandsStill::at(T));
        let mut journal = Journal::open(&folder.path("p"), KEEP, &[("disks".into(), RHYTHM)]).unwrap();
        journal.most = 500;
        journal.begin(T - 1);
        Stage { journal, source: source(&folder, &clock), clock, folder }
    }
    impl Stage {
        /// The door is open until then.
        fn at(&self, now: i64) {
            self.clock.set(now);
            self.journal.stays_open(now);
        }
        fn sends(&self, at: i64, text: &str) {
            self.sends_in("ns", at, text);
        }
        fn sends_in(&self, times: &str, at: i64, text: &str) {
            self.at(at);
            self.journal.copy("disks", &format!("{at}-0"), Some((text.as_bytes(), times))).unwrap();
            self.journal.tidy(at, true);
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
    fn ns(at: i64) -> i64 {
        at * 1_000_000
    }

    #[test]
    fn the_newest_line_of_everybody_counts_until_it_comes_again() {
        let stage = stage();
        assert_eq!(stage.has_no_answer(), Failure::NothingYet);
        stage.sends_in("unknown", T, &format!("load,node=a cpu=1 {T}\nload,node=b cpu=2 {T}\nother,node=a cpu=7 {T}"));
        assert_eq!(stage.says(), [format!("a - 1 {T}"), format!("b - 2 {T}")]);
        // The same one again changes nothing. `b` does not come any more, and its time says how old it is.
        let later = T + 300_000;
        stage.sends_in("ms", later, &format!("load,node=a cpu=3 {later}"));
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
        let sends = |at, text| stage.sends_in("s", at, text);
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
        stage.sends_in("unknown", T, &format!("load,node=a cpu=2 {}\nload,node=a cpu=1 {}", T - 1000, T - 2000));
        stage.sends_in("unknown", T + 1000, &format!("load,node=a cpu=0 {}", T - 3000));
        assert_eq!(stage.says(), [format!("a - 2 {}", T - 1000)]);
    }

    #[test]
    fn lines_that_nobody_can_use_are_counted_in_their_own_round() {
        let stage = stage();
        stage.sends(T, "load,node= cpu=1\nload,node=a cpu=1\n\u{1}\0");
        stage.journal.copy("disks", &format!("{}-0", T + 1000), Some((b"\xff\xfe", "unknown"))).unwrap();
        let empty = |all: Vec<String>| all.iter().filter(|line| line.starts_with(' ')).count();
        assert_eq!(empty(stage.says()), 3);
        stage.sends(T + 300_000, "load,node=a cpu=1");
        assert_eq!(empty(stage.says()), 0);
    }

    #[test]
    fn a_copy_that_we_cannot_read_is_told() {
        use std::os::unix::fs::PermissionsExt;
        let stage = stage();
        stage.sends(T, "load,node=a cpu=1");
        let file = stage.source.from.copies().unwrap().remove(0).path;
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o000)).unwrap();
        assert_eq!(stage.has_no_answer(), Failure::NotNoted { code: Some(13) });
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o600)).unwrap();
        assert_eq!(stage.says().len(), 1);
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
        stage.sends_in("unknown", T, &format!("load,node=a cpu=1 {T}\nload,node=a free=2 {T}"));
        assert_eq!(both(&stage), [("a".into(), [one, two])]);
        // The next round, with a time of its own for each. And what comes twice counts once, the last time.
        let later = T + 300_000;
        stage.sends_in("unknown", later, &format!("load,node=a cpu=7 {later}\nload,node=a free=2 {}\nload,node=a cpu=1 {later}", later + 1));
        assert_eq!(both(&stage), [("a".into(), [none, two]), ("a".into(), [one, none])]);
        // It is there, but it says nothing that we know.
        stage.sends_in("unknown", later + 300_000, &format!("load,node=a x=7 {0}\nload,node=a x=8 {0}", later + 300_000));
        // As long as that round goes on, the rest can still come.
        assert_eq!(both(&stage), [("a".into(), [none, none]), ("a".into(), [none, two]), ("a".into(), [one, none])]);
        stage.at(later + 360_001);
        assert_eq!(both(&stage), [("a".into(), [none, none])]);
    }

    /// Finding: the small part came, then somebody looked, and then the large one came. In between the number "was never there", or was missing.
    #[test]
    fn only_a_round_that_is_over_says_what_was_not_in_it() {
        let stage = stage();
        let says = |name: &str| {
            let answer = stage.source.ask(Duration::ZERO).unwrap();
            assert_eq!(answer, source(&stage.folder, &stage.clock).ask(Duration::ZERO).unwrap(), "a new start says something else");
            let free = answer.lines.iter().filter(|line| &*line.thing == name).map(|line| line.values[1]).find(|field| *field != Field::NotThere);
            (free, answer.whole.why_not(name, i64::MAX).map(Kind::word))
        };
        let (none, goes_on, two) = (None, Some("nothing_yet"), Some(Field::Number(2)));
        stage.sends_in("unknown", T, "load,node=a cpu=1\nload,node=b cpu=1");
        assert_eq!([says("a"), says("b")], [(none, goes_on), (none, goes_on)]);
        stage.sends_in("unknown", T + 20_000, "load,node=a free=2");
        assert_eq!([says("a"), says("b")], [(two, goes_on), (none, goes_on)]);
        stage.at(T + 80_000);
        assert_eq!(says("b"), (none, goes_on));
        stage.at(T + 80_001);
        assert_eq!([says("a"), says("b")], [(two, None), (none, None)]);
        // The next one begins. What it has not brought yet still counts as it was, and what the one before has shown, too.
        stage.sends_in("unknown", T + 300_000, "load,node=a cpu=3,x=1");
        assert_eq!([says("a"), says("b")], [(two, None), (none, None)]);
        // And this time it does not come.
        stage.at(T + 360_001);
        assert_eq!([says("a"), says("b")], [(none, None), (none, None)]);
        // A word of its own is about all of it. So is a new name for the series.
        stage.sends_in("unknown", T + 600_000, "load,node=b,x=1 free=2");
        stage.sends_in("unknown", T + 900_000, "load,node=b,x=2 free=3,cpu=1");
        let lines = |name: &str| stage.source.ask(Duration::ZERO).unwrap().lines.iter().filter(|line| &*line.thing == name).count();
        assert_eq!(([says("b")], lines("b")), ([(Some(Field::Number(3)), None)], 1));
    }
    /// The word of an earlier round was about that round, and a word of this one is about all of it.
    #[test]
    fn a_word_about_why_there_is_nothing_belongs_to_its_round() {
        let one = |round: i64, why: Option<Kind>, values: [Field; 2]| One { line: Line { thing: "a".into(), series: None, time: Stamp::At(round), why, values: values.into() }, round, came: round, copy: "x".into() };
        let (some, none, word) = (|n| Field::Number(n), Field::NotThere, Some(Kind::SaidRefused));
        let of = |now: One, before: One, going: Option<i64>| -> Vec<(Option<Kind>, Vec<Field>)> {
            Said { now: vec![now], before: vec![before] }.lines(going).map(|line| (line.why, line.values)).collect()
        };
        assert_eq!(of(one(2, None, [some(1), none]), one(1, None, [some(7), some(8)]), Some(2)), [(None, vec![some(1), none]), (None, vec![none, some(8)])]);
        assert_eq!(of(one(2, None, [some(1), none]), one(1, None, [some(7), some(8)]), None), [(None, vec![some(1), none])]);
        assert_eq!(of(one(2, None, [some(1), none]), one(1, word, [none, some(8)]), Some(2)), [(None, vec![some(1), none])]);
        assert_eq!(of(one(2, word, [none, none]), one(1, None, [some(7), some(8)]), Some(2)), [(word, vec![none, none])]);
    }
    /// Somebody removes copies, or they get too old. What only they said does not count any more.
    #[test]
    fn what_was_only_in_copies_that_are_gone_does_not_count() {
        let stage = stage();
        for (n, text) in ["load,node=a cpu=1,free=1", "load,node=a cpu=2,free=2", "load,node=a cpu=3"].iter().enumerate() {
            stage.sends_in("unknown", T + n as i64 * 300_000, text);
            stage.source.ask(Duration::ZERO).unwrap();
        }
        let says = || -> Vec<Vec<Field>> { stage.source.ask(Duration::ZERO).unwrap().lines.into_iter().map(|line| line.values).collect() };
        let (two, three, none) = (Field::Number(2), Field::Number(3), Field::NotThere);
        assert_eq!(says(), [vec![three, none], vec![none, two]]);
        let copy = |at: i64| crate::pass::copies(&crate::pass::copies_of(&stage.folder.path("p"), "disks")).unwrap().into_iter().find(|copy| copy.came == at).unwrap();
        let (second, third) = (copy(T + 300_000), copy(T + 600_000));
        let text = std::fs::read(&second.path).unwrap();
        std::fs::remove_file(&second.path).unwrap();
        assert_eq!(says(), [vec![three, none]]);
        std::fs::write(&second.path, text).unwrap();
        assert_eq!(says(), [vec![three, none], vec![none, two]]);
        std::fs::remove_file(&third.path).unwrap();
        assert_eq!(says(), [vec![two, two]]);
    }
    /// Finding: the disks come in each third round, and what belongs to one of them was too large for our door. One round later "it was never
    /// there", because then the newest round was whole.
    #[test]
    fn what_we_lack_of_a_round_counts_as_long_as_that_round_speaks_for_somebody() {
        let stage = stage();
        let why_not = |name: &str| stage.source.ask(Duration::ZERO).unwrap().whole.why_not(name, i64::MAX).map(Kind::word);
        let too_large = |at: i64| {
            let begun = Begun { id: format!("{at}-9"), from: Some("disks".into()), at, lines: None, bytes: 9, is_unread: false };
            stage.journal.note(&Entry::Done(Done { begun, took: Took::NotSent, code: Some(413), ms: 0, copy: false })).unwrap();
        };
        stage.sends_in("unknown", T, "load,node=disk cpu=1");
        stage.sends_in("unknown", T + 20_000, "load,node=other cpu=1");
        // It came before the small part of the same round.
        stage.at(T + 300_000);
        too_large(T + 300_000);
        stage.sends_in("unknown", T + 301_000, "load,node=disk cpu=1");
        assert_eq!([why_not("disk"), why_not("other")], [Some("not_kept"); 2]);
        for n in 2..4 {
            stage.sends_in("unknown", T + n * 300_000, "load,node=other cpu=1");
            stage.at(T + n * 300_000 + 60_001);
            assert_eq!([why_not("disk"), why_not("other")], [Some("not_kept"), None], "round {n}");
        }
    }

    #[test]
    fn a_time_is_what_the_address_says() {
        let stage = stage();
        // Seconds, and the address does not say so. The database puts them into 1970.
        stage.sends(T, "load,node=a cpu=1 1798621200");
        assert_eq!(stage.says(), ["a - 1 1798"]);
        stage.sends_in("m", T + 300_000, "load,node=a cpu=1 29977020");
        assert_eq!(stage.says(), [format!("a - 1 {T}")]);
    }

    /// Once the clock was two hours ahead. Since then it is right.
    #[test]
    fn a_round_from_a_wrong_clock_is_over_with_the_next_one() {
        let stage = stage();
        let wrong = T + 7_200_000;
        stage.sends_in("unknown", wrong, &format!("load,node=a cpu=1 {wrong}"));
        stage.sends_in("unknown", T, &format!("load,node=a cpu=2 {T}"));
        assert_eq!(stage.says(), [format!("a - 2 {T}")]);
    }

    /// The database let the first one wait, so its copy was written after that of the second one.
    #[test]
    fn what_came_first_counts_as_first_however_late_it_is_written() {
        let stage = stage();
        stage.sends_in("unknown", T, &format!("load,node=b cpu=5 {T}"));
        let second = T + 300_000;
        stage.sends_in("unknown", second, &format!("load,node=a cpu=2 {second}"));
        assert_eq!(stage.says(), [format!("a - 2 {second}"), format!("b - 5 {T}")]);
        let first = format!("load,node=a cpu=1 {}", T + 100);
        stage.journal.copy("disks", &format!("{}-0", T + 100), Some((first.as_bytes(), "unknown"))).unwrap();
        assert_eq!(stage.says(), [format!("a - 2 {second}"), format!("b - 5 {T}")]);
    }

    #[test]
    fn when_nothing_comes_our_own_door_is_asked_first() {
        let stage = stage();
        stage.sends_in("unknown", T, &format!("load,node=a cpu=1 {T}"));
        stage.at(T + RHYTHM.oldest() + 1);
        assert_eq!(stage.says(), [format!("a - 1 {T}")], "the door is open, so its age says it");
        drop(stage.journal);
        assert!(stage.source.ask(Duration::ZERO).is_ok(), "it was late before the door closed");
        // And here the door closes in time.
        let stage = self::stage();
        stage.sends_in("unknown", T, &format!("load,node=a cpu=1 {T}"));
        drop(stage.journal);
        stage.clock.set(T + RHYTHM.oldest() + 1);
        assert_eq!(stage.source.ask(Duration::ZERO), Err(Failure::DoorClosed));
        stage.clock.set(T + RHYTHM.oldest());
        assert!(stage.source.ask(Duration::ZERO).is_ok(), "it is not late at all");
    }

    #[test]
    fn what_is_packed_is_told_and_not_taken_for_silence() {
        let stage = stage();
        stage.sends_in("unknown", T, &format!("load,node=a cpu=1 {T}"));
        stage.at(T + 300_000);
        stage.journal.copy("disks", &format!("{}-1", T + 300_000), None).unwrap();
        assert_eq!(stage.has_no_answer(), Failure::Packed);
        stage.sends_in("unknown", T + 600_000, "load,node=a cpu=4");
        assert_eq!(stage.says(), [format!("a - 4 {}", T + 600_000)]);
        // One part of a round is packed. As long as that round counts, nobody can say what was not in it.
        let is_partly = || stage.source.ask(Duration::ZERO).map(|answer| answer.whole.why_not("a", i64::MAX) == Some(Kind::Packed));
        stage.at(T + 660_001);
        assert_eq!(is_partly(), Ok(false));
        stage.at(T + 900_000);
        stage.journal.copy("disks", &format!("{}-0", T + 900_000), None).unwrap();
        stage.sends_in("unknown", T + 900_001, "load,node=a cpu=5");
        assert_eq!(is_partly(), Ok(true));
        stage.sends_in("unknown", T + 1_200_000, "load,node=a cpu=6");
        stage.at(T + 1_260_001);
        assert_eq!(is_partly(), Ok(false));
    }

    /// Some send each line by itself. More of them than we keep, and the rest is no fault of the script.
    #[test]
    fn what_we_lack_ourselves_is_our_fault() {
        let stage = stage();
        let begun = |at: i64| Begun { id: format!("{at}-0"), from: Some("disks".into()), at, lines: Some(1), bytes: 9, is_unread: false };
        let notes = |at: i64, copy| stage.journal.note(&Entry::Done(Done { begun: begun(at), took: Took::Yes, code: Some(204), ms: 5, copy })).unwrap();
        let missed = || {
            let answer = stage.source.ask(Duration::ZERO);
            assert_eq!(answer, source(&stage.folder, &stage.clock).ask(Duration::ZERO), "a new start says something else");
            answer.map(|answer| (answer.lines.len(), answer.missed.map(crate::reasons::Kind::word)))
        };
        for n in 0..510 {
            stage.sends(T + n, &format!("load,node=n{n} cpu=1i {}", ns(T + n)));
        }
        assert_eq!(missed(), Ok((500, Some("not_kept"))));
        // The next round is small. As long as it goes on, those of the round before still count.
        stage.sends(T + 300_000, &format!("load,node=n0 cpu=2i {}", ns(T + 300_000)));
        assert_eq!(missed(), Ok((500, Some("not_kept"))));
        stage.at(T + 300_000 + 270_000);
        assert_eq!(missed(), Ok((500, None)));
        // One of this round has no copy. Somebody with no lines at all has nothing to lose.
        stage.at(T + 600_000);
        notes(T + 600_000, true);
        stage.sends(T + 600_000, &format!("load,node=n0 cpu=3i {}", ns(T + 600_000)));
        stage.journal.note(&Entry::Done(Done { begun: Begun { lines: Some(0), ..begun(T + 600_002) }, took: Took::Yes, code: Some(204), ms: 5, copy: false })).unwrap();
        assert_eq!(missed().unwrap().1, None);
        notes(T + 600_001, false);
        assert_eq!(missed().unwrap().1, Some("not_noted"));
        // That one was larger than the settings allow.
        let large = Done { begun: Begun { lines: None, ..begun(T + 600_003) }, took: Took::NotSent, code: Some(413), ms: 0, copy: false };
        stage.journal.note(&Entry::Done(large)).unwrap();
        assert_eq!(missed().unwrap().1, Some("not_kept"));
        // From a clock that was two hours ahead. Since then it is right, and this one hides nothing.
        stage.at(T + 7_200_000);
        notes(T + 7_200_000, false);
        assert!(missed().is_err());
        stage.at(T + 900_000);
        stage.sends(T + 900_000, "load,node=n0 cpu=1");
        assert_eq!(missed().unwrap().1, Some("not_kept"), "the one of the round before");
        // When it comes, and there has been no copy for long, nobody says that it is late.
        notes(T + 1_700_000, false);
        stage.at(T + 1_700_000);
        stage.journal.tend(T + 1_700_000, false);
        assert_eq!(missed(), Err(Failure::NotNoted { code: None }));
        stage.at(T + 1_700_000 + RHYTHM.oldest() + 1);
        assert_eq!(missed().unwrap().1, None, "now it really does not come");
    }

    /// It comes, and the database does not answer. So it cannot come again, and its numbers get old.
    #[test]
    fn whoever_waits_for_the_database_is_not_late() {
        let stage = stage();
        let begun = |at: i64| Begun { id: format!("{at}-0"), from: Some("disks".into()), at, lines: Some(1), bytes: 9, is_unread: false };
        stage.journal.note(&Entry::Begun(begun(T))).unwrap();
        // Its own time is a little older than its copy.
        stage.sends(T, &format!("load,node=a cpu=1i {}", ns(T - 5000)));
        (0..135).for_each(|n| stage.journal.tend(T + n * 5000, false));
        let missed = |later: i64| {
            stage.at(T + later);
            stage.source.ask(Duration::ZERO).map(|answer| answer.missed.map(crate::reasons::Kind::word))
        };
        assert_eq!([missed(600_000), missed(600_001), missed(660_000)], [Ok(None), Ok(Some("no_answer_yet")), Ok(Some("no_answer_yet"))]);
        assert_eq!(missed(660_001), Err(Failure::NoAnswerYet));
        stage.journal.note(&Entry::Done(Done { begun: begun(T), took: Took::Yes, code: Some(204), ms: 660_500, copy: true })).unwrap();
        assert_eq!(missed(661_000), Ok(None), "now it is its own doing");
    }

    /// Two parts one after the other, and the database needs longer for the first one than any pause in a round.
    #[test]
    fn a_round_goes_on_for_as_long_as_the_database_needs() {
        let stage = stage();
        let note = |at: i64, ms| {
            let begun = Begun { id: format!("{at}-0"), from: Some("disks".into()), at, lines: Some(1), bytes: 9, is_unread: false };
            stage.journal.note(&Entry::Done(Done { begun, took: Took::Yes, code: Some(204), ms, copy: true })).unwrap();
        };
        stage.sends(T, &format!("load,node=a cpu=1i {}", ns(T)));
        assert_eq!(stage.says(), [format!("a - 1 {T}")]);
        stage.sends(T + 100_000, &format!("load,node=a free=2i {}", ns(T)));
        // The note of the first one comes late, and it says that they belong together.
        assert_eq!(stage.source.ask(Duration::ZERO).unwrap().lines[0].values, [Field::NotThere, Field::Number(2)]);
        note(T, 99_990);
        assert_eq!(stage.says(), [format!("a - 1 {T}")]);
        assert_eq!(stage.source.ask(Duration::ZERO).unwrap().lines[0].values, [Field::Number(1), Field::Number(2)]);
        stage.sends(T + 300_000, &format!("load,node=a free=3i {}", ns(T + 300_000)));
        assert_eq!(stage.source.ask(Duration::ZERO).unwrap().lines[0].values, [Field::NotThere, Field::Number(3)]);
    }

    /// As long as the database has not answered the first part, the next one belongs to it. Its end can be noted much later than it was.
    #[test]
    fn a_round_goes_on_while_a_part_of_it_waits() {
        let stage = stage();
        let begun = Begun { id: format!("{T}-0"), from: Some("disks".into()), at: T, lines: Some(1), bytes: 9, is_unread: false };
        stage.journal.note(&Entry::Begun(begun.clone())).unwrap();
        stage.sends(T, &format!("load,node=a cpu=1i {}", ns(T)));
        stage.sends(T + 100_000, &format!("load,node=a free=2i {}", ns(T)));
        let values = || stage.source.ask(Duration::ZERO).unwrap().lines[0].values.clone();
        assert_eq!(values(), [Field::Number(1), Field::Number(2)]);
        stage.journal.note(&Entry::Done(Done { begun, took: Took::Yes, code: Some(204), ms: 10, copy: true })).unwrap();
        assert_eq!(values(), [Field::NotThere, Field::Number(2)], "they were two rounds");
    }

    /// It may have answered long ago.
    #[test]
    fn while_we_cannot_write_the_database_is_not_to_blame() {
        use std::os::unix::fs::PermissionsExt;
        let stage = stage();
        let begun = Begun { id: format!("{T}-0"), from: Some("disks".into()), at: T, lines: Some(1), bytes: 9, is_unread: false };
        stage.journal.note(&Entry::Begun(begun)).unwrap();
        stage.sends(T, "load,node=a cpu=1i");
        (0..135).for_each(|n| stage.journal.tend(T + n * 5000, false));
        stage.at(T + 670_000);
        assert_eq!(stage.has_no_answer(), Failure::NoAnswerYet);
        let mode = |mode| std::fs::set_permissions(stage.folder.path("p/copies"), std::fs::Permissions::from_mode(mode)).unwrap();
        mode(0o500);
        let says = stage.source.ask(Duration::ZERO);
        mode(0o700);
        assert_eq!(says, Err(Failure::NotNoted { code: Some(13) }));
    }

    #[test]
    fn whoever_is_in_the_last_round_is_there_whatever_his_clock_says() {
        let stage = stage();
        let sent = || stage.source.ask(Duration::ZERO).unwrap().sent.iter().map(ToString::to_string).collect::<Vec<_>>();
        stage.sends(T, &format!("load,node=b cpu=1i {}\nload,node=a cpu=1i {}", ns(T - 7_200_000), ns(T)));
        assert_eq!(sent(), ["a", "b"]);
        // As long as the next round goes on, the one before still counts.
        stage.sends(T + 300_000, &format!("load,node=a cpu=1i {}", ns(T + 300_000)));
        assert_eq!(sent(), ["a", "b"]);
        stage.at(T + 300_000 + 270_000);
        assert_eq!(sent(), ["a"]);
    }

    #[test]
    fn whoever_comes_with_nothing_has_come() {
        let stage = stage();
        let note = |at: i64, lines| {
            let begun = Begun { id: format!("{at}-0"), from: Some("disks".into()), at, lines: Some(lines), bytes: 9, is_unread: false };
            stage.journal.note(&Entry::Done(Done { begun, took: Took::Yes, code: Some(204), ms: 1, copy: lines > 0 })).unwrap();
        };
        stage.at(T + 660_000);
        assert_eq!(stage.has_no_answer(), Failure::NeverCame);
        note(T + 1, 0);
        assert_eq!(stage.source.ask(Duration::ZERO), Ok(Answer::default()));
        // It had lines, and a copy of them. Somebody has removed it.
        note(T + 2, 5);
        assert_eq!(stage.has_no_answer(), Failure::NotNoted { code: None });
    }

    /// It was cut off in the middle, and the copy was made already. Nothing is missing.
    #[test]
    fn a_copy_that_nobody_noted_is_a_copy() {
        let stage = stage();
        let begun = Begun { id: format!("{T}-0"), from: Some("disks".into()), at: T, lines: Some(1), bytes: 9, is_unread: false };
        stage.journal.note(&Entry::Begun(begun.clone())).unwrap();
        stage.sends(T, &format!("load,node=n1 cpu=1i {}", ns(T)));
        stage.journal.note(&Entry::Start(T + 5)).unwrap();
        assert_eq!(stage.source.ask(Duration::ZERO).unwrap().missed, None);
        stage.journal.note(&Entry::Begun(Begun { id: format!("{}-9", T + 9), at: T + 9, ..begun })).unwrap();
        stage.journal.note(&Entry::Start(T + 10)).unwrap();
        assert_eq!(stage.source.ask(Duration::ZERO).unwrap().missed.map(crate::reasons::Kind::word), Some("not_noted"));
    }
}
