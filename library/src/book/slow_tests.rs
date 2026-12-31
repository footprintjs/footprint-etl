//! The fast sums against a slow count, second by second. The slow one knows nothing of rows and
//! sums. It only remembers what was true at each second.
use super::tests::{open, save};
use super::*;
use crate::facts::{State, Thing};
use crate::reasons::{Facts, Gap as Seen, Kind, Why, rules};
use crate::scratch::{Dice, Scratch};
use crate::shape::{Source, Things, Value};
use crate::time::At;
use std::collections::{BTreeMap, HashMap};

/// What was true in one second: a number, or a gap with its level and the moment since when.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Truth {
    Number(i64),
    Gap { level: usize, since: i64, kind: Kind },
}
fn why_of(kind: Kind) -> Why {
    static KNOWN: std::sync::OnceLock<Vec<Why>> = std::sync::OnceLock::new();
    KNOWN.get_or_init(|| Kind::ALL.iter().map(|k| ask_the_rules(*k)).collect())[Kind::ALL.iter().position(|k| *k == kind).unwrap()]
}
fn ask_the_rules(kind: Kind) -> Why {
    let facts = [("kind".to_owned(), serde_json::json!(kind.word()))].into_iter().collect();
    Why::from_word(footprint_rs::decide_from_facts(&rules(), &facts, "unknown").unwrap().branch.as_str()).unwrap()
}

/// The state of a series, and since when it has been like that.
type Now = std::result::Result<i64, Kind>;
type Since = Option<(Now, i64)>;
fn go_on(old: Since, new: Now, at: i64) -> Since {
    match old {
        Some((state, _)) if state == new => old,
        _ => Some((new, at)),
    }
}

#[test]
fn the_fast_sums_say_what_a_slow_count_says() {
    let folder = Scratch::new("slow");
    for seed in 1..=36 {
        let mut dice = Dice::new(seed);
        // One step of the dice is a second. Or about ten minutes, so that weeks are asked for, too.
        let step = if seed % 3 == 0 { 613 } else { 1 };
        let path = folder.path(&format!("{seed}.db"));
        let shape = Shape { sources: vec![Source { name: "s".into(), things: Things::Learned { gone: vec![] }, values: vec![Value { name: "v".into(), what: String::new(), unit: String::new(), decimals: 0 }] }] };
        Book::create(&path).unwrap();
        let mut book = Book::open(&path, shape, Duration::ZERO).unwrap();
        let names = ["x", "y", "z"];
        let first = 100_000 + dice.roll(5000) as i64;
        let (mut at, mut truth): (i64, [Vec<Truth>; 3]) = (first, Default::default());
        let (mut program, mut source): (Since, Since) = (None, None);
        let mut things: [(Since, Since); 3] = Default::default();
        let (mut quiet, stand_still) = (0, dice.roll(3) == 0);
        while at < first + 12_000 {
            // Sometimes nobody looks for a while, for one reason or two.
            let mut holes = vec![];
            if at > first && dice.roll(12) == 0 {
                for _ in 0..=dice.roll(2) {
                    let (kind, end) = (dice.pick(&[Kind::Silent, Kind::Stopped, Kind::CutOff, Kind::Late]), at + 1 + dice.roll(900) as i64);
                    program = go_on(program, Err(kind), at);
                    holes.push(Hole { from: at, gap: Seen::new(kind, Facts::default()) });
                    for t in &mut truth {
                        t.extend((at..end).map(|_| Truth::Gap { level: 0, since: program.unwrap().1, kind }));
                    }
                    at = end;
                }
            }
            program = go_on(program, Ok(1), at);
            let until = at + 1 + dice.roll(20) as i64;
            let trouble = |dice: &mut Dice, list: &[Kind]| (dice.roll(9) == 0).then(|| dice.pick(list));
            let reading = if let Some(kind) = trouble(&mut dice, &[Kind::Limit, Kind::SaidRefused, Kind::NoLines]) {
                source = go_on(source, Err(kind), at);
                Reading::from(Seen::from(kind))
            } else {
                source = go_on(source, Ok(3), at);
                let mut list = vec![];
                for (n, (thing, value)) in things.iter_mut().enumerate() {
                    if thing.is_none() && dice.roll(30) > 0 {
                        continue; // It never came so far, so nobody expects it.
                    }
                    if let Some(kind) = trouble(&mut dice, &[Kind::NotThere, Kind::Old]) {
                        *thing = go_on(*thing, Err(kind), at);
                        list.push(Thing { name: names[n].into(), state: kind.into(), values: vec![] });
                        continue;
                    }
                    *thing = go_on(*thing, Ok(1), at);
                    let new = trouble(&mut dice, &[Kind::NoNumber, Kind::Different]).map_or_else(|| Ok(if stand_still { 7 } else { dice.roll(50) as i64 - 20 }), Err);
                    *value = go_on(*value, new, at);
                    list.push(Thing { name: names[n].into(), state: State::Number(1), values: vec![new.map_or_else(State::from, State::Number)] });
                }
                Reading { state: State::Number(3), things: list, crowd: None, not_used: 0 }
            };
            for (t, (thing, value)) in truth.iter_mut().zip(&things) {
                let levels = [program, source, *thing, *value];
                let now = levels.iter().enumerate().find_map(|(level, s)| match s {
                    Some((Ok(_), _)) => None,
                    Some((Err(kind), since)) => Some(Truth::Gap { level, since: *since, kind: *kind }),
                    None => Some(Truth::Gap { level, since: 0, kind: Kind::OffTheList }),
                });
                let now = now.unwrap_or_else(|| Truth::Number(value.unwrap().0.unwrap()));
                t.extend((at..until).map(|_| now));
            }
            for hole in &mut holes {
                hole.from *= step;
            }
            let readings = [reading];
            let news = book.compare(at * step, holes, &readings).unwrap();
            quiet += usize::from(news.rows.is_empty());
            super::tests::finish(&mut book, at * step, until * step, news, &readings).unwrap();
            at = until;
        }
        let covered = at;
        let (mut kept, mut limit) = (first, first * step);
        for round in 0..3 {
            if round > 0 {
                let wish = (first + dice.roll(5000) as i64 * round) * step;
                limit = limit.max(wish.div_euclid(3600) * 3600);
                assert_eq!(book.forget(wish).unwrap().unwrap().0, At(limit), "the hour of the wish, and never back again");
                kept = -(-limit).div_euclid(step);
                let most = "SELECT max(n) FROM (SELECT count(*) AS n FROM said WHERE at <= ? GROUP BY series)";
                assert_eq!(book.db.one(most, &[limit.into()], |row| row.number(0)).unwrap(), Some(1), "only the row that still counts stays");
                assert_eq!(book.forget(wish).unwrap(), Some((At(limit), 0)), "the second time there is nothing left to do");
            }
            let reader = Reader::open(&path, Duration::ZERO).unwrap();
            let view = reader.view(&super::tests::LATER).unwrap().unwrap();
            assert_eq!((view.alive.first, view.alive.covered), (At(first * step), At(covered * step)));
            for _ in 0..40 {
                let n = dice.roll(3) as usize;
                let from = kept + dice.roll((covered - kept) as u64) as i64;
                let until = from + 1 + dice.roll((covered - from) as u64) as i64;
                let sums = view.sums(&view.way(&[("source", "s"), ("thing", names[n]), ("value", "v")]).unwrap(), At(from * step), At(until * step), 5).unwrap();
                compare(&truth[n][(from - first) as usize..(until - first) as usize], from, step, &sums, &format!("seed {seed} round {round} {} from {from} until {until}", names[n]));
            }
        }
        assert!(quiet > 0 || !stand_still);
    }
}

fn compare(truth: &[Truth], from: i64, step: i64, sums: &Sums, place: &str) {
    let numbers: Vec<i64> = truth.iter().filter_map(|t| if let Truth::Number(n) = t { Some(*n) } else { None }).collect();
    let total = numbers.iter().map(|n| i128::from(n * step)).sum();
    assert_eq!((sums.seconds, sums.good, sums.total), (truth.len() as i64 * step, numbers.len() as i64 * step, total), "{place}");
    assert_eq!((sums.low, sums.high), (numbers.iter().min().copied(), numbers.iter().max().copied()), "{place}");
    // For each gap: its level and its beginning, then the kind and its seconds.
    let mut gaps: HashMap<(usize, i64), (Kind, i64)> = HashMap::new();
    for t in truth {
        if let Truth::Gap { level, since, kind } = t {
            gaps.entry((*level, *since)).or_insert((*kind, 0)).1 += step;
        }
    }
    let mut without: BTreeMap<&str, (i64, i64)> = BTreeMap::new();
    for (kind, seconds) in gaps.values() {
        let sum = without.entry(why_of(*kind).word()).or_default();
        *sum = (sum.0 + seconds, sum.1 + 1);
    }
    assert_eq!(sums.without, without, "{place}");
    let mut gaps: Vec<_> = gaps.into_iter().map(|((level, since), (kind, seconds))| (since.max(from) * step, level, since, kind, seconds)).collect();
    gaps.sort_by_key(|g| (g.0, g.1));
    let found: Vec<_> = sums.gaps.iter().map(|g| (g.from.0, g.why, g.seen["kind"].as_str().unwrap(), g.seconds, g.began.map(|a| a.0))).collect();
    // What never had a row has no beginning.
    let right: Vec<_> = gaps.iter().take(5).map(|(at, _, since, kind, seconds)| (*at, why_of(*kind), kind.word(), *seconds, (*since != 0 && *since < from).then_some(since * step))).collect();
    assert_eq!(found, right, "{place}");
}

/// The work for a card does not grow with its time.
#[test]
fn thirty_days_cost_little_more_than_an_hour() {
    let folder = Scratch::new("cost");
    let shape = || Shape { sources: vec![Source { name: "s".into(), things: Things::Listed(vec!["x".into()]), values: vec![Value { name: "v".into(), what: String::new(), unit: String::new(), decimals: 0 }] }] };
    let mut book = open(&folder, shape());
    // A number that is new at every look. A look every ten minutes, so a month is not too long for a check.
    let numbers = |n: i64| Reading { state: State::Number(1), things: vec![Thing { name: "x".into(), state: State::Number(1), values: vec![State::Number(n)] }], crowd: None, not_used: 0 };
    let mut cost = vec![];
    for n in 0..40 * 144 {
        save(&mut book, n * 600, vec![], vec![numbers(n * 7919 % 1000)]).unwrap();
    }
    let reader = Reader::open(&folder.path("facts.db"), Duration::ZERO).unwrap();
    let view = reader.view(&super::tests::LATER).unwrap().unwrap();
    let way = view.way(&[("source", "s"), ("thing", "x"), ("value", "v")]).unwrap();
    for hours in [1, 24, 720] {
        let before = view.db().steps();
        view.sums(&way, At(601), At(601 + hours * 3600), 20).unwrap();
        cost.push(view.db().steps() - before);
    }
    println!("steps of the database for 1 hour, 1 day, 30 days: {cost:?}");
    assert!(cost[2] <= 2 * cost[0], "{cost:?}");
}
