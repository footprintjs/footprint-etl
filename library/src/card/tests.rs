//! Cards and single moments from whole invented looks.
use super::*;
use crate::adapters::RowsReader;
use crate::ask::{Failure, Field};
use crate::book::Reader;
use crate::look::tests::{Little, START, little, little_crowd, looks};
use crate::shape::Things;
use crate::time::{Clocks, Time};
use std::time::Duration;

fn wall(at: i64) -> Wall {
    Wall(START + at)
}
fn text(at: i64) -> String {
    wall(at).to_string()
}
/// Somebody asks when all that is told has come.
fn with<T>(world: &Little, ask: impl FnOnce(&View) -> T) -> T {
    with_clocks(world, &world.an_hour_later(), ask)
}
fn with_clocks<T>(world: &Little, now: &Clocks, ask: impl FnOnce(&View) -> T) -> T {
    let reader = Reader::open(&world.folder.path("facts.db"), Duration::ZERO).unwrap();
    let view = reader.view(now).unwrap().unwrap();
    ask(&view)
}
const ABOUT: About = About { source: "s0", thing: Some("a"), value: Some("n") };

/// 41 for 100 seconds, no answer for 100, then 45 without a number for the first 50 of them.
fn story() -> Little {
    let mut world = little(vec![Box::new(|now| match now - START {
        ..100 => Ok(vec![("a", Field::Number(410)), ("b", Field::Number(1))]),
        100..200 => Err(Failure::SaidNoConnection),
        200..250 => Ok(vec![("a", Field::NoNumber), ("b", Field::Number(1))]),
        _ => Ok(vec![("a", Field::Number(455))]),
    })]);
    world.settings.shape.sources[0].values[0].decimals = 1;
    world.run(400);
    world
}

#[test]
fn a_card_says_what_was_there_what_was_missing_and_why_and_adds_up() {
    let world = story();
    let card = with(&world, |view| card(view, ABOUT, wall(-60), wall(460)).unwrap());
    assert_eq!(serde_json::to_value(&card).unwrap(), json!({
        "source": "s0", "system": "a", "number": "n", "what": "a number", "unit": "count",
        "from": text(-60), "to": text(460),
        "minutes_with_a_number": "4:10",
        // 100 seconds with 41, and 150 with 45.5.
        "mean": 43.7, "lowest": 41, "highest": 45.5,
        "minutes_without_a_number": {"no_connection": "1:40", "unreadable": "0:50"},
        "minutes_nobody_can_know": {"before_the_first_look": "1:00", "after_the_last_look": "1:00", "not_yet": "0:00", "no_longer_kept": "0:00"},
        "adds_up": true,
        "gaps": [
            {"from": text(100), "until": text(200), "minutes": "1:40", "why": "no_connection", "means": "there was no connection to it", "noticed_in": "the_call",
             "first_look": {"kind": "said_no_connection", "tries": 2, "failed": 2, "waited_ms": 580}},
            {"from": text(200), "until": text(250), "minutes": "0:50", "why": "unreadable", "means": "something came, but it could not be read", "noticed_in": "the_answer",
             "first_look": {"kind": "no_number"}},
        ],
        "more_gaps": 0,
    }));
    assert_eq!(shared_words(&card), json!([
        {"reason": "unavailable", "why": "no_connection", "from": text(100), "until": text(200)},
        {"reason": "invalid-data", "why": "unreadable", "from": text(200), "until": text(250)},
    ]));
    // A gap that began before the time of the card, and somebody we never heard of.
    let short = with(&world, |view| super::card(view, ABOUT, wall(150), wall(210)).unwrap());
    assert_eq!((short.gaps[0].began.clone(), short.gaps[0].minutes.as_str(), short.gaps[1].began.clone()), (Some(text(100)), "0:50", None));
    let nobody = with(&world, |view| super::card(view, About { thing: Some("x"), ..ABOUT }, wall(0), wall(60)).unwrap());
    assert_eq!((nobody.minutes_without_a_number, nobody.adds_up, nobody.mean), ([("nobody_asked", "1:00".to_owned())].into(), true, Value::Null));
}

#[test]
fn more_gaps_than_a_card_lists_are_counted() {
    let world = little(vec![Box::new(|now| if (now - START) / 10 % 2 == 0 { Ok(vec![("a", Field::Number(1))]) } else { Err(Failure::Limit) })]);
    world.run(1000);
    let card = with(&world, |view| card(view, ABOUT, wall(0), wall(1000)).unwrap());
    assert_eq!((card.gaps.len(), card.more_gaps, card.adds_up), (20, 30, true));
}

/// Finding of the judge: somebody was taken off the list while the source was silent. Until the source was back nobody could see
/// that, and still the card said "1 more gap".
#[test]
fn a_gap_that_nobody_can_see_does_not_count() {
    let mut world = little(vec![Box::new(|now| if (10..40).contains(&(now - START)) { Err(Failure::Limit) } else { Ok(vec![("a", Field::Number(1)), ("b", Field::Number(1))]) })]);
    let all = world.settings.clone();
    let mut only_a = all.clone();
    only_a.shape.sources[0].things = Things::Listed(vec!["a".into()]);
    for (settings, until) in [(&all, 20), (&only_a, 30), (&all, 50), (&only_a, 60)] {
        world.settings = settings.clone();
        world.run(until);
    }
    let gaps = |from: i64, to: i64| {
        let card = with(&world, |view| card(view, About { thing: Some("b"), ..ABOUT }, wall(from), wall(to)).unwrap());
        assert!(card.adds_up);
        (card.gaps.iter().map(|gap| gap.why).collect::<Vec<_>>(), card.more_gaps)
    };
    // It was taken off at 20, was back with the source at 40, and was taken off again at 50.
    assert_eq!([gaps(0, 30), gaps(0, 60), gaps(25, 60)], [(vec!["no_answer"], 0), (vec!["no_answer", "nobody_asked"], 0), (vec!["no_answer", "nobody_asked"], 0)]);
    assert_eq!([gaps(50, 60), gaps(55, 60)], [(vec!["nobody_asked"], 0), (vec!["nobody_asked"], 0)]);
}

/// Finding: whoever asked about a time without a look got no unit, and nothing about what the number means. And the same
/// count was called "things" only on a card.
#[test]
fn what_a_number_means_does_not_depend_on_the_time() {
    let world = story();
    let source = &world.settings.shape.sources[0];
    for (thing, value, means) in [
        (Some("a"), Some("n"), ("a number", "count")),
        (Some("a"), None, ("1 means that it was in the answer", "")),
        (None, None, ("how many different things were in the answer", "things")),
    ] {
        let card = with(&world, |view| card(view, About { source: "s0", thing, value }, wall(0), wall(60)).unwrap());
        assert_eq!((card.what.as_str(), card.unit.as_str()), means);
        // Before the first look, while it looked, after the last look, and still to come.
        for at in [-1, 5, 400, 10_000] {
            let then = with(&world, |view| then(view, None, source, thing, value, wall(at)).unwrap().remove(0));
            assert_eq!((then.what.as_str(), then.unit.as_str()), means, "{at}");
        }
    }
}

#[test]
fn one_moment_is_a_number_or_a_reason() {
    let world = story();
    let source = &world.settings.shape.sources[0];
    let at = |at: i64| with(&world, |view| then(view, None, source, Some("a"), Some("n"), wall(at)).unwrap().remove(0));
    let short = |t: Then| (t.value, t.came, t.no_number.map(|n| (n.why, n.from, n.until)));
    assert_eq!(short(at(99)), (json!(41), Some(text(0)), None));
    assert_eq!(short(at(100)), (Value::Null, None, Some(("no_connection", Some(text(100)), Some(text(200))))));
    assert_eq!(short(at(249)), (Value::Null, None, Some(("unreadable", Some(text(200)), Some(text(250))))));
    assert_eq!(short(at(399)), (json!(45.5), Some(text(250)), None));
    // Somebody asks an hour later. The second 4000 goes on right now.
    let quiet = [-1, 400, 4000, 4001].map(|moment| short(at(moment)).2.unwrap());
    assert_eq!(quiet, ["before_the_first_look", "after_the_last_look", "after_the_last_look", "not_yet"].map(|word| (word, None, None)));
    // "b" was in the answer at first. Now it is missing, and that goes on.
    let b = with(&world, |view| then(view, None, source, Some("b"), None, wall(300)).unwrap().remove(0));
    assert_eq!(short(b), (Value::Null, None, Some(("not_in_answer", Some(text(250)), None))));
}

#[test]
fn where_things_come_and_go_not_there_is_an_answer_and_never_a_guess() {
    let world = little_crowd(Box::new(|now| match now - START {
        ..10 => Ok(vec![("a", Field::Number(9)), ("b", Field::NoNumber)]),
        10..20 => Ok(vec![("a", Field::Number(9)), ("b", Field::Number(1))]),
        20..30 => Ok(vec![("b", Field::Number(1)), ("", Field::Number(1))]),
        30..40 => Err(Failure::SaidError),
        40..50 => Ok(vec![]),
        _ => Ok(vec![("a", Field::Number(9)), ("b", Field::Number(1)), ("", Field::Number(1))]),
    }));
    world.run(60);
    let source = &world.settings.shape.sources[0];
    let rows = RowsReader::open(&world.folder.path("rows.db"), Duration::ZERO).unwrap();
    let ask = |rows: Option<&RowsReader>, name: &str, at: i64| {
        let then = with(&world, |view| then(view, rows, source, Some(name), Some("n"), wall(at)).unwrap().remove(0));
        (then.value, then.no_number.map_or("", |n| n.why))
    };
    let at = |name: &str, at: i64| ask(Some(&rows), name, at);
    assert_eq!((at("a", 5), at("b", 5)), ((json!(9), ""), (Value::Null, "not_active_or_left_out")));
    assert_eq!((at("a", 15), at("b", 15)), ((json!(9), ""), (Value::Null, "not_active_or_left_out")));
    assert_eq!((at("a", 25), at("b", 25)), ((Value::Null, "not_active_or_unreadable"), (json!(1), "")));
    assert_eq!((at("a", 35), at("a", 45)), ((Value::Null, "error_answer"), (Value::Null, "not_active")));
    // Finding: somebody was left out here, and a line could not be used, too. Only one of the two was said.
    assert_eq!(at("b", 55), (Value::Null, "not_active_or_left_out_or_unreadable"));
    // Somebody was left out at this look. But "x" never came in this hour, so it was not "x".
    assert_eq!(at("x", 5), (Value::Null, "not_active"));
    // Nobody has the rows. For "x" the facts are enough.
    assert_eq!((ask(None, "a", 5), ask(None, "x", 5)), ((Value::Null, "rows_not_there"), (Value::Null, "not_active")));
}

/// Finding: right after a look a card counted all the time until the next one, although it had not come yet. With a look every eight
/// hours it said "eight hours with a number" one minute later.
#[test]
fn nobody_says_anything_about_a_time_that_has_not_come_yet() {
    let mut world = little(vec![Box::new(|now| Ok(vec![("a", Field::Number(if now < START + 3600 { 1 } else { 5 })), ("b", Field::Number(1))]))]);
    world.settings.pace = 3600;
    assert_eq!(looks(&mut world.open(1_000_000).unwrap(), 2), [None; 2]);
    world.time.pass(100_000);
    // The second of this question is the last one that is known.
    let now = world.time.clocks();
    let card = serde_json::to_value(with_clocks(&world, &now, |view| card(view, ABOUT, wall(0), wall(7200)).unwrap())).unwrap();
    assert_eq!([&card["minutes_with_a_number"], &card["minutes_nobody_can_know"]["not_yet"], &card["mean"]], [&json!("61:41"), &json!("58:19"), &json!(1.109)]);
    assert_eq!([&card["highest"], &card["adds_up"]], [&json!(5), &json!(true)]);
    let source = &world.settings.shape.sources[0];
    let then = |now: &Clocks, at: i64| with_clocks(&world, now, |view| then(view, None, source, Some("a"), Some("n"), wall(at)).unwrap().remove(0));
    assert_eq!((then(&now, 3700).value, then(&now, 3701).no_number.unwrap().why, then(&world.an_hour_later(), 3701).value), (json!(5), "not_yet", json!(5)));
}

/// Finding: somebody set the clock on the wall between two looks. Until the next look a card named all hours by the clock that was wrong,
/// and time that had come was "not yet".
#[test]
fn nobody_has_to_wait_for_the_next_look_after_somebody_set_the_clock() {
    let world = story();
    let ask = |from: i64, to: i64| serde_json::to_value(with_clocks(&world, &world.time.clocks(), |view| card(view, ABOUT, wall(from), wall(to)).unwrap())).unwrap();
    let before = ask(0, 400);
    // The clock was half an hour ahead, and somebody sets it right.
    world.time.change(|c| c.wall -= 1_800_000);
    let after = ask(-1800, -1400);
    for same in ["mean", "highest", "minutes_with_a_number", "minutes_without_a_number", "minutes_nobody_can_know", "adds_up"] {
        assert_eq!(before[same], after[same], "{same}");
    }
    assert_eq!([&after["minutes_with_a_number"], &after["gaps"][0]["from"]], [&json!("4:10"), &json!(text(-1700))]);
    // A minute later. What this clock has shown since the last look has come, and only the rest has not.
    world.time.pass(60_000);
    let nobody = ask(-1800, -1300)["minutes_nobody_can_know"].clone();
    assert_eq!(nobody, json!({"before_the_first_look": "0:00", "after_the_last_look": "1:01", "not_yet": "0:39", "no_longer_kept": "0:00"}));
    // The next look sees the clock as well, and changes nothing about the time before it.
    world.run(470);
    assert_eq!(ask(-1800, -1400), after);
}

/// The same for those who come and go. Their hours count a look with all of its time as soon as it is saved.
#[test]
fn an_hour_that_still_goes_on_counts_only_what_has_come_of_it() {
    let mut world = little_crowd(Box::new(|now| match now - START {
        ..10_800 => Ok(vec![("a", Field::Number(9)), ("b", Field::Number(1)), ("c", Field::NoNumber), ("d", Field::Number(2))]),
        ..21_600 => Ok(vec![("a", Field::Number(-4)), ("b", Field::Number(1)), ("c", Field::NoNumber)]),
        _ => Err(Failure::SaidError),
    }));
    world.settings.pace = 10_800;
    let mut one = world.open(1_000_000).unwrap();
    assert_eq!(looks(&mut one, 2), [None; 2]);
    // An hour and a half after the second look.
    world.time.pass(5_400_000);
    let ask = |now: &Clocks, thing: &'static str, value: Option<&'static str>, from: i64| {
        let card = serde_json::to_value(with_clocks(&world, now, |view| card(view, About { source: "s0", thing: Some(thing), value }, wall(from), wall(21_600)).unwrap())).unwrap();
        assert_eq!(card["adds_up"], json!(true), "{card:#}");
        ["minutes_with_a_number", "mean", "minutes_without_a_number", "minutes_active_without_a_row"].map(|field| card[field].clone())
    };
    let now = world.time.clocks();
    let of_the_second_look = |thing: &'static str| ask(&now, thing, Some("n"), 10_800);
    assert_eq!(of_the_second_look("a"), [json!("90:01"), json!(-4), json!({}), json!("90:01")]);
    assert_eq!(of_the_second_look("b"), [json!("90:01"), json!(1), json!({}), Value::Null]);
    assert_eq!(of_the_second_look("c"), [json!("0:00"), Value::Null, json!({"active_without_a_number": "90:01"}), json!("90:01")]);
    assert_eq!(of_the_second_look("d"), [json!("0:00"), Value::Null, json!({"not_active": "90:01"}), Value::Null]);
    assert_eq!(ask(&now, "a", None, 10_800)[..2], [json!("90:01"), json!(1)]);
    // 180 minutes with 9, and then 90 with -4. An hour later 60 more of them have come.
    assert_eq!(ask(&now, "a", Some("n"), 0)[..2], [json!("270:01"), json!(4.666)]);
    assert_eq!(ask(&world.an_hour_later(), "a", Some("n"), 10_800)[0], json!("150:01"));

    let source = &world.settings.shape.sources[0];
    let rows = RowsReader::open(&world.folder.path("rows.db"), Duration::ZERO).unwrap();
    let then = |now: &Clocks, thing: &str| with_clocks(&world, now, |view| then(view, Some(&rows), source, Some(thing), Some("n"), wall(15_000)).unwrap().remove(0).no_number.unwrap());
    // The look still speaks. So nobody knows its end, and the evidence counts only what has come of this hour.
    let still = then(&now, "a");
    assert_eq!((still.why, still.from, still.until), ("not_active_or_left_out", Some(text(10_800)), None));
    assert_eq!((&still.seen["active_s_in_this_hour"], &still.seen["with_a_row_s_in_this_hour"]), (&json!(1801), &json!(0)));
    // With its last second it is over, and not before.
    let clocks_at = |ms: i64| {
        let later = START * 1000 + ms - now.wall;
        Clocks { wall: now.wall + later, steady: now.steady + later, awake: now.awake + later, ..now.clone() }
    };
    assert_eq!([21_598_999, 21_599_000].map(|ms| then(&clocks_at(ms), "a").until), [None, Some(text(21_600))]);
    // When it is over, everybody knows. And a source without an answer has nothing ahead.
    assert_eq!(looks(&mut one, 1), [None]);
    world.time.pass(100_000);
    let now = world.time.clocks();
    assert_eq!((then(&now, "a").until, ask(&now, "b", Some("n"), 0)), (Some(text(21_600)), [json!("360:00"), json!(1), json!({}), json!("180:00")]));
    // Some hours of its newest answer are deleted, and one of them stays.
    assert_eq!(world.forget(20_000), 18_000);
    assert_eq!(ask(&now, "b", Some("n"), 0)[0], json!("60:00"));
}

/// Finding: whether a look covers a moment was decided with the pace of today.
#[test]
fn the_rows_of_a_look_count_as_long_as_the_look_did() {
    let mut world = little_crowd(Box::new(|_| Ok(vec![("a", Field::Number(9))])));
    world.settings.pace = 60;
    world.run(120);
    world.settings.pace = 10;
    world.run(200);
    let rows = RowsReader::open(&world.folder.path("rows.db"), Duration::ZERO).unwrap();
    let then = with(&world, |view| then(view, Some(&rows), &world.settings.shape.sources[0], Some("a"), Some("n"), wall(45)).unwrap().remove(0));
    assert_eq!((then.value, then.no_number), (json!(9), None));
}

/// Finding: these totals were written at each look, and nobody could ask for them. A card said "nobody asked".
#[test]
fn a_card_about_somebody_who_comes_and_goes_knows_the_time_without_a_row_too() {
    let world = little_crowd(Box::new(|now| match now - START {
        4000..4100 => Err(Failure::SaidError),
        t => Ok(vec![("a", Field::Number(9)), ("b", if (100..200).contains(&t) { Field::NoNumber } else { Field::Number(1) })].split_off(usize::from(t >= 1800))),
    }));
    world.run(5000);
    let about = |thing: &'static str, value: Option<&'static str>| About { source: "s0", thing: Some(thing), value };
    // Only whole hours are added up. So this is the first hour, and the second one as far as it is told.
    let card = |about: About| serde_json::to_value(with(&world, |view| card(view, about, wall(600), wall(4500)).unwrap())).unwrap();
    let nothing = json!({"before_the_first_look": "0:00", "after_the_last_look": "0:00", "not_yet": "0:00", "no_longer_kept": "0:00"});
    let gap = json!([{"from": text(4000), "until": text(4100), "minutes": "1:40", "why": "error_answer", "means": "it answered with an error", "noticed_in": "the_call",
        "first_look": {"kind": "said_error", "tries": 2, "failed": 2, "waited_ms": 580}}]);
    assert_eq!(card(about("b", Some("n"))), json!({
        "source": "s0", "system": "b", "number": "n", "what": "a number", "unit": "count",
        "from": text(0), "to": text(5000), "only_whole_hours": true,
        "minutes_with_a_number": "80:00", "mean": 1,
        "minutes_without_a_number": {"error_answer": "1:40", "active_without_a_number": "1:40"},
        "minutes_active_without_a_row": "30:00",
        "minutes_nobody_can_know": nothing, "adds_up": true, "gaps": gap, "more_gaps": 0,
    }));
    let a = card(about("a", Some("n")));
    assert_eq!((&a["mean"], &a["minutes_with_a_number"], &a["minutes_without_a_number"]), (&json!(9), &json!("30:00"), &json!({"error_answer": "1:40", "not_active": "51:40"})));
    let nobody = card(about("x", None));
    assert_eq!((&nobody["minutes_with_a_number"], &nobody["minutes_without_a_number"], &nobody["adds_up"]), (&json!("0:00"), &json!({"error_answer": "1:40", "not_active": "81:40"}), &json!(true)));
    // The last look told until 5000. Now it is 8600, and the question goes further than that.
    let later = serde_json::to_value(with(&world, |view| super::card(view, about("b", None), wall(4200), wall(9000)).unwrap())).unwrap();
    assert_eq!([&later["from"], &later["to"], &later["adds_up"]], [&json!(text(3600)), &json!(text(9000)), &json!(true)]);
    assert_eq!(later["minutes_nobody_can_know"], json!({"before_the_first_look": "0:00", "after_the_last_look": "60:01", "not_yet": "6:39", "no_longer_kept": "0:00"}));
}

/// How many were there, and how many of them have no row. Without the second number nobody knows how much is missing.
#[test]
fn a_card_about_such_a_source_says_how_many_were_left_out() {
    let world = little_crowd(Box::new(|now| Ok(vec![("a", Field::Number(9)), ("b", Field::Number(1)), ("", Field::Number(1))].split_off(usize::from(now >= START + 100)))));
    world.run(200);
    let source = About { source: "s0", thing: None, value: None };
    let card = serde_json::to_value(with(&world, |view| card(view, source, wall(0), wall(200)).unwrap())).unwrap();
    assert_eq!((&card["mean"], &card["left_out"], &card["not_used"]), (&json!(1.5), &json!({"mean": 0.5, "lowest": 0, "highest": 1}), &json!({"mean": 1, "lowest": 1, "highest": 1})));
    let then = |at: i64| with(&world, |view| then(view, None, &world.settings.shape.sources[0], None, None, wall(at)).unwrap().remove(0));
    assert_eq!((then(50).value, then(50).left_out, then(50).not_used), (json!(2), Some(1), Some(1)));
    assert_eq!((then(150).value, then(150).left_out, then(150).not_used), (json!(1), Some(0), Some(1)));
}

/// Finding of the judge: for a time with a full hour in it, a thing had no lowest and no highest number.
#[test]
fn whatever_is_there_has_the_number_one_also_in_a_long_time() {
    let world = little(vec![Box::new(|now| match now - START {
        5000..5100 => Ok(vec![]),
        5100..9000 => Ok(vec![("b", Field::Number(3))]),
        _ => Ok(vec![("a", Field::Number(3)), ("b", Field::Number(3))]),
    })]);
    world.run(12_000);
    let card = |thing: Option<&'static str>, from: i64, to: i64| {
        let card = with(&world, |view| card(view, About { source: "s0", thing, value: None }, wall(from), wall(to)).unwrap());
        serde_json::to_value(card).map(|c| (c["lowest"].clone(), c["highest"].clone())).unwrap()
    };
    assert_eq!((card(Some("a"), 0, 60), card(Some("a"), 0, 12_000)), ((json!(1), json!(1)), (json!(1), json!(1))));
    // It was not there in all of this time, so there is no number. Then it came back in the middle of an hour.
    assert_eq!((card(Some("a"), 5200, 8900), card(Some("a"), 5200, 12_000)), ((Value::Null, Value::Null), (json!(1), json!(1))));
    assert_eq!(card(None, 0, 12_000), (json!(1), json!(2)));
}

/// Nobody can do this by accident, because the book refuses it. But who takes its guard away can.
#[test]
fn a_card_from_which_somebody_took_rows_says_that_it_does_not_add_up() {
    let world = little(vec![Box::new(|now| Ok(vec![("a", Field::Number((now - START) / 100)), ("b", Field::Number(1))]))]);
    world.run(1000);
    let ask = || [(250, 450), (250, 750), (250, 950)].map(|(from, to)| with(&world, |view| card(view, ABOUT, wall(from), wall(to)).unwrap().adds_up));
    assert_eq!(ask(), [true; 3]);
    let db = crate::door::sqlite::Db::open(&world.folder.path("facts.db"), crate::door::sqlite::How::Write, Duration::ZERO).unwrap();
    assert!(db.run("DELETE FROM said WHERE number = 5", &[]).is_err());
    db.run("DROP TRIGGER what_still_holds_stays", &[]).unwrap();
    db.run("DELETE FROM said WHERE at < ?", &[(START + 600).into()]).unwrap();
    assert_eq!(ask(), [false; 3]);
}

/// Old rows are gone. The one that still holds is there, and for the time before it nobody invents anything.
#[test]
fn what_is_deleted_is_a_time_that_nobody_can_know() {
    // It begins 150 seconds before a full hour. No answer from 50 before until 50 after it, and then no number for a while.
    let world = little(vec![Box::new(|now| match now - START {
        ..-50 => Ok(vec![("a", Field::Number(41)), ("b", Field::Number(1))]),
        -50..50 => Err(Failure::SaidNoConnection),
        _ => Ok(vec![("a", Field::NoNumber), ("b", Field::Number(1))]),
    })]);
    world.time.change(|c| c.wall -= 150_000);
    world.run(300);
    assert_eq!(world.forget(60), 0);
    let card = serde_json::to_value(with(&world, |view| card(view, ABOUT, wall(-100), wall(100)).unwrap())).unwrap();
    assert_eq!(card["minutes_nobody_can_know"], json!({"before_the_first_look": "0:00", "after_the_last_look": "0:00", "not_yet": "0:00", "no_longer_kept": "1:40"}));
    assert_eq!((&card["minutes_without_a_number"], &card["adds_up"]), (&json!({"no_connection": "0:50", "unreadable": "0:50"}), &json!(true)));
    assert_eq!((&card["gaps"][0]["from"], &card["gaps"][0]["began"]), (&json!(text(0)), &json!(text(-50))));
    let why = |at: i64| with(&world, |view| then(view, None, &world.settings.shape.sources[0], Some("a"), Some("n"), wall(at)).unwrap().remove(0)).no_number.map(|n| n.why);
    assert_eq!((why(-100), why(-1), why(0)), (Some("no_longer_kept"), Some("no_longer_kept"), Some("no_connection")));
}

/// Finding: of an hour there is one sum. A limit in the middle of the hour took it away, and a card about three seconds
/// said that thirteen were deleted.
#[test]
fn no_hour_is_ever_torn_apart() {
    let world = little_crowd(Box::new(|_| Ok(vec![("a", Field::Number(9)), ("b", Field::Number(1))])));
    world.run(5000);
    let card = |thing: Option<&'static str>| serde_json::to_value(with(&world, |view| card(view, About { source: "s0", thing, value: None }, wall(0), wall(5000)).unwrap())).unwrap();
    let both = || [Some("b"), None].map(card).map(|c| [&c["minutes_with_a_number"], &c["minutes_nobody_can_know"]["no_longer_kept"], &c["adds_up"]].map(Clone::clone));
    assert_eq!((world.forget(1800), both()), (0, [(); 2].map(|_| [json!("83:20"), json!("0:00"), json!(true)])));
    assert_eq!((world.forget(4000), both()), (3600, [(); 2].map(|_| [json!("23:20"), json!("60:00"), json!(true)])));
}

/// Finding: with a time that has not come yet everything was gone, and nothing was left to ask about.
#[test]
fn the_hour_of_the_last_look_always_stays() {
    let world = story();
    assert_eq!(world.forget(1_000_000_000), 0);
    let card = with(&world, |view| card(view, ABOUT, wall(0), wall(400)).unwrap());
    assert_eq!((card.minutes_with_a_number.as_str(), card.adds_up), ("4:10", true));
    // The next hour begins with the next look. So this one is still the last.
    let world = little_crowd(Box::new(|_| Ok(vec![("a", Field::Number(9))])));
    world.run(3600);
    assert_eq!((world.forget(3600), world.forget(7200)), (0, 0));
}

/// Somebody pulls the plug, and when the computer is back, its clock is 500 seconds behind. So it shows a time once more.
#[test]
fn a_time_that_the_clock_showed_twice_is_told() {
    let world = little(vec![Box::new(|_| Ok(vec![("a", Field::Number(1)), ("b", Field::Number(1))]))]);
    world.run(1000);
    world.time.change(|c| *c = Clocks { wall: c.wall - 500_000, steady: 5_000_000, awake: 5_000_000, boot: "two".into() });
    world.run(300);
    let card = serde_json::to_value(with(&world, |view| card(view, ABOUT, wall(400), wall(1010)).unwrap())).unwrap();
    assert_eq!(card["adds_up"], json!(true), "{card:#}");
    assert_eq!(card["minutes_nobody_can_know"]["the_clock_showed_twice"], json!("5:00"), "{card:#}");
}

/// The computer was off for 300 seconds, and some time later its clock is set 200 seconds back. That counts for everything since
/// the new start, but not for the gap before it.
#[test]
fn a_gap_ends_on_the_clock_on_which_it_began() {
    let world = little(vec![Box::new(|_| Ok(vec![("a", Field::Number(1)), ("b", Field::Number(1))]))]);
    world.run(100);
    world.time.change(|c| *c = Clocks { wall: c.wall + 300_000, steady: 5_000_000, awake: 5_000_000, boot: "two".into() });
    world.run(100);
    world.time.change(|c| c.wall -= 200_000);
    world.run(200);
    let card = serde_json::to_value(with(&world, |view| card(view, ABOUT, wall(0), wall(400)).unwrap())).unwrap();
    let gap = &card["gaps"][0];
    assert_eq!((&gap["from"], &gap["until"], &gap["minutes"], &card["adds_up"]), (&json!(text(100)), &json!(text(400)), &json!("5:00"), &json!(true)), "{card:#}");
}

/// The clock was right, then the computer began again, and then somebody set the clock 500 seconds ahead.
#[test]
fn a_time_that_the_clock_never_showed_is_told() {
    let world = little(vec![Box::new(|_| Ok(vec![("a", Field::Number(1)), ("b", Field::Number(1))]))]);
    world.run(100);
    world.time.change(|c| c.boot = "two".into());
    world.run(200);
    world.time.change(|c| c.wall += 500_000);
    world.run(300);
    let card = serde_json::to_value(with(&world, |view| card(view, ABOUT, wall(50), wall(750)).unwrap())).unwrap();
    assert_eq!((&card["minutes_nobody_can_know"]["the_clock_never_showed"], &card["adds_up"]), (&json!("8:20"), &json!(true)), "{card:#}");
}

/// Things come and go there, and its script never got an answer so far. Each question gets a reason, and none ends with an error of
/// the database.
#[test]
fn whoever_asks_about_a_source_that_never_answered_gets_a_reason() {
    let world = little_crowd(Box::new(|_| Err(Failure::SaidRefused)));
    world.run(100);
    let now = world.an_hour_later();
    let source = &world.settings.shape.sources[0];
    for (thing, value) in [(None, None), (Some("a"), None), (Some("a"), Some("n"))] {
        let card = with_clocks(&world, &now, |view| card(view, About { source: "s0", thing, value }, wall(0), wall(100)).unwrap());
        assert_eq!((card.minutes_without_a_number.get("refused").map(|_| ()), card.minutes_with_a_number.as_str(), card.adds_up), (Some(()), "0:00", true), "{thing:?} {value:?} {card:?}");
        let moment = with_clocks(&world, &now, |view| then(view, None, source, thing, value, wall(50)).unwrap());
        assert_eq!(moment.iter().map(|then| then.no_number.as_ref().map(|no| no.why)).collect::<Vec<_>>(), [Some("refused")], "{thing:?} {value:?} {moment:?}");
    }
}
