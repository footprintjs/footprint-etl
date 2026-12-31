//! What a look found. Everything ends in one of two ways: a number, or a gap that says what was
//! seen instead.
use crate::reasons::{Gap, Kind};
use std::sync::Arc;

#[derive(Clone, PartialEq, Eq, Debug)]
pub enum State {
    Number(i64),
    Gap(Gap),
}
impl From<Kind> for State {
    fn from(kind: Kind) -> Self {
        Self::Gap(kind.into())
    }
}

/// What one source said at one look. Its number is how many different things came.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Reading {
    pub state: State,
    /// Everything that is on its list, or was there before, or came now. Each only once.
    pub things: Vec<Thing>,
    /// Only where things come and go.
    pub crowd: Option<Crowd>,
    /// How many lines were not used: nobody asked for their thing, or their name or their time was no good.
    pub not_used: i64,
}
impl From<Gap> for Reading {
    fn from(gap: Gap) -> Self {
        Self { state: State::Gap(gap), things: vec![], crowd: None, not_used: 0 }
    }
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Thing {
    pub name: Arc<str>,
    /// The number 1 says: it is there.
    pub state: State,
    /// In the order of the settings. Empty when the thing itself is a gap.
    pub values: Vec<State>,
}

/// Things that come and go. "Not there" is a fact here and no gap, but only when we know how
/// many were left out.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Crowd {
    /// All that were there. In the order of their names, each only once.
    pub members: Vec<Member>,
}
impl Crowd {
    pub fn left_out(&self) -> i64 {
        self.members.iter().filter(|m| !m.kept).count() as i64
    }
    pub fn kept(&self) -> impl Iterator<Item = &Member> {
        self.members.iter().filter(|m| m.kept)
    }
}
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Member {
    pub name: Arc<str>,
    /// In the order of the settings: a number, or what was wrong with it.
    pub values: Vec<Result<i64, Kind>>,
    /// It gets a row of its own. The others are only counted and added up.
    pub kept: bool,
}
