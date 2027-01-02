//! Who has to come from a source, and with which numbers?
//!
//! Where that is learned, both are learned: whoever came once is expected, and so is a number that somebody had once. A disk without a
//! temperature does not get one because another disk has it.
use crate::facts::{State, Thing};
use crate::reasons::Kind;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Expected {
    /// In their order.
    pub names: Arc<[Arc<str>]>,
    /// The places of a name and of a value: this one has never had that number. And what was said about it last, if anything: once a whole
    /// answer has shown it, it is [`Kind::NeverHad`], and it stays that.
    never: Arc<BTreeMap<(usize, usize), Option<Kind>>>,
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
    pub fn learned(names: Vec<Arc<str>>, never: BTreeMap<(usize, usize), Option<Kind>>, anybody: Vec<bool>, before: BTreeSet<(Arc<str>, usize)>) -> Self {
        Self { names: names.into(), never: never.into(), anybody: Some(anybody.into()), before: before.into() }
    }
    /// The same, and these, too. Of the new ones it is known only what `never` says: the name, and the place of the value. Somebody has
    /// said so after a whole answer.
    pub fn and(&self, more: impl IntoIterator<Item = Arc<str>>, is_gone: impl Fn(&str) -> bool, never: &BTreeSet<(Arc<str>, usize)>) -> Self {
        let before = self.never.iter().map(|((at, n), said)| ((self.names[*at].clone(), *n), *said));
        let is_new = |name: &Arc<str>| self.names.binary_search(name).is_err();
        let never: BTreeMap<_, _> = before.chain(never.iter().filter(|(name, _)| is_new(name)).map(|one| (one.clone(), Some(Kind::NeverHad)))).collect();
        let names: BTreeSet<_> = self.names.iter().cloned().chain(more).filter(|name| !is_gone(name)).collect();
        let names: Arc<[Arc<str>]> = names.into_iter().collect();
        let never = never.iter().filter_map(|((name, n), said)| Some(((names.binary_search(name).ok()?, *n), *said))).collect();
        Self { names, never: Arc::new(never), anybody: self.anybody.clone(), before: self.before.clone() }
    }
    pub fn place(&self, name: &str) -> Option<usize> {
        self.names.binary_search_by(|one| (**one).cmp(name)).ok()
    }

    /// `things`: first those of the names, in their order, and then whoever is new. A number that one of them never had is not missing.
    /// But when nobody has ever had it, something is wrong with the settings or with the source, and that stays a trouble.
    ///
    /// `why_not`: why nobody can say so far what this one never had. Then that is the reason, unless a whole answer has shown it before.
    pub(super) fn never_had(&self, things: &mut [Thing], why_not: impl Fn(&str) -> Option<Kind>) {
        let is_there = |things: &[Thing], n: usize| things.iter().any(|thing| matches!(thing.values.get(n), Some(State::Number(_))));
        let count = things.iter().map(|thing| thing.values.len()).max().unwrap_or(0);
        for n in 0..count {
            let is_somebody = self.anybody.as_ref().is_none_or(|all| all.get(n) == Some(&true) || is_there(things, n));
            for (at, thing) in things.iter_mut().enumerate().filter(|_| is_somebody) {
                let is_new = || (self.anybody.is_some() && !self.before.contains(&(thing.name.clone(), n))).then_some(None);
                let Some(said) = (if at < self.names.len() { self.never.get(&(at, n)).copied() } else { is_new() }) else { continue };
                let why = match Some(Kind::NeverHad).filter(|_| said == Some(Kind::NeverHad)).or_else(|| why_not(&thing.name)) {
                    None => Kind::NeverHad,
                    // Somebody misses it already. A round that is still going on is no reason to stop that.
                    Some(Kind::NothingYet) if said.is_some_and(|said| !said.is_calm()) => continue,
                    Some(why) => why,
                };
                if let Some(State::Gap(gap)) = thing.values.get_mut(n)
                    && gap.trouble.kind == Kind::NoValue
                {
                    *gap = why.into();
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
        expected.never_had(&mut things, |_| None);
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
        let known = Expected::learned(names(&["a", "b"]), [((1, 1), None)].into(), vec![true, true], [("old".into(), 1)].into());
        assert_eq!(says(&known, &[("a", [None, NO]), ("b", [None, NO]), ("new", [None, NO]), ("old", [NO, NO])]), ["a1-", "b1.", "new1.", "old.-"]);
        assert_eq!(says(&known, &[("a", [NO, NO]), ("b", [NO, None])]), ["a--", "b-1"]);
        // Something came, and it could not be used. That is no sign that it never has it.
        assert_eq!(says(&known, &[("a", [None, None]), ("b", [None, Some(Kind::Old)])]), ["a11", "b1-"]);
        // At the first look nobody is known, so the others at this look decide.
        let first = Expected::learned(vec![], [].into(), vec![false, false], [].into());
        assert_eq!(says(&first, &[("a", [None, None]), ("b", [None, NO])]), ["a11", "b1."]);
        // One system that is not there says nothing about the numbers of the others.
        let gone = |name: &str| Thing { name: name.into(), state: State::Gap(Kind::NotThere.into()), values: vec![] };
        let mut things = vec![gone("a"), Thing { name: "b".into(), state: State::Number(1), values: vec![State::Number(1), State::Gap(Kind::NoValue.into())] }];
        known.never_had(&mut things, |_| None);
        assert_eq!(things[1].values[1], State::Gap(Kind::NeverHad.into()));
        // The book is away, and the notes say of "c" that it never had the second number. They heard that after a whole answer, so it stays
        // true when something is lacking now. Of "b" no whole answer has shown it.
        let away = known.and(names(&["c"]), |_| false, &[("c".into(), 1)].into());
        let mut things: Vec<_> = ["a", "b", "c"].map(|name| Thing { name: name.into(), state: State::Number(1), values: vec![State::Number(1), State::Gap(Kind::NoValue.into())] }).into();
        away.never_had(&mut things, |_| Some(Kind::NotKept));
        assert_eq!([&things[1].values[1], &things[2].values[1]], [&State::Gap(Kind::NotKept.into()), &State::Gap(Kind::NeverHad.into())]);
    }

    /// Finding: the first look fell into the middle of a round, and the number was in the part that came later.
    #[test]
    fn while_a_round_goes_on_nobody_can_say_never() {
        let after = |said: Option<Kind>, why_not: Option<Kind>| {
            let known = Expected::learned(names(&["a", "b"]), [((1, 0), said)].into(), vec![true], [].into());
            let thing = |name: &str, state| Thing { name: name.into(), state: State::Number(1), values: vec![state] };
            let mut things = [thing("a", State::Number(1)), thing("b", State::Gap(Kind::NoValue.into()))];
            known.never_had(&mut things, |name| why_not.filter(|_| name == "b"));
            let State::Gap(gap) = &things[1].values[0] else { panic!("{things:?}") };
            gap.trouble.kind
        };
        let goes_on = Some(Kind::NothingYet);
        assert_eq!([after(None, goes_on), after(goes_on, goes_on), after(goes_on, None), after(Some(Kind::NeverHad), goes_on)], [Kind::NothingYet, Kind::NothingYet, Kind::NeverHad, Kind::NeverHad]);
        // Somebody was told already that it is missing. It is not over because a new round begins, but when a whole one has shown it.
        assert_eq!([after(Some(Kind::NotKept), goes_on), after(Some(Kind::NotKept), None)], [Kind::NoValue, Kind::NeverHad]);
    }
    #[test]
    fn what_nobody_ever_had_stays_a_trouble() {
        let known = Expected::learned(names(&["a", "b"]), [((0, 1), None), ((1, 1), Some(Kind::NeverHad))].into(), vec![true, false], [].into());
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
        let known = Expected::learned(names(&["b", "d"]), [((1, 0), None)].into(), vec![true, true], [].into());
        let more = known.and(names(&["a", "b"]), |_| false, &[("b".into(), 1), ("a".into(), 1)].into());
        assert_eq!(*more.names, *names(&["a", "b", "d"]));
        assert_eq!(says(&more, &[("a", [NO, NO]), ("b", [NO, NO]), ("d", [NO, NO]), ("new", [NO, NO])]), ["a-.", "b--", "d.-", "new.."]);
        // Somebody who was off the list had it, and the book has said so before it was away.
        let known = Expected::learned(names(&["b"]), [].into(), vec![true, true], [("old".into(), 1)].into());
        assert_eq!(says(&known.and([], |_| false, &[].into()), &[("b", [None, None]), ("old", [NO, NO])]), ["b11", "old.-"]);
    }
}
