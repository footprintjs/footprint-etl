//! How do these lines come? Whoever says what to expect has to know what is usual. Otherwise somebody would hear of a trouble where
//! nothing is wrong.
//!
//! A look takes the newest line of everybody and asks how old its time is. So what counts here is how old a healthy number gets before
//! the next one comes, and that is measured in the same way: by the time in the line.
use super::format::{Thing, thing};
use super::{Database, Sent};
use crate::ask::{Stamp, number};
use crate::names::is_usable;
use std::collections::{BTreeMap, BTreeSet};

/// Lines that are one source, or could be one.
#[derive(Clone, Copy)]
pub struct Wanted<'a> {
    pub line: &'a str,
    pub thing_from: &'a [String],
    /// Only lines with one of these numbers. Empty: all of them.
    pub fields: &'a [String],
}
/// All times are thousandths of a second.
#[derive(Debug, Default)]
pub struct Habit {
    every: i64,
    late_after: i64,
    /// So long the script has come, without the time in which it did not come at all.
    until: i64,
    /// In so many rounds were these lines.
    rounds: usize,
    things: BTreeMap<String, Vec<Visit>>,
    /// For each number who ever had it, and how often it was there and as new as the rest.
    numbers: BTreeMap<String, BTreeMap<String, usize>>,
}
/// A thing came in a round.
#[derive(Clone, Copy, Debug)]
struct Visit {
    at: i64,
    /// So old its newest time was when it came.
    age: i64,
}
/// What one thing said in one round: the newest of its times, and that of each number.
struct Now {
    newest: i64,
    numbers: BTreeMap<String, i64>,
}
/// These lines need more patience than the script itself.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Patience {
    /// After this a number of them is too old.
    pub oldest: i64,
    /// They came only once in all this time, so this is no more than a guess.
    pub is_guess: bool,
}
/// A number that is not there most of the time, also for those who have had it. Or its time is much older than that of the others.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Seldom {
    pub number: String,
    pub came: usize,
    pub of: usize,
}

/// One answer for each of `wanted`. `every` and `late_after`: of the script.
pub fn habits(database: &dyn Database, rounds: &[Sent], (every, late_after): (i64, i64), wanted: &[Wanted]) -> Vec<Habit> {
    let mut all: Vec<Habit> = wanted.iter().map(|_| Habit { every, late_after, ..Habit::default() }).collect();
    let (mut at, mut before) = (0, None);
    for round in rounds {
        // While the script itself stays away, nobody else does.
        let since = before.replace(round.came).map_or(0, |before| round.came - before);
        at += if since > late_after { every } else { since };
        // Many scripts send one line for each number, so only the whole round says who had what.
        let mut now: BTreeMap<(usize, String), Now> = BTreeMap::new();
        for (text, times) in &round.texts {
            let _ = database.read(text, Some(times), &mut |row| {
                let Some(row) = row.filter(|row| row.is_whole) else { return };
                for (place, one) in wanted.iter().enumerate().filter(|(_, one)| *row.name == *one.line) {
                    let numbers = row.fields.iter().filter(|(_, value)| value.number.as_ref().is_some_and(|text| number(text, 0).is_some())).map(|(field, _)| &**field);
                    if !one.fields.is_empty() && !numbers.clone().any(|field| one.fields.iter().any(|one| one == field)) {
                        continue;
                    }
                    let Thing::Named(name) = thing(&row, one.thing_from) else { continue };
                    if !is_usable(&name) {
                        continue;
                    }
                    // What carries no time is from the moment it came.
                    let time = if let Stamp::At(time) = row.time { time.min(round.came) } else { round.came };
                    let now = now.entry((place, name)).or_insert(Now { newest: time, numbers: BTreeMap::new() });
                    now.newest = now.newest.max(time);
                    for field in numbers {
                        let newest = now.numbers.entry(field.into()).or_insert(time);
                        *newest = time.max(*newest);
                    }
                }
            });
        }
        let came: BTreeSet<usize> = now.keys().map(|(place, _)| *place).collect();
        came.into_iter().for_each(|place| all[place].rounds += 1);
        for ((place, name), now) in now {
            all[place].take(name, Visit { at, age: round.came - now.newest }, now);
        }
    }
    all.iter_mut().for_each(|habit| habit.until = at);
    all
}

impl Habit {
    /// After it should have come a script still has so much time until it is late.
    fn spare(&self) -> i64 {
        self.late_after - self.every
    }
    fn take(&mut self, name: String, visit: Visit, now: Now) {
        for (field, time) in now.numbers {
            let is_as_new = now.newest - time <= self.spare();
            *self.numbers.entry(field).or_default().entry(name.clone()).or_default() += usize::from(is_as_new);
        }
        self.things.entry(name).or_default().push(visit);
    }

    /// So many different things came.
    pub fn things(&self) -> usize {
        self.things.len()
    }
    /// Do healthy numbers get older than the script allows? That is so when it is usual for most things: a single long pause is an outage,
    /// and somebody wants to hear of those.
    pub fn needs(&self) -> Option<Patience> {
        if self.rounds == 1 && self.until > self.late_after {
            let age = self.things.values().flatten().map(|visit| visit.age).max().unwrap_or(0);
            return Some(Patience { oldest: self.until + age + self.spare(), is_guess: true });
        }
        let mut long: Vec<i64> = self.things.values().filter_map(|visits| self.usually_gets(visits)).collect();
        long.sort();
        (long.len() * 2 > self.things.len()).then(|| Patience { oldest: long[long.len() / 2] + self.spare(), is_guess: false })
    }
    /// So old the numbers of one thing get before the next ones come, when at least half of the times that is too old.
    fn usually_gets(&self, visits: &[Visit]) -> Option<i64> {
        let mut all: Vec<i64> = visits.windows(2).map(|two| two[1].at - two[0].at + two[0].age).collect();
        if all.is_empty() {
            all.extend(visits.first().map(|visit| self.every + visit.age));
        }
        let long = all.iter().filter(|reached| **reached > self.late_after);
        (long.clone().count() * 2 >= all.len()).then(|| long.max().copied()).flatten()
    }
    /// Those who have not come for longer than this. They would be missing now.
    pub fn left(&self, oldest: i64) -> Vec<String> {
        self.who(|visits| visits.last().is_some_and(|last| self.until - last.at > oldest))
    }
    /// Those who came for the first time when the script had already come for longer than this.
    pub fn joined(&self, oldest: i64) -> Vec<String> {
        self.who(|visits| visits.first().is_some_and(|first| first.at > oldest))
    }
    /// Those of whom this is so: most of all things, and some have left while others have joined. Then being away is nothing special. Less
    /// than that can be a few outages.
    pub fn come_and_go(&self, oldest: i64) -> Option<Vec<String>> {
        let (left, joined) = (self.left(oldest), self.joined(oldest));
        let is_both = !left.is_empty() && !joined.is_empty();
        let all: BTreeSet<String> = left.into_iter().chain(joined).collect();
        (is_both && all.len() * 2 > self.things.len()).then(|| all.into_iter().collect())
    }
    fn who(&self, is_one: impl Fn(&[Visit]) -> bool) -> Vec<String> {
        self.things.iter().filter(|(_, visits)| is_one(visits)).map(|(name, _)| name.clone()).collect()
    }

    /// The looks forget the number of an earlier round as soon as its thing comes without it. So whoever has had one of these would miss
    /// it most of the time.
    pub fn seldom(&self) -> Vec<Seldom> {
        let all = self.numbers.iter().map(|(number, who)| {
            let of = who.keys().filter_map(|name| self.things.get(name)).map(Vec::len).sum();
            Seldom { number: number.clone(), came: who.values().sum(), of }
        });
        all.filter(|one| one.came * 2 < one.of).collect()
    }
    /// Those who never had this number.
    pub fn without(&self, number: &str) -> Vec<String> {
        let who = self.numbers.get(number);
        self.things.keys().filter(|name| !who.is_some_and(|who| who.contains_key(*name))).cloned().collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MINUTE: i64 = 60_000;
    const BEGIN: i64 = 1_800_000_000_000;
    /// A script that comes every five minutes, and is late after eleven. `rounds`: the minute of each round, and its lines. `@7` at the end
    /// of a line: its time is seven minutes before that round.
    fn habit(rounds: &[(i64, &str)], fields: &[&str]) -> Habit {
        let texts: Vec<(i64, String)> = rounds.iter().map(|(minute, lines)| {
            let came = BEGIN + minute * MINUTE;
            let dated = |line: &str| line.split_once(" @").map_or(line.to_owned(), |(line, age)| format!("{line} {}", came - age.parse::<i64>().unwrap() * MINUTE));
            (came, lines.split('\n').map(dated).collect::<Vec<_>>().join("\n"))
        }).collect();
        let rounds: Vec<Sent> = texts.iter().map(|(came, text)| Sent { came: *came, texts: vec![(text.as_bytes(), "ms")] }).collect();
        let (names, fields) = (["n".to_owned()], fields.iter().map(|name| (*name).to_owned()).collect::<Vec<_>>());
        habits(&crate::adapters::Influx, &rounds, (5 * MINUTE, 11 * MINUTE), &[Wanted { line: "d", thing_from: &names, fields: &fields }]).remove(0)
    }
    /// A round every five minutes until the hour is full. `lines`: of the round with this number.
    fn hour(lines: impl Fn(i64) -> String) -> Habit {
        let rounds: Vec<(i64, String)> = (0..=12).map(|n| (n * 5, lines(n))).collect();
        habit(&rounds.iter().map(|(minute, lines)| (*minute, lines.as_str())).collect::<Vec<_>>(), &[])
    }
    fn needs(habit: &Habit) -> Option<(i64, bool)> {
        habit.needs().map(|needs| (needs.oldest / MINUTE, needs.is_guess))
    }

    /// Finding: a line that comes once an hour was expected every five minutes.
    #[test]
    fn what_comes_seldom_is_given_more_time() {
        let hourly = |n: i64| if n % 12 == 0 { "d,n=a v=1\nd,n=b v=1\ne,n=a v=1" } else { "e,n=a v=1" }.to_owned();
        assert_eq!(needs(&hour(hourly)), Some((66, false)));
        // Not all at the same time, but each of them once an hour.
        assert_eq!(needs(&hour(|n| format!("d,n=k{} v=1", n % 6))), Some((36, false)));
        // Each five minutes is what the script says itself. And one long pause is an outage.
        assert_eq!(needs(&hour(|_| "d,n=a v=1".into())), None);
        assert_eq!(needs(&hour(|n| if (3..10).contains(&n) { "e,n=a v=1" } else { "d,n=a v=1" }.into())), None);
        // Their clock is ten minutes ahead. That makes no number younger than it is.
        assert_eq!(needs(&hour(|n| if n % 3 == 0 { "d,n=a v=1 @-10" } else { "e,n=a v=1" }.into())), Some((21, false)));
        // Most of them have to be like that.
        let mixed = |slow: i64| hour(move |n| (0..4).filter(|k| *k >= slow || n % 12 == 0).map(|k| format!("d,n=k{k} v=1")).collect::<Vec<_>>().join("\n"));
        assert_eq!([needs(&mixed(2)), needs(&mixed(3))], [None, Some((66, false))]);
    }
    #[test]
    fn what_came_only_once_is_a_guess() {
        let once = |at: i64| needs(&hour(move |n| if n == at { "d,n=a v=1\nd,n=b v=1" } else { "e,n=a v=1" }.into()));
        assert_eq!([once(0), once(6), once(12)], [Some((66, true)); 3]);
        // There were not enough rounds to know that. Each script begins like this.
        assert_eq!(needs(&habit(&[(0, "d,n=a v=1")], &[])), None);
        assert_eq!(needs(&habit(&[(0, "d,n=a v=1"), (5, "e,n=a v=1"), (11, "e,n=a v=1")], &[])), None);
        assert_eq!(needs(&habit(&[(0, "d,n=a v=1"), (6, "e,n=a v=1"), (12, "e,n=a v=1")], &[])), Some((18, true)));
    }
    /// Finding: the time in the line was never looked at, and the looks go by nothing else.
    #[test]
    fn a_time_that_is_old_already_when_it_comes_counts() {
        let aged = |age: i64| needs(&hour(move |_| format!("d,n=a v=1 @{age}")));
        assert_eq!([aged(0), aged(6), aged(7), aged(120)], [None, None, Some((18, false)), Some((131, false))]);
        assert_eq!(needs(&habit(&[(0, "d,n=a v=1 @7")], &[])), Some((18, false)));
        // A clock that is ahead makes nothing younger than new.
        assert_eq!(aged(-30), None);
        // The newest time of a thing is the one that the looks take.
        assert_eq!(needs(&hour(|_| "d,n=a v=1 @60\nd,n=a v=1 @0\nd,n=a v=1 @30".into())), None);
    }
    #[test]
    fn while_the_script_is_away_nobody_else_is() {
        let lines = "d,n=a v=1";
        let away = habit(&[(0, "d,n=a v=1\nd,n=b v=1"), (5, lines), (105, lines), (110, "d,n=a v=1\nd,n=c v=1")], &[]);
        assert_eq!((away.until, needs(&away)), (15 * MINUTE, None));
        assert_eq!((away.left(15 * MINUTE).len(), away.left(15 * MINUTE - 1), away.joined(15 * MINUTE - 1)), (0, vec!["b".to_owned()], vec!["c".to_owned()]));
        assert!(away.joined(15 * MINUTE).is_empty());
    }

    /// Finding: two small outages among 300 systems, and nobody was expected any more.
    #[test]
    fn a_few_outages_are_no_coming_and_going() {
        let all = |n: i64| (0..9).filter(move |k| !(*k == 7 && n < 4) && !(*k == 8 && n > 8)).map(|k| format!("d,n=k{k} v=1")).collect::<Vec<_>>().join("\n");
        let few = hour(all);
        assert_eq!((few.left(11 * MINUTE), few.joined(11 * MINUTE), few.come_and_go(11 * MINUTE)), (vec!["k8".to_owned()], vec!["k7".to_owned()], None));
        // Each job lasts three rounds.
        let jobs = hour(|n| (n..n + 3).map(|k| format!("d,n=j{k:02} v=1")).collect::<Vec<_>>().join("\n"));
        assert_eq!(jobs.things(), 15);
        assert_eq!(jobs.come_and_go(11 * MINUTE).map(|who| (who.len(), who[0].clone())), Some((15, "j00".into())));
        // Most have left and nobody has joined: that is an outage. And more systems than before are good news.
        assert_eq!(hour(|n| if n < 3 { "d,n=a v=1\nd,n=b v=1\nd,n=c v=1" } else { "d,n=a v=1" }.into()).come_and_go(11 * MINUTE), None);
        assert_eq!(hour(|n| if n > 9 { "d,n=a v=1\nd,n=b v=1\nd,n=c v=1" } else { "d,n=a v=1" }.into()).come_and_go(11 * MINUTE), None);
        // One has left and one has joined: with the third one that is most of them, with a fourth one it is half.
        let half = |others: &'static str| hour(move |n| format!("d,n={} v=1{others}", if n < 6 { "a" } else { "b" })).come_and_go(11 * MINUTE).is_some();
        assert_eq!([half("\nd,n=c v=1"), half("\nd,n=c v=1\nd,n=e v=1")], [true, false]);
    }

    #[test]
    fn a_number_that_is_not_there_most_of_the_time_is_seldom() {
        let seldom = |habit: &Habit| habit.seldom().into_iter().map(|one| format!("{} {}/{}", one.number, one.came, one.of)).collect::<Vec<_>>();
        // Who never had it says nothing about those who have it.
        assert_eq!(seldom(&hour(|_| "d,n=a v=1,w=1\nd,n=b v=1".into())), [""; 0]);
        let heat = |from: i64| hour(move |n| if n >= from { "d,n=a v=1\nd,n=a w=1\nd,n=b v=1" } else { "d,n=a v=1\nd,n=b v=1" }.into());
        assert_eq!((seldom(&heat(6)), seldom(&heat(7))), (vec![], vec!["w 6/13".to_owned()]));
        // Its own time is far behind the others.
        assert_eq!(seldom(&hour(|_| "d,n=a v=1 @1\nd,n=a w=1 @7".into())), [""; 0]);
        assert_eq!(seldom(&hour(|_| "d,n=a v=1 @1\nd,n=a w=1 @8".into())), ["w 0/13"]);
        assert_eq!(hour(|_| "d,n=a v=1,w=1\nd,n=b v=1\nd,n=c v=1".into()).without("w"), ["b", "c"]);
        assert_eq!(hour(|_| "d,n=a v=1".into()).without("x"), ["a"]);
    }
    #[test]
    fn only_lines_that_the_looks_can_use_count() {
        let long = "x".repeat(201);
        let odd = habit(&[(0, &format!("d,n=a v=1\nd,n={long} v=1\nd,m=b v=1\nd,n=c v=\ne,n=f v=1"))], &[]);
        assert_eq!(odd.things.keys().collect::<Vec<_>>(), ["a"]);
        // Only those with this number.
        let some = habit(&[(0, "d,n=a v=1,w=1\nd,n=b v=1\nd,n=c w=\"no\""), (5, "d,n=b v=1")], &["w"]);
        assert_eq!((some.things(), some.things.contains_key("a"), some.rounds), (1, true, 1));
    }
}
