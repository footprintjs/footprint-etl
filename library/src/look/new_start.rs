//! Somebody starts the program in the time that the last look has told already. It has nothing to do yet, for a slow script for
//! hours. But it looks after the book again, and everybody can see that.
use super::tests::{Little, START, good, little, row};
use crate::notebook::Health;
use crate::time::Clocks;
use std::sync::Arc;
use std::sync::atomic::{AtomicI64, Ordering::Relaxed};

const HOUR: i64 = 3600;

/// A script that looks every eight hours. The first look is at `START`.
fn slow() -> Little {
    let mut world = little(vec![Box::new(good)]);
    world.settings.pace = 8 * HOUR;
    world.time.pass((8 * HOUR - START.rem_euclid(8 * HOUR)) % (8 * HOUR) * 1000);
    world
}
/// Seconds after `START` on the steady clock, also after a new start of the computer.
fn now(world: &Little) -> i64 {
    (world.time.0.lock().unwrap().wall - START * 1000).div_euclid(1000)
}
/// Does it look, does it run, did somebody stop it, and how many seconds ago was its last sign of life?
fn health(world: &Little) -> (bool, bool, bool, Option<i64>) {
    let health = Health::of(&world.folder.path("facts.db.notes"), || world.time.0.lock().unwrap().clone()).unwrap();
    (health.looks, health.runs, health.stopped_by_somebody, health.last_sign_s_ago)
}
/// The computer was started again, and that took so many seconds. Its other clocks begin anew.
fn restart_the_computer(world: &Little, seconds: i64) {
    world.time.change(|clocks| *clocks = Clocks { wall: clocks.wall + seconds * 1000, steady: 7_000, awake: 7_000, boot: "two".into() });
}

#[test]
fn a_restarted_computer_is_no_clock_that_somebody_set() {
    let world = slow();
    let first = now(&world);
    let mut one = world.open(100_000_000).unwrap();
    let moment = one.wait().unwrap();
    assert_eq!(one.look(moment).refused, None);
    drop(one);
    world.time.pass(2 * HOUR * 1000);
    restart_the_computer(&world, 60);
    let mut two = world.open(100_000_000).unwrap();
    let next = two.wait().unwrap();
    assert_eq!((next.at - START, next.wall - START, next.set), (first + 8 * HOUR, first + 8 * HOUR, 0));
    assert_eq!(two.look(next).refused, None);
    assert_eq!((world.rows(&[]), world.messages()), (vec![row(first, "1")], vec![]));
}

#[test]
fn whoever_starts_says_so_at_once_also_when_the_next_look_is_hours_away() {
    let world = slow();
    let first = now(&world);
    world.run(first + 60);
    assert_eq!(health(&world), (false, false, true, Some(0)));
    world.time.pass(HOUR * 1000);
    let mut two = world.open(first + 2 * HOUR).unwrap();
    assert!(two.wait().is_none());
    assert_eq!(health(&world), (true, true, false, Some(HOUR - 60)));
    // And whoever ends suddenly is gone at once, and not only when some looks are missing.
    drop(two);
    assert_eq!(health(&world), (false, false, false, Some(HOUR - 60)));
}

/// It looks every ten seconds, and somebody stopped it in the time of its second look. That one has told everything until 20.
fn stopped_at_12() -> Little {
    let world = little(vec![Box::new(good)]);
    world.run(12);
    assert_eq!(health(&world), (false, false, true, Some(0)));
    world
}

/// Until now the book and the notes said "stopped", because that was the last thing that either of them had heard.
#[test]
fn whoever_dies_while_it_waits_was_not_stopped() {
    for (is_stopped, why, messages) in [(false, "silent", vec![row(20, "program_was_silent")]), (true, "stopped", vec![])] {
        let world = stopped_at_12();
        let mut two = world.open(15).unwrap();
        if is_stopped {
            two.run(|_| panic!("it is not time for a look")).unwrap();
        } else {
            assert!(two.wait().is_none());
        }
        drop(two);
        world.time.pass(100_000);
        world.run(130);
        assert_eq!((world.rows(&[]), world.messages()), (vec![row(0, "1"), row(20, why), row(115, "1")], messages));
    }
}

/// The program is there, only the computer sleeps. And nobody can say how long the look before it took, because there was none.
#[test]
fn a_computer_that_sleeps_while_we_wait_makes_us_late() {
    let (world, until) = (stopped_at_12(), Arc::new(AtomicI64::new(15)));
    let mut two = world.open_until(&until).unwrap();
    assert!(two.wait().is_none());
    world.time.change(|clocks| (clocks.wall, clocks.steady) = (clocks.wall + 100_000, clocks.steady + 100_000));
    until.store(130, Relaxed);
    two.run(|_| ()).unwrap();
    assert_eq!(world.rows(&[]), [row(0, "1"), row(20, "late"), row(115, "1")]);
    let seen = world.db().one("SELECT seen FROM said WHERE at = ? AND series = 1", &[(START + 20).into()], |r| r.text(0)).unwrap().unwrap();
    assert_eq!(seen, r#"{"computer_restarted":0,"kind":"late","slept_s":100}"#);
}

/// Only a time before our last sign of life is wrong for sure. And then nobody knows how long the computer was off.
#[test]
fn after_a_restart_a_clock_that_went_back_is_told_as_far_as_that_is_known() {
    let world = stopped_at_12();
    restart_the_computer(&world, -500);
    let until = Arc::new(AtomicI64::new(0));
    let mut two = world.open_until(&until).unwrap();
    until.store(1000, Relaxed);
    let next = two.wait().unwrap();
    // The line goes on where it was at the goodbye.
    assert_eq!((next.at - START, next.wall - START), (20, 20 - 500));
    assert_eq!(two.look(next).refused, None);
    assert_eq!((world.rows(&[]), world.messages()), (vec![row(0, "1")], vec![row(12, "clock_was_set")]));
    assert_eq!(world.texts(), ["Somebody set the clock of this computer back by at least 500 seconds."]);
}

/// Somebody gives it a shorter pace. The last look with the old one has told the next hours already.
#[test]
fn a_shorter_pace_begins_when_the_time_of_the_last_look_is_over() {
    let mut world = slow();
    let first = now(&world);
    world.run(first + 60);
    world.settings.pace = 10;
    let mut two = world.open(first + 5 * HOUR).unwrap();
    assert!(two.wait().is_none());
    assert_eq!(health(&world), (true, true, false, Some(5 * HOUR - 60)));
    drop(two);
    let next = world.open(100_000_000).unwrap().wait().unwrap();
    assert_eq!(next.at - START, first + 8 * HOUR);
}
