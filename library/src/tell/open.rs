//! The open troubles. A trouble is open from the first look without a number until the first one
//! with a number again. It does not matter how the reason changes in between.
use super::{Area, BELOW};
use crate::reasons::{Kind, Trouble};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

type Names = HashSet<(Area, String)>;

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct Open {
    pub area: Area,
    /// The source, the thing and the value, with [`BELOW`] between them. Empty when it is about ourselves.
    pub who: String,
    pub trouble: Trouble,
    /// Its first look without a number: on our own line, and on the clock on the wall.
    pub since: i64,
    pub wall: i64,
    /// So many looks had ended at that time.
    pub from: i64,
    pub told: bool,
    /// Something further up is missing, too. That one is told, not this.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub hidden: bool,
}
/// Somebody who has no number at this look. What hangs under it is not named separately.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Missing {
    pub area: Area,
    pub who: String,
    pub trouble: Trouble,
}
/// This look: when it was, and how many had ended before it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Moment {
    pub at: i64,
    pub wall: i64,
    pub looks: i64,
}

/// What a look says about an open trouble of somebody who is not among the missing.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Shown {
    /// Nothing. A step of ours broke before that, for example: nobody missed anything, and nothing got well either.
    Nothing,
    /// It was tried again. When nothing further up is missing, it went well.
    Tried,
    /// Nobody asks for it any more.
    OffTheList,
}

/// Bring the open troubles up to this look. The answer: those that are over.
///
/// A trouble is over when it was tried again and went well, or when nobody asks for it any more. The second one counts at once,
/// also while something further up is missing: whoever is on no list is not missing.
///
/// And it is over when nobody misses it any more, because it turned out that this one never had it. The other way round a trouble begins
/// that was none before. So what somebody was told of the one, and how long it took, says nothing about the other.
pub fn compare(open: &mut Vec<Open>, missing: Vec<Missing>, now: Moment, shown: impl Fn(&Open) -> Shown) -> Vec<Open> {
    if open.is_empty() && missing.is_empty() {
        return vec![];
    }
    let mut before = std::mem::take(open);
    let places: HashMap<(Area, String), usize> = before.iter().enumerate().map(|(n, o)| ((o.area, o.who.clone()), n)).collect();
    // For each open trouble: is it still there? Or is it hidden by one further up?
    let (mut stays, mut turned) = (vec![false; before.len()], vec![false; before.len()]);
    for m in missing {
        let mut key = (m.area, m.who.clone());
        if let Some(n) = places.get(&key) {
            turned[*n] = before[*n].trouble.kind.is_calm() != m.trouble.kind.is_calm();
            (before[*n].trouble, stays[*n]) = (m.trouble, !turned[*n]);
            if stays[*n] {
                continue;
            }
        }
        // Did it hang under something that has its number again? Then it has been missing just as long.
        let above = loop {
            let Some((above, _)) = key.1.rsplit_once(BELOW) else { break None };
            key.1 = above.to_owned();
            if let Some(n) = places.get(&key) {
                break Some(&before[*n]).filter(|above| above.trouble.kind.is_calm() == m.trouble.kind.is_calm());
            }
        };
        open.push(match above {
            Some(above) => Open { who: m.who, trouble: m.trouble, hidden: false, ..above.clone() },
            None => Open { area: m.area, who: m.who, trouble: m.trouble, since: now.at, wall: now.wall, from: now.looks, told: false, hidden: false },
        });
    }
    let name = |o: &Open| (o.area, o.who.clone());
    let is_missing: Names = before.iter().zip(&stays).filter(|(_, stays)| **stays).map(|(o, _)| name(o)).chain(open.iter().map(name)).collect();
    // Who heard about a source heard about everything in it. But not about what nobody misses.
    let was_told: Names = before.iter().filter(|o| o.told && !o.hidden).map(name).collect();
    let (mut kept, mut over) = (vec![], vec![]);
    for ((mut old, stays), turned) in before.into_iter().zip(stays).zip(turned) {
        if turned {
            if old.trouble.kind.is_calm() {
                over.push(Open { hidden: false, ..old });
            }
            continue;
        }
        let shown = if stays { Shown::Tried } else { shown(&old) };
        if shown == Shown::Nothing {
            old.from += 1;
            kept.push(old);
            continue;
        }
        (old.hidden, old.told) = (is_under(&is_missing, &old), old.told || !old.trouble.kind.is_calm() && is_under(&was_told, &old));
        if shown == Shown::OffTheList {
            old.trouble = Kind::OffTheList.into();
            old.hidden = false;
        }
        if stays || old.hidden { kept.push(old) } else { over.push(old) }
    }
    kept.append(open);
    *open = kept;
    over
}
/// Is something further up among these?
fn is_under(all: &Names, this: &Open) -> bool {
    std::iter::successors(this.who.rsplit_once(BELOW), |(up, _)| up.rsplit_once(BELOW)).any(|(up, _)| all.contains(&(this.area, up.to_owned())))
}

/// Troubles from before a new beginning, each with its first moment. Nobody knows who heard of them, so all of them can be told again.
pub fn from_before(all: Vec<(Missing, Moment)>) -> Vec<Open> {
    let names: Names = all.iter().map(|(m, _)| (m.area, m.who.clone())).collect();
    let open = |(m, first): (Missing, Moment)| {
        let open = Open { area: m.area, who: m.who, trouble: m.trouble, since: first.at, wall: first.wall, from: first.looks, told: false, hidden: false };
        Open { hidden: is_under(&names, &open), ..open }
    };
    all.into_iter().map(open).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn missing(list: &[&str]) -> Vec<Missing> {
        list.iter().map(|who| Missing { area: Area::Numbers, who: who.replace('/', "\u{1f}"), trouble: Kind::Limit.into() }).collect()
    }
    fn look(open: &mut Vec<Open>, n: i64, list: &[&str]) -> Vec<String> {
        compare(open, missing(list), Moment { at: 100 + 10 * n, wall: n, looks: n }, |_| Shown::Tried).iter().map(|o| o.who.replace('\u{1f}', "/")).collect()
    }
    fn state(open: &[Open], n: i64) -> Vec<(String, i64, i64)> {
        open.iter().map(|o| (o.who.replace('\u{1f}', "/"), o.since, n + 1 - o.from)).collect()
    }

    #[test]
    fn misses_are_counted_from_the_last_number() {
        let mut open = vec![];
        assert!(look(&mut open, 0, &[]).is_empty());
        assert!(look(&mut open, 1, &["s/a"]).is_empty());
        assert!(look(&mut open, 2, &["s/a", "s/b"]).is_empty());
        assert_eq!(state(&open, 2), [("s/a".into(), 110, 2), ("s/b".into(), 120, 1)]);
        assert_eq!(look(&mut open, 3, &["s/b"]), ["s/a"]);
        assert_eq!(look(&mut open, 4, &[]), ["s/b"]);
        assert!(open.is_empty());
    }

    #[test]
    fn what_hangs_under_a_silent_source_has_been_missing_just_as_long() {
        let mut open = vec![];
        look(&mut open, 0, &["s/a"]);
        look(&mut open, 1, &["s"]);
        look(&mut open, 2, &["s"]);
        // "a" was missing before. It waits under the source, and nobody forgets it.
        assert_eq!(state(&open, 2), [("s/a".into(), 100, 3), ("s".into(), 110, 2)]);
        open[1].told = true;
        assert_eq!([open[0].hidden, open[1].hidden], [true, false]);
        // The source is back, "a" is there again, and "b" and a value of "c" are not.
        assert_eq!(look(&mut open, 3, &["s/b", "s/c/v"]), ["s/a", "s"]);
        assert_eq!(state(&open, 3), [("s/b".into(), 110, 3), ("s/c/v".into(), 110, 3)]);
        assert!(open.iter().all(|o| o.told && !o.hidden));
    }

    /// After a lost notebook the book names a silent source and also the systems in it. `health` tells only of the source.
    #[test]
    fn what_hangs_under_a_trouble_from_before_is_no_trouble_of_its_own() {
        let before = from_before(missing(&["s/b", "s", "s/b/v", "t/b"]).into_iter().map(|m| (m, Moment { at: 100, wall: 1, looks: 7 })).collect());
        assert_eq!(before.iter().map(|o| o.hidden).collect::<Vec<_>>(), [true, false, true, false]);
    }

    #[test]
    fn who_heard_about_a_source_heard_about_all_of_it() {
        let mut open = vec![];
        look(&mut open, 0, &["s/a", "t/a"]);
        look(&mut open, 1, &["s", "t/a"]);
        open[2].told = true;
        assert_eq!(open[2].who, "s");
        assert_eq!(look(&mut open, 2, &["s/a", "t/a"]), ["s"]);
        assert_eq!(open.iter().map(|o| (o.who.replace('\u{1f}', "/"), o.told, o.hidden)).collect::<Vec<_>>(), [("s/a".into(), true, false), ("t/a".into(), false, false)]);
    }

    /// The source is back, and one of its systems has never had a number of the others. Nobody misses that, so nobody has heard of it.
    #[test]
    fn what_nobody_misses_is_told_by_nobody() {
        let mut open = vec![];
        let now = |open: &mut Vec<Open>, n: i64, all: &[(&str, Kind)]| {
            let missing = all.iter().map(|(who, kind)| Missing { area: Area::Numbers, who: who.replace('/', "\u{1f}"), trouble: (*kind).into() }).collect();
            compare(open, missing, Moment { at: n, wall: n, looks: n }, |_| Shown::Tried).len()
        };
        now(&mut open, 0, &[("s/a/w", Kind::NeverHad)]);
        now(&mut open, 1, &[("s", Kind::Limit)]);
        open[1].told = true;
        assert_eq!(now(&mut open, 2, &[("s/a/w", Kind::NeverHad), ("s/b/w", Kind::NeverHad), ("s/b/v", Kind::NoValue)]), 1);
        assert_eq!(open.iter().map(|o| (o.who.replace('\u{1f}', "/"), o.told)).collect::<Vec<_>>(), [("s/a/w".into(), false), ("s/b/w".into(), false), ("s/b/v".into(), true)]);
    }

    /// Finding: the quiet time counted as if somebody had waited for it, so a message came at once. And what had been told before was never
    /// told again.
    #[test]
    fn a_trouble_that_nobody_missed_begins_when_somebody_misses_it() {
        let now = |open: &mut Vec<Open>, n: i64, all: &[(&str, Kind)]| {
            let missing = all.iter().map(|(who, kind)| Missing { area: Area::Numbers, who: who.replace('/', "\u{1f}"), trouble: (*kind).into() }).collect();
            let over = compare(open, missing, Moment { at: n, wall: n, looks: n }, |_| Shown::Nothing);
            over.iter().map(|o| (o.who.replace('\u{1f}', "/"), o.trouble.kind, o.since, o.told, o.hidden)).collect::<Vec<_>>()
        };
        let all = |open: &[Open]| open.iter().map(|o| (o.who.replace('\u{1f}', "/"), o.trouble.kind, o.since, o.from, o.told)).collect::<Vec<_>>();
        let mut open = vec![];
        now(&mut open, 0, &[("s/a/w", Kind::NeverHad)]);
        now(&mut open, 5, &[("s/a/w", Kind::NeverHad)]);
        assert_eq!(now(&mut open, 6, &[("s/a/w", Kind::NoNumber)]), []);
        assert_eq!(all(&open), [("s/a/w".into(), Kind::NoNumber, 6, 6, false)]);
        open[0].told = true;
        // Somebody has heard of it, so it is over for them, too. The next time it is a new one.
        assert_eq!(now(&mut open, 7, &[("s/a/w", Kind::NeverHad)]), [("s/a/w".into(), Kind::NeverHad, 6, true, false)]);
        assert_eq!(all(&open), [("s/a/w".into(), Kind::NeverHad, 7, 7, false)]);
        now(&mut open, 8, &[("s/a/w", Kind::NoValue)]);
        assert_eq!(all(&open), [("s/a/w".into(), Kind::NoValue, 8, 8, false)]);
        // The source was silent since 9, and then only what is missed has been missing since then.
        now(&mut open, 9, &[("s", Kind::Limit)]);
        open[1].told = true;
        let over = |open: &mut Vec<Open>, missing| compare(open, missing, Moment { at: 11, wall: 11, looks: 11 }, |_| Shown::Tried).len();
        let some = |list: &[(&str, Kind)]| list.iter().map(|(who, kind)| Missing { area: Area::Numbers, who: who.replace('/', "\u{1f}"), trouble: (*kind).into() }).collect::<Vec<_>>();
        let mut other = open.clone();
        assert_eq!(over(&mut open, some(&[("s/a/w", Kind::NoValue), ("s/b/w", Kind::NeverHad), ("s/b/v", Kind::NoValue)])), 1);
        assert_eq!(all(&open), [("s/a/w".into(), Kind::NoValue, 8, 9, true), ("s/b/w".into(), Kind::NeverHad, 11, 11, false), ("s/b/v".into(), Kind::NoValue, 9, 9, true)]);
        assert_eq!(over(&mut other, some(&[("s/a/w", Kind::NeverHad)])), 2);
        assert_eq!(all(&other), [("s/a/w".into(), Kind::NeverHad, 11, 11, false)]);
        // Nothing was there so far, and nobody missed that. The first time something comes, one of them is not in it.
        let mut first = vec![];
        now(&mut first, 0, &[("s", Kind::NothingYet)]);
        assert_eq!(over(&mut first, some(&[("s/a", Kind::NotThere)])), 1);
        assert_eq!(all(&first), [("s/a".into(), Kind::NotThere, 11, 11, false)]);
    }

    /// Finding: somebody was taken off the list while the whole source was silent, and stayed "missing" until the source was back.
    #[test]
    fn whoever_is_off_the_list_is_not_missing_also_under_a_silent_source() {
        let mut open = vec![];
        look(&mut open, 0, &["s/a", "s/b"]);
        open.iter_mut().for_each(|o| o.told = true);
        let gone = |o: &Open| if o.who.ends_with('a') { Shown::OffTheList } else { Shown::Tried };
        let over = compare(&mut open, missing(&["s"]), Moment { at: 110, wall: 1, looks: 1 }, gone);
        assert_eq!(over.iter().map(|o| (o.who.replace('\u{1f}', "/"), o.trouble, o.since, o.told, o.hidden)).collect::<Vec<_>>(), [("s/a".into(), Kind::OffTheList.into(), 100, true, false)]);
        assert_eq!(state(&open, 1), [("s/b".into(), 100, 2), ("s".into(), 110, 1)]);
        // On the list again when the source is back: it is missing just as long as the source was, and not since 100.
        assert_eq!(look(&mut open, 2, &["s/a", "s/b"]), ["s"]);
        assert_eq!(state(&open, 2), [("s/b".into(), 100, 3), ("s/a".into(), 110, 2)]);
    }

    /// Its first look stays the first one. But what is told about it is what is wrong now.
    #[test]
    fn a_trouble_has_the_newest_reason() {
        let mut open = vec![];
        look(&mut open, 0, &["s"]);
        let other = Missing { area: Area::Numbers, who: "s".into(), trouble: Kind::SaidRefused.into() };
        compare(&mut open, vec![other], Moment { at: 110, wall: 1, looks: 1 }, |_| Shown::Tried);
        assert_eq!(open.iter().map(|o| (o.trouble, o.since)).collect::<Vec<_>>(), [(Kind::SaidRefused.into(), 100)]);
    }

    #[test]
    fn a_look_that_broke_is_nobodys_miss() {
        let mut open = vec![];
        look(&mut open, 0, &["s"]);
        let program = Missing { area: Area::Program, who: String::new(), trouble: Kind::Step.into() };
        let over = compare(&mut open, vec![program], Moment { at: 110, wall: 1, looks: 1 }, |o| if o.area == Area::Numbers { Shown::Nothing } else { Shown::Tried });
        assert!(over.is_empty());
        assert_eq!(state(&open, 1), [("s".into(), 100, 1), (String::new(), 110, 1)]);
        assert_eq!(look(&mut open, 2, &["s"]), [""]);
        assert_eq!(state(&open, 2), [("s".into(), 100, 2)]);
    }
}
