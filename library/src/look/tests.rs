//! Whole looks, one after the other, with an invented clock. A day passes in a moment here.
use super::*;
use crate::ask::{Answer, Failure, Field, Here, Line, Stamp, Whole};
use crate::book::{Book, Reader};
use crate::door::sqlite::{Db, How};
use crate::facts::State;
use crate::notebook::Health;
use crate::reasons::{Kind, Trouble};
use crate::scratch::Scratch;
use crate::shape::{Keep, Things, Value};
use crate::tell::Message;
use crate::time::Clocks;
use footprint_rs::{Flow, Options};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicI64, Ordering::Relaxed};
use std::sync::{Mutex, OnceLock};

/// Where the invented time begins: a full hour.
pub(crate) const START: i64 = 1_798_621_200;

pub(crate) struct FakeTime(pub Mutex<Clocks>);
impl FakeTime {
    pub(crate) fn pass(&self, ms: i64) {
        let mut c = self.0.lock().unwrap();
        (c.wall, c.steady, c.awake) = (c.wall + ms, c.steady + ms, c.awake + ms);
    }
    pub(crate) fn change(&self, how: impl FnOnce(&mut Clocks)) {
        how(&mut self.0.lock().unwrap());
    }
}
impl Time for FakeTime {
    fn clocks(&self) -> Clocks {
        self.0.lock().unwrap().clone()
    }
    fn steady(&self) -> i64 {
        self.clocks().steady
    }
    fn sleep(&self, ms: i64) {
        self.pass(ms.min(250));
    }
}
/// What a source says, from the moment on the wall in seconds.
pub(crate) type Says = Box<dyn Fn(i64) -> Result<Vec<(&'static str, Field)>, Failure> + Send + Sync>;
pub(crate) struct FakeSource {
    time: Arc<FakeTime>,
    says: Says,
    asked: Mutex<Vec<i64>>,
    /// Its answer needs so many thousandths of a second more.
    slow: Mutex<i64>,
    /// So far from now is the time in its lines. Nothing: they carry none.
    off: Mutex<Option<i64>>,
    /// A part of its answer is packed.
    pub is_packed: std::sync::atomic::AtomicBool,
}
impl Source for FakeSource {
    fn ask(&self, limit: Duration) -> Result<Answer, Failure> {
        let now = self.time.clocks().wall;
        self.asked.lock().unwrap().push(now / 1000);
        let answer = (self.says)(now / 1000);
        self.time.pass(*self.slow.lock().unwrap() + if answer == Err(Failure::Limit) { limit.as_millis() as i64 } else { 40 });
        let time = self.off.lock().unwrap().map_or(Stamp::None, |off| Stamp::At(now + off));
        let lines = answer?.into_iter().map(|(thing, value)| Line { thing: thing.into(), series: None, time, why: None, values: vec![value] }).collect();
        let lacks = if self.is_packed.load(std::sync::atomic::Ordering::Relaxed) { vec![(i64::MAX, Kind::Packed)] } else { vec![] };
        Ok(Answer { whole: Whole { lacks, ..Whole::default() }, ..Answer::of(lines) })
    }
}
#[derive(Default)]
pub(crate) struct FakeTell {
    got: Mutex<Vec<Message>>,
    deaf: std::sync::atomic::AtomicBool,
    broken: std::sync::atomic::AtomicBool,
    /// Each message needs so many thousandths of a second.
    slow: Mutex<Option<(Arc<FakeTime>, i64)>>,
}
impl Tell for FakeTell {
    fn tell(&self, message: &Message) -> bool {
        assert!(!self.broken.load(std::sync::atomic::Ordering::Relaxed), "password=123");
        let deaf = self.deaf.load(std::sync::atomic::Ordering::Relaxed);
        if !deaf {
            self.got.lock().unwrap().push(message.clone());
        }
        if let Some((time, ms)) = &*self.slow.lock().unwrap() {
            time.pass(*ms);
        }
        !deaf
    }
}
#[derive(Default)]
pub(crate) struct FakeRows(Mutex<Vec<(i64, usize)>>, Mutex<i64>);
impl Rows for FakeRows {
    fn keep(&self, _: &shape::Source, when: When, crowd: &Crowd, _: i64) -> Result<(), i64> {
        let code = *self.1.lock().unwrap();
        match code {
            0 => Ok(self.0.lock().unwrap().push((when.at, crowd.kept().count()))),
            -1 => panic!("broken"),
            code => Err(code),
        }
    }
}

pub(crate) struct Little {
    pub folder: Scratch,
    pub settings: Settings,
    pub time: Arc<FakeTime>,
    pub sources: Vec<Arc<FakeSource>>,
    tell: Arc<FakeTell>,
    pub rows: Arc<dyn Rows>,
    kept: Arc<FakeRows>,
    /// None at all, unless a check wants some.
    pub transforms: Vec<Transforms>,
}
/// One source for each function, every 10 seconds, with the things "a" and "b" and one value.
pub(crate) fn little(says: Vec<Says>) -> Little {
    let time = Arc::new(FakeTime(Mutex::new(Clocks { wall: START * 1000, steady: 5_000_000, awake: 4_000_000, boot: "one".into() })));
    let value = Value { name: "n".into(), what: "a number".into(), unit: "count".into(), decimals: 0 };
    let source = |n: usize| shape::Source { name: format!("s{n}"), things: Things::Listed(vec!["a".into(), "b".into()]), values: vec![value.clone()] };
    let asking = Asking { limit: Duration::from_secs(1), tries: 2, pause: 500, age: Age { oldest: 60_000, ahead: 5_000 } };
    let settings = Settings {
        pace: 10,
        shape: Shape { sources: (0..says.len()).map(source).collect() },
        asking: vec![asking; says.len()],
        busy: Duration::from_millis(1),
        telling: Duration::ZERO,
        at_once: 1,
        patience: Patience { misses: 3, seconds: 30 },
        clock: 60,
    };
    let sources = says.into_iter().map(|says| Arc::new(FakeSource { time: time.clone(), says, asked: Mutex::default(), slow: Mutex::default(), off: Mutex::default(), is_packed: false.into() })).collect();
    let folder = Scratch::new("look");
    Book::create(&folder.path("facts.db")).unwrap();
    let kept: Arc<FakeRows> = Arc::default();
    Little { folder, settings, time, sources, tell: Arc::default(), rows: kept.clone(), kept, transforms: vec![] }
}
/// The same where things come and go. Only the largest one gets a row. The place of their rows is `rows.db`.
pub(crate) fn little_crowd(says: Says) -> Little {
    let mut world = little(vec![says]);
    world.settings.shape.sources[0].things = Things::ComeAndGo(Keep { most: Some(1), by: vec![vec![0]], add_up: vec![0] });
    let path = world.folder.path("rows.db");
    crate::adapters::RowsFile::create(&path).unwrap();
    world.rows = Arc::new(crate::adapters::RowsFile::new(path, Duration::ZERO));
    world
}
impl Little {
    /// What the clocks show an hour later. All that is told has come by then.
    pub(crate) fn an_hour_later(&self) -> Clocks {
        let c = self.time.clocks();
        Clocks { wall: c.wall + 3_600_000, steady: c.steady + 3_600_000, awake: c.awake + 3_600_000, ..c }
    }
    pub(crate) fn open(&self, until: i64) -> Result<Collector, String> {
        self.open_until(&Arc::new(until.into()))
    }
    /// The same, and somebody can change his mind.
    pub(super) fn open_until(&self, until: &Arc<AtomicI64>) -> Result<Collector, String> {
        let (time, until) = (self.time.clone(), until.clone());
        let stop = Arc::new(move || time.clocks().steady >= 5_000_000 + until.load(Relaxed) * 1000);
        let ports = Ports {
            sources: self.sources.iter().map(|s| s.clone() as Arc<dyn Source>).collect(),
            calls: Arc::new(Here),
            time: self.time.clone(),
            tell: self.tell.clone(),
            stop,
            rows: Some(self.rows.clone()),
            transforms: self.transforms.clone(),
            observers: vec![],
            record: None,
        };
        Collector::open(self.settings.clone(), ports, &self.folder.path("facts.db"))
    }
    /// Look until so many seconds after the start have passed on the steady clock.
    pub(crate) fn run(&self, until: i64) -> Vec<Outcome> {
        let mut all = vec![];
        self.open(until).unwrap().run(|outcome| all.push(outcome.clone())).unwrap();
        all
    }
    pub(super) fn copy_the_book(&self, copy: &Path) {
        let book = Db::open(&self.folder.path("facts.db"), How::Write, Duration::ZERO).unwrap();
        book.run("VACUUM INTO ?", &[copy.to_str().unwrap().into()]).unwrap();
    }
    pub(super) fn put_back(&self, copy: &Path) {
        for end in ["-wal", "-shm"] {
            let _ = std::fs::remove_file(self.folder.path(&format!("facts.db{end}")));
        }
        std::fs::rename(copy, self.folder.path("facts.db")).unwrap();
    }
    pub(super) fn db(&self) -> Db {
        Db::open(&self.folder.path("facts.db"), How::Read, Duration::ZERO).unwrap()
    }
    /// Clean up: nothing from before the hour of this moment is kept. The answer: from when on it is.
    pub(crate) fn forget(&self, before: i64) -> i64 {
        let settings = &self.settings;
        let mut book = Book::open(&self.folder.path("facts.db"), settings.shape.clone(), settings.busy).unwrap();
        book.forget(START + before).unwrap().unwrap().0.0 - START
    }
    /// The rows of one series: seconds after the start, and the number or the word for the trouble.
    pub(super) fn rows(&self, names: &[(&str, &str)]) -> Vec<(i64, String)> {
        let db = self.db();
        let mut id = 1;
        for (kind, name) in names {
            id = db.one("SELECT id FROM series WHERE above = ? AND kind = ? AND name = ?", &[id.into(), (*kind).into(), (*name).into()], |r| r.number(0)).unwrap().unwrap();
        }
        let mut rows = vec![];
        db.each("SELECT at, number, seen FROM said WHERE series = ? ORDER BY at", &[id.into()], |r| {
            let seen = r.maybe_text(2).map(|t| serde_json::from_str::<serde_json::Value>(&t).unwrap());
            let word = |v: serde_json::Value| format!("{}{}", v["kind"].as_str().unwrap(), v["step"].as_str().map_or(String::new(), |s| format!(":{s}")));
            rows.push((r.number(0) - START, seen.map_or_else(|| r.number(1).to_string(), word)));
        }).unwrap();
        rows
    }
    pub(super) fn times_asked(&self, source: usize) -> usize {
        self.sources[source].asked.lock().unwrap().len()
    }
    /// So far from now is the time in the lines of all sources.
    pub(super) fn old(&self, off: i64) {
        self.sources.iter().for_each(|source| *source.off.lock().unwrap() = Some(off));
    }
    pub(super) fn texts(&self) -> Vec<String> {
        self.tell.got.lock().unwrap().iter().map(|message| message.text.clone()).collect()
    }
    pub(super) fn messages(&self) -> Vec<(i64, String)> {
        let id = |m: &Message| {
            let (what, number) = m.id.split_once(':').unwrap();
            // The number of the others is a moment.
            let is_about_somebody = what.ends_with("_begins") || what.ends_with("_over");
            let at = if is_about_somebody { crate::time::read(&m.at).unwrap().0 } else { number.parse().unwrap() };
            (at - START, what.to_owned())
        };
        self.tell.got.lock().unwrap().iter().map(id).collect()
    }
}
pub(super) fn good(_: i64) -> Result<Vec<(&'static str, Field)>, Failure> {
    Ok(vec![("a", Field::Number(1)), ("b", Field::Number(2))])
}
pub(super) fn row(at: i64, what: &str) -> (i64, String) {
    (at, what.to_owned())
}

#[test]
fn quiet_looks_write_nothing_new() {
    let world = little(vec![Box::new(good), Box::new(good)]);
    let all = world.run(3600);
    assert_eq!((all.len(), all.iter().all(|o| o.refused.is_none())), (360, true));
    assert_eq!(world.rows(&[]), [row(0, "1")]);
    assert_eq!(world.rows(&[("source", "s1"), ("thing", "b"), ("value", "n")]), [row(0, "2")]);
    assert_eq!(world.messages(), []);
    assert_eq!(world.sources[0].asked.lock().unwrap().len(), 360);
}

#[test]
fn a_source_that_does_not_answer_is_one_row_with_its_reason_and_one_message() {
    let world = little(vec![Box::new(good), Box::new(|now| if (START + 100..START + 200).contains(&now) { Err(Failure::Limit) } else { good(now) })]);
    world.run(400);
    // The first try and the second one take a second each, with half a second between.
    assert_eq!(world.rows(&[("source", "s1")]), [row(0, "2"), row(100, "limit"), row(200, "2")]);
    assert_eq!(world.rows(&[("source", "s1"), ("thing", "a")]), [row(0, "1")]);
    assert_eq!(world.rows(&[("source", "s0")]), [row(0, "2")]);
    assert_eq!(world.messages(), [row(130, "numbers_begins"), row(200, "numbers_over")]);
    let text = |n: usize| world.tell.got.lock().unwrap()[n].text.clone();
    assert!(text(0).starts_with("No numbers from s1 (our time limit ended the call, since "), "{}", text(0));
    assert!(text(1).starts_with("Numbers again from s1 (none since "), "{}", text(1));
    let db = world.db();
    let seen = db.one("SELECT why, place, seen FROM said WHERE why IS NOT NULL", &[], |r| (r.text(0), r.text(1), r.text(2))).unwrap().unwrap();
    assert_eq!(seen, ("no_answer".into(), "the_call".into(), r#"{"failed":2,"kind":"limit","tries":2,"waited_ms":2500}"#.into()));
}

/// Finding: a refused login was tried 360 times in an hour.
#[test]
fn a_refused_login_is_asked_again_less_and_less_often() {
    let world = little(vec![Box::new(|_| Err(Failure::SaidRefused))]);
    world.run(1000);
    let asked: Vec<_> = world.sources[0].asked.lock().unwrap().iter().map(|at| at - START).collect();
    assert_eq!(asked, [0, 10, 30, 70, 150, 310, 630]);
    // Somebody stops it, repairs the password and starts it again. Then it is asked at once.
    world.run(1010);
    assert_eq!(world.sources[0].asked.lock().unwrap().len(), 8);
    assert_eq!(world.rows(&[("source", "s0")]), [row(0, "said_refused")]);
}

/// While a source is left alone, the evidence of each look says that nobody asked, and for how long that goes on.
#[test]
fn whoever_is_left_alone_says_for_how_long() {
    let world = little(vec![Box::new(|_| Err(Failure::SaidBusy { after: Some(25) }))]);
    let mut one = world.open(1000).unwrap();
    let seen = [(); 4].map(|()| {
        let moment = one.wait().unwrap();
        one.look(moment);
        let State::Gap(gap) = one.desk.now().readings[0].state.clone() else { panic!("a number") };
        let seen = gap.facts.to_map();
        ["asked", "rests_s"].map(|fact| seen.get(fact).and_then(serde_json::Value::as_i64))
    });
    assert_eq!(seen, [[None, None], [Some(0), Some(15)], [Some(0), Some(5)], [None, None]]);
}

/// The same when the program ends in the middle of each look and somebody always starts it again.
#[test]
fn a_program_that_always_breaks_does_not_lock_the_login() {
    let world = little(vec![Box::new(|_| Err(Failure::SaidRefused))]);
    for _ in 0..100 {
        let mut one = world.open(100_000).unwrap();
        let moment = one.wait().unwrap();
        // Only the first two steps of the look, and then nothing more.
        one.desk.clear(moment);
        let half = Flow::new().then(crate::steps::step("begin", begin::begin)).parallel_for_each("sources", "sources", "came", 9, footprint_rs::FailurePolicy::BestEffort, |_, _| Ok(chart::one_source(&[])));
        half.run_with(Options::default().with_resource(one.desk.clone())).unwrap();
        world.time.pass(9_900);
    }
    let asked = world.sources[0].asked.lock().unwrap().len();
    assert!((5..=8).contains(&asked), "{asked} times in 1000 seconds");
}

/// The same when it dies during the call itself, and what another source said was noted just before that.
#[test]
fn a_program_that_always_dies_while_it_asks_does_not_lock_the_login() {
    let (notes, copy): (Arc<OnceLock<PathBuf>>, _) = (Arc::default(), Arc::new(OnceLock::<PathBuf>::new()));
    let (from, to) = (notes.clone(), copy.clone());
    let world = little(vec![
        Box::new(|now| Err(if now == START { Failure::SaidRefused } else { Failure::SaidNoConnection })),
        // This is how the disk looks when the plug is pulled during this call.
        Box::new(move |_| { if let (Some(from), Some(to)) = (from.get(), to.get()) { std::fs::copy(from, to).unwrap(); } Err(Failure::SaidRefused) }),
    ]);
    let look = || {
        let mut one = world.open(1_000_000).unwrap();
        let moment = one.wait().unwrap();
        one.desk.clear(moment);
        let half = Flow::new().then(crate::steps::step("begin", begin::begin)).parallel_for_each("sources", "sources", "came", 9, footprint_rs::FailurePolicy::BestEffort, |_, _| Ok(chart::one_source(&[])));
        half.run_with(Options::default().with_resource(one.desk.clone())).unwrap();
    };
    // Once it hears the answer of both.
    look();
    notes.set(world.folder.path("facts.db.notes")).unwrap();
    copy.set(world.folder.path("pulled")).unwrap();
    for _ in 0..100 {
        world.time.pass(9_900);
        look();
        if copy.get().unwrap().exists() {
            std::fs::rename(copy.get().unwrap(), notes.get().unwrap()).unwrap();
        }
    }
    let asked = world.sources[1].asked.lock().unwrap().len();
    assert!((5..=9).contains(&asked), "{asked} times in 1000 seconds");
}

/// The first try hangs, so the second one cannot even begin. What was seen first is the reason.
#[test]
fn a_call_that_hangs_from_this_look_on_is_no_earlier_call() {
    let world = little(vec![Box::new(|now| if now % 10 == 0 { Err(Failure::Limit) } else { Err(Failure::StillHanging) })]);
    world.run(10);
    let seen = world.db().one("SELECT seen FROM said WHERE why IS NOT NULL", &[], |r| r.text(0)).unwrap().unwrap();
    assert_eq!(seen, r#"{"failed":2,"kind":"limit","tries":2,"waited_ms":1540}"#);
}

#[test]
fn a_step_of_ours_that_breaks_is_named_and_the_others_go_on() {
    let world = little(vec![Box::new(good), Box::new(|now| if (START + 20..START + 60).contains(&now) { panic!("password=123") } else { good(now) })]);
    let all = world.run(100);
    assert!(all.iter().all(|o| o.refused.is_none()));
    assert_eq!(world.rows(&[("source", "s1")]), [row(0, "2"), row(20, "step:ask"), row(60, "2")]);
    assert_eq!(world.rows(&[("source", "s0")]), [row(0, "2")]);
    assert_eq!(world.messages(), [row(50, "numbers_begins"), row(60, "numbers_over")]);
}

#[test]
fn stopped_silent_and_slept_are_three_different_things() {
    let world = little(vec![Box::new(good)]);
    world.run(100);
    world.time.pass(200_000);
    // It was stopped politely. So nobody has to hear of it.
    let mut second = world.open(100_000).unwrap();
    for _ in 0..3 {
        let moment = second.wait().unwrap();
        second.look(moment);
    }
    // The computer sleeps for an hour.
    world.time.change(|c| (c.wall, c.steady) = (c.wall + 3_600_000, c.steady + 3_600_000));
    let moment = second.wait().unwrap();
    second.look(moment);
    // And here somebody pulls the plug. The computer is back after five minutes.
    drop(second);
    world.time.change(|c| *c = Clocks { wall: c.wall + 300_000, steady: 7_000, awake: 7_000, boot: "two".into() });
    let mut third = world.open(1_000_000).unwrap();
    let moment = third.wait().unwrap();
    third.look(moment);
    assert_eq!(world.rows(&[]), [row(0, "1"), row(100, "stopped"), row(300, "1"), row(330, "late"), row(3920, "1"), row(3930, "silent"), row(4220, "1")]);
    assert_eq!(world.messages(), [row(330, "program_was_silent"), row(3930, "program_was_silent")]);
    let db = world.db();
    let mut seen = vec![];
    db.each("SELECT seen FROM said WHERE why IS NOT NULL ORDER BY at", &[], |r| seen.push(r.text(0))).unwrap();
    assert_eq!(seen, [
        r#"{"computer_restarted":0,"kind":"stopped","slept_s":0}"#,
        r#"{"computer_restarted":0,"kind":"late","slept_s":3600,"took_ms":40}"#,
        r#"{"computer_restarted":1,"kind":"silent"}"#,
    ]);
}

/// It crashed. An hour later somebody starts it and stops it again before its first look. That does not
/// make the hour before a time in which it was stopped.
#[test]
fn a_goodbye_explains_only_the_time_after_it() {
    let world = little(vec![Box::new(good)]);
    let mut one = world.open(100_000).unwrap();
    for _ in 0..3 {
        let moment = one.wait().unwrap();
        one.look(moment);
    }
    drop(one);
    world.time.pass(3_600_000);
    let now = |world: &Little| world.time.clocks().wall / 1000 - START;
    let goodbye = now(&world);
    world.run(0);
    world.time.pass(500_000);
    let back = now(&world);
    let mut one = world.open(100_000).unwrap();
    let moment = one.wait().unwrap();
    one.look(moment);
    assert_eq!(world.rows(&[]), [row(0, "1"), row(30, "silent"), row(goodbye, "stopped"), row(back, "1")]);
    assert_eq!(world.messages(), [row(30, "program_was_silent")]);
}

/// The look that notices it is cut off itself. Somebody still has to hear of it.
#[test]
fn what_is_noticed_before_a_look_is_told_also_when_that_look_is_cut_off() {
    let world = little(vec![Box::new(good)]);
    let mut one = world.open(100_000).unwrap();
    let moment = one.wait().unwrap();
    one.look(moment);
    drop(one);
    world.time.change(|c| (c.wall, c.steady, c.awake) = (c.wall + 1_000_000 - 7_200_000, c.steady + 1_000_000, c.awake + 1_000_000));
    let mut two = world.open(100_000).unwrap();
    let moment = two.wait().unwrap();
    let at = moment.at - START;
    two.desk.clear(moment);
    Flow::new().then(crate::steps::step("begin", begin::begin)).run_with(Options::default().with_resource(two.desk.clone())).unwrap();
    drop(two);
    let mut three = world.open(100_000).unwrap();
    let moment = three.wait().unwrap();
    three.look(moment);
    assert_eq!(world.messages(), [row(10, "program_was_silent"), row(at, "clock_was_set")]);
}

/// Finding of the judge: the clock was set back, our program ended a moment after its last look, and the computer was started
/// again. Then somebody heard twice that the clock was set, with two different numbers, and the time in between was missing.
#[test]
fn what_the_goodbye_noticed_counts_also_right_after_a_look() {
    // Held by somebody, the book hears nothing of the goodbye. Then only the notes know that the clock was set.
    for is_held in [false, true] {
        let world = little(vec![Box::new(good)]);
        let mut one = world.open(100_000).unwrap();
        assert_eq!(looks(&mut one, 1), [None]);
        drop(one);
        world.time.change(|c| (c.wall, c.steady, c.awake) = (c.wall + 23 - 4_333_079, c.steady + 23, c.awake + 23));
        let other = Db::open(&world.folder.path("facts.db"), How::Write, Duration::ZERO).unwrap();
        let held = is_held.then(|| other.begin().unwrap());
        world.run(0);
        drop(held);
        world.time.change(|c| (c.wall, c.steady, c.awake, c.boot) = (c.wall + 50_000, 3000, 3000, "later".into()));
        assert_eq!(looks(&mut world.open(100_000).unwrap(), 1), [None]);
        assert_eq!(world.rows(&[]), [row(0, "1"), row(10, "stopped"), row(49, "1")]);
        assert_eq!(world.messages(), [row(10, "clock_was_set")]);
    }
}

/// Findings: a refused save was silent, one refused save blocked all later ones, and messages were
/// forgotten while the database was full.
#[test]
fn while_the_database_is_full_somebody_hears_it_at_once_and_nothing_is_left_unexplained() {
    let world = little(vec![Box::new(|now| Ok(vec![("a", Field::Number(now)), ("b", if now < START + 500 { Field::Number(2) } else { Field::NoNumber })]))]);
    let mut one = world.open(100_000).unwrap();
    let mut look = |n: usize| (0..n).map(|_| { let moment = one.wait().unwrap(); one.look(moment).refused.map(|g| g.trouble.kind.word()) }).collect::<Vec<_>>();
    assert_eq!(look(10), [None; 10]);
    let other = Db::open(&world.folder.path("facts.db"), How::Write, Duration::ZERO).unwrap();
    // Somebody else holds the file, so nothing can be written.
    let held = other.begin().unwrap();
    assert_eq!(look(100), [Some("disk"); 100]);
    drop(held);
    assert_eq!(look(5), [None; 5]);
    assert_eq!(world.rows(&[]), [row(0, "1"), row(100, "disk"), row(1100, "1")]);
    assert_eq!(world.messages(), [row(100, "database_begins"), row(530, "numbers_begins"), row(1100, "database_over")]);
    // The numbers of these looks are gone, and the book says so.
    let reader = Reader::open(&world.folder.path("facts.db"), Duration::ZERO).unwrap();
    let view = reader.view(&world.an_hour_later()).unwrap().unwrap();
    let sums = view.sums(&view.way(&[("source", "s0"), ("thing", "b"), ("value", "n")]).unwrap(), crate::time::At(START), crate::time::At(START + 1150), 20).unwrap();
    assert_eq!((sums.seconds, sums.good), (1150, 100));
}

#[test]
fn a_look_of_which_the_program_died_is_told_by_the_next_start() {
    let world = little(vec![Box::new(good)]);
    world.run(30);
    let mut one = world.open(100_000).unwrap();
    let moment = one.wait().unwrap();
    one.desk.clear(moment);
    Flow::new().then(crate::steps::step("begin", begin::begin)).run_with(Options::default().with_resource(one.desk.clone())).unwrap();
    drop(one);
    // It is back in the same second. Both looks would have the same moment.
    let mut two = world.open(100_000).unwrap();
    let moment = two.wait().unwrap();
    assert_eq!((moment.at, moment.until), (START + 31, START + 40));
    two.look(moment);
    assert_eq!(world.rows(&[]), [row(0, "1"), row(30, "cut_off"), row(31, "1")]);
}

#[test]
fn when_the_telling_breaks_the_looks_go_on_and_somebody_hears_it_later() {
    let mut world = little(vec![Box::new(|now| if (START + 100..START + 200).contains(&now) { Err(Failure::NoText) } else { good(now) })]);
    world.settings.patience = Patience { misses: 1, seconds: 0 };
    world.tell.deaf.store(true, std::sync::atomic::Ordering::Relaxed);
    let all = world.run(150);
    assert_eq!((all.len(), all.last().unwrap().waiting), (15, 1));
    world.tell.deaf.store(false, std::sync::atomic::Ordering::Relaxed);
    world.run(300);
    assert_eq!(world.messages(), [row(100, "numbers_begins"), row(200, "numbers_over")]);
    assert_eq!(world.rows(&[]), [row(0, "1")]);
}

/// Six messages wait, and the mail program needs three seconds for each of them.
#[test]
fn another_message_goes_out_only_when_it_will_be_out_before_the_next_look() {
    let mut world = little(vec![Box::new(|now| if (START + 100..START + 160).contains(&now) && now % 20 < 10 { Err(Failure::NoText) } else { good(now) })]);
    (world.settings.patience, world.settings.telling) = (Patience { misses: 1, seconds: 0 }, Duration::from_secs(3));
    world.tell.deaf.store(true, std::sync::atomic::Ordering::Relaxed);
    assert_eq!(world.run(160).last().unwrap().waiting, 6);
    world.tell.deaf.store(false, std::sync::atomic::Ordering::Relaxed);
    *world.tell.slow.lock().unwrap() = Some((world.time.clone(), 3000));
    let after: Vec<_> = world.run(200).iter().map(|o| (o.at - START, o.waiting)).collect();
    assert_eq!(after, [(160, 3), (170, 0), (180, 0), (190, 0)]);
}

/// Findings: with a clock that was set back, nothing was written until it had caught up. And the hour of
/// a number was wrong.
#[test]
fn a_clock_that_is_set_changes_one_small_table_and_no_row() {
    let world = little(vec![Box::new(good)]);
    let mut one = world.open(100_000).unwrap();
    let mut look = |n: usize| (0..n).map(|_| { let moment = one.wait().unwrap(); one.look(moment).at - START }).collect::<Vec<_>>();
    assert_eq!(look(2), [0, 10]);
    world.time.change(|c| c.wall -= 7_200_000);
    assert_eq!(look(3), [20, 30, 40]);
    assert_eq!((world.rows(&[]), world.messages()), (vec![row(0, "1")], vec![row(20, "clock_was_set")]));
    // The computer ran all the time. So its steady clock knows it to the second, and not only "at least".
    assert_eq!(world.texts(), ["Somebody set the clock of this computer back by about 7200 seconds."]);
    let db = world.db();
    let mut clock = vec![];
    db.each("SELECT at, era, shift FROM clock ORDER BY at", &[], |r| clock.push((r.number(0) - START, r.number(1), r.number(2)))).unwrap();
    assert_eq!(clock, [(0, 0, 0), (20, 0, 7200)]);
}

#[test]
fn rows_of_those_who_come_and_go_are_kept_before_the_facts() {
    let mut world = little(vec![Box::new(good), Box::new(good)]);
    world.settings.shape.sources[0].things = Things::ComeAndGo(Keep { most: Some(1), by: vec![vec![0]], add_up: vec![0] });
    world.run(30);
    *world.kept.1.lock().unwrap() = 13;
    world.run(60);
    *world.kept.1.lock().unwrap() = -1;
    world.run(100);
    *world.kept.1.lock().unwrap() = 0;
    world.run(110);
    let crowd = ("source", "s0");
    assert_eq!(world.rows(&[crowd]), [row(0, "2"), row(30, "disk"), row(60, "step:keep-rows"), row(100, "2")]);
    assert_eq!(world.rows(&[crowd, ("count", "left out")]), [row(0, "1")]);
    assert_eq!(world.kept.0.lock().unwrap().iter().map(|(at, n)| (at - START, *n)).collect::<Vec<_>>(), [(0, 1), (10, 1), (20, 1), (100, 1)]);
    // Only the rows of this source are in trouble, and not our database. While a step of ours broke, nobody
    // could know whether the rows would be kept again.
    assert_eq!(world.messages(), [row(30, "rows_begins"), row(90, "numbers_begins"), row(100, "rows_over"), row(100, "numbers_over")]);
}

/// Finding: the next look without an error of the database counted as a proof that everything is saved again.
#[test]
fn a_trouble_is_over_only_when_it_was_tried_again_and_went_well() {
    let world = little(vec![Box::new(good)]);
    let mut one = world.open(100_000).unwrap();
    let mut look = |n: usize| (0..n).map(|_| { let moment = one.wait().unwrap(); one.look(moment).refused.map(|g| g.trouble.kind.word()) }).collect::<Vec<_>>();
    assert_eq!(look(2), [None; 2]);
    let other = Db::open(&world.folder.path("facts.db"), How::Write, Duration::ZERO).unwrap();
    let held = other.begin().unwrap();
    assert_eq!(look(2), [Some("disk"); 2]);
    // The file can be written again, but now it has a row that nobody understands. So nothing is saved.
    held.run("INSERT INTO said VALUES (1, ?, NULL, 'unknown', 'our_program', 'nonsense', 0, 0, 0, 0, 0, 1)", &[(START + 15).into()]).unwrap();
    held.commit().unwrap();
    assert_eq!(look(2), [Some("step"); 2]);
    other.run("DROP TRIGGER what_still_holds_stays", &[]).unwrap();
    other.run("DELETE FROM said WHERE seen = 'nonsense'", &[]).unwrap();
    assert_eq!(look(2), [None; 2]);
    assert_eq!(world.messages(), [row(20, "database_begins"), row(40, "program_begins"), row(60, "program_over"), row(60, "database_over")]);
}

/// The same for the rows: a source that does not answer proves nothing about the place for its rows.
#[test]
fn the_rows_are_kept_again_only_when_there_were_some() {
    let mut world = little(vec![Box::new(|now| if (START + 40..START + 60).contains(&now) { Err(Failure::SaidError) } else { good(now) })]);
    world.settings.shape.sources[0].things = Things::ComeAndGo(Keep { most: None, by: vec![], add_up: vec![] });
    world.run(20);
    *world.kept.1.lock().unwrap() = 13;
    world.run(40);
    *world.kept.1.lock().unwrap() = 0;
    world.run(80);
    assert_eq!(world.rows(&[("source", "s0")]), [row(0, "2"), row(20, "disk"), row(40, "said_error"), row(60, "2")]);
    assert_eq!(world.messages(), [row(20, "rows_begins"), row(60, "rows_over")]);
    let got = world.tell.got.lock().unwrap();
    assert!(got[0].text.starts_with("The rows cannot be kept from s0 (the place of the database was in trouble, since "), "{}", got[0].text);
    assert!(got[0].text.ends_with("). Without them there is no number from there."), "{}", got[0].text);
    assert!(got[1].text.starts_with("The rows are kept again from s0 (none since "), "{}", got[1].text);
}

/// No numbers from the source, and then no place for its rows. Its numbers are back when there is one, and not before.
#[test]
fn numbers_are_back_when_there_is_a_number() {
    let mut world = little(vec![Box::new(|now| if now < START + 50 { Err(Failure::SaidError) } else { good(now) })]);
    world.settings.shape.sources[0].things = Things::ComeAndGo(Keep { most: None, by: vec![], add_up: vec![] });
    world.run(50);
    *world.kept.1.lock().unwrap() = 13;
    world.run(80);
    *world.kept.1.lock().unwrap() = 0;
    world.run(90);
    assert_eq!(world.messages(), [row(30, "numbers_begins"), row(50, "rows_begins"), row(80, "rows_over"), row(80, "numbers_over")]);
}

#[test]
fn a_book_that_is_taken_away_is_noticed_and_a_new_one_begins_with_its_own_first_row() {
    let world = little(vec![Box::new(good)]);
    let mut one = world.open(100_000).unwrap();
    let mut look = |n: usize| (0..n).map(|_| { let moment = one.wait().unwrap(); one.look(moment).refused.map(|g| g.trouble.detail) }).collect::<Vec<_>>();
    look(3);
    let (here, away) = (world.folder.path("facts.db"), world.folder.path("away.db"));
    std::fs::rename(&here, &away).unwrap();
    assert_eq!(look(2), [Some(Some(crate::reasons::Detail::Code(14))); 2]);
    Book::create(&here).unwrap();
    assert_eq!(look(2), [None; 2]);
    assert_eq!(world.rows(&[]), [row(50, "1")]);
    // The old one comes back. Only it knows when it was there.
    std::fs::remove_file(&here).unwrap();
    std::fs::rename(&away, &here).unwrap();
    for end in ["-wal", "-shm"] {
        let _ = std::fs::remove_file(world.folder.path(&format!("facts.db{end}")));
    }
    assert_eq!(look(1), [None]);
    assert_eq!(world.messages(), [row(30, "database_begins"), row(50, "database_over")]);
}

#[test]
fn it_does_not_even_start_with_settings_that_cannot_work() {
    let world = little(vec![Box::new(good), Box::new(good)]);
    let why = |change: fn(&mut Settings)| {
        let mut settings = world.settings.clone();
        change(&mut settings);
        settings.check().err().unwrap_or_default()
    };
    assert_eq!(why(|_| ()), "");
    assert_eq!(why(|s| s.shape.sources[1].name = "s0".into()), "the source \"s0\" is there twice");
    // Two sources with 3.5 seconds each, one after the other, or both at once. Finding: a call that hangs gets
    // half a second more than its limit, and nobody counted that.
    assert!(why(|s| s.asking[0].tries = 6).starts_with("one look may take 15.0 seconds"), "{}", why(|s| s.asking[0].tries = 6));
    assert_eq!(why(|s| (s.asking[0].tries, s.at_once) = (4, 2)), "");
    assert!(why(|s| s.busy = Duration::from_secs(6)).starts_with("one look may take 13.0 seconds"));
    // Finding: a look waits for a message, too.
    assert_eq!(why(|s| s.telling = Duration::from_millis(2999)), "");
    assert_eq!(why(|s| s.telling = Duration::from_secs(4)), "one look may take 11.0 seconds, and that is too long for a look every 10 seconds");
    // Where things come and go, two files can be held by somebody else.
    assert!(why(|s| (s.busy, s.shape.sources[0].things) = (Duration::from_secs(2), Things::ComeAndGo(Keep::default()))).starts_with("one look may take 11.0 seconds"));
    assert!(why(|s| s.shape.sources[0].name = "a\nb".into()).contains("cannot be the name"));
    // Only one program may write.
    let one = world.open(10).unwrap();
    assert!(world.open(10).err().unwrap().starts_with("another program is writing into "));
    drop(one);
    std::fs::remove_file(world.folder.path("facts.db")).unwrap();
    assert!(world.open(10).err().unwrap().starts_with("there is no book at "));
}

/// Who learns by itself has only the book to know who has to come.
pub(crate) fn learned(says: Says) -> Little {
    let mut world = little(vec![says]);
    world.settings.shape.sources[0].things = Things::Learned { gone: vec![] };
    world
}
/// The names in the messages about numbers, without those about the database.
fn told(world: &Little) -> Vec<(i64, String)> {
    let texts: Vec<_> = world.tell.got.lock().unwrap().iter().map(|m| m.text.split(" (").next().unwrap().to_owned()).collect();
    world.messages().into_iter().zip(texts).filter(|((_, what), _)| what.starts_with("numbers")).map(|((at, _), text)| (at, text)).collect()
}

/// Finding of the judge: "b" came for the first time, then the book was away and "b" too. Nobody heard of "b".
#[test]
fn whoever_came_just_before_the_book_was_away_is_missed_too() {
    let world = learned(Box::new(|now| if now < START + 10 { good(now) } else { Ok(vec![("a", Field::Number(1))]) }));
    let (here, away) = (world.folder.path("facts.db"), world.folder.path("away.db"));
    let mut collector = world.open(100).unwrap();
    let first = collector.wait().unwrap();
    collector.look(first);
    std::fs::rename(&here, &away).unwrap();
    collector.run(|_| ()).unwrap();
    std::fs::rename(&away, &here).unwrap();
    assert_eq!(told(&world), [(40, "No numbers from s0 / b".to_owned())]);
}

/// Finding of the judge: a new start without a book, and the open trouble of "b" was over: "Nobody asks any more for s0 / b".
#[test]
fn without_a_book_the_notes_know_who_was_missing() {
    let world = learned(Box::new(|now| if (START + 10..START + 200).contains(&now) { Ok(vec![("a", Field::Number(1))]) } else { good(now) }));
    let (here, away) = (world.folder.path("facts.db"), world.folder.path("away.db"));
    world.run(100);
    let mut collector = world.open(150).unwrap();
    std::fs::rename(&here, &away).unwrap();
    collector.run(|_| ()).unwrap();
    std::fs::rename(&away, &here).unwrap();
    assert_eq!(told(&world), [(40, "No numbers from s0 / b".to_owned())]);
    drop(collector);
    world.run(300);
    assert_eq!(told(&world)[1..], [(200, "Numbers again from s0 / b".to_owned())]);
}

/// The program begins without its book. The notes said that "b" is missing, so we know "b": it comes back, and then it is missing again.
#[test]
fn whoever_comes_back_while_the_book_is_away_is_missed_again() {
    let there = |now: i64| !(START + 10..START + 200).contains(&now) && now < START + 250;
    let world = learned(Box::new(move |now| if there(now) { good(now) } else { Ok(vec![("a", Field::Number(1))]) }));
    let (here, away) = (world.folder.path("facts.db"), world.folder.path("away.db"));
    world.run(100);
    std::fs::rename(&here, &away).unwrap();
    let begun = world.open(400);
    std::fs::rename(&away, &here).unwrap();
    assert!(begun.is_err(), "there has to be a book at the start");
    let mut collector = world.open(400).unwrap();
    std::fs::rename(&here, &away).unwrap();
    collector.run(|_| ()).unwrap();
    std::fs::rename(&away, &here).unwrap();
    let all = [(40, "No numbers from s0 / b"), (200, "Numbers again from s0 / b"), (280, "No numbers from s0 / b")];
    assert_eq!(told(&world), all.map(|(at, text)| (at, text.to_owned())));
}

/// Each of them waits until all three were asked. One after the other, that would never come.
#[test]
fn all_sources_are_asked_at_the_same_time() {
    let here = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let says = |_| -> Says {
        let here = here.clone();
        Box::new(move |now| {
            here.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            let begun = std::time::Instant::now();
            while here.load(std::sync::atomic::Ordering::SeqCst) < 3 {
                if begun.elapsed() > Duration::from_secs(1) {
                    return Err(Failure::SaidRefused);
                }
                std::thread::sleep(Duration::from_millis(1));
            }
            good(now)
        })
    };
    let mut world = little((0..3).map(says).collect());
    world.settings.at_once = 3;
    world.run(10);
    for source in ["s0", "s1", "s2"] {
        assert_eq!(world.rows(&[("source", source)]), [row(0, "2")]);
    }
}

/// The disk is really full, and later it has room again.
#[test]
fn a_full_disk_is_told_once_and_all_that_is_missing_has_this_reason() {
    let world = little(vec![Box::new(|now| Ok(vec![("a", Field::Number(now)), ("b", Field::Number(-now))]))]);
    let mut one = world.open(1_000_000).unwrap();
    let look = |one: &mut Collector| {
        let moment = one.wait().unwrap();
        one.look(moment).refused.map(|gap| gap.trouble)
    };
    let room = |one: &Collector, pages: i64| one.desk.shelf().ask(|book| Ok(book.room_for(pages))).unwrap();
    assert_eq!((0..20).filter_map(|_| look(&mut one)).count(), 0);
    room(&one, 0);
    let good = (0..5000).take_while(|_| look(&mut one).is_none()).count() as i64;
    // The first refused look is the one that ended the count.
    let refused: Vec<_> = (0..199).map(|_| look(&mut one)).collect();
    assert_eq!(refused, [Some(Trouble::with_code(Kind::Disk, 13)); 199]);
    room(&one, 1_000_000);
    assert_eq!((0..5).filter_map(|_| look(&mut one)).count(), 0);
    let (from, until) = ((20 + good) * 10, (20 + good + 200) * 10);
    assert_eq!(world.rows(&[]), [row(0, "1"), row(from, "disk"), row(until, "1")]);
    assert_eq!(world.messages(), [row(from, "database_begins"), row(until, "database_over")]);
    let reader = Reader::open(&world.folder.path("facts.db"), Duration::ZERO).unwrap();
    let about = crate::card::About { source: "s0", thing: Some("a"), value: Some("n") };
    let card = crate::card::card(&reader.view(&world.an_hour_later()).unwrap().unwrap(), about, crate::time::Wall(START), crate::time::Wall(START + until + 50)).unwrap();
    assert_eq!((card.minutes_without_a_number, card.adds_up), ([("not_saved", "33:20".to_owned())].into(), true));
}

/// Finding: somebody deleted the notebook while the loop was running. `health` said that nobody looks, and a second program could begin.
/// Then each of the two lost every other look.
#[test]
fn a_running_program_takes_back_its_place_or_ends() {
    let world = little(vec![Box::new(good)]);
    let (book, notes) = (world.folder.path("facts.db"), world.folder.path("facts.db.notes"));
    let taken = Some(format!("another program is writing into {}", book.display()));
    let health = || Health::of(&notes, || world.time.clocks()).map(|h| (h.looks, h.last_sign_s_ago)).unwrap();
    let mut one = world.open(1_000_000).unwrap();
    assert_eq!(looks(&mut one, 2), [None; 2]);
    std::fs::remove_file(&notes).unwrap();
    assert_eq!(health(), (false, None));
    // It notices that as soon as it wakes up, and not at its next look: that can be hours away.
    let next = one.wait().unwrap();
    assert_eq!(health(), (true, Some(10)));
    assert_eq!(world.open(1_000_000).err(), taken);
    assert_eq!(one.look(next).refused, None);
    // Somebody deletes it again, and another program is faster. It looks from now on, so the first one ends, without a goodbye.
    std::fs::remove_file(&notes).unwrap();
    let mut two = world.open(1_000_000).unwrap();
    assert_eq!(one.run(|_| panic!("it must not look any more")).err(), taken);
    drop(one);
    assert_eq!(looks(&mut two, 2), [None; 2]);
    assert_eq!((world.rows(&[]), world.messages()), (vec![row(0, "1")], vec![]));
}

/// So many looks, one after the other, and why each of them is not in the book.
pub(crate) fn looks(one: &mut Collector, many: usize) -> Vec<Option<Trouble>> {
    (0..many).map(|_| { let moment = one.wait().unwrap(); one.look(moment).refused.map(|gap| gap.trouble) }).collect()
}
/// Only the first steps of a look: what broke after them never ran.
fn half_a_look(one: &mut Collector, steps: impl FnOnce(Flow) -> Flow) {
    let moment = one.wait().unwrap();
    one.desk.clear(moment);
    let mut options = Options::default().with_resource(one.desk.clone());
    options.observers.push(one.desk.recorder.clone());
    steps(Flow::new().then(crate::steps::step("begin", begin::begin))).run_with(options).unwrap();
}

/// The computer slept in the middle of the call, or the source has no limit of its own. What comes then is about another moment.
#[test]
fn an_answer_that_comes_far_too_late_does_not_count() {
    let world = little(vec![Box::new(good)]);
    world.run(10);
    // The limit is one second, and an answer may be late by one second and a half.
    *world.sources[0].slow.lock().unwrap() = 2_460;
    world.run(20);
    assert_eq!(world.rows(&[("source", "s0")]), [row(0, "2")]);
    *world.sources[0].slow.lock().unwrap() = 2_461;
    world.run(30);
    assert_eq!(world.rows(&[("source", "s0")]), [row(0, "2"), row(20, "limit")]);
}

/// This look begins one second before the next full pace. The first try takes all of it.
#[test]
fn no_try_begins_after_the_end_of_its_look() {
    let world = little(vec![Box::new(|_| Err(Failure::Limit))]);
    world.time.pass(9_000);
    world.run(20);
    let asked: Vec<_> = world.sources[0].asked.lock().unwrap().iter().map(|at| at - START).collect();
    assert_eq!(asked, [9, 10, 11]);
}

#[test]
fn how_old_a_number_is_counts_from_the_moment_when_it_came() {
    let world = little(vec![Box::new(good)]);
    // Sixty seconds are not too old, and five are not too far ahead. The answer needs 0.04 seconds.
    for (until, off) in [(10, -59_960), (20, -59_961), (30, 5_040), (40, 5_041)] {
        *world.sources[0].off.lock().unwrap() = Some(off);
        world.run(until);
    }
    assert_eq!(world.rows(&[("source", "s0"), ("thing", "a")]), [row(0, "1"), row(10, "old"), row(20, "1"), row(30, "ahead_of_us")]);
}

#[test]
fn a_row_says_what_the_clock_on_the_wall_showed() {
    let world = little_crowd(Box::new(good));
    world.run(20);
    world.time.change(|c| c.wall -= 7_200_000);
    world.run(40);
    let mut looks = vec![];
    Db::open(&world.folder.path("rows.db"), How::Read, Duration::ZERO).unwrap().each("SELECT at, wall FROM looks ORDER BY at", &[], |r| looks.push((r.number(0) - START, r.number(1) - START))).unwrap();
    assert_eq!(looks, [(0, 0), (10, 10), (20, -7180), (30, -7170)]);
}

/// Three misses, and the time does not matter. Or one miss, and 25 seconds.
#[test]
fn somebody_hears_of_it_at_the_third_miss_and_not_before() {
    for (misses, seconds, told_at) in [(3, 0, 70), (1, 25, 80), (1, 0, 50)] {
        let mut world = little(vec![Box::new(|now| if now < START + 50 { good(now) } else { Err(Failure::SaidError) })]);
        world.settings.patience = Patience { misses, seconds };
        world.run(100);
        assert_eq!(world.messages(), [row(told_at, "numbers_begins")], "{misses} misses, {seconds} seconds");
    }
}

#[test]
fn whoever_is_taken_off_the_list_is_not_back() {
    let mut world = little(vec![Box::new(|_| Ok(vec![("a", Field::Number(1))]))]);
    world.run(50);
    world.settings.shape.sources[0].things = Things::Listed(vec!["a".into()]);
    world.run(70);
    assert_eq!(told(&world), [(30, "No numbers from s0 / b".to_owned()), (50, "Nobody asks any more for s0 / b".to_owned())]);
    assert_eq!(world.rows(&[("source", "s0"), ("thing", "b")]), [row(0, "not_there"), row(50, "off_the_list")]);
}

/// Finding: nobody heard of it as long as the whole source was silent.
#[test]
fn whoever_is_taken_off_the_list_under_a_silent_source_is_off_it_at_once() {
    let mut world = little(vec![Box::new(|now| if now < START + 50 { Ok(vec![("a", Field::Number(1))]) } else { Err(Failure::Limit) })]);
    world.run(50);
    world.settings.shape.sources[0].things = Things::Listed(vec!["a".into()]);
    world.run(60);
    assert_eq!(told(&world), [(30, "No numbers from s0 / b".to_owned()), (50, "Nobody asks any more for s0 / b".to_owned())]);
}

#[test]
fn whoever_is_gone_in_the_settings_is_not_missed() {
    let mut world = learned(Box::new(|now| if now < START + 20 { good(now) } else { Ok(vec![("a", Field::Number(1))]) }));
    world.run(20);
    world.settings.shape.sources[0].things = Things::Learned { gone: vec!["b".into()] };
    world.run(100);
    assert_eq!(told(&world), []);
    assert_eq!(world.rows(&[("source", "s0"), ("thing", "b")]), [row(0, "1"), row(20, "off_the_list")]);
}

#[test]
fn messages_that_had_no_place_are_counted_and_somebody_hears_of_it() {
    let world = little(vec![Box::new(good)]);
    let mut one = world.open(100_000).unwrap();
    looks(&mut one, 2);
    one.desk.pocket().notes.dropped = 3;
    looks(&mut one, 2);
    assert_eq!(world.messages(), [row(20, "dropped")]);
    assert_eq!(world.tell.got.lock().unwrap()[0].text, "3 older messages had no place left and are lost.");
}

/// Finding: somebody deleted the notebook while a system was missing. From then on it was said to be missing since the new start.
#[test]
fn with_a_lost_notebook_a_trouble_is_told_again_with_its_true_beginning() {
    let world = little(vec![Box::new(|now| match now - START {
        ..100 => good(now),
        100..200 => Ok(vec![("a", Field::Number(1))]),
        200..220 => Err(Failure::Limit),
        220..300 => Ok(vec![("a", Field::Number(1))]),
        _ => good(now),
    })]);
    world.run(210);
    std::fs::remove_file(world.folder.path("facts.db.notes")).unwrap();
    world.run(400);
    // Nobody knows whether somebody heard of it. So it is told again after three looks, but only of "b": the source is back by then.
    assert_eq!(world.messages(), [row(130, "numbers_begins"), row(230, "numbers_begins"), row(300, "numbers_over")]);
    let got = world.tell.got.lock().unwrap();
    let since: Vec<_> = got.iter().map(|m| (m.who[0].who.clone(), m.who[0].since.clone())).collect();
    let begin = crate::time::Wall(START + 100).to_string();
    assert_eq!(since, vec![("s0 / b".to_owned(), begin); 3]);
    // So whoever gets both can see that they are the same.
    assert_eq!([got[0].id == got[1].id, got[1].id == got[2].id], [true, false]);
}

/// The program ended after a look was saved, and before the notebook heard of that. The book knows who was missing in it.
#[test]
fn a_trouble_of_which_only_the_book_has_heard_keeps_its_beginning() {
    let paths: Arc<OnceLock<[PathBuf; 2]>> = Arc::default();
    let ways = paths.clone();
    let world = little(vec![Box::new(move |now| {
        if now < START + 100 {
            return good(now);
        }
        if now == START + 100 {
            // The notes as they are while this look goes on.
            let [notes, copy] = ways.get().unwrap();
            std::fs::copy(notes, copy).unwrap();
        }
        Ok(vec![("a", Field::Number(1))])
    })]);
    let [notes, copy] = ["facts.db.notes", "copy"].map(|name| world.folder.path(name));
    paths.set([notes.clone(), copy.clone()]).unwrap();
    let mut one = world.open(100_000).unwrap();
    assert_eq!(looks(&mut one, 11), [None; 11]);
    drop(one);
    std::fs::copy(&copy, &notes).unwrap();
    world.run(200);
    assert_eq!(world.messages(), [row(130, "numbers_begins")]);
    assert_eq!(world.tell.got.lock().unwrap()[0].who[0].since, crate::time::Wall(START + 100).to_string());
    assert_eq!(world.rows(&[]), [row(0, "1")]);
}

/// Somebody sets the clock two hours back, later the computer begins again, and an old copy of the notebook is put back. It has never
/// heard of that clock, and yet its moments are those of the same time line.
#[test]
fn the_moments_of_an_old_notebook_stay_where_they_are() {
    let world = little(vec![Box::new(good)]);
    let (notes, old) = (world.folder.path("facts.db.notes"), world.folder.path("old"));
    world.run(20);
    std::fs::copy(&notes, &old).unwrap();
    world.time.change(|c| c.wall -= 7_200_000);
    world.run(40);
    std::fs::copy(&old, &notes).unwrap();
    world.time.change(|c| (c.wall, c.steady, c.awake, c.boot) = (c.wall + 60_000, 3000, 3000, "later".into()));
    assert_eq!(looks(&mut world.open(100_000).unwrap(), 1), [None]);
    assert_eq!(world.rows(&[]), [row(0, "1"), row(40, "stopped"), row(100, "1")]);
}

/// The book names the source and also the system that was missing before it. Whoever hears of the source needs no word about the system.
#[test]
fn with_a_lost_notebook_nobody_hears_of_a_system_below_a_silent_source() {
    let world = little(vec![Box::new(|now| match now - START {
        ..100 => good(now),
        100..200 => Ok(vec![("a", Field::Number(1))]),
        _ => Err(Failure::SaidNoConnection),
    })]);
    world.run(300);
    std::fs::remove_file(world.folder.path("facts.db.notes")).unwrap();
    world.run(400);
    let who: Vec<Vec<_>> = world.tell.got.lock().unwrap().iter().map(|m| m.who.iter().map(|w| w.who.clone()).collect()).collect();
    assert_eq!(who, [["s0 / b"], ["s0"], ["s0"]]);
}

/// It came for the first time while nothing could be saved, so the book has never heard of it. And yet it is asked for like any other.
#[test]
fn whoever_came_while_nothing_could_be_saved_is_on_the_list() {
    let world = learned(Box::new(|now| {
        let c = match now - START {
            ..100 => None,
            100..200 => Some(Field::NoNumber),
            _ => Some(Field::Number(1)),
        };
        Ok([("a", Field::Number(1))].into_iter().chain(c.map(|c| ("c", c))).collect())
    }));
    let mut one = world.open(100_000).unwrap();
    assert_eq!(looks(&mut one, 10), [None; 10]);
    let other = Db::open(&world.folder.path("facts.db"), How::Write, Duration::ZERO).unwrap();
    let held = other.begin().unwrap();
    assert!(looks(&mut one, 11).iter().all(Option::is_some));
    drop(held);
    assert_eq!(world.messages(), [row(100, "database_begins"), row(130, "numbers_begins"), row(200, "numbers_over")]);
    let last = world.tell.got.lock().unwrap()[2].text.clone();
    assert!(last.starts_with("Numbers again from s0 / c / n"), "{last}");
}

/// Finding: somebody put back an old copy of the notebook. It says that somebody has heard of "b", but that was another time, and it is
/// over. So nobody would have heard that "b" is missing again.
#[test]
fn an_old_notebook_hides_no_new_trouble() {
    let world = little(vec![Box::new(|now| match now - START {
        100..200 | 300.. => Ok(vec![("a", Field::Number(1))]),
        _ => good(now),
    })]);
    let (notes, old) = (world.folder.path("facts.db.notes"), world.folder.path("old"));
    world.run(150);
    std::fs::copy(&notes, &old).unwrap();
    world.run(310);
    std::fs::copy(&old, &notes).unwrap();
    world.run(400);
    assert_eq!(world.messages(), [row(130, "numbers_begins"), row(200, "numbers_over"), row(330, "numbers_begins")]);
    let since = world.tell.got.lock().unwrap()[2].who[0].since.clone();
    assert_eq!(since, crate::time::Wall(START + 300).to_string());
}

/// Somebody can hold or pull away the file of the book just when a new start wants to read where its time line stands. Then the
/// next look has to try it again. Otherwise it would go on with a line of its own.
#[test]
fn a_book_is_a_new_one_until_the_notebook_knows_it() {
    let world = little(vec![Box::new(good)]);
    let mut shelf = desk::Shelf::new(world.folder.path("facts.db"), world.settings.clone());
    let mut is_new = |known: bool| {
        let is_new = shelf.look_again().unwrap().1;
        if known {
            shelf.is_known();
        }
        is_new
    };
    assert_eq!([is_new(false), is_new(true), is_new(false)], [true, true, false]);
    // Another file at its place is another book.
    std::fs::remove_file(world.folder.path("facts.db")).unwrap();
    Book::create(&world.folder.path("facts.db")).unwrap();
    assert_eq!([is_new(true), is_new(true)], [true, false]);
}

/// The looks are all in the book. But when the program ends now, the next start does not know who was told what.
#[test]
fn notes_that_cannot_be_written_are_a_trouble_that_somebody_hears_of() {
    let world = little(vec![Box::new(good)]);
    let (mut one, notes) = (world.open(100_000).unwrap(), world.folder.path("facts.db.notes"));
    let mut all = looks(&mut one, 2);
    one.desk.pocket().hold(&notes, true);
    all.extend(looks(&mut one, 3));
    one.desk.pocket().hold(&notes, false);
    all.extend(looks(&mut one, 2));
    assert_eq!((all, world.rows(&[])), (vec![None; 7], vec![row(0, "1")]));
    assert_eq!(world.messages(), [row(20, "program_begins"), row(50, "program_over")]);
}

/// Foreign code sends the messages, and it can crash. Nothing is lost, and nobody hears of it again and again.
#[test]
fn when_the_way_to_tell_crashes_that_is_told_once_and_over_once() {
    let world = little(vec![Box::new(|now| if (START + 20..START + 60).contains(&now) { Err(Failure::SaidError) } else { good(now) })]);
    let mut one = world.open(100_000).unwrap();
    world.tell.broken.store(true, std::sync::atomic::Ordering::Relaxed);
    assert_eq!(looks(&mut one, 10), [None; 10]);
    assert_eq!(world.messages(), []);
    world.tell.broken.store(false, std::sync::atomic::Ordering::Relaxed);
    assert_eq!(looks(&mut one, 3), [None; 3]);
    assert_eq!(world.messages(), [row(50, "numbers_begins"), row(50, "program_begins"), row(60, "numbers_over"), row(110, "program_over")]);
}

/// The look broke right after its beginning. Nobody was asked, so nobody is back.
#[test]
fn a_look_in_which_nobody_was_asked_ends_no_trouble() {
    let world = little(vec![Box::new(|_| Err(Failure::SaidError))]);
    let mut one = world.open(100_000).unwrap();
    looks(&mut one, 5);
    half_a_look(&mut one, |flow| flow.then(crate::steps::step("how-did-it-end", after::how_did_it_end)).then(crate::steps::step("who-is-missing", after::who_is_missing)));
    assert_eq!(one.desk.now().over, []);
    let open: Vec<_> = one.desk.pocket().notes.open.iter().map(|o| (o.area, o.who.clone(), o.told)).collect();
    assert_eq!(open, [(crate::tell::Area::Numbers, "s0".into(), true), (crate::tell::Area::Program, String::new(), false)]);
}

/// The search for the reason is a flowchart of its own, and it can break. Then what was seen is still in the book, and that nobody
/// knows the reason, too.
#[test]
fn when_the_search_for_the_reason_breaks_the_book_says_so() {
    let world = little(vec![Box::new(|_| Err(Failure::SaidError))]);
    let mut one = world.open(100_000).unwrap();
    half_a_look(&mut one, |flow| {
        flow.parallel_for_each("sources", "sources", "came", 9, footprint_rs::FailurePolicy::BestEffort, |_, _| Ok(chart::one_source(&[])))
            .then(crate::steps::step("compare", news::compare))
            .then(crate::steps::step("save", news::save))
    });
    let said = world.db().one("SELECT why, place, seen FROM said WHERE why IS NOT NULL", &[], |r| [0, 1, 2].map(|n| r.text(n))).unwrap().unwrap();
    assert_eq!(said, ["unknown", "the_call", r#"{"failed":2,"kind":"said_error","tries":2,"waited_ms":580,"why_broke":1}"#]);
}

/// Somebody moves the book away while a source is asked. What this look has found must not go into the file that is away.
#[test]
fn a_book_that_is_taken_away_in_the_middle_of_a_look_gets_nothing_from_it() {
    let paths: Arc<OnceLock<[PathBuf; 2]>> = Arc::default();
    let ways = paths.clone();
    let world = little(vec![Box::new(move |now| {
        if now == START + 20 {
            std::fs::rename(&ways.get().unwrap()[0], &ways.get().unwrap()[1]).unwrap();
        }
        Ok(vec![("a", Field::Number(now)), ("b", Field::Number(1))])
    })]);
    let [here, away] = ["facts.db", "away.db"].map(|name| world.folder.path(name));
    paths.set([here.clone(), away.clone()]).unwrap();
    let mut one = world.open(100_000).unwrap();
    assert_eq!(looks(&mut one, 4), [None, None, Some(Trouble::with_code(Kind::Disk, 14)), Some(Trouble::with_code(Kind::Disk, 14))]);
    std::fs::rename(&away, &here).unwrap();
    assert_eq!(world.db().one("SELECT covered FROM alive", &[], |r| r.number(0) - START).unwrap(), Some(20));
    assert_eq!(looks(&mut one, 1), [None]);
    assert_eq!(world.rows(&[]), [row(0, "1"), row(20, "disk"), row(40, "1")]);
}

/// Somebody puts back a copy of yesterday. The notes know more than this book, and the book is right.
#[test]
fn an_older_copy_of_the_book_says_what_it_has_lost() {
    let world = little(vec![Box::new(good)]);
    let copy = world.folder.path("copy.db");
    world.run(30);
    world.copy_the_book(&copy);
    world.run(60);
    world.put_back(&copy);
    world.run(100);
    assert_eq!(world.rows(&[]), [row(0, "1"), row(30, "lost"), row(60, "1")]);
}

/// Somebody puts back a copy and still holds it when we start. It is free again before the look ends, so this look is saved.
#[test]
fn a_copy_that_is_still_held_when_we_start_costs_no_look() {
    let held: Arc<Mutex<Option<Db>>> = Arc::default();
    let lets_go = held.clone();
    let world = little(vec![Box::new(move |now| {
        drop(lets_go.lock().unwrap().take());
        good(now)
    })]);
    let [here, copy] = ["facts.db", "copy.db"].map(|name| world.folder.path(name));
    world.copy_the_book(&copy);
    world.put_back(&copy);
    let mode = || world.db().one("PRAGMA journal_mode", &[], |row| row.text(0)).unwrap().unwrap();
    let somebody = Db::open(&here, How::Write, Duration::ZERO).unwrap();
    somebody.run("BEGIN IMMEDIATE", &[]).unwrap();
    *held.lock().unwrap() = Some(somebody);
    let mut one = world.open(100_000).unwrap();
    assert_eq!((looks(&mut one, 1), mode()), (vec![None], "delete".into()));
    assert_eq!((looks(&mut one, 1), mode()), (vec![None], "wal".into()), "the next look makes it ready");
    assert_eq!((world.rows(&[]), world.messages()), (vec![row(0, "1")], vec![]));
}

/// The file is there, but nobody may open it. That can get well again without us.
#[test]
fn a_book_that_cannot_be_opened_at_the_start_stops_nothing() {
    use std::os::unix::fs::PermissionsExt;
    let world = little(vec![Box::new(good)]);
    let may = |mode: u32| std::fs::set_permissions(world.folder.path("facts.db"), std::fs::Permissions::from_mode(mode)).unwrap();
    may(0o000);
    let mut one = world.open(100_000).unwrap();
    assert_eq!(looks(&mut one, 3), [Some(Trouble::with_code(Kind::Disk, 14)); 3]);
    may(0o600);
    assert_eq!(looks(&mut one, 2), [None; 2]);
    assert_eq!(world.rows(&[]), [row(0, "disk"), row(30, "1")]);
    assert_eq!(world.messages(), [row(0, "database_begins"), row(30, "database_over")]);
}

/// The page asks since when our last look knows something. A look that broke before it asked anybody knows nothing.
#[test]
fn only_a_look_that_asked_somebody_says_when_our_last_look_was() {
    let world = little(vec![Box::new(good)]);
    let mut one = world.open(100).unwrap();
    let looked = |one: &Collector| one.desk.pocket().notes.looked;
    looks(&mut one, 1);
    let first = looked(&one).unwrap();
    half_a_look(&mut one, |flow| flow.then(crate::steps::step("end", super::after::how_did_it_end)).then(crate::steps::step("who", super::after::who_is_missing)));
    assert_eq!(looked(&one), Some(first));
    looks(&mut one, 1);
    assert_eq!(looked(&one), Some(first + 20));
}

/// Somebody asks while a look is being noted. Finding: the clocks were read first, and the newer note looked like another start of the computer.
#[test]
fn whoever_asks_for_the_health_reads_the_notebook_before_the_clocks() {
    let world = little(vec![Box::new(good)]);
    let mut one = world.open(100).unwrap();
    looks(&mut one, 1);
    let health = Health::of(&world.folder.path("facts.db.notes"), || {
        looks(&mut one, 1);
        world.time.clocks()
    });
    let health = health.unwrap();
    assert!(health.looks && health.last_sign_s_ago >= Some(10), "{health:?}");
}
