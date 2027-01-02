//! Asking a source, and what can come of it. A source says either lines with numbers or one of a
//! few words why not. There is no place for any other text, so a password in an error can never get
//! into our facts.
mod call;
mod expected;
mod number;
mod recorder;
mod rest;
mod sort;
pub use call::{Calls, GRACE, Here, InTime};
pub use expected::Expected;
pub use number::number;
pub use recorder::{Heard, Recorder, WAITED};
pub use rest::{Rest, rest};
pub use sort::{Age, sort};
pub(crate) use sort::{Clock, value};

use crate::reasons::{Detail, Fact, Facts, Gap, Kind, Trouble};
use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;

/// A place where numbers come from: a script, a database, a web service.
pub trait Source: Send + Sync {
    /// Ask once. After `limit` nobody waits for the answer any more.
    fn ask(&self, limit: Duration) -> Result<Answer, Failure>;
}

#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Answer {
    pub lines: Vec<Line>,
    /// Something more came, and we lack it ourselves. Then nobody else is to blame for what is not in the lines.
    pub missed: Option<Kind>,
    /// What has come in rounds says only at the end of a round what was not in it.
    pub whole: Whole,
    /// The names in the lines that somebody sent just now, in their order. They are there, also when nobody can use the times of these
    /// lines. What a database finds is different: there can be somebody in it who is long gone.
    pub sent: Vec<Arc<str>>,
}
impl Answer {
    pub fn of(lines: Vec<Line>) -> Self {
        Self { lines, ..Self::default() }
    }
}
/// Do we have all that came? Nobody can say of a number that it was never there when it could have been in what we lack, or when it can
/// still come. Empty: the answer is all there is.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Whole {
    /// For each name in the lines when its last round began that is over. Nothing: none is over so far.
    pub since: BTreeMap<Arc<str>, Option<i64>>,
    /// Why we lack something, and when the newest of it came.
    pub lacks: Vec<(i64, Kind)>,
}
impl Whole {
    /// Why can nobody say so far what was never there? Nothing: everybody can. `counts_from`: a number from before that is too old. So
    /// what we lack counts for as long as a number of then, and for as long as it can belong to the round that speaks for this one.
    pub fn why_not(&self, name: &str, counts_from: i64) -> Option<Kind> {
        let begun = self.since.get(name).copied();
        let from = begun.flatten().map_or(counts_from, |begun| begun.min(counts_from));
        let lacks = self.lacks.iter().find(|(came, _)| *came >= from).map(|(_, kind)| *kind);
        lacks.or((begun == Some(None)).then_some(Kind::NothingYet))
    }
    /// The same for lines that have got other names. Nobody knows who was who, so the most careful answer counts for all of them.
    pub fn with_names<'a>(self, names: impl Iterator<Item = &'a Arc<str>>) -> Self {
        let Some(since) = self.since.into_values().min() else { return Self { since: BTreeMap::new(), lacks: self.lacks } };
        Self { since: names.map(|name| (name.clone(), since)).collect(), lacks: self.lacks }
    }
}
/// One line about one thing.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Line {
    pub thing: Arc<str>,
    /// What else it says about itself. Two lines about one thing that differ here tell of two
    /// different series, and we cannot know which of them is meant.
    pub series: Option<Box<str>>,
    pub time: Stamp,
    /// It says itself why it has no number.
    pub why: Option<Kind>,
    /// One place for each value of the settings.
    pub values: Vec<Field>,
}
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Stamp {
    /// It carries no time, so it counts from the moment it came.
    None,
    Unreadable,
    /// Thousandths of a second since 1970.
    At(i64),
}
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Field {
    NotThere,
    NoNumber,
    Number(i64),
    /// A transform of ours should have given one and did not. No source says this.
    NotMade,
    /// It was packed, so nobody can see it.
    Packed,
    /// Our own adapter broke at it.
    NotRead,
}

/// Why there was no answer. Whoever notices it says which of these it was.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Failure {
    /// Our own time limit ended it.
    Limit,
    /// An earlier call has not come back yet. So there was no new one.
    StillHanging,
    SaidNoAnswer,
    SaidNoConnection,
    SaidRefused,
    /// Too much to do. Sometimes it says after how many seconds to come back.
    SaidBusy { after: Option<i64> },
    SaidError,
    /// It ended with this number and did not say why.
    Failed { code: Option<i64> },
    TooLong { most: i64 },
    NoText,
    /// What came through the door was packed.
    Packed,
    /// It comes by itself, and it has not come so far.
    NothingYet,
    /// It has not come so far, and it should have come long ago.
    NeverCame,
    /// Whoever sends it waits for the database, and so nothing new comes.
    NoAnswerYet,
    /// It would come by itself, but our door was closed.
    DoorClosed,
    /// It may have come, but we could not write it down: the error number of the system.
    NotNoted { code: Option<i64> },
    /// More came at once than we keep of it.
    NotKept,
    /// It could not even be started: the error number of the system.
    NotStarted { code: i64 },
}
impl Failure {
    /// The same for a word that a script says about one thing, or about all of its answer.
    pub fn from_kind(kind: Kind) -> Option<Self> {
        Some(match kind {
            Kind::SaidNoAnswer => Self::SaidNoAnswer,
            Kind::SaidNoConnection => Self::SaidNoConnection,
            Kind::SaidRefused => Self::SaidRefused,
            Kind::SaidBusy => Self::SaidBusy { after: None },
            Kind::SaidError => Self::SaidError,
            _ => return None,
        })
    }
    pub fn kind(self) -> Kind {
        match self {
            Self::Limit => Kind::Limit,
            Self::StillHanging => Kind::StillHanging,
            Self::SaidNoAnswer => Kind::SaidNoAnswer,
            Self::SaidNoConnection => Kind::SaidNoConnection,
            Self::SaidRefused => Kind::SaidRefused,
            Self::SaidBusy { .. } => Kind::SaidBusy,
            Self::SaidError => Kind::SaidError,
            Self::Failed { .. } => Kind::ScriptFailed,
            Self::TooLong { .. } => Kind::TooLong,
            Self::NoText => Kind::NoText,
            Self::Packed => Kind::Packed,
            Self::NothingYet => Kind::NothingYet,
            Self::NeverCame => Kind::NeverCame,
            Self::NoAnswerYet => Kind::NoAnswerYet,
            Self::DoorClosed => Kind::DoorClosed,
            Self::NotNoted { .. } => Kind::NotNoted,
            Self::NotKept => Kind::NotKept,
            Self::NotStarted { .. } => Kind::NotStarted,
        }
    }
    /// Can a second try help right away? Not when it said no, and not when it has too much to do already.
    pub fn may_go_away(self) -> bool {
        matches!(self, Self::Limit | Self::SaidNoAnswer | Self::SaidNoConnection | Self::SaidError | Self::Failed { .. })
    }
    /// The gap that comes of it. `facts`: what was counted during the call.
    pub fn gap(self, facts: Facts) -> Gap {
        let (code, facts) = match self {
            Self::Failed { code } => (code, facts),
            Self::NotStarted { code } => (Some(code), facts),
            Self::NotNoted { code } => (code, facts),
            Self::SaidBusy { after: Some(after) } => (None, facts.with(Fact::ComeBackAfterS, after)),
            Self::TooLong { most } => (None, facts.with(Fact::MostBytes, most)),
            _ => (None, facts),
        };
        Gap::new(Trouble { kind: self.kind(), detail: code.map(Detail::Code) }, facts)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// All that a source told about its failure, apart from its own words, is evidence.
    /// What we lack counts for as long as a number of then, and for as long as it can belong to the round that speaks for somebody.
    #[test]
    fn nobody_says_never_before_all_of_a_round_is_there() {
        let (a, b): (Arc<str>, Arc<str>) = ("a".into(), "b".into());
        let of = |since: [Option<i64>; 2], lacks: &[(i64, Kind)]| Whole { since: [(a.clone(), since[0]), (b.clone(), since[1])].into(), lacks: lacks.to_vec() };
        let says = |whole: &Whole| ["a", "b", "new"].map(|name| whole.why_not(name, 50));
        let (packed, lost, yet) = (Some(Kind::Packed), Some(Kind::NotKept), Some(Kind::NothingYet));
        assert_eq!(says(&Whole::default()), [None; 3]);
        assert_eq!(says(&of([Some(90), None], &[])), [None, yet, None]);
        assert_eq!(says(&of([Some(90), Some(20)], &[(50, Kind::Packed)])), [packed; 3]);
        assert_eq!(says(&of([Some(90), Some(20)], &[(49, Kind::Packed)])), [None, packed, None]);
        assert_eq!(says(&of([Some(90), Some(20)], &[(19, Kind::Packed), (60, Kind::NotKept)])), [lost; 3]);
        // Under other names the most careful one of them speaks for all.
        let renamed = |since: [Option<i64>; 2], lacks: &[(i64, Kind)]| of(since, lacks).with_names([&b].into_iter()).why_not("b", 50);
        assert_eq!(renamed([Some(20), Some(90)], &[(30, Kind::Packed)]), packed);
        assert_eq!(renamed([None, Some(90)], &[]), yet);
        assert_eq!(Whole { lacks: vec![(60, Kind::Packed)], ..Whole::default() }.with_names([&b].into_iter()).why_not("b", 50), packed);
    }
    #[test]
    fn what_was_told_with_a_failure_is_kept() {
        let seen = |failure: Failure| {
            let gap = failure.gap(Facts::default().with(Fact::Tries, 1));
            serde_json::to_string(&gap.trouble.seen(&gap.facts)).unwrap()
        };
        assert_eq!(seen(Failure::SaidBusy { after: Some(90) }), r#"{"come_back_after_s":90,"tries":1}"#);
        assert_eq!(seen(Failure::SaidBusy { after: None }), r#"{"tries":1}"#);
        assert_eq!(seen(Failure::Failed { code: Some(3) }), r#"{"code":3,"tries":1}"#);
        assert_eq!(seen(Failure::Failed { code: None }), r#"{"tries":1}"#);
        assert_eq!(seen(Failure::NotStarted { code: 2 }), r#"{"code":2,"tries":1}"#);
        assert_eq!(seen(Failure::TooLong { most: 100 }), r#"{"most_bytes":100,"tries":1}"#);
    }
}
