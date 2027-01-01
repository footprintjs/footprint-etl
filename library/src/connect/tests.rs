use super::*;
use crate::ask::{Failure, Field};
use crate::book::Reader;
use crate::look::tests::{Little, START, learned, little, little_crowd, looks};
use crate::shape::Things;
use crate::time::{Clocks, Time};
use std::time::Duration;

fn world() -> Little {
    // "a" changes at 100, "Node-1" at 100 and at 200, and between 300 and 400 there is no answer.
    let mut world = little(vec![Box::new(|now| match now - START {
        300..400 => Err(Failure::Limit),
        t => Ok(vec![("a", Field::Number(if t < 100 { 1 } else { 50 })), ("Node-1", Field::Number(1 + t / 100 * 10)), ("node_1", Field::Number(7)), ("müller-1", Field::Number(7))]),
    })]);
    world.settings.shape.sources[0].things = Things::Listed(["a", "Node-1", "node_1", "müller-1"].map(Into::into).to_vec());
    world.run(500);
    world
}
fn ask(world: &Little, by: By, at: i64) -> Connection {
    ask_at(world, &world.an_hour_later(), by, at)
}
fn ask_at(world: &Little, now: &Clocks, by: By, at: i64) -> Connection {
    let reader = Reader::open(&world.folder.path("facts.db"), Duration::ZERO).unwrap();
    let view = reader.view(now).unwrap().unwrap();
    connect(&view, None, &world.settings.shape.sources[0], by, Some("n"), Wall(START + at)).unwrap()
}
fn systems(c: &Connection) -> Vec<&str> {
    c.systems.iter().map(|p| p.system.as_str()).collect()
}

#[test]
fn everybody_by_name_and_no_more_than_somebody_wants() {
    let everybody = |world: &Little, source: &str, most: usize| {
        let reader = Reader::open(&world.folder.path("facts.db"), Duration::ZERO).unwrap();
        reader.view(&world.an_hour_later()).unwrap().unwrap().everybody(source, most).unwrap()
    };
    let world = world();
    assert_eq!(everybody(&world, "s0", 9), ["Node-1", "a", "müller-1", "node_1"]);
    assert_eq!((everybody(&world, "s0", 2).len(), everybody(&world, "nobody", 9).len()), (2, 0));
    // Where things come and go, they stand in another table.
    let crowd = little_crowd(Box::new(|_| Ok(vec![("x", Field::Number(1)), ("y", Field::Number(2))])));
    crowd.run(20);
    assert!(everybody(&crowd, "s0", 1).len() == 1);
}

#[test]
fn by_name_it_is_sure_or_it_says_why_not() {
    let world = world();
    let by = |name: &str, at: i64| ask(&world, By::Name(name), at);
    let one = by("MÜLLER 1", 150);
    assert_eq!((one.answer, one.sure, systems(&one), one.systems[0].then[0].value.clone()), ("same_name", true, vec!["müller-1"], 7.into()));
    // Finding: "möller-1" was the same.
    let other = by("möller-1", 150);
    assert_eq!((other.answer, other.sure, systems(&other)), ("name_not_known_there", false, vec![]));
    let two = by("NODE 1", 150);
    assert_eq!((two.answer, two.sure, systems(&two)), ("name_fits_several", false, vec!["Node-1", "node_1"]));
    assert_eq!(systems(&by("node_1", 150)), ["node_1"], "written in the same way");
    // The partner is known, but it had no number then.
    let then = &by("a", 350).systems[0].then[0];
    assert_eq!((then.value.clone(), then.no_number.as_ref().unwrap().why), (Value::Null, "no_answer"));
}

/// Finding: a name that nobody had was "the same name", and sure.
#[test]
fn where_things_come_and_go_a_name_that_nobody_had_is_no_partner() {
    let world = little_crowd(Box::new(|now| match now - START {
        ..20 => Ok(vec![("a", Field::Number(9)), ("Node-1", Field::Number(1))]),
        20..30 => Ok(vec![]),
        _ => Err(Failure::SaidError),
    }));
    world.run(60);
    let (reader, rows) = (Reader::open(&world.folder.path("facts.db"), Duration::ZERO).unwrap(), RowsReader::open(&world.folder.path("rows.db"), Duration::ZERO).unwrap());
    let view = reader.view(&world.an_hour_later()).unwrap().unwrap();
    let ask = |by: By, at: i64| connect(&view, Some(&rows), &world.settings.shape.sources[0], by, Some("n"), Wall(START + at)).unwrap();
    let by = |name: &str, at: i64| {
        let c = ask(By::Name(name), at);
        let then = &c.systems[0].then[0];
        (c.answer, c.sure, c.systems[0].system.clone(), then.value.clone(), then.no_number.as_ref().map_or("", |n| n.why))
    };
    let row = |answer: &'static str, sure: bool, system: &str, value: Value, why: &'static str| (answer, sure, system.to_owned(), value, why);
    assert_eq!(by("A", 5), row("same_name", true, "a", 9.into(), ""));
    // It was there and has no row. It is still the right one.
    assert_eq!(by("node_1", 5), row("same_name", true, "Node-1", Value::Null, "not_active_or_left_out"));
    assert_eq!(by("a", 25), row("same_name", true, "a", Value::Null, "not_active"));
    assert_eq!(by("x", 5), row("name_not_there_then", false, "x", Value::Null, "not_active"));
    // At this moment nobody could see who was there.
    assert_eq!(by("x", 35), row("unknown_time", false, "x", Value::Null, "error_answer"));
    assert_eq!(by("x", -5), row("unknown_time", false, "x", Value::Null, "before_the_first_look"));
    // And nobody writes down when their numbers changed.
    let near = ask(By::Time { value: "n", seconds: 30, least: 1 }, 15);
    assert_eq!((near.answer, near.sure, near.systems.len()), ("changes_not_kept", false, 0));
}

#[test]
fn more_systems_than_are_listed_are_counted() {
    const NAMES: [&str; 25] = ["a", "b", "c", "d", "e", "f", "g", "h", "i", "j", "k", "l", "m", "n", "o", "p", "q", "r", "s", "t", "u", "v", "w", "x", "y"];
    let mut world = little(vec![Box::new(|now| Ok(NAMES.map(|n| (n, Field::Number(if now < START + 100 { 1 } else { 50 }))).to_vec()))]);
    world.settings.shape.sources[0].things = Things::Listed(NAMES.map(Into::into).to_vec());
    world.run(300);
    let near = ask(&world, By::Time { value: "n", seconds: 30, least: 10 }, 110);
    assert_eq!((near.answer, near.systems.len(), near.more_systems), ("several_near_in_time", 20, 5));
}

/// Somebody who came only during this time, or never, had no number before. A change of theirs would not have been seen.
#[test]
fn whoever_had_no_number_at_first_counts_as_unknown() {
    let mut world = little(vec![Box::new(|now| {
        let mut lines = vec![("a", Field::Number(1))];
        if now - START >= 120 {
            lines.push(("late", Field::Number(50)));
        }
        Ok(lines)
    })]);
    world.settings.shape.sources[0].things = Things::Listed(["a", "late", "never"].map(Into::into).to_vec());
    world.run(500);
    let by = |at: i64| ask(&world, By::Time { value: "n", seconds: 30, least: 10 }, at);
    assert_eq!((by(110).answer, by(110).systems_without_numbers_then), ("too_far_in_time", Some(2)));
    assert_eq!(by(300).systems_without_numbers_then, Some(1));
    // Before the first look nobody saw anything.
    assert_eq!(by(10).systems_without_numbers_then, Some(3));
}

#[test]
fn by_time_it_is_only_a_maybe_and_says_what_nobody_can_know() {
    let world = world();
    let by = |at: i64, seconds: i64| ask(&world, By::Time { value: "n", seconds, least: 10 }, at);
    let near = by(190, 30);
    assert_eq!((near.answer, near.sure, systems(&near), near.systems[0].seconds_away, near.systems_without_numbers_then, near.can_still_change), ("near_in_time", false, vec!["Node-1"], Some(10), Some(0), false));
    assert_eq!(near.systems[0].changed.as_ref().map(|c| (c.from.clone(), c.to.clone())), Some((11.into(), 21.into())));
    // Both changed in the same look.
    let several = by(110, 30);
    assert_eq!((several.answer, systems(&several)), ("several_near_in_time", vec!["Node-1", "a"]));
    // The same distance to both sides: 100 and 200.
    assert_eq!(systems(&by(150, 60)), ["Node-1", "Node-1", "a"]);
    assert_eq!((by(150, 40).answer, by(150, 40).systems_without_numbers_then), ("too_far_in_time", Some(0)));
    // While nobody answered, a change would have no moment. So this is said, too.
    let hidden = by(390, 30);
    assert_eq!((hidden.answer, hidden.systems_without_numbers_then), ("too_far_in_time", Some(4)));
    // The book ends at 500.
    assert_eq!((by(490, 30).answer, by(490, 30).can_still_change, by(600, 30).answer, by(600, 30).can_still_change), ("too_far_in_time", true, "unknown_time", true));
}

/// A look every hour, the second one 100 seconds ago. Its time has not come yet, but nothing new can be written before it is over.
#[test]
fn what_has_not_come_yet_can_still_change_and_what_the_last_look_told_can_not() {
    let mut world = little(vec![Box::new(|now| Ok(vec![("a", Field::Number(if now < START + 3600 { 1 } else { 5 })), ("b", Field::Number(1))]))]);
    world.settings.pace = 3600;
    assert_eq!(looks(&mut world.open(1_000_000).unwrap(), 2), [None; 2]);
    world.time.pass(100_000);
    let near = |at: i64| {
        let found = ask_at(&world, &world.time.clocks(), By::Time { value: "n", seconds: 3000, least: 1 }, at);
        (found.answer, found.can_still_change)
    };
    assert_eq!([near(3700), near(3701), near(7100)], [("near_in_time", false), ("unknown_time", true), ("unknown_time", true)]);
}

/// Finding of the judge: the question ended with an error of the database, because no look had made the table of the hours.
#[test]
fn where_things_come_and_go_a_source_that_never_answered_gives_a_reason_too() {
    let world = little_crowd(Box::new(|_| Err(Failure::SaidError)));
    world.run(60);
    let (reader, rows) = (Reader::open(&world.folder.path("facts.db"), Duration::ZERO).unwrap(), RowsReader::open(&world.folder.path("rows.db"), Duration::ZERO).unwrap());
    let view = reader.view(&world.an_hour_later()).unwrap().unwrap();
    let c = connect(&view, Some(&rows), &world.settings.shape.sources[0], By::Name("a"), Some("n"), Wall(START + 5)).unwrap();
    assert_eq!((c.answer, c.sure, c.systems[0].then[0].no_number.as_ref().map(|n| n.why)), ("unknown_time", false, Some("error_answer")));
}

/// Finding of the judge: a change at the first moment of this time needs a number before it. Without one nobody would have seen it.
#[test]
fn whoever_got_its_first_number_right_then_may_have_changed_too() {
    let world = little(vec![Box::new(|now| Ok(vec![("a", Field::Number(1)), ("b", if now < START + 100 { Field::NoNumber } else { Field::Number(2) })]))]);
    world.run(200);
    let without = |at: i64, seconds: i64| ask(&world, By::Time { value: "n", seconds, least: 1 }, at).systems_without_numbers_then;
    // Both began at 0. At 100 "b" got its first number.
    assert_eq!((without(0, 0), without(1, 0), without(5, 5)), (Some(2), Some(1), Some(2)));
    assert_eq!((without(100, 0), without(101, 0), without(110, 9)), (Some(1), Some(0), Some(0)));
}

/// Finding of the judge: the next look can begin right where the last one ended. A change that it finds there was not counted.
#[test]
fn what_the_next_look_finds_right_away_can_still_change_the_answer() {
    let world = world();
    // The book ends at 500. Nothing changes by 100 or more.
    let open = |at: i64, seconds: i64, least: i64| ask(&world, By::Time { value: "n", seconds, least }, at).can_still_change;
    assert_eq!((open(480, 19, 100), open(480, 20, 100), open(480, 21, 100)), (false, true, true));
    // A change at 200 is 150 seconds away, and one at 500 would be just as near.
    assert_eq!((open(350, 200, 5), open(349, 200, 5)), (true, false));
}

/// The same for somebody whose very first row stands exactly where this time begins.
#[test]
fn whoever_came_for_the_first_time_right_then_had_no_number_before() {
    let world = learned(Box::new(|now| Ok([("a", Field::Number(1)), ("late", Field::Number(2))][..if now < START + 120 { 1 } else { 2 }].to_vec())));
    world.run(200);
    let without = |at: i64, seconds: i64| ask(&world, By::Time { value: "n", seconds, least: 1 }, at).systems_without_numbers_then;
    assert_eq!((without(130, 11), without(130, 10), without(130, 9)), (Some(1), Some(1), Some(0)));
}

/// However well a name fits, nobody knows any more what was then. And next to such a time a change may be missing.
#[test]
fn at_a_moment_that_is_deleted_nobody_knows_a_partner() {
    // It begins 200 seconds before a full hour. "b" changes every 100 seconds, also at this hour.
    let world = little(vec![Box::new(|now| Ok(vec![("a", Field::Number(1)), ("b", Field::Number((now - START).div_euclid(100)))]))]);
    world.time.change(|c| c.wall -= 200_000);
    world.run(400);
    let near = |at: i64| { let c = ask(&world, By::Time { value: "n", seconds: 20, least: 1 }, at); (c.answer, c.systems_without_numbers_then) };
    assert_eq!((near(-90), near(10), near(30)), (("near_in_time", Some(0)), ("near_in_time", Some(0)), ("too_far_in_time", Some(0))));
    assert_eq!(world.forget(50), 0);
    assert_eq!((near(-90), near(10), near(30)), (("unknown_time", None), ("too_far_in_time", Some(2)), ("too_far_in_time", Some(0))));
    let named = ask(&world, By::Name("a"), -90);
    assert_eq!((named.answer, named.systems[0].then[0].no_number.as_ref().map(|n| n.why)), ("same_name", Some("no_longer_kept")));
    // Where things come and go, only the rows of that time know who was there.
    let world = little_crowd(Box::new(|_| Ok(vec![("a", Field::Number(1))])));
    world.run(5000);
    let named = |name: &str, at: i64| ask(&world, By::Name(name), at).answer;
    assert_eq!((named("a", 100), named("x", 100)), ("same_name", "name_not_there_then"));
    assert_eq!(world.forget(3700), 3600);
    assert_eq!((named("a", 100), named("a", 3600)), ("unknown_time", "same_name"));
    assert_eq!((named("x", 100), named("x", 3600)), ("unknown_time", "name_not_there_then"));
}

/// Finding: "VOL_1" came in one hour and "vol-1" in the next one. For either hour the answer was "sure", because the other
/// one was not there just then.
#[test]
fn where_things_come_and_go_all_names_decide_who_can_be_meant() {
    let world = little_crowd(Box::new(|now| Ok(vec![(if now < START + 3600 { "VOL_1" } else { "vol-1" }, Field::Number(1)), (if now < START + 3600 { "Node-7" } else { "b" }, Field::Number(2))])));
    world.run(5000);
    let by = |name: &str, at: i64| { let c = ask(&world, By::Name(name), at); (c.answer, c.sure, systems(&c).join(" ")) };
    let not_sure = ("name_fits_several", false, "VOL_1 vol-1".to_owned());
    assert_eq!((by("Vol 1", 100), by("Vol 1", 4000)), (not_sure.clone(), not_sure));
    // Written in the same way it is this one, and it was there or it was not.
    assert_eq!((by("vol-1", 100), by("vol-1", 4000)), (("name_not_there_then", false, "vol-1".into()), ("same_name", true, "vol-1".into())));
    // Only one there has this name, but it was not there in this hour. The answer says who is meant.
    assert_eq!((by("node 7", 100), by("node 7", 4000)), (("same_name", true, "Node-7".into()), ("name_not_there_then", false, "Node-7".into())));
    // Nobody can be mixed up with somebody whose time is deleted.
    assert_eq!(world.forget(4000), 3600);
    assert_eq!((by("Vol 1", 4000), by("node 7", 4000)), (("same_name", true, "vol-1".into()), ("name_not_there_then", false, "node 7".into())));
}

/// Finding: "nobody there has this name" was said about a system on the list, because its source never answered so far.
#[test]
fn whoever_is_on_the_list_is_known_also_before_the_first_answer() {
    let world = little(vec![Box::new(|_| Err(Failure::SaidRefused))]);
    world.run(100);
    let c = ask(&world, By::Name("A"), 50);
    assert_eq!((c.answer, c.sure, systems(&c), c.systems[0].then[0].no_number.as_ref().map(|n| n.why)), ("same_name", true, vec!["a"], Some("refused")));
    assert_eq!(ask(&world, By::Name("x"), 50).answer, "name_not_known_there");
}
