//! Whole looks in which an answer is changed before it is saved.
use super::tests::{START, good, little, little_crowd, row};
use super::*;
use crate::ask::{Failure, Field, Line, Stamp, Whole};
use crate::reasons::Kind;
use crate::shape::Things;
use crate::transform::{Broke, Column, Compute, Factor, Formula, Step, Transform};
use footprint_rs::{Error, Flow, Stage};
use serde_json::json;

/// Any function as a transform.
struct With<F>(F);
impl<F: Fn(Vec<Line>) -> Result<Vec<Line>, Broke> + Send + Sync> Transform for With<F> {
    fn apply(&self, lines: Vec<Line>, _: &[Column]) -> Result<Vec<Line>, Broke> {
        (self.0)(lines)
    }
}
fn with(what: impl Fn(Vec<Line>) -> Result<Vec<Line>, Broke> + Send + Sync + 'static) -> Step {
    Step::own(Arc::new(With(what)))
}
fn each(what: impl Fn(&mut Line) + Send + Sync + 'static) -> Step {
    with(move |mut lines| {
        lines.iter_mut().for_each(&what);
        Ok(lines)
    })
}
fn times(factor: &str) -> Step {
    Step::compute(Compute(vec![Formula { into: (0, 0), from: vec![(0, 0, Factor::read(factor).unwrap())] }]))
}
fn some(steps: Vec<Step>) -> Transforms {
    Transforms { columns: vec![Column { name: "n".into(), decimals: 0, made: false }], steps }
}
fn plus_one(line: &mut Line) {
    if let Field::Number(n) = &mut line.values[0] {
        *n += 1;
    }
}
const A: [(&str, &str); 3] = [("source", "s0"), ("thing", "a"), ("value", "n")];
const B: [(&str, &str); 3] = [("source", "s0"), ("thing", "b"), ("value", "n")];

#[test]
fn an_answer_is_changed_step_by_step_before_it_is_saved() {
    let mut world = little(vec![Box::new(good), Box::new(good)]);
    let flow = Flow::new().then(Stage::new("minus", |s| {
        let mut lines = s.get("came").cloned().unwrap_or_default();
        for line in lines.as_array_mut().into_iter().flatten() {
            line["values"]["n"] = json!(-line["values"]["n"].as_i64().unwrap());
        }
        s.set("lines", lines)
    }));
    // Times ten, plus one, and then the other sign: the order counts.
    world.transforms = vec![some(vec![times("10"), each(plus_one), Step::flow(flow, Duration::ZERO)]), Transforms::default()];
    let all = world.run(100);
    assert!(all.iter().all(|o| o.refused.is_none() && o.broke.is_none()));
    assert_eq!((world.rows(&A), world.rows(&B)), (vec![row(0, "-11")], vec![row(0, "-21")]));
    assert_eq!(world.rows(&[("source", "s1"), ("thing", "b"), ("value", "n")]), [row(0, "2")], "this one has no transform");
    assert_eq!(world.messages(), []);
}

/// What we lack of an answer is lacking after a transform as well. A part of this one was packed: nobody can say "never" of it.
#[test]
fn what_we_lack_is_known_after_a_transform() {
    let half = |_| Ok(vec![("a", Field::Number(1)), ("b", Field::NotThere)]);
    let mut world = little(vec![Box::new(half), Box::new(half)]);
    for (source, its) in world.sources.iter().zip(&mut world.settings.shape.sources) {
        its.things = Things::Learned { gone: vec![] };
        source.is_packed.store(true, std::sync::atomic::Ordering::Relaxed);
    }
    world.transforms = vec![some(vec![times("10")]), Transforms::default()];
    world.run(10);
    let why = |source: &str| world.rows(&[("source", source), ("thing", "b"), ("value", "n")]);
    assert_eq!((why("s0"), why("s1")), (vec![row(0, "packed")], vec![row(0, "packed")]));
}

/// So a screen can draw it, and nobody pays for what is not there.
#[test]
fn the_transforms_are_a_subflow_only_where_there_are_some() {
    let mut world = little(vec![Box::new(good), Box::new(good)]);
    let plan = world.open(10).unwrap().plan();
    assert!(!plan["sources"].to_string().contains("transform"));
    assert_eq!(plan["sources_with_transforms"], json!({}));
    world.transforms = vec![Transforms::default(), some(vec![times("10"), each(plus_one)])];
    let plan = world.open(10).unwrap().plan();
    let theirs = plan["sources_with_transforms"].as_object().unwrap();
    assert_eq!(theirs.keys().collect::<Vec<_>>(), ["s1"]);
    let text = theirs["s1"].to_string();
    for word in ["\"transform\"", "transform-1", "transform-2", "\"compute\"", "\"your own\""] {
        assert!(text.contains(word), "{word}: {text}");
    }
}

/// Rule 48.
#[test]
fn a_transform_that_breaks_costs_its_source_this_look_and_nobody_else() {
    let now = Arc::new(std::sync::atomic::AtomicI64::new(0));
    let looks = now.clone();
    let mut world = little(vec![Box::new(good), Box::new(good)]);
    let broken = with(move |lines| match looks.fetch_add(1, std::sync::atomic::Ordering::Relaxed) {
        3 => Err(Broke::Failed { code: Some(7) }),
        4 => Err(Broke::Limit),
        5 => panic!("password=123"),
        _ => Ok(lines),
    });
    let never = with(|lines| Ok(lines));
    world.transforms = vec![some(vec![times("1"), broken, never]), Transforms::default()];
    world.run(80);
    assert_eq!(world.rows(&A[..1]), [row(0, "2"), row(30, "transform_failed"), row(40, "transform_limit"), row(50, "transform_failed"), row(60, "2")]);
    assert_eq!(world.rows(&[("source", "s1")]), [row(0, "2")]);
    let said = world.db().one("SELECT why, place, seen FROM said WHERE why IS NOT NULL ORDER BY at LIMIT 1", &[], |r| [0, 1, 2].map(|n| r.text(n))).unwrap().unwrap();
    assert_eq!(said, ["our_transform", "our_program", r#"{"code":7,"kind":"transform_failed","transform":2}"#]);
    // It was asked once at each look, as if nothing had happened.
    assert_eq!(world.times_asked(0), 8);
}

/// An app's own flowchart breaks like anything else, and its text goes nowhere.
#[test]
fn a_flowchart_of_an_app_that_breaks_is_named_too() {
    for (flow, kind) in [
        (Flow::new().then(Stage::new("bad", |_| Err(Error("password=123".into())))), "transform_failed"),
        (Flow::new().then(Stage::new("bad", |_| panic!("password=123"))), "transform_failed"),
        // It has forgotten to write anything.
        (Flow::new().then(Stage::new("bad", |s| s.set("other", json!([])))), "transform_failed"),
        (Flow::new().then(Stage::new("bad", |s| s.set("lines", json!("password=123")))), "transform_unreadable"),
        (Flow::new().then(Stage::new("bad", |s| s.set("lines", json!([{"thing": "a"}, {"password": 123}])))), "transform_unreadable"),
    ] {
        let mut world = little(vec![Box::new(good)]);
        world.transforms = vec![some(vec![Step::flow(flow, Duration::ZERO)])];
        let outcome = world.run(10).remove(0);
        assert_eq!((outcome.refused, outcome.broke), (None, None));
        assert_eq!(world.rows(&A[..1]), [row(0, kind)]);
        assert!(!world.texts().iter().any(|text| text.contains("123")));
    }
}

/// Rules 45 and 46, in the book.
#[test]
fn the_book_says_who_took_a_number_away() {
    let mut world = little(vec![Box::new(|now| match now - START {
        ..20 => good(now),
        20..40 => Ok(vec![("a", Field::NoNumber), ("b", Field::Number(2))]),
        _ => Err(Failure::SaidRefused),
    })]);
    world.transforms = vec![some(vec![with(|lines| Ok(lines.into_iter().filter(|l| &*l.thing != "b").collect()))])];
    world.run(60);
    assert_eq!(world.rows(&A), [row(0, "1"), row(20, "no_number")]);
    assert_eq!(world.rows(&B[..2]), [row(0, "transform_left_out")]);
    assert_eq!(world.rows(&A[..1])[1], row(40, "said_refused"));
}

/// What a transform has to make does not come from the source, whatever stands there.
#[test]
fn a_value_that_a_transform_makes_is_never_taken_from_the_source() {
    let mut world = little(vec![Box::new(good)]);
    let mut same = some(vec![with(Ok)]);
    same.columns[0].made = true;
    world.transforms = vec![same];
    world.run(10);
    assert_eq!(world.rows(&A), [row(0, "transform_gave_none")]);
}

/// Rule 47: also with a number that is made anew at each look.
#[test]
fn an_old_number_does_not_look_new_after_a_transform() {
    let mut world = little(vec![Box::new(good)]);
    world.transforms = vec![some(vec![each(|line| line.time = Stamp::None)])];
    world.old(-61_000);
    world.run(10);
    assert_eq!(world.rows(&A[..2]), [row(0, "old")]);
}

/// The first round still goes on, so the second number can still come. That is so under a new name, too.
#[test]
fn while_a_round_goes_on_nobody_says_never_of_a_new_name() {
    use crate::ask::{Age, Answer, Expected};
    use crate::facts::State;
    let value = |name: &str| crate::shape::Value { name: name.into(), what: "x".into(), unit: "x".into(), decimals: 0 };
    let source = crate::shape::Source { name: "s".into(), things: Things::Learned { gone: vec![] }, values: vec![value("n"), value("m")] };
    let columns = ["n", "m"].map(|name| Column { name: name.into(), decimals: 0, made: false }).to_vec();
    let renamed = Transforms { columns, steps: vec![each(|line| line.thing = "all".into()).with_new_names()] };
    let says = |since: Option<i64>| {
        let line = Line { thing: "a".into(), series: None, time: Stamp::None, why: None, values: vec![Field::Number(1), Field::NotThere] };
        let whole = Whole { since: [("a".into(), since)].into(), lacks: vec![] };
        let expected = Expected::learned(vec!["all".into()], [((0, 1), None)].into(), vec![true, true], [].into());
        let done = renamed.then_sort(Answer { whole, ..Answer::of(vec![line]) }, &source, &expected, Age { oldest: 0, ahead: 0 }, 5);
        let State::Gap(gap) = &done.things[0].values[1] else { panic!("{done:?}") };
        gap.trouble.kind
    };
    assert_eq!([says(None), says(Some(5))], [Kind::NothingYet, Kind::NeverHad]);
}

/// Rule 49.
#[test]
fn a_sum_with_a_new_name_is_expected_like_any_other() {
    let mut world = little(vec![Box::new(|now| if now < START + 20 { good(now) } else { Ok(vec![("a", Field::Number(1))]) })]);
    world.settings.shape.sources[0].things = Things::Listed(vec!["both".into()]);
    let sum = with(|lines| {
        let numbers: Vec<i64> = lines.iter().filter_map(|l| if let Field::Number(n) = l.values[0] { Some(n) } else { None }).collect();
        let sum = Line { thing: "both".into(), series: None, time: Stamp::None, why: None, values: vec![Field::Number(numbers.iter().sum())] };
        let other = Line { thing: "x".into(), ..sum.clone() };
        Ok(vec![if numbers.len() == 2 { sum } else { other }])
    });
    world.transforms = vec![some(vec![sum.with_new_names()])];
    world.run(40);
    assert_eq!(world.rows(&[("source", "s0"), ("thing", "both"), ("value", "n")])[0], row(0, "3"));
    assert_eq!(world.rows(&[("source", "s0"), ("thing", "both")]), [row(0, "1"), row(20, "transform_gave_none")]);
}

/// "Nobody was active" would be a lie.
#[test]
fn where_things_come_and_go_an_empty_answer_of_a_transform_is_not_nobody() {
    let mut world = little_crowd(Box::new(good));
    world.transforms = vec![some(vec![with(|_| Ok(vec![])).with_new_names()])];
    world.run(10);
    assert_eq!(world.rows(&A[..1]), [row(0, "transform_gave_none")]);
}

/// Only a line without a name came. So there was nothing to add up, and that is not our fault.
#[test]
fn a_sum_of_nothing_is_the_fault_of_the_source() {
    let mut world = little(vec![Box::new(|_| Ok(vec![("", Field::Number(1))]))]);
    world.transforms = vec![some(vec![with(|_| panic!("nothing went in")).with_new_names()])];
    world.run(10);
    assert_eq!(world.rows(&A[..2]), [row(0, "not_there")]);
}

#[test]
fn a_look_has_time_for_its_transforms_or_it_does_not_begin() {
    struct Slow;
    impl Transform for Slow {
        fn apply(&self, lines: Vec<Line>, _: &[Column]) -> Result<Vec<Line>, Broke> {
            Ok(lines)
        }
        fn longest(&self) -> Duration {
            Duration::from_millis(3300)
        }
    }
    let world = little(vec![Box::new(good), Box::new(good)]);
    let slow = || Step::own(Arc::new(Slow));
    let check = |steps: Vec<Step>| world.settings.check_with(&[Transforms::default(), some(steps)]).err().unwrap_or_default();
    // Without any, a look takes seven seconds at most.
    assert_eq!(check(vec![times("1")]), "");
    assert_eq!(check(vec![Step::flow(Flow::new(), Duration::from_secs(2))]), "");
    assert_eq!(check(vec![slow()]), "one look may take 10.3 seconds, and that is too long for a look every 10 seconds");
    assert_eq!(check(vec![slow(), Step::flow(Flow::new(), Duration::from_secs(1))]), "one look may take 11.3 seconds, and that is too long for a look every 10 seconds");
    assert_eq!(world.settings.check_with(&[Transforms::default()]).err().unwrap(), "it needs transforms for each source, or none at all");
}

/// The first try of new settings says the same as the looks afterwards.
#[test]
fn outside_of_a_look_the_same_comes_of_it() {
    use crate::ask::{Age, Answer};
    use crate::facts::State;
    let source = little(vec![Box::new(good)]).settings.shape.sources.remove(0);
    let flow = || Flow::new().then(Stage::new("same", |s| { let lines = s.get("came").cloned().unwrap_or_default(); s.set("lines", lines) }));
    let line = |thing: &str, n: i64| Line { thing: thing.into(), series: None, time: Stamp::None, why: None, values: vec![Field::Number(n)] };
    let reading = |steps: Vec<Step>, expected: &[&str]| {
        some(steps).then_sort(Answer::of(vec![line("a", 1), line("b", 2)]), &source, &expected.into(), Age { oldest: 0, ahead: 0 }, 5)
    };
    let says = |steps: Vec<Step>, expected: &[&str]| {
        let reading = reading(steps, expected);
        let word = |state: &State| match state { State::Number(n) => n.to_string(), State::Gap(gap) => gap.trouble.kind.word().into() };
        let things = reading.things.iter().map(|t| t.values.first().map_or(word(&t.state), word));
        std::iter::once(word(&reading.state)).chain(things).collect::<Vec<_>>().join(" ")
    };
    assert_eq!(says(vec![], &["a", "b"]), "2 1 2");
    let same = || Step::flow(flow(), Duration::ZERO);
    assert_eq!(says(vec![times("10"), same(), each(plus_one), same()], &["a", "b"]), "2 11 21");
    assert_eq!(says(vec![times("10"), with(|_| panic!("password=123")), each(plus_one)], &["a", "b"]), "transform_failed");
    assert_eq!(says(vec![same().with_new_names()], &["a", "c"]), "1 1 transform_gave_none");
    assert_eq!(says(vec![same().with_new_names(), each(plus_one)], &["a", "c"]), "1 2 transform_gave_none", "a later one does not make it forgotten");
    // With other names the answer can be a word only, and still nobody says that the source should have given the new name.
    let word = Answer::of(vec![Line { why: Some(Kind::SaidBusy), ..line("a", 0) }]);
    let done = some(vec![same().with_new_names()]).then_sort(word, &source, &["all"][..].into(), Age { oldest: 0, ahead: 0 }, 5);
    assert!(matches!(&done.things[0].state, State::Gap(gap) if gap.trouble.kind == Kind::TransformGaveNone), "{done:?}");
    // The clock is that of the answer. Two lines into one, without a time that counts: it is as old as the older one.
    let older = Line { time: Stamp::At(4), values: vec![Field::NotThere], ..line("a", 0) };
    let together = with(|mut lines| { lines.truncate(1); lines[0].time = Stamp::Unreadable; Ok(lines) });
    let answer = Answer::of(vec![Line { time: Stamp::At(5), ..line("a", 1) }, older]);
    let done = some(vec![together]).then_sort(answer, &source, &["a"][..].into(), Age { oldest: 0, ahead: 0 }, 5);
    assert!(matches!(&done.things[0].state, State::Gap(gap) if gap.trouble.kind == Kind::TransformLeftOut), "{done:?}");
    // The second one makes the value, in one line of two. The first one is not to blame for not having made it.
    let mut two = Transforms { columns: vec![Column { name: "n".into(), decimals: 0, made: true }], steps: vec![same(), with(|mut lines| { lines[0].values = vec![Field::Number(7)]; Ok(lines) })] };
    let answer = Answer::of(vec![line("a", 0), Line { time: Stamp::None, ..line("a", 0) }]);
    let done = two.then_sort(answer.clone(), &source, &["a"][..].into(), Age { oldest: 0, ahead: 0 }, 5);
    assert_eq!(done.things[0].values, [State::Number(7)]);
    two.steps[1] = same();
    let done = two.then_sort(answer, &source, &["a"][..].into(), Age { oldest: 0, ahead: 0 }, 5);
    assert!(matches!(&done.things[0].values[0], State::Gap(gap) if gap.trouble.kind == Kind::TransformGaveNone), "{done:?}");
    // A name that an earlier transform made up does not go into the next one.
    let made_up = with(|mut lines| { lines.push(Line { thing: "c".into(), ..lines[0].clone() }); Ok(lines) });
    let none = with(|lines| { assert!(lines.iter().all(|l| &*l.thing != "c")); Ok(lines) });
    assert_eq!(says(vec![made_up, none], &["a", "c"]), "1 1 transform_new_name");
    // The evidence says which line of a flowchart it was.
    let bad = Flow::new().then(Stage::new("bad", |s| s.set("lines", json!([{"thing": "a"}, {"password": 123}]))));
    let State::Gap(gap) = reading(vec![Step::flow(bad, Duration::ZERO)], &["a"]).state else { panic!("a number") };
    assert_eq!(json!(gap.trouble.seen(&gap.facts)), json!({"at_line": 2, "transform": 1}));
}
