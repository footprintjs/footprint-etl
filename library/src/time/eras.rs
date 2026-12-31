//! Which hour was that? From our own line back to the clock on the wall.
//!
//! Within one start of the computer the steady clock connects everything. So when the clock on
//! the wall is set right, the hours before that get their right names, too: the newest reading
//! of an era counts for all of it.
use super::{At, Wall};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Era {
    from: i64,
    until: i64,
    shift: i64,
}
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Eras {
    all: Vec<Era>,
    next: i64,
}

/// What a period on the wall means on our line. All lengths in seconds.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Period {
    /// How much of it lies before our first look.
    pub before: i64,
    /// Mostly one piece. More only when the clock on the wall was set, or was wrong at a start.
    pub pieces: Vec<(At, At)>,
    /// How much of it lies after the end of what is told, although the clock on the wall has shown it already.
    pub after: i64,
    /// How much of it has not come yet.
    pub not_yet: i64,
    /// Time that the clock on the wall jumped over (more than 0) or showed twice (less than 0).
    pub never_shown: i64,
}

impl Eras {
    /// `rows`: since when, which era, and how far the wall was behind, in their order.
    /// `end`: the end of what is told. `next`: the first second that the clock on the wall has not shown yet.
    pub fn new(rows: impl IntoIterator<Item = (i64, i64, i64)>, end: At, next: Wall) -> Self {
        let (mut eras, mut number) = (Vec::<Era>::new(), None);
        for (from, era, shift) in rows {
            if number != Some(era) {
                if from >= end.0 {
                    // The computer began again, and somebody stopped the program before its first look. This era has no time so far.
                    break;
                }
                if let Some(last) = eras.last_mut() {
                    last.until = from;
                }
                eras.push(Era { from, until: end.0, shift });
                number = Some(era);
            }
            // The newest reading counts for the whole era.
            eras.last_mut().expect("there is one now").shift = shift;
        }
        Self { all: eras, next: next.0 }
    }

    /// What the clock on the wall should have shown at this moment.
    pub fn wall(&self, at: At) -> Wall {
        let era = self.all.iter().rev().find(|e| e.from <= at.0).or(self.all.first());
        Wall(at.0 - era.map_or(0, |e| e.shift))
    }
    /// The same for the end of a time. An end belongs to what comes before it.
    pub fn wall_end(&self, at: At) -> Wall {
        Wall(self.wall(At(at.0 - 1)).0 + 1)
    }

    pub fn period(&self, from: Wall, until: Wall) -> Period {
        let (from, until) = (from.0, until.0.max(from.0));
        let first = self.all.iter().map(|e| e.from - e.shift).min().unwrap_or(until);
        let last = self.all.iter().map(|e| e.until - e.shift).max().unwrap_or(until).max(from);
        let mut found = Period {
            before: (first.min(until) - from).max(0),
            after: (until.min(self.next) - last).max(0),
            not_yet: (until - last.max(self.next)).max(0),
            ..Period::default()
        };
        for era in &self.all {
            let (a, b) = (era.from.max(from + era.shift), era.until.min(until + era.shift));
            if a >= b {
                continue;
            }
            match found.pieces.last_mut() {
                Some(last) if last.1.0 == a => last.1 = At(b),
                _ => found.pieces.push((At(a), At(b))),
            }
        }
        let known: i64 = found.pieces.iter().map(|(a, b)| b.0 - a.0).sum();
        found.never_shown = until - from - found.before - found.after - found.not_yet - known;
        found
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Somebody asks a long time after the last look.
    fn eras<const N: usize>(rows: [(i64, i64, i64); N], end: i64) -> Eras {
        Eras::new(rows, At(end), Wall(100_000))
    }
    fn period(eras: &Eras, from: i64, until: i64) -> (i64, Vec<(i64, i64)>, i64, i64) {
        let p = eras.period(Wall(from), Wall(until));
        assert_eq!(p.not_yet, 0);
        (p.before, p.pieces.iter().map(|(a, b)| (a.0, b.0)).collect(), p.after, p.never_shown)
    }

    #[test]
    fn a_quiet_day_is_one_piece() {
        // Two starts of the computer, and the clock was right all the time.
        let eras = eras([(1000, 0, 0), (2000, 1, 0)], 3000);
        assert_eq!(period(&eras, 1500, 2500), (0, vec![(1500, 2500)], 0, 0));
        assert_eq!(period(&eras, 900, 3100), (100, vec![(1000, 3000)], 100, 0));
        assert_eq!(period(&eras, 0, 500), (500, vec![], 0, 0));
        assert_eq!(period(&eras, 4000, 4100), (0, vec![], 100, 0));
        assert_eq!(period(&eras, 2000, 2000), (0, vec![], 0, 0));
        assert_eq!((eras.wall(At(2500)), eras.wall_end(At(2000))), (Wall(2500), Wall(2000)));
    }

    /// Finding: after a sudden end the time since then was called "not yet", although the clock had shown it long ago.
    #[test]
    fn what_has_come_and_what_has_not_are_two_times() {
        // The last look told until 3000.
        let split = |next: i64, from: i64, until: i64| {
            let p = Eras::new([(1000, 0, 0)], At(3000), Wall(next)).period(Wall(from), Wall(until));
            assert_eq!(p.never_shown, 0);
            (p.pieces.len(), p.after, p.not_yet)
        };
        assert_eq!([split(3050, 2900, 3100), split(3050, 3010, 3020), split(3050, 3060, 3070)], [(1, 50, 50), (0, 10, 0), (0, 0, 10)]);
        // It still speaks. Or somebody set the clock back.
        assert_eq!([split(3000, 2900, 3100), split(1500, 2900, 3100)], [(1, 0, 100); 2]);
    }

    /// Finding while the goodbye was built: the computer began again, and somebody stopped the program before its first look.
    #[test]
    fn a_start_without_any_time_so_far_says_nothing() {
        let before = eras([(1000, 0, 0)], 2000);
        assert_eq!(eras([(1000, 0, 0), (2000, 1, 1500)], 2000), before);
        // But when the clock was only set right then, this counts for all of its start.
        assert_eq!(eras([(1000, 0, 0), (2000, 0, 1500)], 2000).wall(At(1200)), Wall(-300));
    }

    #[test]
    fn a_clock_that_was_wrong_for_a_while_changes_no_hour() {
        // At 2000 somebody sets the clock two hours back, at 2600 it is set right again.
        let eras = eras([(1000, 0, 0), (2000, 0, 7200), (2600, 0, 0)], 3000);
        assert_eq!(period(&eras, 1900, 2700), (0, vec![(1900, 2700)], 0, 0));
    }

    #[test]
    fn a_clock_that_was_wrong_from_the_start_gets_right_afterwards() {
        // It began two hours behind. After 600 seconds it was set right.
        let eras = eras([(1000, 0, 0), (1600, 0, -7200)], 2000);
        assert_eq!(period(&eras, 8200, 8800), (0, vec![(1000, 1600)], 0, 0));
        assert_eq!(eras.wall(At(1000)), Wall(8200));
    }

    #[test]
    fn an_hour_that_was_shown_twice_or_never_says_so() {
        // After a start of the computer the clock is 500 behind, and nobody sets it right.
        let twice = eras([(1000, 0, 0), (2000, 1, 500)], 3000);
        assert_eq!(period(&twice, 1400, 2100), (0, vec![(1400, 2600)], 0, -500));
        assert_eq!(twice.wall_end(At(2000)), Wall(2000));
        assert_eq!(twice.wall(At(2000)), Wall(1500));
        // Here it was behind before the start, and is right after it.
        let never = eras([(1000, 0, 0), (2000, 1, -500)], 3000);
        assert_eq!(period(&never, 1900, 2600), (0, vec![(1900, 2100)], 0, 500));
        assert_eq!(period(&never, 1900, 2400), (0, vec![(1900, 2000)], 0, 400));
    }
}
