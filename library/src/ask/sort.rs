//! From the lines of an answer to a reading: for each thing and each value a number, or what is
//! wrong with it. Nothing falls under the table: whatever is left out is counted.
use super::{Answer, Expected, Field, Line, Stamp};
use crate::facts::{Crowd, Member, Reading, State, Thing};
use crate::names::is_usable;
use crate::reasons::{Fact, Facts, Gap, Kind};
use crate::shape::{Keep, Source, Things};
use std::cmp::Reverse;
use std::collections::HashMap;
use std::sync::Arc;

/// How far from now the time of a number may be, in thousandths of a second.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Age {
    pub oldest: i64,
    pub ahead: i64,
}

/// `now`: when the answer came, on the clock on the wall, in thousandths of a second.
pub fn sort(answer: Answer, source: &Source, expected: &Expected, age: Age, now: i64) -> Reading {
    let clock = Clock { age, now };
    let mut lines: Vec<Dated> = answer.lines.iter().map(|line| clock.dated(line)).collect();
    // The order of their names. Lines about the same thing stay in the order in which they came.
    lines.sort_by(|a, b| a.line.thing.cmp(&b.line.thing));
    let all: Vec<&[Dated]> = lines.chunk_by(|a, b| a.line.thing == b.line.thing).collect();
    // Nobody can be new under this name any more, so nobody looks at it either.
    let is_gone = |name: &str| matches!(&source.things, Things::Learned { gone } if gone.iter().any(|g| g == name));
    if expected.names.is_empty() && let Some(why) = nobody_of_them(&all, age, is_gone) {
        return why.into();
    }
    let why_not = |name: &str| answer.whole.why_not(name, now.saturating_sub(age.oldest));
    let reading = match &source.things {
        // Nobody knows who of them is missing, so nobody can say how many there are.
        Things::ComeAndGo(_) if answer.missed.is_some() => Gap::from(answer.missed.unwrap_or(Kind::NotThere)).into(),
        Things::ComeAndGo(keep) => crowd(&all, source.values.len(), keep),
        Things::Learned { .. } => list(&all, source.values.len(), (expected, &why_not), age, |lines| {
            let name = &lines[0].line.thing;
            let is_there = || answer.sent.binary_search(name).is_ok() && !lines.iter().all(|l| l.is_ours());
            is_usable(name) && !is_gone(name) && (lines.iter().any(Dated::is_good) || is_there())
        }),
        Things::Listed(_) => list(&all, source.values.len(), (expected, &why_not), age, |_| false),
    };
    match answer.missed {
        Some(missed) => ours(reading, missed),
        None => reading,
    }
}
/// Whatever is missing can be in what we lack ourselves. So that is the reason, and not that it did not come.
fn ours(mut reading: Reading, missed: Kind) -> Reading {
    let change = |state: &mut State| {
        if matches!(state, State::Gap(gap) if matches!(gap.trouble.kind, Kind::NoLines | Kind::NotThere | Kind::NoValue | Kind::Old)) {
            *state = State::Gap(missed.into());
        }
    };
    change(&mut reading.state);
    for thing in &mut reading.things {
        change(&mut thing.state);
        thing.values.iter_mut().for_each(change);
    }
    reading
}

/// Lines came about somebody, and not one of them can be used. Nobody is known who could have a gap because of it, and "nobody is
/// there" would be wrong. So the source itself has it. What a transform of ours left out was there, and it is right that it is gone.
fn nobody_of_them(all: &[&[Dated]], age: Age, is_gone: impl Fn(&str) -> bool) -> Option<Gap> {
    let of_somebody = all.iter().filter(|lines| is_usable(&lines[0].line.thing) && !is_gone(&lines[0].line.thing));
    let lines: Vec<Dated> = of_somebody.flat_map(|lines| lines.iter().copied()).collect();
    (!lines.is_empty() && !lines.iter().any(|line| line.is_good() || line.is_left_out())).then(|| why_not(&lines, age))
}

/// When the answer came, and how far from that the time of a number may be.
#[derive(Clone, Copy)]
pub(crate) struct Clock {
    pub age: Age,
    pub now: i64,
}
impl Clock {
    pub fn dated(self, line: &Line) -> Dated<'_> {
        Dated { when: self.when(line.time), line }
    }
    fn when(self, time: Stamp) -> When {
        let time = match time {
            Stamp::None => self.now,
            Stamp::Unreadable => return When::Unreadable,
            Stamp::At(time) => time,
        };
        match self.now.saturating_sub(time) {
            off if off > self.age.oldest => When::Old(off),
            off if off < -self.age.ahead => When::Ahead(-off),
            _ => When::Good(time),
        }
    }
    /// The newer of two times. A line without a time is from now, and nothing is newer. A time that has not come yet is worse than
    /// any that has, and worst is one that nobody can read.
    pub fn better(self, a: Stamp, b: Stamp) -> Stamp {
        if self.rank(a) >= self.rank(b) { a } else { b }
    }
    pub fn worse(self, a: Stamp, b: Stamp) -> Stamp {
        if self.rank(a) <= self.rank(b) { a } else { b }
    }
    fn rank(self, time: Stamp) -> (u8, i64) {
        match (time, self.when(time)) {
            (Stamp::None, _) => (3, 0),
            (Stamp::At(time), When::Ahead(_)) => (1, time.saturating_neg()),
            (Stamp::At(time), _) => (2, time),
            (Stamp::Unreadable, _) => (0, 0),
        }
    }
}

#[derive(Clone, Copy)]
pub(crate) struct Dated<'a> {
    line: &'a Line,
    when: When,
}
/// Is its time good? With the thousandths of a second it is away from now.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum When {
    Good(i64),
    Old(i64),
    Ahead(i64),
    Unreadable,
}
impl Dated<'_> {
    /// A line that may have numbers for now.
    fn is_good(&self) -> bool {
        matches!(self.when, When::Good(_)) && self.line.why.is_none()
    }
    /// Our transform has left it out, or made it up.
    fn is_ours(&self) -> bool {
        matches!(self.line.why, Some(Kind::TransformLeftOut | Kind::TransformNewName))
    }
    /// It came just now, and then our transform left it out.
    fn is_left_out(&self) -> bool {
        matches!(self.when, When::Good(_)) && self.line.why == Some(Kind::TransformLeftOut)
    }
}
/// What our transform left out stands next to what it gave back, only to say what got lost. So it is no line more.
fn counted<'a>(lines: &'a [Dated<'a>]) -> impl Iterator<Item = &'a Dated<'a>> {
    let mark = |l: &Dated| l.line.why == Some(Kind::TransformLeftOut);
    let only_marks = lines.iter().all(mark);
    lines.iter().filter(move |l| only_marks || !mark(l))
}

/// `why_not`: why nobody can say so far what this one never had.
fn list(all: &[&[Dated]], values: usize, (expected, why_not): (&Expected, &dyn Fn(&str) -> Option<Kind>), age: Age, may_learn: impl Fn(&[Dated]) -> bool) -> Reading {
    if all.is_empty() {
        return Gap::from(Kind::NoLines).into();
    }
    let name = |lines: &&[Dated]| lines[0].line.thing.clone();
    let (known, strangers): (Vec<&&[Dated]>, Vec<_>) = all.iter().partition(|lines| expected.place(&lines[0].line.thing).is_some());
    let (new, others): (Vec<&&[Dated]>, Vec<_>) = strangers.into_iter().partition(|lines| may_learn(lines));
    let from_another_time = known.iter().chain(&new).flat_map(|lines| counted(lines)).filter(|l| !matches!(l.when, When::Good(_))).count();
    let not_used = from_another_time + others.iter().map(|lines| counted(lines).count()).sum::<usize>();
    let count = Facts::default()
        .with(Fact::Came, all.len() as i64)
        .with(Fact::Expected, expected.names.len() as i64)
        .with(Fact::NotOnTheList, others.len() as i64);
    let known = expected.names.iter().map(|name| match all.binary_search_by(|lines| lines[0].line.thing.cmp(name)) {
        Ok(at) => thing(name.clone(), all[at], values, age),
        Err(_) => Thing { name: name.clone(), state: State::Gap(Gap::new(Kind::NotThere, count.clone())), values: vec![] },
    });
    let mut things: Vec<_> = known.chain(new.into_iter().map(|lines| thing(name(lines), lines, values, age))).collect();
    expected.never_had(&mut things, why_not);
    let there = things.iter().filter(|t| matches!(t.state, State::Number(_))).count();
    Reading { state: State::Number(there as i64), things, crowd: None, not_used: not_used as i64 }
}

fn thing(name: Arc<str>, lines: &[Dated], values: usize, age: Age) -> Thing {
    if lines.iter().any(Dated::is_good) {
        let values = (0..values)
            .map(|n| match value(lines, n) {
                Ok(number) => State::Number(number),
                Err(kind) => State::Gap(Gap::new(kind, facts(kind, lines, n, age))),
            })
            .collect();
        return Thing { name, state: State::Number(1), values };
    }
    Thing { name, state: State::Gap(why_not(lines, age)), values: vec![] }
}
/// None of these lines can be used.
fn why_not(lines: &[Dated], age: Age) -> Gap {
    // Whatever we lost ourselves is not the fault of the source. Then its own word. Then what is most surprising.
    let ours = lines.iter().any(Dated::is_left_out).then_some(Kind::TransformLeftOut);
    let said = lines.iter().filter(|l| matches!(l.when, When::Good(_))).find_map(|l| l.line.why);
    let ahead = lines.iter().any(|l| matches!(l.when, When::Ahead(_)));
    let old = lines.iter().any(|l| matches!(l.when, When::Old(_)));
    let kind = ours.or(said).unwrap_or(if ahead { Kind::AheadOfUs } else if old { Kind::Old } else { Kind::NoTime });
    Gap::new(kind, off(kind, lines.iter(), age))
}

/// The newest number of this value. Lines of one series: the last one counts. Several series have to agree.
pub(crate) fn value(lines: &[Dated], n: usize) -> Result<i64, Kind> {
    /// What the newest lines of one series say. Nothing: two of them do not agree.
    struct Newest<'a> {
        series: Option<&'a str>,
        time: i64,
        says: Option<Field>,
    }
    let mut all: Vec<Newest> = vec![];
    // Only where one thing has very many lines. For a few it is faster to look at each of them.
    let mut places = (lines.len() > 50).then(HashMap::new);
    for dated in lines.iter().filter(|l| l.is_good()) {
        let (When::Good(time), field) = (dated.when, dated.line.values.get(n).copied().unwrap_or(Field::NotThere)) else { continue };
        if field == Field::NotThere {
            continue;
        }
        let series = dated.line.series.as_deref();
        let place = match &mut places {
            Some(places) => Some(*places.entry(series).or_insert(all.len())),
            None => all.iter().position(|newest| newest.series == series),
        };
        match place.and_then(|place| all.get_mut(place)) {
            None => all.push(Newest { series, time, says: Some(field) }),
            // Whatever older lines said, and whether they agreed, does not count any more.
            Some(newest) if time > newest.time => (newest.time, newest.says) = (time, Some(field)),
            Some(newest) if time == newest.time && newest.says != Some(field) => newest.says = None,
            Some(_) => (),
        }
    }
    let Some(first) = all.first() else {
        let lost = |what: fn(&Field) -> bool| lines.iter().filter(|l| l.is_left_out()).any(|l| l.line.values.get(n).is_some_and(what));
        if lost(|field| matches!(field, Field::Number(_) | Field::NotMade)) {
            return Err(Kind::TransformGaveNone);
        } else if lost(|field| *field == Field::NoNumber) {
            return Err(Kind::NoNumber);
        }
        let was_there = |l: &Dated| matches!(l.when, When::Old(_)) && matches!(l.line.values.get(n), Some(Field::Number(_)));
        return Err(if lines.iter().any(was_there) { Kind::Old } else { Kind::NoValue });
    };
    match first.says {
        Some(field) if all.iter().all(|newest| newest.says == first.says) => match field {
            Field::Number(number) => Ok(number),
            Field::NotMade => Err(Kind::TransformGaveNone),
            Field::Packed => Err(Kind::Packed),
            Field::NotRead => Err(Kind::NotNoted),
            Field::NoNumber | Field::NotThere => Err(Kind::NoNumber),
        },
        _ => Err(Kind::Different),
    }
}

/// What was seen, for one value without a number.
fn facts(kind: Kind, lines: &[Dated], n: usize, age: Age) -> Facts {
    let field = |l: &Dated| l.line.values.get(n).copied().unwrap_or(Field::NotThere);
    match kind {
        Kind::Old => off(kind, lines.iter().filter(|l| matches!(field(l), Field::Number(_))), age),
        Kind::Different => Facts::default().with(Fact::Lines, lines.iter().filter(|l| l.is_good() && field(l) != Field::NotThere).count() as i64),
        _ => Facts::default(),
    }
}
/// How far away the nearest time was, and how far it may be.
fn off<'a>(kind: Kind, lines: impl Iterator<Item = &'a Dated<'a>>, age: Age) -> Facts {
    let seconds = |ms: i64| ms.div_euclid(1000);
    match kind {
        Kind::Old => {
            let nearest = lines.filter_map(|l| if let When::Old(off) = l.when { Some(off) } else { None }).min();
            Facts::default().with(Fact::AgeS, seconds(nearest.unwrap_or(0))).with(Fact::LimitS, seconds(age.oldest))
        }
        Kind::AheadOfUs => {
            let nearest = lines.filter_map(|l| if let When::Ahead(off) = l.when { Some(off) } else { None }).min();
            Facts::default().with(Fact::AheadS, seconds(nearest.unwrap_or(0))).with(Fact::LimitS, seconds(age.ahead))
        }
        _ => Facts::default(),
    }
}

fn crowd(all: &[&[Dated]], values: usize, keep: &Keep) -> Reading {
    let (mut crowd, mut not_used) = (Crowd::default(), 0);
    for lines in all {
        let good = if is_usable(&lines[0].line.thing) { lines.iter().filter(|l| l.is_good()).count() } else { 0 };
        // Without a good line all of them are not used. Otherwise all but the good ones.
        not_used += (counted(lines).count() - good) as i64;
        if good > 0 {
            crowd.members.push(Member { name: lines[0].line.thing.clone(), values: (0..values).map(|n| value(lines, n)).collect(), kept: keep.most.is_none() });
        }
    }
    let most = keep.most.unwrap_or(0);
    if crowd.members.len() <= most {
        crowd.members.iter_mut().for_each(|m| m.kept = true);
    } else if most > 0 {
        for ranking in &keep.by {
            // The members stand in the order of their names, so for equal ones the place decides.
            let mut order: Vec<_> = crowd.members.iter().enumerate().map(|(place, m)| (Reverse(score(m, ranking)), place)).collect();
            order.select_nth_unstable(most - 1);
            for (_, place) in &order[..most] {
                crowd.members[*place].kept = true;
            }
        }
    }
    Reading { state: State::Number(crowd.members.len() as i64), things: vec![], crowd: Some(crowd), not_used }
}
/// Without any number it comes last.
fn score(member: &Member, ranking: &[usize]) -> Option<i128> {
    ranking.iter().filter_map(|n| member.values[*n].ok()).map(i128::from).reduce(|a, b| a + b)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ask::Whole;
    use crate::reasons::Trouble;
    use crate::shape;

    const NOW: i64 = 1_000_000_000;
    const AGE: Age = Age { oldest: 600_000, ahead: 5_000 };
    fn source(things: Things) -> Source {
        let value = |name: &str| shape::Value { name: name.into(), what: String::new(), unit: String::new(), decimals: 0 };
        Source { name: "s".into(), things, values: vec![value("a"), value("b")] }
    }
    fn line(thing: &str, off: i64, a: Field, b: Field) -> Line {
        Line { thing: thing.into(), series: None, time: Stamp::At(NOW + off), why: None, values: vec![a, b] }
    }
    use Field::{NoNumber, NotThere, Number as N};
    fn listed(names: &[&str], lines: Vec<Line>) -> Reading {
        sort(Answer::of(lines), &source(Things::Listed(vec![])), &names.into(), AGE, NOW)
    }
    /// One word for each state.
    fn short(state: &State) -> String {
        match state {
            State::Number(n) => n.to_string(),
            State::Gap(Gap { trouble: Trouble { kind, .. }, facts }) => format!("{} {}", kind.word(), facts.iter().map(|(n, v)| format!("{n}={v}")).collect::<Vec<_>>().join(" ")).trim().into(),
        }
    }
    fn shown(reading: &Reading) -> Vec<String> {
        let things = reading.things.iter().map(|t| format!("{}: {} [{}]", t.name, short(&t.state), t.values.iter().map(short).collect::<Vec<_>>().join(", ")));
        std::iter::once(short(&reading.state)).chain(things).collect()
    }

    /// Something more came, and we could not keep it. What is there counts, and for the rest nobody else is to blame.
    #[test]
    fn what_we_lack_ourselves_is_not_said_to_be_missing_in_the_answer() {
        let answer = |lines| Answer { lines, missed: Some(Kind::NotKept), ..Answer::default() };
        let lines = vec![line("a", 0, N(1), NotThere), line("b", -700_500, N(1), N(1)), line("d", 0, N(1), NoNumber)];
        let listed = |lines| shown(&sort(answer(lines), &source(Things::Listed(vec![])), &["a", "b", "c", "d"][..].into(), AGE, NOW));
        assert_eq!(listed(lines.clone()), ["2", "a: 1 [1, not_kept]", "b: not_kept []", "c: not_kept []", "d: 1 [1, no_number]"]);
        assert_eq!(listed(vec![])[0], "not_kept");
        // Nobody ever had the second number of "a", and "d" had it once. Whatever we lack can be "never" only for somebody of whom a
        // whole answer has shown it.
        let learned = |is_shown: bool| Expected::learned(["a", "d"].map(Into::into).into(), [((0, 1), is_shown.then_some(Kind::NeverHad))].into(), vec![true, true], [].into());
        let lines = vec![line("a", 0, N(1), NotThere), line("d", 0, N(1), NotThere), line("n", 0, N(1), NotThere)];
        let of = |is_shown, missed, lacks: &[(i64, Kind)]| {
            let all = Answer { missed, whole: Whole { lacks: lacks.to_vec(), ..Whole::default() }, ..Answer::of(lines.clone()) };
            shown(&sort(all, &source(Things::Learned { gone: vec![] }), &learned(is_shown), AGE, NOW))[1..].join(" ")
        };
        let not_kept = [(NOW, Kind::NotKept), (NOW, Kind::Packed)];
        assert_eq!(of(false, None, &[]), "a: 1 [1, never_had] d: 1 [1, no_value] n: 1 [1, never_had]");
        assert_eq!(of(false, Some(Kind::NotKept), &not_kept), "a: 1 [1, not_kept] d: 1 [1, not_kept] n: 1 [1, not_kept]");
        assert_eq!(of(true, Some(Kind::NotKept), &not_kept), "a: 1 [1, never_had] d: 1 [1, not_kept] n: 1 [1, not_kept]");
        // That was some rounds ago. A number of then would still count, and a moment later it would not.
        assert_eq!(of(false, None, &[(NOW - AGE.oldest, Kind::NotKept)]), "a: 1 [1, not_kept] d: 1 [1, no_value] n: 1 [1, not_kept]");
        assert_eq!(of(false, None, &[(NOW - AGE.oldest - 1, Kind::NotKept)]), "a: 1 [1, never_had] d: 1 [1, no_value] n: 1 [1, never_had]");
        // Nobody waits for what we do not unpack. But whoever had a number is missed, as always.
        assert_eq!(of(false, None, &not_kept[1..]), "a: 1 [1, packed] d: 1 [1, no_value] n: 1 [1, packed]");
        assert_eq!(of(true, None, &not_kept[1..]), "a: 1 [1, never_had] d: 1 [1, no_value] n: 1 [1, packed]");
        let lines = vec![line("a", 0, N(1), NotThere)];
        // Nobody knows who of those that come and go is missing, so there is no number at all.
        assert_eq!(shown(&sort(answer(lines), &source(Things::ComeAndGo(Keep::default())), &Expected::default(), AGE, NOW)), ["not_kept"]);
    }

    /// Its clock is two hours behind from the very beginning. In a database that could be somebody who is long gone.
    #[test]
    fn whoever_was_sent_just_now_is_there_whatever_its_clock_says() {
        let of = |sent: &[&str], lines: &[Line], gone: &[&str]| {
            let answer = Answer { lines: lines.to_vec(), sent: sent.iter().map(|name| (*name).into()).collect(), ..Answer::default() };
            let things = Things::Learned { gone: gone.iter().map(|name| (*name).into()).collect() };
            shown(&sort(answer, &source(things), &["a"][..].into(), AGE, NOW))
        };
        let lines = [line("a", 0, N(1), N(1)), line("b", -7_200_000, N(1), N(1))];
        assert_eq!(of(&["a", "b"], &lines, &[]), ["1", "a: 1 [1, 1]", "b: old age_s=7200 limit_s=600 []"]);
        assert_eq!(of(&["a"], &lines, &[]).len(), 2);
        assert_eq!(of(&["a", "b"], &lines, &["b"]).len(), 2);
        // What our own transform left out is not missing.
        let left_out = [lines[0].clone(), Line { why: Some(Kind::TransformLeftOut), ..lines[1].clone() }];
        assert_eq!(of(&["a", "b"], &left_out, &[]).len(), 2);
    }

    #[test]
    fn each_expected_thing_is_there_or_a_gap() {
        let reading = listed(&["n0", "n1", "n2", "n3", "n4", "n5"], vec![
            line("n0", 0, NotThere, N(1)),
            line("n1", 0, N(1), NoNumber),
            line("n3", -700_500, N(1), N(1)),
            line("n4", 6_000, N(1), N(1)),
            Line { time: Stamp::Unreadable, ..line("n5", 0, N(1), N(1)) },
            line("x", 0, N(1), N(1)),
        ]);
        assert_eq!(shown(&reading), [
            "2",
            "n0: 1 [no_value, 1]",
            "n1: 1 [1, no_number]",
            "n2: not_there came=6 expected=6 not_on_the_list=1 []",
            "n3: old age_s=700 limit_s=600 []",
            "n4: ahead_of_us ahead_s=6 limit_s=5 []",
            "n5: no_time []",
        ]);
    }

    /// Nothing falls under the table, also when nobody is missing.
    #[test]
    fn how_many_lines_were_not_used_is_counted() {
        let not_used = |lines: Vec<Line>| listed(&["n1", "n2"], lines).not_used;
        let both = [line("n1", 0, N(1), N(1)), line("n2", 0, N(1), N(1))];
        let and = |more: Vec<Line>| both.iter().cloned().chain(more).collect::<Vec<_>>();
        assert_eq!(not_used(and(vec![])), 0);
        // One that nobody asked for, with two lines, and one without a name that can be read.
        assert_eq!(not_used(and(vec![line("x", 0, N(1), N(1)), line("x", -1, N(1), N(1)), line("", 0, N(1), N(1))])), 3);
        // From another time. An older line that is still good was looked at, and so was one that says why.
        let said = Line { why: Some(Kind::SaidRefused), ..line("n1", 0, NotThere, NotThere) };
        assert_eq!(not_used(and(vec![line("n1", -700_000, N(1), N(1)), Line { time: Stamp::Unreadable, ..line("n1", 0, N(1), N(1)) }, line("n1", -9, N(1), N(1)), said])), 2);
        // Whoever is learned right now is used.
        let learned = sort(Answer::of(and(vec![line("x", 0, N(1), N(1))])), &source(Things::Learned { gone: vec!["n1".into()] }), &["n2"][..].into(), AGE, NOW);
        assert_eq!((learned.state, learned.not_used), (State::Number(2), 1));
    }

    #[test]
    fn the_newest_line_with_the_value_counts() {
        let reading = listed(&["n"], vec![line("n", -1, N(5), N(7)), line("n", -3, N(4), N(6)), line("n", 0, N(8), NotThere)]);
        assert_eq!(shown(&reading), ["1", "n: 1 [8, 7]"]);
        // Only an old line has the second value.
        let reading = listed(&["n"], vec![line("n", 0, N(5), NotThere), line("n", -900_000, N(4), N(6))]);
        assert_eq!(shown(&reading), ["1", "n: 1 [5, old age_s=900 limit_s=600]"]);
    }

    #[test]
    fn two_lines_that_do_not_agree_are_no_number() {
        let disc = |name: &str, off: i64, a: Field| Line { series: Some(name.into()), ..line("n", off, a, N(1)) };
        assert_eq!(shown(&listed(&["n"], vec![line("n", 0, N(5), N(1)), line("n", 0, N(6), N(1))])), ["1", "n: 1 [different lines=2, 1]"]);
        // Two discs. Also when one of them is newer, nobody can know which one is meant.
        assert_eq!(shown(&listed(&["n"], vec![disc("a", 0, N(5)), disc("b", -1, N(6))])), ["1", "n: 1 [different lines=2, 1]"]);
        assert_eq!(shown(&listed(&["n"], vec![disc("a", 0, N(5)), disc("b", -1, N(5))])), ["1", "n: 1 [5, 1]"]);
    }

    /// What two older lines said about each other does not matter any more, in whatever order they come.
    #[test]
    fn a_newer_line_ends_an_old_disagreement() {
        let mut lines = vec![line("n", -2, N(5), N(1)), line("n", -2, N(6), N(1)), line("n", 0, N(7), N(1))];
        for _ in 0..3 {
            lines.rotate_left(1);
            assert_eq!(shown(&listed(&["n"], lines.clone())), ["1", "n: 1 [7, 1]"]);
        }
        // Here the newest two do not agree, and an older one agrees with one of them.
        let mut lines = vec![line("n", -2, N(5), N(1)), line("n", 0, N(5), N(1)), line("n", 0, N(6), N(1))];
        for _ in 0..3 {
            lines.rotate_left(1);
            assert_eq!(shown(&listed(&["n"], lines.clone())), ["1", "n: 1 [different lines=3, 1]"]);
        }
    }

    #[test]
    fn a_line_may_say_itself_why_it_has_no_number() {
        let said = Line { why: Some(Kind::SaidRefused), ..line("n", 0, NotThere, NotThere) };
        assert_eq!(shown(&listed(&["n"], vec![said])), ["0", "n: said_refused []"]);
        assert_eq!(shown(&listed(&["n"], vec![])), ["no_lines"]);
    }

    /// One number of a line can be missing for another reason than the others.
    #[test]
    fn a_number_says_itself_why_nobody_knows_it() {
        let reading = shown(&listed(&["n"], vec![line("n", 0, Field::Packed, Field::NotRead)]));
        assert_eq!(reading, ["1", "n: 1 [packed, not_noted]"]);
    }

    #[test]
    fn whoever_came_once_is_learned_unless_it_is_gone() {
        let learned = source(Things::Learned { gone: vec!["old".into()] });
        let lines = ["b", "a", "old", "bad\u{7}name"].map(|n| line(n, 0, N(1), N(2))).to_vec();
        let reading = sort(Answer::of(lines), &learned, &["c"][..].into(), AGE, NOW);
        assert_eq!(shown(&reading), ["2", "c: not_there came=4 expected=1 not_on_the_list=2 []", "a: 1 [1, 2]", "b: 1 [1, 2]"]);
    }

    /// Whoever is new and has no good line yet is a stranger, and nobody who has to come from now on.
    #[test]
    fn nobody_is_learned_from_a_line_that_is_no_good() {
        let learned = source(Things::Learned { gone: vec![] });
        let refused = Line { why: Some(Kind::SaidRefused), ..line("refused", 0, NotThere, NotThere) };
        let lines = vec![line("a", 0, N(1), N(2)), line("old", -700_000, N(1), N(2)), line("ahead", 60_000, N(1), N(2)), refused];
        let reading = sort(Answer::of(lines), &learned, &["c"][..].into(), AGE, NOW);
        assert_eq!(shown(&reading), ["1", "c: not_there came=4 expected=1 not_on_the_list=3 []", "a: 1 [1, 2]"]);
    }

    /// "Nobody is there" would be wrong: somebody came. But nobody has a place yet where the reason could stand.
    #[test]
    fn when_lines_came_and_none_can_be_used_the_source_has_the_reason() {
        let learned = source(Things::Learned { gone: vec!["gone".into()] });
        let reading = |lines: Vec<Line>| shown(&sort(Answer::of(lines), &learned, &Expected::default(), AGE, NOW));
        let old = || line("a", -700_000, N(1), N(2));
        assert_eq!(reading(vec![old()]), ["old age_s=700 limit_s=600"]);
        assert_eq!(reading(vec![line("gone", -700_000, N(1), N(2))]), ["0"]);
        assert_eq!(reading(vec![old(), line("b", 0, N(1), N(2))]), ["1", "b: 1 [1, 2]"]);
        // It was there, and a transform of ours did not want it.
        let left_out = || Line { why: Some(Kind::TransformLeftOut), ..line("b", 0, NotThere, NotThere) };
        assert_eq!(reading(vec![old(), left_out()]), ["0"]);
    }

    #[test]
    fn a_ranking_by_two_values_goes_by_their_sum() {
        let keep = Keep { most: Some(1), by: vec![vec![0, 1]], add_up: vec![] };
        let lines = vec![line("a", 0, N(9), N(1)), line("b", 0, N(1), N(10)), line("c", 0, N(10), NoNumber)];
        let crowd = sort(Answer::of(lines), &source(Things::ComeAndGo(keep)), &Expected::default(), AGE, NOW).crowd.unwrap();
        assert_eq!(crowd.kept().map(|m| &*m.name).collect::<Vec<_>>(), ["b"]);
    }

    #[test]
    fn where_things_come_and_go_the_most_active_get_a_row() {
        let keep = Keep { most: Some(2), by: vec![vec![0], vec![1]], add_up: vec![] };
        let members = |lines: Vec<Line>, keep: &Keep| sort(Answer::of(lines), &source(Things::ComeAndGo(keep.clone())), &Expected::default(), AGE, NOW);
        let lines = vec![line("e", 0, N(1), N(1)), line("d", 0, N(9), N(1)), line("c", 0, N(9), N(1)), line("b", 0, N(9), N(8)), line("a", 0, NoNumber, NoNumber), line("z", -900_000, N(99), N(99)), line("", 0, N(99), N(99))];
        let reading = members(lines, &keep);
        let crowd = reading.crowd.unwrap();
        assert_eq!((reading.state, reading.not_used, crowd.left_out()), (State::Number(5), 2, 3));
        // By the first value: b and c, because the names decide among equals. By the second one: b and c again.
        assert_eq!(crowd.kept().map(|m| &*m.name).collect::<Vec<_>>(), ["b", "c"]);
        assert_eq!(crowd.members[0].values, [Err(Kind::NoNumber), Err(Kind::NoNumber)]);
        // Nobody at all is a number, too.
        assert_eq!(members(vec![], &keep).state, State::Number(0));
        let all = members(vec![line("a", 0, N(1), N(1)), line("a", 0, N(2), N(1))], &Keep::default()).crowd.unwrap();
        assert_eq!((all.members[0].kept, &all.members[0].values), (true, &vec![Err(Kind::Different), Ok(1)]));
    }
}
