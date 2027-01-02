//! Who has to come from a source, and with which numbers?
//!
//! Where that is learned, both are learned: whoever came once is expected, and so is a number that somebody had once. A disk without a
//! temperature does not get one because another disk has it.
use crate::facts::{State, Thing};
use crate::reasons::{Gap, Kind};
use std::collections::BTreeSet;
use std::sync::Arc;

#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Expected {
    /// In their order.
    pub names: Arc<[Arc<str>]>,
    /// The places of a name and of a value: this one has never had that number.
    never: Arc<BTreeSet<(usize, usize)>>,
    /// Is it known who never came? Then this says for each value whether anybody has ever had it. Without it nobody claims that somebody
    /// who is not among the names never had a number.
    anybody: Option<Arc<[bool]>>,
    /// Somebody who is on no list any more, and the place of a value: this one had that number, so when it comes again, it can miss it.
    before: Arc<BTreeSet<(Arc<str>, usize)>>,
}
/// All of these, and with all of their numbers.
impl From<Vec<Arc<str>>> for Expected {
    fn from(names: Vec<Arc<str>>) -> Self {
        Self { names: names.into(), ..Self::default() }
    }
}
#[cfg(test)]
impl From<&[&str]> for Expected {
    fn from(names: &[&str]) -> Self {
        names.iter().map(|name| Arc::from(*name)).collect::<Vec<_>>().into()
    }
}
impl Expected {
    pub fn learned(names: Vec<Arc<str>>, never: BTreeSet<(usize, usize)>, anybody: Vec<bool>, before: BTreeSet<(Arc<str>, usize)>) -> Self {
        Self { names: names.into(), never: never.into(), anybody: Some(anybody.into()), before: before.into() }
    }
    /// The same, and these, too. Of the new ones it is known only what `never` says: the name, and the place of the value.
    pub fn and(&self, more: impl IntoIterator<Item = Arc<str>>, is_gone: impl Fn(&str) -> bool, never: &BTreeSet<(Arc<str>, usize)>) -> Self {
        let before = self.never.iter().map(|(at, n)| (self.names[*at].clone(), *n));
        let is_new = |name: &Arc<str>| self.names.binary_search(name).is_err();
        let never: BTreeSet<_> = before.chain(never.iter().filter(|(name, _)| is_new(name)).cloned()).collect();
        let names: BTreeSet<_> = self.names.iter().cloned().chain(more).filter(|name| !is_gone(name)).collect();
        let names: Arc<[Arc<str>]> = names.into_iter().collect();
        let never = never.iter().filter_map(|(name, n)| Some((names.binary_search(name).ok()?, *n))).collect();
        Self { names, never: Arc::new(never), anybody: self.anybody.clone(), before: self.before.clone() }
    }
    pub fn place(&self, name: &str) -> Option<usize> {
        self.names.binary_search_by(|one| (**one).cmp(name)).ok()
    }

    /// `things`: first those of the names, in their order, and then whoever is new. A number that one of them never had is not missing.
    /// But when nobody has ever had it, something is wrong with the settings or with the source, and that stays a trouble.
    pub(super) fn never_had(&self, things: &mut [Thing]) {
        let is_there = |things: &[Thing], n: usize| things.iter().any(|thing| matches!(thing.values.get(n), Some(State::Number(_))));
        let count = things.iter().map(|thing| thing.values.len()).max().unwrap_or(0);
        for n in 0..count {
            let is_somebody = self.anybody.as_ref().is_none_or(|all| all.get(n) == Some(&true) || is_there(things, n));
            for (at, thing) in things.iter_mut().enumerate().filter(|_| is_somebody) {
                let never = if at < self.names.len() { self.never.contains(&(at, n)) } else { self.anybody.is_some() && !self.before.contains(&(thing.name.clone(), n)) };
                if let Some(State::Gap(gap)) = thing.values.get_mut(n).filter(|_| never)
                    && gap.trouble.kind == Kind::NoValue
                {
                    *gap = Gap::from(Kind::NeverHad);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(all: &[&str]) -> Vec<Arc<str>> {
        all.iter().map(|name| (*name).into()).collect()
    }
    /// For each thing its two values: `1` is a number, `-` is one that nobody saw, and `.` is one that it never had.
    fn says(expected: &Expected, all: &[(&str, [Option<Kind>; 2])]) -> Vec<String> {
        let state = |kind: &Option<Kind>| kind.map_or(State::Number(1), |kind| State::Gap(kind.into()));
        let mut things: Vec<_> = all.iter().map(|(name, values)| Thing { name: (*name).into(), state: State::Number(1), values: values.iter().map(state).collect() }).collect();
        expected.never_had(&mut things);
        let sign = |state: &State| match state {
            State::Number(_) => '1',
            State::Gap(gap) if gap.trouble.kind == Kind::NeverHad => '.',
            State::Gap(_) => '-',
        };
        things.iter().map(|thing| format!("{}{}", thing.name, thing.values.iter().map(sign).collect::<String>())).collect()
    }
    const NO: Option<Kind> = Some(Kind::NoValue);

    #[test]
    fn whoever_never_had_a_number_does_not_miss_it() {
        let known = Expected::learned(names(&["a", "b"]), [(1, 1)].into(), vec![true, true], [("old".into(), 1)].into());
        assert_eq!(says(&known, &[("a", [None, NO]), ("b", [None, NO]), ("new", [None, NO]), ("old", [NO, NO])]), ["a1-", "b1.", "new1.", "old.-"]);
        assert_eq!(says(&known, &[("a", [NO, NO]), ("b", [NO, None])]), ["a--", "b-1"]);
        // Something came, and it could not be used. That is no sign that it never has it.
        assert_eq!(says(&known, &[("a", [None, None]), ("b", [None, Some(Kind::Old)])]), ["a11", "b1-"]);
        // At the first look nobody is known, so the others at this look decide.
        let first = Expected::learned(vec![], [].into(), vec![false, false], [].into());
        assert_eq!(says(&first, &[("a", [None, None]), ("b", [None, NO])]), ["a11", "b1."]);
    }
    #[test]
    fn what_nobody_ever_had_stays_a_trouble() {
        let known = Expected::learned(names(&["a", "b"]), [(0, 1), (1, 1)].into(), vec![true, false], [].into());
        assert_eq!(says(&known, &[("a", [None, NO]), ("b", [None, NO]), ("new", [None, NO])]), ["a1-", "b1-", "new1-"]);
        assert_eq!(says(&known, &[("a", [None, NO]), ("b", [None, None]), ("new", [None, NO])]), ["a1.", "b11", "new1."]);
    }
    #[test]
    fn nobody_claims_never_without_knowing_it() {
        // A list of the settings: whoever wrote it wants all of it.
        assert_eq!(says(&names(&["a", "b"]).into(), &[("a", [None, None]), ("b", [None, NO])]), ["a11", "b1-"]);
        // The book is away, and only the notebook knows something.
        let noted = Expected::default().and(names(&["b", "a", "x"]), |name| name == "x", &[("b".into(), 1)].into());
        assert_eq!(*noted.names, *names(&["a", "b"]));
        assert_eq!(says(&noted, &[("a", [None, NO]), ("b", [None, NO]), ("new", [None, NO])]), ["a1-", "b1.", "new1-"]);
        // What the book said before counts more than an older note.
        let known = Expected::learned(names(&["b", "d"]), [(1, 0)].into(), vec![true, true], [].into());
        let more = known.and(names(&["a", "b"]), |_| false, &[("b".into(), 1), ("a".into(), 1)].into());
        assert_eq!(*more.names, *names(&["a", "b", "d"]));
        assert_eq!(says(&more, &[("a", [NO, NO]), ("b", [NO, NO]), ("d", [NO, NO]), ("new", [NO, NO])]), ["a-.", "b--", "d.-", "new.."]);
    }
}
