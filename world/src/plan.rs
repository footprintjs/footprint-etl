//! What a plan can say. The judge writes it, so everything in here is only data.
use crate::changes::Changes;
use footprint_etl::ask::{Age, Failure};
use footprint_etl::look::{Asking, Settings};
use footprint_etl::shape::{Keep, Shape, Source, Things, Value};
use footprint_etl::tell::Patience;
use footprint_etl::time::Clocks;
use footprint_etl::transform::Transforms;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::time::Duration;

#[derive(Deserialize)]
pub struct Plan {
    /// The program begins with the first ones. A new start can come with others.
    pub settings: Vec<Setting>,
    pub start: Clocks,
    pub events: Vec<Event>,
    /// For each source: from which moment on it says what.
    pub answers: HashMap<String, Vec<(i64, Says)>>,
    pub questions: Vec<Asked>,
}
#[derive(Deserialize)]
pub struct Setting {
    pub pace: i64,
    pub at_once: usize,
    pub misses: i64,
    pub seconds: i64,
    pub clock: i64,
    /// So long it takes until a message is out, in thousandths of a second.
    pub telling: u64,
    pub sources: Vec<OneSource>,
}
#[derive(Deserialize)]
pub struct OneSource {
    pub name: String,
    pub listed: Option<Vec<String>>,
    pub gone: Option<Vec<String>>,
    pub keep: Option<KeepPlan>,
    pub values: Vec<OneValue>,
    pub changes: Option<Changes>,
    pub limit: u64,
    pub tries: usize,
    pub pause: i64,
    pub oldest: i64,
    pub ahead: i64,
}
#[derive(Deserialize, Clone)]
pub struct KeepPlan {
    pub most: Option<usize>,
    pub by: Vec<Vec<usize>>,
    pub add_up: Vec<usize>,
}
#[derive(Deserialize)]
pub struct OneValue {
    pub name: String,
    pub what: String,
    pub unit: String,
    pub decimals: u32,
}
impl Setting {
    pub fn settings(&self) -> Settings {
        Settings {
            pace: self.pace,
            shape: Shape { sources: self.sources.iter().map(OneSource::shape).collect() },
            asking: self.sources.iter().map(|s| Asking { limit: Duration::from_millis(s.limit), tries: s.tries, pause: s.pause, age: Age { oldest: s.oldest, ahead: s.ahead } }).collect(),
            busy: Duration::from_millis(1),
            telling: Duration::from_millis(self.telling),
            at_once: self.at_once,
            patience: Patience { misses: self.misses, seconds: self.seconds },
            clock: self.clock,
        }
    }
}
impl OneSource {
    /// So many values each of its lines has.
    pub fn places(&self) -> usize {
        self.values.len() + self.changes.as_ref().map_or(0, |c| c.extra.len())
    }
    pub fn transforms(&self) -> Transforms {
        self.changes.as_ref().map_or_else(Transforms::default, |changes| changes.transforms(&self.values))
    }
    pub fn shape(&self) -> Source {
        let things = match (&self.listed, &self.keep) {
            (Some(names), _) => Things::Listed(names.clone()),
            (None, Some(keep)) => Things::ComeAndGo(Keep { most: keep.most, by: keep.by.clone(), add_up: keep.add_up.clone() }),
            (None, None) => Things::Learned { gone: self.gone.clone().unwrap_or_default() },
        };
        let values = self.values.iter().map(|v| Value { name: v.name.clone(), what: v.what.clone(), unit: v.unit.clone(), decimals: v.decimals }).collect();
        Source { name: self.name.clone(), things, values }
    }
}

/// `t` counts thousandths of a second from the beginning of the world. Nobody can set it.
#[derive(Deserialize, Clone)]
pub struct Event {
    pub t: i64,
    #[serde(flatten)]
    pub what: What,
}
#[derive(Deserialize, Clone)]
#[serde(tag = "do", rename_all = "snake_case")]
pub enum What {
    /// Somebody sets the clock on the wall.
    Wall { by: i64 },
    /// The computer sleeps.
    Nap { ms: i64 },
    /// Another program holds a file, or lets it go.
    Hold { file: File },
    Release { file: File },
    /// A file is moved away, or put back.
    Away { file: File },
    Back { file: File },
    /// Messages do not go out, or go out again.
    Deaf,
    Hears,
    /// Somebody makes a copy of the facts.
    Copy,
    /// Somebody deletes the little notebook, or puts its old copy there, whether the program runs or not.
    Notes { now: Notebook },
    /// Somebody deletes everything that is older than this, in seconds before the end of what is told.
    Forget { keep: i64 },
    /// Somebody stops the program and starts it again.
    Stop { again: Again },
    /// From now on it dies as soon as it gets to this edge of this step.
    Kill { step: String, edge: Edge, skip: i64, again: Again },
    /// The world ends.
    End,
}
#[derive(Deserialize, Serialize, Clone, Copy, PartialEq, Eq, Hash)]
#[serde(rename_all = "snake_case")]
pub enum File {
    Facts,
    Rows,
}
#[derive(Deserialize, Serialize, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Edge {
    Start,
    End,
}
/// How it goes on after an end.
#[derive(Deserialize, Serialize, Clone)]
pub struct Again {
    /// So long nobody looks.
    pub pause: i64,
    /// The computer was started again: its new name, and what its steady clock shows then.
    pub boot: Option<(String, i64)>,
    pub settings: usize,
    /// The copy of the facts is put into their place.
    pub restore: bool,
    /// What somebody does with the little notebook.
    pub notes: Notebook,
}
#[derive(Deserialize, Serialize, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Notebook {
    /// Nothing. It is still there.
    There,
    /// It is deleted.
    Lost,
    /// The one from the time of the copy is put into its place.
    Old,
}
#[derive(Deserialize, Serialize, Clone)]
pub struct Kill {
    pub step: String,
    pub edge: Edge,
    pub skip: i64,
    pub again: Again,
}

/// One answer, and how long it takes.
#[derive(Deserialize)]
pub struct Says {
    pub took: i64,
    #[serde(default)]
    pub fail: Option<String>,
    #[serde(default)]
    pub number: Option<i64>,
    #[serde(default)]
    pub lines: Vec<OneLine>,
}
#[derive(Deserialize)]
pub struct OneLine {
    pub n: String,
    #[serde(default)]
    pub s: Option<String>,
    /// Nothing: it carries no time. A number: so far from the clock on the wall. A text: nobody can read it.
    #[serde(default)]
    pub t: Option<serde_json::Value>,
    #[serde(default)]
    pub w: Option<String>,
    pub v: Vec<serde_json::Value>,
}
impl Says {
    /// Nothing: our own code breaks.
    pub fn failure(&self, word: &str) -> Option<Failure> {
        Some(match word {
            "limit" => Failure::Limit,
            "still_hanging" => Failure::StillHanging,
            "said_no_answer" => Failure::SaidNoAnswer,
            "said_no_connection" => Failure::SaidNoConnection,
            "said_refused" => Failure::SaidRefused,
            "said_busy" => Failure::SaidBusy { after: self.number },
            "said_error" => Failure::SaidError,
            "script_failed" => Failure::Failed { code: self.number },
            "too_long" => Failure::TooLong { most: self.number.unwrap_or(0) },
            "no_text" => Failure::NoText,
            "not_started" => Failure::NotStarted { code: self.number.unwrap_or(0) },
            "it_breaks" => return None,
            other => panic!("the plan says {other:?}, and there is no such failure"),
        })
    }
}

/// Each question is asked at a time of its own: what the clocks show then.
#[derive(Deserialize)]
pub struct Asked {
    pub now: Clocks,
    #[serde(flatten)]
    pub question: Question,
}
#[derive(Deserialize)]
#[serde(tag = "ask", rename_all = "snake_case")]
pub enum Question {
    Card { source: String, thing: Option<String>, value: Option<String>, from: i64, to: i64 },
    Then { source: String, thing: Option<String>, value: Option<String>, at: i64 },
    Name { source: String, name: String, value: Option<String>, at: i64 },
    Near { source: String, changed: String, seconds: i64, least: i64, value: Option<String>, at: i64 },
}
