//! The notebook can get lost at any moment. Then the book has to say what the notes would have said: who is missing, and since when.
//! Many small invented lives in which much happens at once: sources fall silent, things and numbers go away, and somebody changes
//! the list in the middle of all that. Each look is done twice, once with the notes and once as if they had just been lost.
use super::tests::{FakeTime, START};
use super::*;
use crate::ask::{Answer, Failure, Field, Here, Line, Stamp};
use crate::book::Book;
use crate::reasons::Trouble;
use crate::scratch::{Dice, Scratch};
use crate::shape::{Things, Value};
use crate::tell::{Area, BELOW, Message};
use crate::time::Clocks;
use std::path::Path;
use std::sync::Mutex;

/// It says the same at each try.
struct Says(Result<Answer, Failure>);
impl Source for Says {
    fn ask(&self, _: Duration) -> Result<Answer, Failure> {
        self.0.clone()
    }
}
struct Nobody;
impl Tell for Nobody {
    fn tell(&self, _: &Message) -> bool {
        true
    }
}

const THINGS: [&str; 3] = ["a", "b", "c"];

/// Some of these, and at least the first one.
fn some(dice: &mut Dice, all: &[&str]) -> Vec<String> {
    let some: Vec<_> = all.iter().filter(|_| dice.roll(3) > 0).map(|name| (*name).to_owned()).collect();
    if some.is_empty() { vec![all[0].to_owned()] } else { some }
}
fn settings(dice: &mut Dice) -> Settings {
    let sources: Vec<_> = some(dice, &["s", "t"])
        .into_iter()
        .map(|name| {
            let values = some(dice, &["m", "n"]).into_iter().map(|name| Value { name, what: String::new(), unit: String::new(), decimals: 0 }).collect();
            let things = if dice.roll(2) == 0 { Things::Listed(some(dice, &THINGS)) } else { Things::Learned { gone: some(dice, &THINGS)[1..].to_vec() } };
            shape::Source { name, things, values }
        })
        .collect();
    let asking = Asking { limit: Duration::from_millis(100), tries: 1, pause: 0, age: Age { oldest: 60_000, ahead: 5_000 } };
    Settings {
        pace: 10,
        asking: vec![asking; sources.len()],
        shape: Shape { sources },
        busy: Duration::from_millis(1),
        telling: Duration::ZERO,
        at_once: 1,
        patience: Patience { misses: 3, seconds: 30 },
        clock: 60,
    }
}
fn answer(dice: &mut Dice, source: &shape::Source) -> Result<Answer, Failure> {
    if dice.roll(3) == 0 {
        return Err(dice.pick(&[Failure::Limit, Failure::NoText]));
    }
    let mut lines = vec![];
    for thing in THINGS {
        if dice.roll(3) > 0 {
            let values = source.values.iter().map(|_| dice.pick(&[Field::Number(1), Field::Number(2), Field::NoNumber, Field::NotThere])).collect();
            lines.push(Line { thing: thing.into(), series: None, time: Stamp::None, why: None, values });
        }
    }
    Ok(Answer::of(lines))
}

/// Who is missing, why, since when (on both clocks), and whether somebody further up is missing, too.
type Missing = (String, Area, Trouble, i64, i64, bool);

/// One look of a program that has just been started. The answer: what its notes say afterwards.
fn look(book: &Path, settings: &Settings, clocks: &Clocks, answers: &[Result<Answer, Failure>]) -> Vec<Missing> {
    let ports = Ports {
        sources: answers.iter().map(|answer| Arc::new(Says(answer.clone())) as Arc<dyn Source>).collect(),
        calls: Arc::new(Here),
        time: Arc::new(FakeTime(Mutex::new(clocks.clone()))),
        tell: Arc::new(Nobody),
        stop: Arc::new(|| false),
        rows: None,
        transforms: vec![],
        observers: vec![],
        record: None,
    };
    let mut one = Collector::open(settings.clone(), ports, book).unwrap();
    let moment = one.wait().unwrap();
    assert_eq!(one.look(moment).refused, None);
    let mut all: Vec<_> = one.desk.pocket().notes.open.iter().map(|o| (o.who.replace(BELOW, "/"), o.area, o.trouble, o.since - START, o.wall - START, o.hidden)).collect();
    all.sort_by(|a, b| a.0.cmp(&b.0));
    all
}

/// One line for each look, to read when something is wrong.
fn told(settings: &Settings, answers: &[Result<Answer, Failure>]) -> String {
    let one = |(source, answer): (&shape::Source, &Result<Answer, Failure>)| {
        let values: Vec<_> = source.values.iter().map(|v| v.name.as_str()).collect();
        let came = answer.as_ref().map(|a| a.lines.iter().map(|l| format!("{}={:?}", l.thing, l.values)).collect::<Vec<_>>());
        format!("{} {:?} {values:?}: {came:?}", source.name, source.things)
    };
    settings.shape.sources.iter().zip(answers).map(one).collect::<Vec<_>>().join("\n      ")
}

#[test]
fn a_lost_notebook_changes_nothing_about_who_is_missing_and_since_when() {
    let lives = std::env::var("LIVES").map_or(12, |n| n.parse().unwrap());
    let folder = Scratch::new("lost-notebook");
    for life in 1..=lives {
        let mut dice = Dice::new(life);
        let (book, copy) = (folder.path(&format!("{life}.db")), folder.path(&format!("{life}-copy.db")));
        Book::create(&book).unwrap();
        let mut clocks = Clocks { wall: START * 1000, steady: 5_000_000, awake: 4_000_000, boot: "one".into() };
        let (mut now, mut story) = (settings(&mut dice), vec![]);
        for look_ in 0..30 {
            if dice.roll(3) == 0 {
                now = settings(&mut dice);
            }
            let answers: Vec<_> = now.shape.sources.iter().map(|source| answer(&mut dice, source)).collect();
            story.push(format!("{:4}  {}", look_ * 10, told(&now, &answers)));
            // The program is not running at this moment, so the book is only this one file.
            std::fs::copy(&book, &copy).unwrap();
            let with = look(&book, &now, &clocks, &answers);
            let without = look(&copy, &now, &clocks, &answers);
            std::fs::remove_file(folder.path(&format!("{life}-copy.db.notes"))).unwrap();
            assert!(with == without, "life {life}\n{}\nwith the notes:    {with:?}\nwithout the notes: {without:?}", story[story.len().saturating_sub(12)..].join("\n"));
            (clocks.wall, clocks.steady, clocks.awake) = (clocks.wall + 10_000, clocks.steady + 10_000, clocks.awake + 10_000);
        }
    }
}
