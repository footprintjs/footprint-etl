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
    /// For each number who ever had it, and when.
    numbers: BTreeMap<String, BTreeMap<String, Came>>,
    /// Nobody looks at these, because their names cannot be used.
    strange: BTreeSet<String>,
}
/// A thing came in a round.
#[derive(Clone, Copy, Debug)]
struct Visit {
    at: i64,
    /// Its newest time, and so old that was when it came.
    time: i64,
    age: i64,
}
/// Counted in the visits of its thing. It was there, and as new as the rest.
#[derive(Clone, Copy, Debug)]
struct Came {
    /// Also when it was much older than the rest.
    first: usize,
    last: Option<usize>,
    times: usize,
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
    /// And so long their copies have to stay.
    pub keep: i64,
    pub because: Because,
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Because {
    /// The lines have shown it.
    Seen,
    /// They came only once in all this time, so this is a guess.
    CameOnce,
    /// They came again and again with the same old time. Nobody has seen how old that gets, so this is a guess, too.
    StoodStill,
    /// Their time is so long ago that it is hardly the time of a number. So this is only how old it is.
    LongAgo,
}
/// A number of somebody who has had it, and it was not there each time when this one came.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Lacks {
    pub who: String,
    pub number: String,
    /// So often it was there and as new as the rest, and so often it could have been, since it was there for the first time.
    pub came: usize,
    pub of: usize,
    /// It has not come for longer than the looks wait.
    pub has_stopped: bool,
}
/// A number that is not there most of the time, also for those who have had it. Or its time is much older than that of the others.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Seldom {
    pub number: String,
    pub came: usize,
    pub of: usize,
}

/// Nobody waits for a number for longer than this without having said so.
const LONG_AGO: i64 = 31 * 24 * 3_600_000;

/// One answer for each of `wanted`. `every` and `late_after`: of the script.
pub fn habits(database: &dyn Database, rounds: &[Sent], (every, late_after): (i64, i64), wanted: &[Wanted]) -> Vec<Habit> {
    let mut all: Vec<Habit> = wanted.iter().map(|_| Habit { every, late_after, ..Habit::default() }).collect();
    let moments = moments(rounds, (every, late_after));
    for (round, at) in rounds.iter().zip(moments.iter().copied()) {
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
                    let (name, can_be_used) = match thing(&row, one.thing_from) {
                        Thing::Named(name) => { let is = is_usable(&name); (name, is) }
                        Thing::Unclear => (one.thing_from.iter().filter_map(|label| row.label(label)).collect::<Vec<_>>().join(", "), false),
                        Thing::Nobody => continue,
                    };
                    if !can_be_used {
                        all[place].strange.insert(name);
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
            all[place].take(name, Visit { at, time: now.newest, age: round.came - now.newest }, now);
        }
    }
    all.iter_mut().for_each(|habit| habit.until = moments.last().copied().unwrap_or(0));
    all
}
/// When these rounds were, on a clock that stands still while the script itself stays away. Then nobody else can come either.
pub(super) fn moments(rounds: &[Sent], (every, late_after): (i64, i64)) -> Vec<i64> {
    let (mut at, mut before) = (0, None);
    rounds.iter().map(|round| {
        let since = before.replace(round.came).map_or(0, |before| round.came - before);
        at += if since > late_after { every } else { since };
        at
    }).collect()
}

impl Habit {
    /// After it should have come a script still has so much time until it is late.
    fn spare(&self) -> i64 {
        self.late_after - self.every
    }
    fn take(&mut self, name: String, visit: Visit, now: Now) {
        let spare = self.spare();
        let visits = self.things.entry(name.clone()).or_default();
        for (field, time) in now.numbers {
            let came = self.numbers.entry(field).or_default().entry(name.clone()).or_insert(Came { first: visits.len(), last: None, times: 0 });
            if now.newest - time <= spare {
                (came.last, came.times) = (Some(visits.len()), came.times + 1);
            }
        }
        visits.push(visit);
    }

    /// So many different things came.
    pub fn things(&self) -> usize {
        self.things.len()
    }
    /// Nobody looks at these. Their names are too long, or they could be two names, or there are signs in them that nobody can see.
    pub fn strange(&self) -> Vec<String> {
        self.strange.iter().cloned().collect()
    }
    /// Do healthy numbers get older than the script allows? That is so when it is usual for most things: a single long pause is an outage,
    /// and somebody wants to hear of those.
    pub fn needs(&self) -> Option<Patience> {
        if self.rounds == 1 && self.until > self.late_after {
            let age = self.things.values().flatten().map(|visit| visit.age).max().unwrap_or(0);
            return Some(self.patience(self.until + age, self.until, Because::CameOnce));
        }
        let mut long: Vec<(i64, i64, bool)> = self.things.values().filter_map(|visits| self.usually_gets(visits)).collect();
        long.sort();
        let (age, pause, _) = *long.get(long.len() / 2).filter(|_| long.len() * 2 > self.things.len())?;
        let stood_still = long.iter().filter(|(.., stood_still)| *stood_still).count() * 2 > long.len();
        Some(self.patience(age, pause, if stood_still { Because::StoodStill } else { Because::Seen }))
    }
    fn patience(&self, age: i64, pause: i64, because: Because) -> Patience {
        let (oldest, because) = match because {
            _ if age > LONG_AGO => (age, Because::LongAgo),
            // It can get much older than that. Twice as old is no more than a beginning.
            Because::StoodStill => (2 * age + self.spare(), because),
            _ => (age + self.spare(), because),
        };
        Patience { oldest, keep: pause + self.spare(), because }
    }
    /// The same for somebody who has said already after how long they are too old. A little less is no reason to say it again.
    pub fn needs_more_than(&self, oldest: i64) -> Option<Patience> {
        self.needs().filter(|needs| needs.oldest > oldest + self.spare() / 2)
    }
    /// So old the numbers of one thing get before the next ones come, when at least half of the times that is too old. Then the longest
    /// pause between two of its visits, and whether it came with the same time each time.
    fn usually_gets(&self, visits: &[Visit]) -> Option<(i64, i64, bool)> {
        let mut all: Vec<i64> = reached(visits).collect();
        if all.is_empty() {
            all.extend(visits.first().map(|visit| self.every + visit.age));
        }
        let long = all.iter().filter(|reached| **reached > self.late_after);
        let oldest = (long.clone().count() * 2 >= all.len()).then(|| long.max().copied()).flatten()?;
        let pause = visits.windows(2).map(|two| two[1].at - two[0].at).max().unwrap_or(self.every);
        Some((oldest, pause, visits.iter().all(|visit| visit.time == visits[0].time)))
    }
    /// Those whose numbers got older than this before the next ones came. They would have been missed in between. And what would be enough for
    /// all of them.
    pub fn got_older(&self, oldest: i64) -> Option<(Vec<String>, i64)> {
        let who = self.who(|visits| reached(visits).any(|reached| reached > oldest));
        let most = self.things.values().flat_map(|visits| reached(visits)).max()?;
        (!who.is_empty()).then(|| (who, most + self.spare()))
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
            Seldom { number: number.clone(), came: who.values().map(|came| came.times).sum(), of }
        });
        all.filter(|one| one.came * 2 < one.of).collect()
    }
    /// Whoever has had a number would have missed it each time when it was not there. Those who do not come any more have lost more than that.
    pub fn lacks(&self, oldest: i64) -> Vec<Lacks> {
        let of_one = |number: &String, who: &String, came: &Came| {
            let visits = self.things.get(who).filter(|visits| visits.last().is_some_and(|last| self.until - last.at <= oldest))?;
            let has_stopped = came.last.is_some_and(|last| self.until - visits[last].at > oldest);
            let of = visits.len() - came.first;
            (came.times < of).then(|| Lacks { who: who.clone(), number: number.clone(), came: came.times, of, has_stopped })
        };
        self.numbers.iter().flat_map(|(number, all)| all.iter().filter_map(move |(who, came)| of_one(number, who, came))).collect()
    }
    /// Those who never had this number.
    pub fn without(&self, number: &str) -> Vec<String> {
        let who = self.numbers.get(number);
        self.things.keys().filter(|name| !who.is_some_and(|who| who.contains_key(*name))).cloned().collect()
    }
}
/// So old its numbers had got when the next ones came.
fn reached(visits: &[Visit]) -> impl Iterator<Item = i64> {
    visits.windows(2).map(|two| two[1].at - two[0].at + two[0].age)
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
    /// After how many minutes, and is it a guess?
    fn needs(habit: &Habit) -> Option<(i64, bool)> {
        habit.needs().map(|needs| (needs.oldest / MINUTE, needs.because != Because::Seen))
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
        // The others have to be named. 66 minutes would be enough for them.
        let names = |all: &[&str]| all.iter().map(|name| (*name).to_owned()).collect::<Vec<_>>();
        assert_eq!(mixed(2).got_older(11 * MINUTE), Some((names(&["k0", "k1"]), 66 * MINUTE)));
        assert_eq!((mixed(2).got_older(60 * MINUTE), mixed(2).got_older(60 * MINUTE - 1).is_some()), (None, true));
        // Not the quickest of the slow ones, and not the slowest.
        let three = hour(|n| [(1, "d,n=a v=1"), (3, "d,n=b v=1"), (4, "d,n=c v=1"), (6, "d,n=e v=1")].iter().filter(|(every, _)| n % every == 0).map(|(_, line)| *line).collect::<Vec<_>>().join("\n"));
        assert_eq!((needs(&three), three.got_older(26 * MINUTE).unwrap()), (Some((26, false)), (names(&["e"]), 36 * MINUTE)));
        // Its pauses are not all the same. The longest of them is usual, too.
        let uneven = hour(|n| if [0, 3, 8, 12].contains(&n) { "d,n=a v=1" } else { "e,n=a v=1" }.into());
        assert_eq!(uneven.needs(), Some(Patience { oldest: 31 * MINUTE, keep: 31 * MINUTE, because: Because::Seen }));
        // Half of its pauses are long. With one more that is short it is less than half.
        let pauses = |short: i64| needs(&hour(move |n| if n % 4 == 0 && n < 9 || (9..9 + short).contains(&n) { "d,n=a v=1" } else { "e,n=a v=1" }.into()));
        assert_eq!([pauses(2), pauses(3)], [Some((26, false)), None]);
        // Three lines shortly after one another, once an hour: most of the time it looks quick.
        let bundle = hour(|n| if [0, 1, 2, 12].contains(&n) { "d,n=a v=1" } else { "e,n=a v=1" }.into());
        assert_eq!((needs(&bundle), bundle.got_older(11 * MINUTE)), (None, Some((names(&["a"]), 56 * MINUTE))));
    }
    #[test]
    fn what_came_only_once_is_a_guess() {
        let once = |at: i64| needs(&hour(move |n| if n == at { "d,n=a v=1\nd,n=b v=1" } else { "e,n=a v=1" }.into()));
        assert_eq!([once(0), once(6), once(12)], [Some((66, true)); 3]);
        // There were not enough rounds to know that. Each script begins like this.
        assert_eq!(needs(&habit(&[(0, "d,n=a v=1")], &[])), None);
        assert_eq!(needs(&habit(&[(0, "d,n=a v=1"), (5, "e,n=a v=1"), (11, "e,n=a v=1")], &[])), None);
        assert_eq!(needs(&habit(&[(0, "d,n=a v=1"), (6, "e,n=a v=1"), (12, "e,n=a v=1")], &[])), Some((18, true)));
        // It was old already when it came, so the next one will be, too.
        assert_eq!(needs(&habit(&[(0, "d,n=a v=1 @20"), (6, "e,n=a v=1"), (12, "e,n=a v=1")], &[])), Some((38, true)));
    }
    /// Finding: the time in the line was never looked at, and the looks go by nothing else.
    #[test]
    fn a_time_that_is_old_already_when_it_comes_counts() {
        let aged = |age: i64| needs(&hour(move |_| format!("d,n=a v=1 @{age}")));
        assert_eq!([aged(0), aged(6), aged(7), aged(120)], [None, None, Some((18, false)), Some((131, false))]);
        // It came once, so nobody knows whether the next one is newer.
        assert_eq!(habit(&[(0, "d,n=a v=1 @7")], &[]).needs(), Some(Patience { oldest: 30 * MINUTE, keep: 11 * MINUTE, because: Because::StoodStill }));
        // A clock that is ahead makes nothing younger than new.
        assert_eq!(aged(-30), None);
        // The newest time of a thing is the one that the looks take.
        assert_eq!(needs(&hour(|_| "d,n=a v=1 @60\nd,n=a v=1 @0\nd,n=a v=1 @30".into())), None);
    }
    /// Finding: the result of each night was sent every five minutes. It was called too old after a quarter of an hour.
    #[test]
    fn a_time_that_stands_still_says_nothing_about_the_next_one() {
        // `from`: so old it was at first. `changes`: after so many rounds there is a new one.
        let result = |from: i64, changes: i64| hour(move |n| format!("d,n=a v=1 @{}", if n < changes { from + n * 5 } else { (n - changes) * 5 }));
        let needs = |habit: &Habit| habit.needs().map(|needs| (needs.oldest / MINUTE, needs.keep / MINUTE, needs.because));
        assert_eq!(needs(&result(180, 99)), Some((486, 11, Because::StoodStill)));
        // After two hours there was a new one, and that was seen.
        assert_eq!(needs(&result(90, 6)), Some((126, 11, Because::Seen)));
        // One of two stands still. That is not most of them.
        let both = |others: &'static str| hour(move |n| format!("d,n=a v=1 @{}\nd,n=b v=1 @60{others}", 60 + n * 5)).needs().map(|needs| needs.because);
        assert_eq!([both(""), both("\nd,n=c v=1 @60")], [Some(Because::Seen); 2]);
        // It is from five weeks ago. Nobody waits that long by accident.
        let week = 7 * 24 * 60;
        assert_eq!(needs(&result(5 * week, 99)).map(|(.., because)| because), Some(Because::LongAgo));
        assert_eq!(needs(&result(2 * week, 99)).map(|(.., because)| because), Some(Because::StoodStill));
    }
    /// Finding: `learn` had counted this, and said nothing.
    #[test]
    fn whoever_lacks_a_number_now_and_then_is_named() {
        let lacks = |habit: &Habit| habit.lacks(11 * MINUTE).into_iter().map(|one| format!("{} of {} {}/{}{}", one.number, one.who, one.came, one.of, if one.has_stopped { " stopped" } else { "" })).collect::<Vec<_>>();
        let heat = |is_there: fn(i64) -> bool| hour(move |n| format!("d,n=a v=1{}\nd,n=b v=1,w=1\nd,n=c v=1", if is_there(n) { ",w=1" } else { "" }));
        assert_eq!(lacks(&heat(|_| true)), [""; 0]);
        assert_eq!(lacks(&heat(|n| n % 12 == 0)), ["w of a 2/13"]);
        assert_eq!(lacks(&heat(|n| n != 3)), ["w of a 12/13"]);
        // It is new, and since then it is there each time.
        assert_eq!(lacks(&heat(|n| n > 8)), [""; 0]);
        // For ten minutes it can come again. After that nobody waits any more.
        assert_eq!([lacks(&heat(|n| n < 11)), lacks(&heat(|n| n < 10))], [["w of a 11/13"], ["w of a 10/13 stopped"]]);
        let last_ten_minutes_ago = heat(|n| n < 11);
        assert_eq!([10 * MINUTE, 10 * MINUTE - 1].map(|oldest| last_ten_minutes_ago.lacks(oldest)[0].has_stopped), [false, true]);
        // All of "a" has stopped coming, and that is more than its number.
        assert_eq!(lacks(&hour(|n| if n < 7 { format!("d,n=a v=1{}", if n < 3 { ",w=1" } else { "" }) } else { "e,n=a v=1".into() })), [""; 0]);
        // It is always much older than the rest.
        assert_eq!(lacks(&hour(|_| "d,n=a v=1 @1\nd,n=a w=1 @8".into())), ["w of a 0/13"]);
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
        let odd = habit(&[(0, &format!("d,n=a v=1\nd,n={long} v=1\nd,m=b v=1\nd,n=c v=1e300\nd,n=g v=\ne,n=f v=1"))], &[]);
        assert_eq!(odd.things.keys().collect::<Vec<_>>(), ["a", "c"]);
        assert_eq!(odd.strange(), [long]);
        // With two labels this could be two names. And whoever has only one of them has no name either.
        let rounds = [Sent { came: BEGIN, texts: vec![(b"d,n=a,m=b v=1\nd,n=x\\ /\\ y,m=b v=1\nd,n=z v=1", "ms")] }];
        let two = habits(&crate::adapters::Influx, &rounds, (5 * MINUTE, 11 * MINUTE), &[Wanted { line: "d", thing_from: &["n".into(), "m".into()], fields: &[] }]).remove(0);
        assert_eq!((two.things.keys().map(String::as_str).collect::<Vec<_>>(), two.strange()), (vec!["a / b"], vec!["x / y, b".to_owned(), "z".into()]));
        // That one of "c" is none that we can save.
        assert_eq!(odd.without("v"), ["c"]);
        // Only those with this number.
        let some = habit(&[(0, "d,n=a v=1,w=1\nd,n=b v=1\nd,n=c w=\"no\""), (5, "d,n=b v=1")], &["w"]);
        assert_eq!((some.things(), some.things.contains_key("a"), some.rounds), (1, true, 1));
    }
}
