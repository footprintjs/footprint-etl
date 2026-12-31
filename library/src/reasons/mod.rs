//! Why there is no number. A short fixed list of reasons, what was seen, and the subflow that
//! gets from the one to the other.
//!
//! Only numbers and words of our own are in here. A text from outside has no way in: there is
//! no field for one.
mod chart;
mod rules;
mod words;
pub use chart::{answer, question, why};
pub(crate) use words::list;
pub use rules::{rules, why_of};
pub use words::{Fact, Kind, Place, Step, Why};

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

/// What was noticed. Two troubles are the same as long as these two are.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize)]
pub struct Trouble {
    pub kind: Kind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<Detail>,
}
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Detail {
    /// It broke in one of our own steps.
    Step(Step),
    /// The database's own error code, or the number a script ended with.
    Code(i64),
}
impl Trouble {
    pub fn with_code(kind: Kind, code: impl Into<i64>) -> Self {
        Self { kind, detail: Some(Detail::Code(code.into())) }
    }
    pub fn in_step(step: Step) -> Self {
        Self { kind: Kind::Step, detail: Some(Detail::Step(step)) }
    }
    /// All that was seen: the detail, and these facts.
    pub fn seen(&self, facts: &Facts) -> Map<String, Value> {
        let detail = self.detail.map(|d| match d {
            Detail::Step(step) => ("step".into(), step.word().into()),
            Detail::Code(number) => ("code".into(), number.into()),
        });
        facts.to_map().into_iter().chain(detail).collect()
    }
    /// The same trouble out of its evidence.
    pub fn from_seen(seen: &Value) -> Option<Self> {
        let detail = match (seen.get("step"), seen.get("code")) {
            // An older version may have had a step that is gone now.
            (Some(step), _) => Some(Detail::Step(Step::from_word(step.as_str()?).unwrap_or(Step::Somewhere))),
            (None, Some(code)) => Some(Detail::Code(code.as_i64()?)),
            _ => None,
        };
        Some(Self { kind: Kind::from_word(seen.get("kind")?.as_str()?)?, detail })
    }
}
impl From<Kind> for Trouble {
    fn from(kind: Kind) -> Self {
        Self { kind, detail: None }
    }
}

/// Numbers that were seen at the first look of a gap.
#[derive(Clone, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub struct Facts(Vec<(Fact, i64)>);
impl Facts {
    pub fn with(mut self, fact: Fact, number: i64) -> Self {
        self.0.push((fact, number));
        self
    }
    pub fn to_map(&self) -> Map<String, Value> {
        self.0.iter().map(|(fact, number)| (fact.word().into(), (*number).into())).collect()
    }
    pub fn iter(&self) -> impl Iterator<Item = (&'static str, i64)> {
        self.0.iter().map(|(fact, number)| (fact.word(), *number))
    }
}

/// No number, but what was seen instead.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct Gap {
    pub trouble: Trouble,
    pub facts: Facts,
}
impl Gap {
    pub fn new(trouble: impl Into<Trouble>, facts: Facts) -> Self {
        Self { trouble: trouble.into(), facts }
    }
}
impl From<Kind> for Gap {
    fn from(kind: Kind) -> Self {
        Self::new(kind, Facts::default())
    }
}
impl From<Trouble> for Gap {
    fn from(trouble: Trouble) -> Self {
        Self::new(trouble, Facts::default())
    }
}

/// The reason with its evidence, ready to be saved.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Reason {
    pub why: Why,
    pub place: Place,
    /// What was seen, always with the kind of trouble in it.
    pub seen: Map<String, Value>,
}
