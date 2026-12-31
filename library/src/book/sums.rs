//! The sums in the rows. They are why nothing has to be added up later: two rows and a
//! subtraction give the sums of any period.
//!
//! `good` seconds of a series are those in which it had a number, and everything above it, too.
//! So a gap further up is told once, up there, and still counts for all that hangs under it.
use crate::facts::State;
use crate::reasons::Trouble;

/// What the newest row of a series says, with the sums up to its moment.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Last {
    pub at: i64,
    pub state: Said,
    /// The good seconds of the series above up to `at`. For the program itself: `at`.
    pub above: i64,
    pub good: i64,
    pub total: i128,
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Said {
    Number(i64),
    Gap(Trouble),
}
impl From<&State> for Said {
    fn from(state: &State) -> Self {
        match state {
            State::Number(n) => Self::Number(*n),
            State::Gap(gap) => Self::Gap(gap.trouble),
        }
    }
}
impl Last {
    /// The sums at a later moment, when the series above has `above` good seconds.
    pub fn good_at(&self, above: i64) -> i64 {
        match self.state {
            Said::Number(_) => self.good + (above - self.above),
            Said::Gap(_) => self.good,
        }
    }
    pub fn total_at(&self, above: i64) -> i128 {
        match self.state {
            Said::Number(n) => self.total + i128::from(n) * i128::from(above - self.above),
            Said::Gap(_) => self.total,
        }
    }
}
/// The row that comes after `last`.
pub fn next(last: Option<&Last>, at: i64, above: i64, state: Said) -> Last {
    Last { at, above, state, good: last.map_or(0, |l| l.good_at(above)), total: last.map_or(0, |l| l.total_at(above)) }
}

/// A sum can get larger than one cell of the database. So it is kept in two.
const PART: i128 = 1 << 62;
pub fn split(total: i128) -> (i64, i64) {
    (total.rem_euclid(PART) as i64, total.div_euclid(PART) as i64)
}
pub fn join(total: i64, over: i64) -> i128 {
    i128::from(over) * PART + i128::from(total)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sums_of_any_size_come_back() {
        for total in [0, 1, -1, PART - 1, PART, -PART, 9_007_199_254_740_991i128 * 40_000_000, -9_007_199_254_740_991i128 * 40_000_000] {
            let (a, b) = split(total);
            assert_eq!(join(a, b), total);
            assert!(a >= 0);
        }
    }

    #[test]
    fn a_gap_further_up_stops_the_sums_below() {
        // 10 seconds with a 5, then 4 seconds in which nobody looked, then 6 more with the 5.
        let five = next(None, 100, 0, Said::Number(5));
        assert_eq!((five.good_at(10), five.total_at(10)), (10, 50));
        assert_eq!((five.good_at(16), five.total_at(16)), (16, 80));
        let gap = next(Some(&five), 120, 16, Said::Gap(crate::reasons::Kind::Old.into()));
        assert_eq!((gap.good_at(99), gap.total_at(99)), (16, 80));
        let two = next(Some(&gap), 130, 20, Said::Number(-2));
        assert_eq!((two.good_at(23), two.total_at(23)), (19, 74));
    }
}
