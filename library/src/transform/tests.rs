//! What went in, what an app's own transform made of it, and what the sorted answer says then.
use super::honest::with_new_names;
use super::*;
use crate::ask::{Age, Clock, Failure, Stamp, sort};
use crate::facts::State;
use crate::shape::{Keep, Source, Things, Value as Kept};
use Field::{NoNumber, NotMade, NotThere, Number as N};

const NOW: i64 = 1_000_000_000;
const CLOCK: Clock = Clock { age: Age { oldest: 60_000, ahead: 5_000 }, now: NOW };
fn compared(before: &[Line], after: Vec<Line>, columns: &[Column], new_names: bool) -> Result<Vec<Line>, Broke> {
    let mut lines = honest::compared(before.to_vec(), after, columns, new_names, CLOCK)?;
    honest::nobody_made(&mut lines, columns);
    Ok(lines)
}
/// Two values that are saved, `made` comes from the transform, and `more` is only read.
fn columns() -> Vec<Column> {
    [("a", false), ("made", true), ("more", false)].map(|(name, made)| Column { name: name.into(), decimals: 0, made }).to_vec()
}
fn source(things: Things) -> Source {
    Source { name: "s".into(), things, values: ["a", "made"].map(|name| Kept { name: name.into(), what: String::new(), unit: String::new(), decimals: 0 }).to_vec() }
}
/// `off`: so many seconds before now.
fn line(thing: &str, off: i64, values: [Field; 3]) -> Line {
    Line { thing: thing.into(), series: None, time: Stamp::At(NOW - off * 1000), why: None, values: values.to_vec() }
}
fn no_time(line: Line) -> Line {
    Line { time: Stamp::None, ..line }
}
fn said(thing: &str, why: Kind) -> Line {
    Line { why: Some(why), ..line(thing, 0, [NotThere; 3]) }
}
fn word(state: &State) -> String {
    match state {
        State::Number(n) => n.to_string(),
        State::Gap(gap) => gap.trouble.kind.word().into(),
    }
}
fn sorted(lines: Vec<Line>, expected: &[&str]) -> Reading {
    sort(Answer { lines }, &source(Things::Listed(vec![])), &expected.iter().map(|n| (*n).into()).collect::<Vec<_>>(), Age { oldest: 60_000, ahead: 5_000 }, NOW)
}
use crate::facts::Reading;
fn shown(reading: Reading) -> Vec<String> {
    reading.things.iter().map(|t| format!("{} {} {}", t.name, word(&t.state), t.values.iter().map(word).collect::<Vec<_>>().join(" ")).trim().into()).collect()
}
/// What is known about "x" when `before` went in and `after` came out.
fn x(before: &[Line], after: &[Line]) -> String {
    shown(sorted(compared(before, after.to_vec(), &columns(), false).unwrap(), &["x"])).remove(0)
}

/// Rule 45.
#[test]
fn what_our_transform_loses_is_never_the_fault_of_the_source() {
    let good = line("x", 1, [N(1), NotThere, N(5)]);
    let other = line("y", 1, [N(1), N(2), N(5)]);
    let done = line("x", 1, [N(1), N(9), NotThere]);
    assert_eq!(x(&[good.clone()], &[done.clone()]), "x 1 1 9");
    assert_eq!(x(&[good.clone()], &[other]), "x transform_left_out");
    // A number is gone, or there is something else instead of it.
    assert_eq!(x(&[good.clone()], &[line("x", 1, [NotThere, N(9), NotThere])]), "x 1 transform_gave_none 9");
    assert_eq!(x(&[good.clone()], &[line("x", 1, [NoNumber, N(9), NotThere])]), "x 1 transform_gave_none 9");
    // An earlier transform could not make it already.
    assert_eq!(x(&[line("x", 1, [NotMade, N(9), N(5)])], &[line("x", 1, [NotThere, N(9), NotThere])]), "x 1 transform_gave_none 9");
    // Another line about it has the number.
    assert_eq!(x(&[good.clone()], &[line("x", 1, [N(1), NotThere, NotThere]), done.clone()]), "x 1 1 9");
    // What only a transform can make is never missing in the answer.
    assert_eq!(x(&[good.clone()], &[line("x", 1, [N(1), NotThere, NotThere])]), "x 1 1 transform_gave_none");
    assert_eq!(x(&[good.clone()], &[line("x", 1, [N(1), NoNumber, NotThere])]), "x 1 1 transform_gave_none");
    // Only the older of two lines came back, and that one is too old.
    let old = line("x", 90, [N(3), NotThere, N(5)]);
    assert_eq!(x(&[good.clone(), old.clone()], &[old.clone()]), "x transform_left_out");
    // The value came back only with the old line.
    assert_eq!(x(&[good.clone(), old], &[line("x", 1, [NotThere, N(9), N(5)]), line("x", 90, [N(3), N(9), N(5)])]), "x 1 transform_gave_none 9");
    // Also when the word of the source stands before what we lost.
    let left_out = Line { why: Some(Kind::TransformLeftOut), ..good.clone() };
    assert_eq!(shown(sorted(vec![said("x", Kind::SaidRefused), left_out], &["x"])), ["x transform_left_out"]);
    // It says itself that the source has refused. The source has not said so.
    assert_eq!(x(&[good.clone()], &[said("x", Kind::SaidRefused)]), "x transform_left_out");
    // What it makes up does not count, so here the source was too late, as before.
    assert_eq!(x(&[line("x", 90, [N(3), N(9), N(5)])], &[said("x", Kind::SaidRefused)]), "x old");
    // The source had a word for it in one line and a number in another one. The number is gone, and that is ours.
    assert_eq!(x(&[said("x", Kind::SaidRefused), good], &[said("x", Kind::SaidRefused)]), "x transform_left_out");
    // It was there, without any number, and only its old line came back.
    let nothing = |off| line("x", off, [NotThere; 3]);
    assert_eq!(x(&[nothing(1), nothing(90)], &[nothing(90)]), "x transform_left_out");
}

/// Several transforms, one after the other: a line of the source is lost only once.
#[test]
fn what_two_transforms_lose_of_one_line_counts_once() {
    let is_mark = |l: &Line| l.why == Some(Kind::TransformLeftOut);
    let before = [line("x", 1, [N(1), NotThere, NotThere])];
    // The first one takes its number, and the second one leaves it out.
    let first = compared(&before, vec![line("x", 1, [NotThere, N(5), NotThere])], &columns(), false).unwrap();
    let (aside, went_on): (Vec<Line>, Vec<Line>) = first.into_iter().partition(is_mark);
    let both = honest::with_earlier(compared(&went_on, vec![], &columns(), false).unwrap(), aside);
    assert_eq!(sorted(both.clone(), &["y"]).not_used, 1);
    assert_eq!(shown(sorted(both, &["x"])), ["x transform_left_out"]);
    // The source gave a 1. The first one put a 7 beside it, and the second one lost both.
    let mark = |values| Line { why: Some(Kind::TransformLeftOut), ..line("x", 1, values) };
    let known = honest::with_earlier(vec![mark([N(2), N(7), NotThere])], vec![mark([N(1), NotThere, NotThere])]);
    assert_eq!(known, [mark([N(1), N(7), NotThere])]);
    // A line that counts is no mark.
    let good = line("x", 1, [N(3), NotThere, NotThere]);
    assert_eq!(honest::with_earlier(vec![good.clone()], known.clone()), [good, known[0].clone()]);
    // Of two later losses the first one counts, and each mark hears of it.
    let two = honest::with_earlier(vec![mark([N(2), N(7), NotThere]), mark([N(3), N(8), N(9)])], vec![mark([N(1), NotThere, NotThere]), mark([NotThere; 3])]);
    assert_eq!(two, [mark([N(1), N(7), N(9)]), mark([N(2), N(7), N(9)])]);
}

/// Rule 46.
#[test]
fn what_the_source_did_not_say_stays_the_fault_of_the_source() {
    let done = |field| line("x", 1, [field, N(9), NotThere]);
    assert_eq!(x(&[line("x", 1, [NotThere, NotThere, N(5)])], &[done(NotThere)]), "x 1 no_value 9");
    for after in [NoNumber, NotThere] {
        assert_eq!(x(&[line("x", 1, [NoNumber, NotThere, N(5)])], &[done(after)]), "x 1 no_number 9");
    }
    let y = line("y", 1, [N(1), N(2), N(5)]);
    assert_eq!(x(&[y.clone()], &[y.clone()]), "x not_there");
    assert_eq!(x(&[line("x", 90, [N(1), NotThere, N(5)]), y.clone()], &[y.clone()]), "x old", "it was too old already, whoever leaves it out");
    assert_eq!(x(&[said("x", Kind::SaidRefused), y.clone()], &[y.clone()]), "x said_refused");
    assert_eq!(x(&[said("x", Kind::SaidRefused), y.clone()], &[said("x", Kind::SaidRefused), y]), "x said_refused");
}

/// The words of the source are not for a transform to change.
#[test]
fn a_transform_cannot_speak_for_the_source() {
    let good = line("x", 1, [N(1), NotThere, N(5)]);
    let refused = said("x", Kind::SaidRefused);
    // It has numbers for somebody about whom the source gave only a word.
    assert_eq!(x(&[refused.clone(), line("y", 1, [N(1), N(2), N(5)])], &[line("x", 1, [N(1), N(9), NotThere])]), "x said_refused");
    // Under a new name a word counts even less, also when the source did say it about somebody.
    for new_names in [false, true] {
        let before = [good.clone(), said("y", Kind::SaidRefused)];
        let after = compared(&before, vec![line("x", 1, [N(1), N(9), NotThere]), said("c", Kind::SaidRefused)], &columns(), new_names).unwrap();
        assert_eq!(shown(sorted(after, &["c", "x", "y"])), ["c not_there", "x 1 1 9", "y said_refused"]);
    }
}

fn dice() -> impl FnMut(usize) -> usize {
    let mut dice = 7u64;
    move |sides| {
        dice = dice.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (dice >> 33) as usize % sides
    }
}
fn any_answer(pick: &mut impl FnMut(usize) -> usize) -> Vec<Line> {
    (0..pick(6)).map(|_| Line {
        thing: ["x", "y"][pick(2)].into(),
        series: [None, Some("one".into()), Some("two".into())][pick(3)].clone(),
        time: [Stamp::None, Stamp::Unreadable, Stamp::At(NOW - 1000), Stamp::At(NOW - 2000), Stamp::At(NOW - 90_000), Stamp::At(NOW + 90_000)][pick(6)],
        why: [None, None, None, Some(Kind::SaidBusy)][pick(4)],
        values: (0..3).map(|_| [N(1), N(2), NoNumber, NotThere][pick(4)]).collect(),
    }).collect()
}

/// Whatever a transform keeps, puts together, or does to the times: a number counts only when a line that is not too old has said it.
#[test]
fn whatever_happens_to_the_times_no_old_number_counts() {
    let mut pick = dice();
    let columns: Vec<Column> = columns().into_iter().map(|c| Column { made: false, ..c }).collect();
    let mut counted = 0;
    for _ in 0..40_000 {
        let answer = any_answer(&mut pick);
        let mut after: Vec<Line> = answer.iter().filter(|_| pick(3) > 0).cloned().collect();
        for line in &mut after {
            let is_fresh = line.time == Stamp::At(NOW - 1000) || line.time == Stamp::At(NOW - 2000);
            line.time = [line.time, Stamp::None, Stamp::Unreadable, Stamp::At(NOW), Stamp::At(NOW - 1500)][pick(5)];
            let other = &answer[pick(answer.len())];
            // An older number under the time of a newer line: that is the one thing that we cannot always see.
            if other.thing == line.thing && other.why.is_none() && !is_fresh && pick(2) == 0 {
                let n = pick(3);
                line.values[n] = other.values[n];
            }
        }
        for thing in sorted(compared(&answer, after.clone(), &columns, false).unwrap(), &["x", "y"]).things {
            for (n, value) in thing.values.iter().enumerate() {
                let State::Number(value) = value else { continue };
                counted += 1;
                let has_said = |l: &Line| l.thing == thing.name && l.why.is_none() && l.values[n] == N(*value);
                let is_fresh = |l: &Line| matches!(l.time, Stamp::None) || matches!(l.time, Stamp::At(time) if (NOW - 60_000..=NOW + 5_000).contains(&time));
                assert!(answer.iter().any(|l| has_said(l) && is_fresh(l)), "{n} of {}: {answer:?} became {after:?}", thing.name);
            }
        }
    }
    assert!(counted > 10_000, "{counted}");
}

/// Whoever drops a time cannot hide behind another line that came without one.
#[test]
fn a_dropped_time_is_not_the_line_that_came_without_one() {
    let (old, now) = (line("x", 7200, [N(30), NotThere, N(5)]), no_time(line("x", 0, [N(31), NotThere, NotThere])));
    let both = [old.clone(), now.clone()];
    assert_eq!(x(&both, &both), "x 1 31 transform_gave_none", "nobody has made the other one");
    assert_eq!(x(&both, &[no_time(old.clone())]), "x transform_left_out");
    assert_eq!(x(&both, &[Line { values: vec![N(31), NotThere, N(5)], ..now.clone() }]), "x transform_left_out", "both in one line");
    // A new number changes nothing about the line that it stands in.
    assert_eq!(x(&both, &[old.clone(), Line { values: vec![N(31), N(62), NotThere], ..now.clone() }]), "x 1 31 62");
    // The same number from another series is another number.
    let series = |name: &str, l: &Line| Line { series: Some(name.into()), ..l.clone() };
    let both = [series("one", &old), series("two", &now)];
    assert_eq!(x(&both, &[Line { series: Some("one".into()), ..both[1].clone() }]), "x transform_left_out");
}

/// Whoever gives back what came changes nothing. So the comparison itself takes no number away.
#[test]
fn giving_back_what_came_changes_nothing() {
    let mut pick = dice();
    for _ in 0..20_000 {
        let answer = any_answer(&mut pick);
        // What only a transform makes would be missed, and here nobody makes it.
        let columns: Vec<Column> = columns().into_iter().map(|c| Column { made: false, ..c }).collect();
        for new_names in [false, true] {
            let after = compared(&answer, answer.clone(), &columns, new_names);
            if new_names && answer.iter().all(|l| l.why.is_some()) {
                continue;
            }
            let once = after.unwrap();
            // Out to a program and back, and through a second one.
            let program = |lines: &[Line]| lines.iter().map(|l| json::take(&json::give(l, &columns), &columns).unwrap()).collect::<Vec<_>>();
            let (aside, given): (Vec<Line>, Vec<Line>) = once.iter().cloned().partition(|l| l.why == Some(Kind::TransformLeftOut));
            assert_eq!(aside, [], "{answer:?}");
            let twice = compared(&given, program(&given), &columns, new_names).unwrap();
            let before = sorted(answer.clone(), &["x", "y"]);
            assert_eq!(before, sorted(once, &["x", "y"]), "{answer:?}");
            assert_eq!(before, sorted(twice, &["x", "y"]), "twice: {answer:?}");
        }
    }
}

/// Rule 47.
#[test]
fn a_number_does_not_get_younger_on_the_way() {
    let (new, old) = (line("x", 1, [N(1), NotThere, N(5)]), line("x", 90, [N(1), NotThere, N(5)]));
    let done = no_time(line("x", 0, [N(1), N(9), NotThere]));
    assert_eq!(x(&[old.clone()], &[done.clone()]), "x old");
    assert_eq!(x(&[Line { time: Stamp::Unreadable, ..old.clone() }], &[done.clone()]), "x no_time");
    assert_eq!(x(&[new.clone(), old.clone()], &[done.clone()]), "x transform_left_out", "it can be made of the old one, so it does not count");
    assert_eq!(x(&[no_time(old.clone())], &[done.clone()]), "x 1 1 9", "it never had one, so it is from now");
    // A time that the source has not given is not believed, whether it helps or not.
    for time in [Stamp::At(NOW), Stamp::At(NOW - 50_000), Stamp::At(NOW - 80_000), Stamp::At(NOW + 90_000), Stamp::Unreadable] {
        let changed = Line { time, ..done.clone() };
        assert_eq!(x(&[old.clone()], &[changed.clone()]), "x old", "{time:?}");
        assert_eq!(x(&[new.clone()], &[changed.clone()]), "x 1 1 9", "{time:?}");
        let ahead = Line { time: Stamp::At(NOW + 7000), ..new.clone() };
        assert_eq!(x(&[ahead], &[changed]), "x ahead_of_us", "{time:?}");
    }
}
/// The source gives `a` in an old line and `more` in a new one. A transform puts both into the new line.
#[test]
fn an_old_number_in_a_new_line_stays_old() {
    let columns: Vec<Column> = ["a", "made"].map(|name| Column { name: name.into(), decimals: 0, made: false }).to_vec();
    for (time, reason) in [(Stamp::At(NOW - 90_000), "old"), (Stamp::At(NOW + 90_000), "no_value"), (Stamp::Unreadable, "no_value")] {
        let before = [Line { time, ..line("x", 0, [N(5), NotThere, NotThere]) }, line("x", 1, [NotThere, N(6), NotThere])];
        let before = before.map(|l| Line { values: l.values[..2].to_vec(), ..l });
        let after = Line { values: vec![N(5), N(6)], ..before[1].clone() };
        let says = |lines: Vec<Line>| shown(sorted(lines, &["x"])).remove(0);
        assert_eq!(says(before.to_vec()), format!("x 1 {reason} 6"));
        assert_eq!(says(compared(&before, vec![after.clone()], &columns, false).unwrap()), format!("x 1 {reason} 6"));
        // The same when an earlier transform has made that number.
        let made: Vec<Column> = columns.iter().map(|c| Column { made: true, ..c.clone() }).collect();
        assert_eq!(says(compared(&before, vec![after], &made, false).unwrap()), format!("x 1 {reason} 6"));
    }
}
/// Under a new name it is as old as the oldest line that went in, or as one of them, when the transform says so.
#[test]
fn a_new_name_is_as_old_as_the_oldest() {
    let (new, old) = (line("x", 1, [N(1), NotThere, N(5)]), line("x", 90, [N(1), NotThere, N(5)]));
    let sum = no_time(line("sum", 0, [N(2), N(9), NotThere]));
    let time_of = |before: &[Line], sum: &Line| compared(before, vec![sum.clone()], &columns(), true).unwrap()[0].time;
    let time = |before: &[Line]| time_of(before, &sum);
    let y = line("y", 70, [N(1), NotThere, N(5)]);
    let at = |ms| Stamp::At(NOW + ms);
    assert_eq!(time(&[new.clone(), old.clone(), y.clone()]), at(-90_000));
    assert_eq!(time(&[no_time(new.clone()), y.clone()]), at(-70_000));
    assert_eq!(time(&[no_time(new.clone())]), Stamp::None);
    assert_eq!(time(&[old.clone(), Line { time: at(9_000), ..new.clone() }, Line { time: at(7_000), ..y.clone() }]), at(9_000), "it has not come yet");
    assert_eq!(time(&[new.clone(), Line { time: Stamp::Unreadable, ..y.clone() }]), Stamp::Unreadable);
    assert_eq!(time_of(&[new.clone(), y.clone()], &Line { time: new.time, ..sum.clone() }), new.time);
    assert_eq!(time_of(&[new, y.clone()], &Line { time: at(-2000), ..sum.clone() }), y.time);
}

/// The lines of the source agreed, or it had only one.
#[test]
fn when_a_transform_makes_two_lines_disagree_it_is_not_the_source() {
    let one = line("x", 1, [N(1), N(4), N(5)]);
    let two = |a, b| line("x", 1, [a, b, NotThere]);
    assert_eq!(x(&[one.clone()], &[two(N(1), N(9)), two(N(2), N(9))]), "x 1 transform_gave_none 9");
    // Another series is the same.
    assert_eq!(x(&[one.clone()], &[two(N(1), N(9)), Line { series: Some("new".into()), ..two(N(2), N(9)) }]), "x 1 transform_gave_none 9");
    // They did not agree before either.
    let other = Line { values: vec![N(2), N(4), N(5)], ..one.clone() };
    let both = [two(N(1), N(8)), two(N(2), N(9))];
    assert_eq!(x(&[one.clone(), other.clone()], &both), "x 1 different different");
    // Under a new name it can be made of any of them.
    let new = |before: &[Line]| shown(sorted(compared(before, both.clone().map(|l| Line { thing: "n".into(), ..l }).to_vec(), &columns(), true).unwrap(), &["n"])).remove(0);
    assert_eq!(new(&[one.clone(), other]), "n 1 different different");
    assert_eq!(new(&[one]), "n 1 transform_gave_none transform_gave_none");
}
/// The newest line says a number. An older one had something that nobody can read.
#[test]
fn only_what_counts_now_can_be_unreadable() {
    let before = [line("x", 9, [NoNumber, NotThere, N(5)]), line("x", 1, [N(5), NotThere, N(5)])];
    assert_eq!(x(&before, &[before[0].clone(), line("x", 1, [NotThere, N(9), N(5)])]), "x 1 transform_gave_none 9");
    let before = [line("x", 9, [N(5), NotThere, N(5)]), line("x", 1, [NoNumber, NotThere, N(5)])];
    assert_eq!(x(&before, &[line("x", 1, [NoNumber, N(9), N(5)])]), "x 1 no_number 9");
}

/// Rule 49.
#[test]
fn with_new_names_nobody_says_who_was_left_out() {
    let before = [line("x", 1, [N(1), NotThere, N(5)]), line("y", 1, [N(2), NotThere, NoNumber])];
    let sum = |a: Field, made: Field| line("sum", 1, [a, made, NotThere]);
    let made = |after: Vec<Line>, expected: &[&str]| shown(with_new_names(sorted(compared(&before, after, &columns(), true).unwrap(), expected)));
    assert_eq!(made(vec![sum(N(3), N(4))], &["sum"]), ["sum 1 3 4"]);
    assert_eq!(made(vec![sum(N(3), N(4))], &["other", "sum"]), ["other transform_gave_none", "sum 1 3 4"]);
    // It was made out of numbers that were there.
    assert_eq!(made(vec![sum(NotThere, N(4))], &["sum"]), ["sum 1 transform_gave_none 4"]);
    assert_eq!(made(vec![sum(NoNumber, NoNumber)], &["sum"]), ["sum 1 transform_gave_none transform_gave_none"]);
    assert_eq!(compared(&before, vec![], &columns(), true), Err(Broke::Nothing));
    // Whoever keeps its name can still be compared.
    let x = |a| line("x", 1, [a, N(9), NotThere]);
    assert_eq!(made(vec![x(NotThere), sum(N(3), N(4))], &["sum", "x", "y"]), ["sum 1 3 4", "x 1 transform_gave_none 9", "y transform_gave_none"]);
}
/// Whoever gives new names has to say so.
#[test]
fn a_new_name_that_nobody_announced_does_not_count() {
    let before = [line("x", 1, [N(1), NotThere, N(5)])];
    let after = || compared(&before, vec![line("x", 1, [N(1), N(9), NotThere]), line("sum", 1, [N(3), N(4), NotThere])], &columns(), false).unwrap();
    assert_eq!(shown(sorted(after(), &["sum", "x"])), ["sum transform_new_name", "x 1 1 9"]);
    // Nobody learns it, and nobody who comes and goes has this name.
    let sorts = |things| sort(Answer { lines: after() }, &source(things), &["x".into()], CLOCK.age, NOW);
    let learned = sorts(Things::Learned { gone: vec![] });
    assert_eq!((learned.not_used, shown(learned)), (1, vec!["x 1 1 9".into()]));
    let crowd = sorts(Things::ComeAndGo(Keep::default()));
    assert_eq!((word(&crowd.state), crowd.not_used), ("1".into(), 1));
}

/// Where things come and go, whoever was left out was not active and is counted among the lines that were not used.
#[test]
fn a_filter_is_allowed_and_counted() {
    let crowd = |lines| sort(Answer { lines }, &source(Things::ComeAndGo(Keep::default())), &[], Age { oldest: 60_000, ahead: 5_000 }, NOW);
    let before = [line("x", 1, [N(1), NotThere, N(5)]), line("x", 3, [N(1), NotThere, N(5)]), line("y", 1, [N(2), NotThere, N(5)]), line("z", 90, [N(2), NotThere, N(5)])];
    let done = line("y", 1, [N(2), N(9), NotThere]);
    let reading = crowd(compared(&before, vec![done.clone()], &columns(), false).unwrap());
    assert_eq!((word(&reading.state), reading.not_used), ("1".into(), 3));
    // A mark beside a line that counts is no line of its own.
    let less = Line { values: vec![NotThere, N(9), NotThere], ..done };
    let reading = crowd(compared(&before[2..3], vec![less], &columns(), false).unwrap());
    assert_eq!((word(&reading.state), reading.not_used), ("1".into(), 0));
}

#[test]
fn how_it_broke_is_seen() {
    let seen = |broke: Broke| {
        let gap = broke.gap(2);
        format!("{} {}", gap.trouble.kind.word(), serde_json::to_string(&gap.trouble.seen(&gap.facts)).unwrap())
    };
    assert_eq!(seen(Broke::NotStarted { code: 2 }), r#"transform_not_started {"code":2,"transform":2}"#);
    assert_eq!(seen(Broke::Failed { code: Some(7) }), r#"transform_failed {"code":7,"transform":2}"#);
    assert_eq!(seen(Broke::Failed { code: None }), r#"transform_failed {"transform":2}"#);
    assert_eq!(seen(Broke::Limit), r#"transform_limit {"transform":2}"#);
    assert_eq!(seen(Broke::TooLong { most: 100 }), r#"transform_unreadable {"most_bytes":100,"transform":2}"#);
    assert_eq!(seen(Broke::Unreadable { line: 3 }), r#"transform_unreadable {"at_line":3,"transform":2}"#);
    assert_eq!(seen(Broke::Nothing), r#"transform_gave_none {"transform":2}"#);
}

/// A mistake in the settings would only show after a while, as a gap that looks like any other.
#[test]
fn settings_that_cannot_work_are_refused() {
    let values = source(Things::Listed(vec![])).values;
    let one = |place: usize| (place, 0, Factor::read("1").unwrap());
    let compute = |into: usize, from: &[usize]| Step::compute(Compute(vec![Formula { into: (into, 0), from: from.iter().map(|n| one(*n)).collect() }]));
    let check = |columns: Vec<Column>, steps: Vec<Step>| Transforms { columns, steps }.check(&values).err().unwrap_or_default();
    assert_eq!(check(columns(), vec![compute(1, &[0, 2])]), "");
    assert_eq!(check(vec![], vec![]), "");
    assert_eq!(check(columns(), vec![]), "it has places for transforms, and no transform");
    assert_eq!(check(columns(), vec![compute(0, &[2])]), "\"made\" is made by a transform, and there is none that makes it");
    assert_eq!(check(columns(), vec![compute(0, &[1]), compute(1, &[0])]), "\"made\" is used before a transform has made it");
    assert_eq!(check(columns(), vec![compute(1, &[])]), "a formula needs at least one number that goes in");
    let place = "a formula names a place that is not there, or with other decimals";
    assert_eq!(check(columns(), vec![compute(1, &[3])]), place);
    assert_eq!(check(columns(), vec![Step::compute(Compute(vec![Formula { into: (1, 2), from: vec![one(0)] }]))]), place);
    let mut other = columns();
    other.swap(0, 1);
    assert_eq!(check(other, vec![compute(1, &[0])]), "the first places of a line for its transforms must be its values");
    let mut twice = columns();
    twice[2].name = "a".into();
    assert_eq!(check(twice, vec![compute(1, &[0])]), "the value \"a\" is there twice");
    struct Any;
    impl Transform for Any {
        fn apply(&self, lines: Vec<Line>, _: &[Column]) -> Result<Vec<Line>, Broke> {
            Ok(lines)
        }
    }
    assert_eq!(check(columns(), vec![Step::own(Arc::new(Any)), compute(0, &[1])]), "", "nobody can see what a function makes");
}

/// Four small things that a planted mistake could change without anybody noticing.
#[test]
fn whose_fault_it_is_stays_right_in_the_corners() {
    let columns = columns();
    // Two lines of one new name, each with another number: neither of them is missing.
    let two = |thing: &str| [line(thing, 1, [N(5), NotThere, NotThere]), line(thing, 1, [NotThere, N(6), NotThere])];
    assert_eq!(shown(sorted(compared(&two("a"), two("sum").to_vec(), &columns, true).unwrap(), &["sum"])), ["sum 1 5 6"]);
    // One of two series could not be read, so there was no number. That one of them is gone now does not make it our fault.
    let series = |name: &str, field| Line { series: Some(name.into()), ..line("x", 1, [field, N(1), NotThere]) };
    let both = [series("one", NoNumber), series("two", N(3))];
    assert_eq!(x(&both, &both), "x 1 different 1");
    assert_eq!(x(&both, &both[..1]), "x 1 no_number 1");
    // A program hears `null` for a number that we could not make. With that the line is still the one that came without a time.
    let ours = [line("x", 7200, [N(30), NotThere, NotThere]), no_time(line("x", 0, [N(31), NotMade, NotThere]))];
    let back = [ours[0].clone(), no_time(line("x", 0, [N(31), NoNumber, NotThere]))];
    assert_eq!(x(&ours, &back), "x 1 31 transform_gave_none");
    // That one name has it does not help the other.
    let names = [line("x", 1, [N(1), NotThere, NotThere]), line("y", 1, [N(1), NotThere, NotThere])];
    let made = [names[0].clone(), line("y", 1, [N(1), N(2), NotThere])];
    assert_eq!(shown(sorted(compared(&names, made.to_vec(), &columns, false).unwrap(), &["x", "y"])), ["x 1 1 transform_gave_none", "y 1 1 2"]);
}

/// Twice as many lines take about twice as long, whether they are about many things or about one.
#[test]
fn a_large_answer_is_compared_in_time() {
    const MANY: i64 = 100_000;
    let about = |name: fn(i64) -> String| (0..MANY).map(|n| line(&name(n), n % 50, [NoNumber, NotThere, N(n)])).collect::<Vec<_>>();
    let begun = std::time::Instant::now();
    for before in [about(|n| format!("n{n}")), about(|_| "x".into())] {
        let after: Vec<Line> = before.iter().map(|l| Line { values: vec![NoNumber, N(1), NotThere], ..l.clone() }).collect();
        let renamed: Vec<Line> = after.iter().map(|l| Line { thing: format!("new {}", l.thing).into(), ..l.clone() }).collect();
        assert!(compared(&before, after, &columns(), false).unwrap().len() >= before.len());
        assert_eq!(compared(&before, renamed, &columns(), true).unwrap().len(), before.len());
        // Half of the lines came without a time, and all of them come back without one.
        let mixed: Vec<Line> = before.iter().zip(0..).map(|(l, n)| if n % 2 == 0 { no_time(l.clone()) } else { l.clone() }).collect();
        assert!(compared(&mixed, mixed.iter().cloned().map(no_time).collect(), &columns(), false).unwrap().len() >= before.len());
        // Two transforms after each other that both lose something.
        let marks = |n| before.iter().map(|l| Line { why: Some(Kind::TransformLeftOut), values: vec![n, NotThere, NotThere], ..l.clone() }).collect::<Vec<_>>();
        assert_eq!(honest::with_earlier(marks(N(1)), marks(NotThere)).len(), before.len());
        // Each line is a series of its own.
        let series = before.iter().zip(0..).map(|(l, n)| Line { series: Some(format!("{n}").into()), ..l.clone() });
        assert_eq!(sorted(series.collect(), &["x"]).things.len(), 1);
    }
    assert!(begun.elapsed().as_secs() < 8, "{:?}", begun.elapsed());
}

mod as_json {
    use super::*;
    use serde_json::json;

    fn columns() -> Vec<Column> {
        [("whole", 0), ("part", 2)].map(|(name, decimals)| Column { name: name.into(), decimals, made: false }).to_vec()
    }
    fn there_and_back(line: Line, shown: Value) {
        assert_eq!(json::give(&line, &columns()), shown);
        assert_eq!(json::take(&shown, &columns()), Some(line));
    }
    #[test]
    fn a_line_goes_out_and_comes_back_as_it_was() {
        let line = |time, why, values: [Field; 2]| Line { thing: "x \"y\"\n".into(), series: None, time, why, values: values.to_vec() };
        there_and_back(line(Stamp::At(5), None, [N(-3), N(125)]), json!({"thing": "x \"y\"\n", "at_ms": 5, "values": {"whole": -3, "part": 1.25}}));
        there_and_back(line(Stamp::None, None, [NotThere, NoNumber]), json!({"thing": "x \"y\"\n", "values": {"part": null}}));
        // Whose fault it is that there is no number is nothing for a program to know.
        assert_eq!(json::give(&line(Stamp::None, None, [NotMade, NotThere]), &columns()), json!({"thing": "x \"y\"\n", "values": {"whole": null}}));
        there_and_back(line(Stamp::Unreadable, Some(Kind::SaidRefused), [NotThere; 2]), json!({"thing": "x \"y\"\n", "at_ms": null, "why": "said_refused", "values": {}}));
        there_and_back(Line { series: Some("cpu=1".into()), ..line(Stamp::None, None, [N(0); 2]) }, json!({"thing": "x \"y\"\n", "series": "cpu=1", "values": {"whole": 0, "part": 0}}));
        // JavaScript, for one, would round these without a word.
        let large = json!({"thing": "x \"y\"\n", "values": {"whole": "9223372036854775807", "part": "-92233720368547758.08"}});
        there_and_back(line(Stamp::None, None, [N(i64::MAX), N(i64::MIN)]), large);
        there_and_back(line(Stamp::None, None, [N(1 << 53), N(1)]), json!({"thing": "x \"y\"\n", "values": {"whole": 1i64 << 53, "part": 0.01}}));
        there_and_back(line(Stamp::None, None, [N((1 << 53) + 1), N(1)]), json!({"thing": "x \"y\"\n", "values": {"whole": "9007199254740993", "part": 0.01}}));
    }
    #[test]
    fn what_other_languages_write_is_understood_and_nothing_is_guessed() {
        let take = |line: Value| json::take(&line, &columns()).map(|l| (l.time, l.values));
        assert_eq!(take(json!({"thing": "x"})), Some((Stamp::None, vec![NotThere; 2])));
        assert_eq!(take(json!({"thing": "x", "at_ms": 5.0, "values": {"whole": 2.0, "part": 0.30000000000000004}})), Some((Stamp::At(5), vec![N(2), N(30)])));
        assert_eq!(take(json!({"thing": "x", "values": {"whole": "n/a", "part": [1]}})), Some((Stamp::None, vec![NoNumber; 2])));
        for wrong in [json!([]), json!({}), json!({"thing": 5}), json!({"thing": "x", "at_ms": "now"}), json!({"thing": "x", "at_ms": 1.5}), json!({"thing": "x", "values": {"hole": 1}}),
            json!({"thing": "x", "value": {}}), json!({"thing": "x", "values": 5}), json!({"thing": "x", "series": 5}), json!({"thing": "x", "why": "step"}), json!({"thing": "x", "why": "no idea"})] {
            assert_eq!(take(wrong.clone()), None, "{wrong}");
        }
        // Each word that a source can say.
        for kind in Kind::ALL {
            let line = Line { thing: "x".into(), series: None, time: Stamp::None, why: Some(*kind), values: vec![NotThere; 2] };
            assert_eq!(json::take(&json::give(&line, &columns()), &columns()), Failure::from_kind(*kind).is_some().then_some(line));
        }
    }
}
