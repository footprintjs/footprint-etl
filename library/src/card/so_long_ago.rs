//! A check that needs no rule of ours. The invented script answers with the moment in which it was asked, on the clock that nobody can
//! set. So "what was so long ago?" has one right answer, whatever somebody did to the clock on the wall, and whenever somebody asks.
//! And whatever a card says has to be true for exactly the time that it names.
//! The judge cannot see all such mistakes: it has its laws from the same page as the library.
use super::*;
use crate::adapters::RowsReader;
use crate::ask::Field;
use crate::book::Reader;
use crate::connect::{By, connect};
use crate::look::tests::{FakeTime, Little, little, little_crowd, looks};
use crate::notebook::Health;
use crate::scratch::Dice;
use crate::time::{Clocks, Time, read};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

/// One call of the script. All moments here are thousandths of a second of the steady clock.
#[derive(Clone, Copy, PartialEq, Debug)]
struct Asked {
    at: i64,
    /// The next look is due when the clock on the wall shows a full pace.
    until: i64,
    /// Our program has just been started.
    is_first: bool,
}
/// What really happened. The script writes it down.
#[derive(Default, Debug)]
struct Diary {
    asked: Vec<Asked>,
    /// When somebody set the clock on the wall.
    set: Vec<i64>,
    /// Our program was started, and has not asked yet.
    starts: bool,
}
/// Somebody may set the clock.
fn a_hand_at_the_clock(time: &FakeTime, diary: &Mutex<Diary>, dice: &mut Dice) {
    if dice.roll(2) == 0 {
        let by = dice.pick(&[1500, 2000, 61_000, 3_600_000, 7_199_400]) * dice.pick(&[1, -1]);
        time.change(|c| c.wall += by);
        diary.lock().unwrap().set.push(time.steady());
    }
}

/// What a question should find now.
#[derive(Debug)]
struct Truth {
    now: Clocks,
    asked: Vec<Asked>,
    set: Vec<i64>,
    runs: bool,
}
impl Truth {
    /// The second that the clock on the wall should have shown then, if it is right now.
    fn name(&self, at: i64) -> Wall {
        Wall((self.now.wall - (self.now.steady - at)).div_euclid(1000))
    }
    fn moment(&self, name: &str) -> i64 {
        self.now.steady - (self.now.wall - read(name).unwrap().0 * 1000)
    }
    /// So far a name can be off. Our line has only whole seconds, so each time that somebody sets the clock, half a second can get lost.
    /// And a clock that is set by less than a thousandth of the time in which nobody looked counts as one that goes too fast or too slow.
    fn roughly(&self, at: i64) -> i64 {
        let set = self.set.iter().filter(|set| **set >= at).count() as i64;
        let away: i64 = self.asked.windows(2).filter(|two| two[1].at >= at && two[1].is_first).map(|two| two[1].at - two[0].at).sum();
        1000 + 500 * (set + 1) + (away + self.now.steady - self.last().at) / 1000
    }
    fn is_called(&self, said: &str, at: i64) -> bool {
        (self.moment(said) - at).abs() <= self.roughly(at)
    }
    /// The second that goes on right now has come.
    fn end_of_this_second(&self) -> i64 {
        self.now.steady + 1000 - self.now.wall.rem_euclid(1000)
    }
    /// The look of this moment. Nothing: nobody looked then.
    fn look(&self, at: i64) -> Option<Asked> {
        self.asked.iter().rev().find(|a| a.at <= at).filter(|a| at < a.until && at <= self.now.steady).copied()
    }
    /// It is not too near to the beginning or the end of a look, nor to now.
    fn is_clear(&self, at: i64) -> bool {
        self.asked.iter().flat_map(|a| [a.at, a.until]).chain([self.now.steady]).all(|edge| (edge - at).abs() > 1000 + self.roughly(at))
    }
    fn begin(&self) -> i64 {
        self.asked[0].at
    }
    fn last(&self) -> Asked {
        self.asked[self.asked.len() - 1]
    }
    /// Times in which nobody looked, between two looks: our program was away, or its last look took too long. A hole of less than a
    /// second is none.
    fn holes(&self) -> Vec<(i64, i64, &'static str)> {
        let why = |next: &Asked| if next.is_first { "no_sign_of_life" } else { "nobody_asked" };
        self.asked.windows(2).map(|two| (two[0].until, two[1].at, why(&two[1]))).filter(|(from, until, _)| until - from >= 700).collect()
    }
    /// What each look saw, and how long that stood.
    fn stood(&self) -> impl Iterator<Item = (i64, i64, i64)> + '_ {
        let next = self.asked.iter().skip(1).map(|a| a.at).chain([self.end_of_this_second()]);
        self.asked.iter().zip(next).map(|(a, next)| (a.at, a.at, a.until.min(next)))
    }
}

struct Life {
    world: Little,
    diary: Arc<Mutex<Diary>>,
    runs: bool,
}
impl Life {
    fn new(seed: u64, dice: &mut Dice) -> Self {
        let (time, diary, pace) = (Arc::<OnceLock<Arc<FakeTime>>>::default(), Arc::<Mutex<Diary>>::default(), dice.pick(&[20, 60, 300, 1800]));
        let says = {
            let (time, diary, dice) = (time.clone(), diary.clone(), Mutex::new(Dice::new(seed + 1_000_000)));
            Box::new(move |_| {
                let (time, dice) = (time.get().unwrap(), &mut *dice.lock().unwrap());
                let now = time.clocks();
                {
                    let mut diary = diary.lock().unwrap();
                    let is_first = std::mem::take(&mut diary.starts);
                    diary.asked.push(Asked { at: now.steady, until: now.steady + pace * 1000 - now.wall.rem_euclid(pace * 1000), is_first });
                }
                // It needs its time, and the clock can be set meanwhile, too.
                time.pass(dice.roll(4000) as i64);
                a_hand_at_the_clock(time, &diary, dice);
                Ok(vec![("a", Field::Number(now.steady)), ("b", Field::Number(1))])
            })
        };
        let mut world = if seed % 2 == 0 { little_crowd(says) } else { little(vec![says]) };
        world.settings.pace = pace;
        world.settings.asking[0].limit = Duration::from_secs(5);
        world.time.change(|c| c.wall += dice.roll(3_600_000) as i64);
        assert!(time.set(world.time.clone()).is_ok());
        Self { world, diary, runs: false }
    }
    /// Some time goes by, less than `most`. And in the middle of it, somebody may set the clock.
    fn pass(&self, most: i64, dice: &mut Dice) {
        let all = dice.roll(most.max(1) as u64) as i64;
        let first = dice.roll(all as u64 + 1) as i64;
        self.world.time.pass(first);
        a_hand_at_the_clock(&self.world.time, &self.diary, dice);
        self.world.time.pass(all - first);
    }
    fn truth(&self) -> Truth {
        let diary = self.diary.lock().unwrap();
        Truth { now: self.world.time.clocks(), asked: diary.asked.clone(), set: diary.set.clone(), runs: self.runs }
    }
    /// How many questions there were.
    fn ask(&self, dice: &mut Dice) -> usize {
        let (truth, path) = (self.truth(), |name: &str| self.world.folder.path(name));
        let (reader, rows) = (Reader::open(&path("facts.db"), Duration::ZERO).unwrap(), RowsReader::open(&path("rows.db"), Duration::ZERO).ok());
        let view = reader.view(&truth.now).unwrap().unwrap();
        let more = 2000 * self.world.settings.pace;
        let mut some = || truth.begin() - more + dice.roll((truth.now.steady - truth.begin() + 2 * more) as u64 + 1) as i64;
        let moments: Vec<_> = (0..12).map(|_| some()).filter(|at| truth.is_clear(*at)).collect();
        moments.iter().for_each(|at| self.one_moment(&truth, &view, rows.as_ref(), *at));
        let changes = moments.iter().filter(|at| self.closest_change(&truth, &view, **at)).count();
        for thing in ["a", "a", "a", "b"] {
            let (one, other) = (some(), some());
            self.one_card(&truth, &view, thing, one.min(other), one.max(other));
        }
        let (health, last) = (Health::of(&path("facts.db.notes"), || truth.now.clone()).unwrap(), truth.last());
        assert!(truth.is_called(&health.saved_until.clone().unwrap(), last.until.min(truth.end_of_this_second())), "{health:?} {truth:?}");
        moments.len() + changes + 5
    }
    fn is_crowd(&self) -> bool {
        self.world.settings.shape.sources[0].crowd().is_some()
    }
    fn one_moment(&self, truth: &Truth, view: &View, rows: Option<&RowsReader>, at: i64) {
        let source = &self.world.settings.shape.sources[0];
        let [then] = <[Then; 1]>::try_from(then(view, rows, source, Some("a"), Some("n"), truth.name(at)).unwrap()).unwrap();
        let (look, why) = (truth.look(at), then.no_number.as_ref().map(|no| no.why));
        let expected = match look {
            Some(_) => None,
            None if at < truth.begin() => Some("before_the_first_look"),
            None if at > truth.now.steady => Some("not_yet"),
            None if at > truth.last().at => Some("after_the_last_look"),
            None => truth.holes().iter().find(|hole| (hole.0..hole.1).contains(&at)).map(|hole| hole.2),
        };
        assert_eq!((why, &then.value), (expected, &look.map_or(Value::Null, |look| look.at.into())), "{at}, {truth:?}");
        assert!(expected != Some("after_the_last_look") || !truth.runs);
        assert!(look.is_none_or(|look| truth.is_called(then.came.as_ref().unwrap(), look.at)), "{at}, {:?}, {truth:?}", then.came);
    }
    /// The change that is the closest one. Whoever comes back after a hole has not changed.
    fn closest_change(&self, truth: &Truth, view: &View, at: i64) -> bool {
        let hole = |next: i64| truth.holes().iter().find(|hole| hole.1 == next).map_or(0, |hole| hole.1 - hole.0);
        let mut changes: Vec<_> = truth.asked[1..].iter().filter(|a| hole(a.at) < 2500).map(|a| ((a.at - at).abs(), a.at)).collect();
        changes.sort_unstable();
        // Whether there was a hole of a second or two is a question of rounding.
        if self.is_crowd() || changes.first().is_some_and(|first| hole(first.1) > 0) || changes.is_empty() || changes.get(1).is_some_and(|second| second.0 - changes[0].0 < 2 * truth.roughly(truth.begin())) {
            return false;
        }
        let found = connect(view, None, &self.world.settings.shape.sources[0], By::Time { value: "n", seconds: 1_000_000, least: 1 }, None, truth.name(at)).unwrap();
        if at < truth.begin() || at > truth.last().at && truth.look(at).is_none() {
            assert_eq!((found.answer, found.systems.len()), ("unknown_time", 0), "{at}, {found:?}, {truth:?}");
            return true;
        }
        let changed = found.systems[0].changed.as_ref().unwrap();
        assert_eq!((found.systems.len(), &changed.to), (1, &json!(changes[0].1)), "{at}, {truth:?}");
        assert!(truth.is_called(&changed.at, changes[0].1), "{at}, {changed:?}, {truth:?}");
        true
    }
    /// Whatever a card says has to be true for exactly the time that it names.
    fn one_card(&self, truth: &Truth, view: &View, thing: &str, from: i64, to: i64) {
        let card = card(view, About { source: "s0", thing: Some(thing), value: Some("n") }, truth.name(from), truth.name(to)).unwrap();
        let says = format!("{from} to {to}, {card:?}, {truth:?}");
        let (begin, end) = (truth.moment(&card.from), truth.moment(&card.to));
        assert!(begin <= from && to < end + 1000 && (self.is_crowd() || from < begin + 1000 && end <= to), "{says}");
        let part = |from: i64, until: i64| (until.min(end) - from.max(begin)).max(0);
        let (last, now) = (truth.last().until, truth.end_of_this_second());
        let holes: Vec<_> = truth.holes().into_iter().filter(|(from, until, _)| part(*from, *until) > 0).collect();
        // Each edge in this time can be off a little.
        let off = truth.roughly(begin) * (2 + 2 * holes.len() as i64);
        let is_near = |said: Option<&String>, real: i64| {
            let (minutes, seconds) = said.map_or(("0", "0"), |said| said.split_once(':').unwrap());
            let said = minutes.parse::<i64>().unwrap() * 60 + seconds.parse::<i64>().unwrap();
            assert!((said * 1000 - real).abs() <= off, "{said} s and not {real}, {says}");
        };
        let stood: Vec<_> = truth.stood().map(|(saw, from, until)| (saw, part(from, until))).collect();
        let good: i64 = stood.iter().map(|(_, long)| long).sum();
        is_near(Some(&card.minutes_with_a_number), good);
        for word in ["no_sign_of_life", "nobody_asked"] {
            is_near(card.minutes_without_a_number.get(word), holes.iter().filter(|hole| hole.2 == word).map(|hole| part(hole.0, hole.1)).sum());
        }
        is_near(card.minutes_nobody_can_know.get("before_the_first_look"), part(i64::MIN / 2, truth.begin()));
        is_near(card.minutes_nobody_can_know.get("after_the_last_look"), part(last, now));
        is_near(card.minutes_nobody_can_know.get("not_yet"), part(now, i64::MAX / 2));
        is_near(card.minutes_active_without_a_row.as_ref(), if self.is_crowd() && thing == "b" { good } else { 0 });
        let words: Vec<_> = card.minutes_without_a_number.iter().chain(&card.minutes_nobody_can_know).filter(|(word, long)| *long != "0:00" && !["no_sign_of_life", "nobody_asked", "before_the_first_look", "after_the_last_look", "not_yet"].contains(word)).collect();
        assert!(card.adds_up && words.is_empty(), "{words:?}, {says}");
        if card.minutes_with_a_number == "0:00" {
            return assert!(card.mean.is_null(), "{says}");
        }
        // The one saw 1 all the time, the other the moment.
        let saw = |moment: i64| if thing == "b" { 1 } else { moment };
        let (sure, possible): (Vec<_>, Vec<_>) = (stood.iter().filter(|s| s.1 > off).map(|s| saw(s.0)).collect(), truth.stood().filter(|s| s.1 < end + off && s.2 > begin - off).map(|s| saw(s.0)).collect());
        let (lowest, highest) = (possible[0], possible[possible.len() - 1]);
        // A mean of less time than the edges can be off says nothing.
        let mean: f64 = card.mean.to_string().trim_matches('"').parse().unwrap();
        let real = stood.iter().map(|(moment, long)| saw(*moment) as f64 * *long as f64).sum::<f64>() / good.max(1) as f64;
        let much = (highest - lowest) as f64 * (2 * off) as f64 / good.max(1) as f64;
        assert!(good <= off || (mean - real).abs() <= much + 0.001, "{mean} and not {real}, {much}, {says}");
        if self.is_crowd() {
            return;
        }
        let number = |said: &Option<Value>| said.as_ref().unwrap().as_i64().unwrap();
        let (low, high) = (number(&card.lowest), number(&card.highest));
        assert!(lowest <= low && high <= highest && sure.first().is_none_or(|n| low <= *n) && sure.last().is_none_or(|n| *n <= high), "{says}");
    }
}

#[test]
fn so_long_ago_is_so_long_ago_whatever_somebody_did_to_the_clock() {
    let lives = std::env::var("LIVES").map_or(16, |n| n.parse().unwrap());
    let mut questions = 0;
    for seed in 1..=lives {
        let mut dice = Dice::new(seed);
        let mut life = Life::new(seed, &mut dice);
        for _ in 0..3 {
            let mut one = life.world.open(1 << 40).unwrap();
            (life.runs, life.diary.lock().unwrap().starts) = (true, true);
            for _ in 0..4 {
                assert!(looks(&mut one, 1 + dice.roll(3) as usize).iter().all(Option::is_none));
                // It waits for the next look.
                let truth = life.truth();
                life.pass(truth.last().until - 2000 - truth.now.steady, &mut dice);
                questions += life.ask(&mut dice);
            }
            // It dies without a word.
            drop(one);
            life.runs = false;
            for _ in 0..2 {
                life.pass(2000 * life.world.settings.pace, &mut dice);
                questions += life.ask(&mut dice);
            }
        }
    }
    assert!(questions as u64 > 100 * lives, "{questions}");
}
