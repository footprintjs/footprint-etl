//! The end of the program. Why nothing was saved before it, and that somebody stopped it: until now only the little notebook knows
//! this, and that can get lost. So the book gets it, too.
//!
//! ```text
//! compare ─▶ anything missing? ─yes─▶ WHY? ─▶ save
//!                   └──────no──────────────▶┘
//! ```
use super::chart::{why_each, yes_if};
use super::desk::desk;
use super::news;
use crate::book::Moment;
use crate::reasons::Step;
use crate::steps::{nothing, step};
use footprint_rs::{Flow, Result, Scope};

pub(super) fn goodbye() -> Flow {
    Flow::new()
        .then(step(Step::Compare.word(), compare))
        .decide_rules("anything-missing", yes_if(news::MISSING.name()), "no", vec![why_each(), nothing("no")])
        .then(step(Step::Save.word(), save))
}

fn compare(s: &mut Scope<'_>) -> Result<()> {
    let desk = desk(s)?;
    let holes = desk.pocket().notes.holes.clone();
    // When the book does not take it, it stays in the notebook, as before.
    let new = desk.shelf().ask(|book| book.compare_the_end(holes)).unwrap_or_default();
    news::questions(s, new.as_ref())?;
    desk.now().news = new;
    Ok(())
}

fn save(s: &mut Scope<'_>) -> Result<()> {
    let desk = desk(s)?;
    let mut now = desk.now();
    let (Some(new), moment) = (now.news.take(), now.moment()?) else { return Ok(()) };
    let reasons = news::reasons(s, &new)?;
    let moment = Moment { at: moment.at, until: moment.at, line: &moment.line };
    if desk.shelf().ask(|book| book.say_goodbye(&moment, new, &reasons)).is_ok() {
        let mut pocket = desk.pocket();
        pocket.notes.is_told();
        pocket.write();
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::super::tests::{Little, good, little, looks, row};
    use crate::door::sqlite::{Db, How};
    use std::time::Duration;

    const NOTES: &str = "facts.db.notes";

    fn lose_the_notebook(world: &Little) {
        std::fs::remove_file(world.folder.path(NOTES)).unwrap();
    }
    fn seconds(world: &Little) -> i64 {
        world.time.0.lock().unwrap().steady / 1000 - 5000
    }
    /// So many seconds later somebody starts it, and it looks once. The answer: when that was.
    fn a_new_start(world: &Little, later: i64) -> i64 {
        world.time.pass(later * 1000);
        assert_eq!(looks(&mut world.open(1_000_000).unwrap(), 1), [None]);
        seconds(world)
    }

    /// Finding: somebody stopped the program, and then the notebook got lost. The book said that the program gave no sign of life,
    /// and somebody got a message about it.
    #[test]
    fn a_stop_is_still_a_stop_when_the_notebook_is_lost() {
        let world = little(vec![Box::new(good)]);
        let mut one = world.open(20).unwrap();
        assert_eq!(looks(&mut one, 2), [None; 2]);
        // It sleeps for an hour before that. The time after the goodbye must not get this evidence.
        world.time.change(|c| (c.wall, c.steady) = (c.wall + 3_600_000, c.steady + 3_600_000));
        one.run(|_| ()).unwrap();
        drop(one);
        lose_the_notebook(&world);
        let back = a_new_start(&world, 500);
        assert_eq!(world.rows(&[]), [row(0, "1"), row(20, "late"), row(3610, "stopped"), row(back, "1")]);
        assert_eq!(world.messages(), []);
        let mut seen = vec![];
        world.db().each("SELECT seen FROM said WHERE why IS NOT NULL ORDER BY at", &[], |r| seen.push(r.text(0))).unwrap();
        assert_eq!(seen, [r#"{"computer_restarted":0,"kind":"late","slept_s":3600,"took_ms":40}"#, r#"{"computer_restarted":0,"kind":"stopped","slept_s":0}"#]);
        // The stop is over with the first look after it. So a crash after that is a crash.
        lose_the_notebook(&world);
        let again = a_new_start(&world, 500);
        assert_eq!(world.rows(&[])[3..], [row(back, "1"), row(back + 10 - back % 10, "silent"), row(again, "1")]);
    }

    /// The last looks before the stop were not saved, because somebody held the file.
    #[test]
    fn why_nothing_was_saved_before_a_stop_stands_in_the_book_as_well() {
        let world = little(vec![Box::new(good)]);
        let mut one = world.open(30).unwrap();
        assert_eq!(looks(&mut one, 1), [None]);
        let other = Db::open(&world.folder.path("facts.db"), How::Write, Duration::ZERO).unwrap();
        let held = other.begin().unwrap();
        assert!(looks(&mut one, 2).iter().all(Option::is_some));
        drop(held);
        world.time.pass(15_000);
        one.run(|_| ()).unwrap();
        drop(one);
        lose_the_notebook(&world);
        let back = a_new_start(&world, 500);
        assert_eq!(world.rows(&[]), [row(0, "1"), row(10, "disk"), row(30, "late"), row(35, "stopped"), row(back, "1")]);
    }

    /// Then it stands only in the notebook, and that is enough as long as it is there. The same for the reasons from before it.
    #[test]
    fn a_stop_while_somebody_holds_the_book() {
        let world = little(vec![Box::new(good)]);
        let mut one = world.open(30).unwrap();
        assert_eq!(looks(&mut one, 1), [None]);
        let other = Db::open(&world.folder.path("facts.db"), How::Write, Duration::ZERO).unwrap();
        let held = other.begin().unwrap();
        assert!(looks(&mut one, 2).iter().all(Option::is_some));
        world.time.pass(15_000);
        one.run(|_| ()).unwrap();
        drop((one, held));
        assert_eq!(world.rows(&[]), [row(0, "1")]);
        let back = a_new_start(&world, 500);
        assert_eq!(world.rows(&[]), [row(0, "1"), row(10, "disk"), row(30, "late"), row(35, "stopped"), row(back, "1")]);
    }

    /// Finding: somebody put back an old copy of the notebook. It was made after a stop, and so a crash long after that was a stop, too.
    #[test]
    fn an_old_notebook_knows_nothing_of_what_came_after_it() {
        let world = little(vec![Box::new(good)]);
        let (notes, old) = (world.folder.path(NOTES), world.folder.path("old"));
        world.run(5);
        std::fs::copy(&notes, &old).unwrap();
        let mut one = world.open(200).unwrap();
        assert_eq!(looks(&mut one, 3), [None; 3]);
        // It crashes, and the old one is put back.
        drop(one);
        std::fs::copy(&old, &notes).unwrap();
        let back = a_new_start(&world, 50);
        assert_eq!(world.rows(&[]), [row(0, "1"), row(40, "silent"), row(back, "1")]);
        // An old one in which it still ran. Then somebody stopped it.
        std::fs::copy(&notes, &old).unwrap();
        world.run(100);
        std::fs::copy(&old, &notes).unwrap();
        let again = a_new_start(&world, 500);
        assert_eq!(world.rows(&[])[2..], [row(back, "1"), row(100, "stopped"), row(again, "1")]);
    }

    /// Somebody sets the clock two hours back and stops the program before its next look. Then the computer begins again.
    #[test]
    fn what_the_goodbye_noticed_about_the_clock_stands_in_the_book_as_well() {
        let world = little(vec![Box::new(good)]);
        let mut one = world.open(20).unwrap();
        assert_eq!(looks(&mut one, 1), [None]);
        world.time.change(|c| (c.wall, c.steady, c.awake) = (c.wall + 30_000 - 7_200_000, c.steady + 30_000, c.awake + 30_000));
        one.run(|_| ()).unwrap();
        drop(one);
        lose_the_notebook(&world);
        world.time.change(|c| (c.wall, c.steady, c.awake, c.boot) = (c.wall + 500_000, 3000, 3000, "later".into()));
        assert_eq!(looks(&mut world.open(1_000_000).unwrap(), 1), [None]);
        assert_eq!(world.rows(&[]), [row(0, "1"), row(10, "late"), row(30, "stopped"), row(530, "1")]);
    }

    /// The clock was set just before the goodbye, and the computer begins again with one that is far behind. So no time lies between
    /// the goodbye and the next look, and both say something about the clock at the same moment.
    #[test]
    fn a_look_at_the_very_moment_of_the_goodbye_is_saved() {
        let world = little(vec![Box::new(good)]);
        let mut one = world.open(20).unwrap();
        assert_eq!(looks(&mut one, 1), [None]);
        world.time.change(|c| (c.wall, c.steady, c.awake) = (c.wall + 30_000 - 100_000, c.steady + 30_000, c.awake + 30_000));
        one.run(|_| ()).unwrap();
        drop(one);
        world.time.change(|c| (c.wall, c.steady, c.awake, c.boot) = (c.wall - 5_000_000, 3000, 3000, "later".into()));
        assert_eq!(looks(&mut world.open(1_000_000).unwrap(), 1), [None]);
        assert_eq!(world.rows(&[]), [row(0, "1"), row(10, "late"), row(30, "1")]);
        let mut clock = vec![];
        world.db().each("SELECT era, shift FROM clock ORDER BY at", &[], |r| clock.push((r.number(0), r.number(1)))).unwrap();
        assert_eq!(clock, [(0, 0), (1, 5100)]);
    }

    /// Until now the book held the reasons from before the goodbye. When somebody puts back a copy from before it, they are lost.
    #[test]
    fn a_book_from_before_the_goodbye_has_lost_what_came_with_it() {
        let world = little(vec![Box::new(good)]);
        let old = world.folder.path("old");
        world.run(20);
        world.copy_the_book(&old);
        let mut one = world.open(45).unwrap();
        assert_eq!(looks(&mut one, 1), [None]);
        // It should have looked at 30, but it is held up until somebody stops it. The book hears that with the goodbye.
        world.time.pass(25_000);
        one.run(|_| ()).unwrap();
        drop(one);
        assert_eq!(world.rows(&[]), [row(0, "1"), row(30, "late")]);
        world.put_back(&old);
        let back = a_new_start(&world, 500);
        assert_eq!(world.rows(&[]), [row(0, "1"), row(20, "lost"), row(45, "stopped"), row(back, "1")]);
    }

    /// Somebody puts back an old copy of the book, and stops the program before it looked again.
    #[test]
    fn a_goodbye_goes_into_the_book_that_is_there_now() {
        let world = little(vec![Box::new(good)]);
        let old = world.folder.path("old");
        let mut one = world.open(35).unwrap();
        assert_eq!(looks(&mut one, 1), [None]);
        world.copy_the_book(&old);
        assert_eq!(looks(&mut one, 2), [None; 2]);
        world.put_back(&old);
        world.time.pass(15_000);
        one.run(|_| ()).unwrap();
        drop(one);
        lose_the_notebook(&world);
        let back = a_new_start(&world, 500);
        assert_eq!(world.rows(&[]), [row(0, "1"), row(10, "lost"), row(30, "late"), row(35, "stopped"), row(back, "1")]);
    }

    /// Nobody looked so far, so there is nothing that a goodbye could end.
    #[test]
    fn a_stop_before_the_first_look_of_all_leaves_an_empty_book() {
        let world = little(vec![Box::new(good)]);
        world.run(0);
        assert_eq!(world.db().one("SELECT count(*) FROM alive", &[], |r| r.number(0)), Ok(Some(0)));
        let first = a_new_start(&world, 70);
        assert_eq!(world.rows(&[]), [row(first, "1")]);
    }
}
