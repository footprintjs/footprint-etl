//! Our own line. In quiet times it goes with the clock on the wall. When that clock is set, the
//! line goes on as if nothing had happened, and we remember how far the two are apart.
use super::{At, Clocks};
use serde::{Deserialize, Serialize};

/// The clock on the wall is this many seconds behind the line. `era` counts the starts of the
/// computer: within one of them the steady clock connects everything.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct Line {
    pub era: i64,
    pub shift: i64,
    pub clocks: Clocks,
}

/// Somebody set the clock on the wall, forward or back, by about this many seconds. After a
/// start of the computer we can only know that it must have gone back at least so far.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Set(pub i64);

impl Line {
    pub fn new(clocks: Clocks) -> Self {
        Self { era: 0, shift: 0, clocks }
    }
    /// The moment on the line at the last look at the clocks, in thousandths of a second.
    pub fn moment(&self) -> i64 {
        self.clocks.wall + self.shift * 1000
    }
    /// How long the computer slept from this look at the clocks until that one, in seconds. Nobody
    /// knows it when the computer was started again meanwhile.
    pub fn slept(&self, now: &Clocks) -> Option<i64> {
        let (all, awake) = (now.steady - self.clocks.steady, now.awake - self.clocks.awake);
        self.is_same_start(now).then(|| (all - awake).max(0).div_euclid(1000))
    }
    pub fn is_same_start(&self, now: &Clocks) -> bool {
        now.boot == self.clocks.boot && now.steady >= self.clocks.steady
    }
    /// Both are the same line, as it was written down at two times. Was this the later one, or were both written at once? The
    /// moments cannot tell: a clock that was set is known only to the second, so the moment after it can lie a little before the last one.
    pub fn is_as_new_as(&self, other: &Self) -> bool {
        (self.era, self.clocks.steady) >= (other.era, other.clocks.steady)
    }

    /// All seconds before this moment have come, or go on right now. Whatever the clock on the wall shows, the last look at the
    /// clocks has come.
    pub fn has_come(&self, now: &Clocks) -> At {
        let moment = self.clone().go_on(now.clone()).0.max(self.moment());
        At(moment.div_euclid(1000) + 1)
    }

    /// How far the clock on the wall is behind, for somebody who looks at the clocks now. Within this start of the computer the
    /// newest look counts for all of it. After a new one nobody can tell whether the clock was right before.
    pub fn shift_now(&self, now: &Clocks) -> i64 {
        let mut line = self.clone();
        if self.is_same_start(now) {
            line.go_on(now.clone());
        }
        line.shift
    }

    /// Go on to this look at the clocks. The first answer is the moment on the line, in thousandths of a second.
    pub fn go_on(&mut self, now: Clocks) -> (i64, Option<Set>) {
        let before = &self.clocks;
        let set = if self.is_same_start(&now) {
            let passed = now.steady - before.steady;
            let off = now.wall - before.wall - passed;
            // Good clocks differ a little, and a time server pulls them together all the time.
            // One part in a thousand is more than any of that.
            (off.abs() > 1000.max(passed / 1000)).then(|| (off + 500).div_euclid(1000))
        } else {
            // The computer was started again. Only the clock on the wall can tell how long that took, and it is wrong when it
            // shows a time before our last look at it. That a look has told the time until later says nothing about the clock.
            let behind = before.wall - now.wall;
            self.era += 1;
            (behind > 0).then(|| -(behind + 999).div_euclid(1000))
        };
        self.shift -= set.unwrap_or(0);
        self.clocks = now;
        (self.moment(), set.map(Set))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn clocks(wall: i64, steady: i64, boot: &str) -> Clocks {
        Clocks { wall: wall * 1000, steady: steady * 1000, awake: 0, boot: boot.into() }
    }
    fn begin() -> Line {
        Line::new(clocks(50_000, 100, "a"))
    }

    #[test]
    fn in_quiet_times_it_is_the_clock_on_the_wall() {
        let mut line = begin();
        assert_eq!(line.go_on(clocks(50_010, 110, "a")), (50_010_000, None));
        // A second more or less is no news. Neither is a minute after a day and a half.
        assert_eq!(line.go_on(clocks(50_021, 120, "a")), (50_021_000, None));
        assert_eq!(line.go_on(clocks(180_021 + 100, 130_120, "a")), (180_121_000, None));
        assert_eq!((line.era, line.shift), (0, 0));
    }

    #[test]
    fn a_clock_that_was_set_by_a_little_is_noticed_also_after_a_long_time() {
        let mut line = begin();
        assert_eq!(line.go_on(clocks(51_005, 1100, "a")), (51_000_000, Some(Set(5))));
        // One second in a thousand can be the clock itself.
        assert_eq!(line.go_on(clocks(52_006, 2100, "a")), (52_001_000, None));
    }

    /// Finding: a clock that was two hours ahead and is set right stopped the loop for two hours.
    #[test]
    fn when_the_clock_is_set_the_line_goes_on() {
        let mut line = begin();
        assert_eq!(line.go_on(clocks(42_810, 110, "a")), (50_010_000, Some(Set(-7200))));
        assert_eq!(line.go_on(clocks(42_820, 120, "a")), (50_020_000, None));
        assert_eq!(line.go_on(clocks(50_030, 130, "a")), (50_030_000, Some(Set(7200))));
        assert_eq!((line.era, line.shift), (0, 0));
    }

    /// Finding of the judge: the clock was set, and our program ended less than half a second after its last look. Then its
    /// notes seemed to be older than the book, and what they said about the clock was lost.
    #[test]
    fn whoever_noticed_that_the_clock_was_set_knows_more_also_a_moment_later() {
        let book = begin();
        let mut notes = book.clone();
        let later = Clocks { wall: 50_000_023 - 4_333_079, steady: 100_023, ..book.clocks.clone() };
        assert_eq!(notes.go_on(later).1, Some(Set(-4333)));
        assert!(notes.moment() < book.moment(), "the moment on the line cannot tell which one is newer");
        assert_eq!([notes.is_as_new_as(&book), book.is_as_new_as(&notes), book.is_as_new_as(&book)], [true, false, true]);
        // After a new start of the computer the steady clock begins again.
        let mut restarted = book.clone();
        restarted.go_on(clocks(50_010, 3, "b"));
        assert_eq!([restarted.is_as_new_as(&book), book.is_as_new_as(&restarted)], [true, false]);
    }

    #[test]
    fn a_new_start_of_the_computer_believes_the_wall_unless_that_cannot_be() {
        let mut line = begin();
        assert_eq!(line.go_on(clocks(50_500, 3, "b")), (50_500_000, None));
        assert_eq!((line.era, line.shift), (1, 0));
        // It shows a time before our last look at it. So the line goes on right where it was, and nobody knows how long this took.
        assert_eq!(line.go_on(clocks(43_000, 3, "c")), (50_500_000, Some(Set(-7500))));
        assert_eq!((line.era, line.shift), (2, 7500));
        // The steady clock can only be behind after a new start, whatever the name says.
        assert_eq!(line.go_on(clocks(43_100, 1, "c")), (50_600_000, None));
        assert_eq!(line.era, 3);
    }

    /// Finding: somebody set the clock between two looks, and until the next one all hours kept their wrong names.
    #[test]
    fn whoever_asks_sees_too_that_the_clock_was_set() {
        let line = Line { shift: 60, ..begin() };
        let later = [(50_100, 200, "a"), (50_107, 200, "a"), (42_900, 200, "a"), (42_900, 3, "b")];
        // Nobody set it. By seven seconds. By two hours. And after a new start of the computer nobody can tell how wrong it was before.
        assert_eq!(later.map(|(wall, steady, boot)| line.shift_now(&clocks(wall, steady, boot))), [60, 53, 7260, 60]);
    }

    #[test]
    fn the_second_that_goes_on_has_come_and_the_next_one_has_not() {
        let line = begin();
        let later = |ms: i64, boot: &str| Clocks { wall: line.clocks.wall + ms, steady: line.clocks.steady + ms, awake: 0, boot: boot.into() };
        assert_eq!([0, 999, 1000, 7300].map(|ms| line.has_come(&later(ms, "a")).0 - 50_000), [1, 1, 2, 8]);
        // Somebody set the clock on the wall. Only to the second is it known by how much, and still the last look has come.
        let set = |by: i64, ms: i64| Clocks { wall: later(ms, "a").wall + by, ..later(ms, "a") };
        assert_eq!([set(-7_200_000, 3000), set(7_200_000, 3000), set(-4_333_400, 20)].map(|now| line.has_come(&now).0 - 50_000), [4, 4, 1]);
        // After a new start of the computer only the wall can tell. When it shows a time before the last look, nobody knows more than that.
        assert_eq!([later(9000, "b"), later(-60_000, "b")].map(|now| line.has_come(&now).0 - 50_000), [10, 1]);
    }

    #[test]
    fn whatever_happens_to_the_wall_the_next_free_moment_is_never_further_away_than_one_pace() {
        let mut dice = 7u64;
        let mut roll = |n: u64| {
            dice = dice.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
            (dice >> 33) % n
        };
        for _ in 0..200 {
            let (mut wall, mut steady, mut boot, mut line) = (900_000i64, 500i64, 0, begin());
            line.clocks = clocks(wall, steady, "0");
            let (mut told, mut last) = (0, 0);
            for _ in 0..200 {
                let (passed, before) = (roll(40) as i64, boot);
                (wall, steady) = (wall + passed, steady + passed);
                match roll(12) {
                    0 => wall += roll(20_000) as i64 - 10_000,
                    1 => (boot, steady, wall) = (boot + 1, 1, wall + roll(300) as i64),
                    2 => (boot, steady, wall) = (boot + 1, 1, wall - roll(9_000) as i64),
                    _ => (),
                }
                let (now, _) = line.go_on(clocks(wall, steady, &boot.to_string()));
                assert!(told * 1000 - now <= 11_000, "at {now} it has to wait until {told}");
                assert!(boot != before || now >= last - 1000, "{now} after {last}");
                last = now;
                told = told.max(now / 10_000 * 10 + 10);
            }
        }
    }
}
