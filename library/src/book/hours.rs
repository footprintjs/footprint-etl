//! Where things come and go, the facts know them only by their hours. What the ready totals say about
//! one name, also about one that never got a row.
use super::sums::join;
use super::totals::{newest, part, table};
use super::tree::LEFT_OUT;
use super::view::View;
use crate::door::sqlite::Result;
use crate::time::At;

/// The hours that this time touches, on our own line. An hour begins where the clock on the wall showed a
/// full one, or where somebody set this clock, whatever came last. So each moment lies in one hour.
///
/// `clock`: since when the clock on the wall was how far behind, in their order.
pub(super) fn hours(clock: &[(i64, i64)], from: i64, until: i64) -> Vec<(i64, i64)> {
    let (mut found, mut at) = (vec![], from);
    while at < until {
        let next = clock.partition_point(|(since, _)| *since <= at);
        let (since, shift) = next.checked_sub(1).map_or((i64::MIN, 0), |n| clock[n]);
        let full = at - (at - shift).rem_euclid(3600);
        let end = clock.get(next).map_or(full + 3600, |(set, _)| (full + 3600).min(*set));
        found.push((full.max(since), end));
        at = end;
    }
    found
}

/// What some hours say about one name together. All but `total` are seconds.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Total {
    /// It was in the answer.
    pub there: i64,
    /// And it got a row of its own.
    pub kept: i64,
    /// It was there and had a number. Only when one was asked for.
    pub good: i64,
    /// It was there, and its number was none.
    pub none: i64,
    /// Number times seconds.
    pub total: i128,
}
impl Total {
    fn plus(self, other: Self, times: i64) -> Self {
        Self {
            there: self.there + other.there * times,
            kept: self.kept + other.kept * times,
            good: self.good + other.good * times,
            none: self.none + other.none * times,
            total: self.total + other.total * i128::from(times),
        }
    }
}

impl View<'_> {
    /// Do things come and go in this source? Then nobody but their hours knows them.
    pub fn comes_and_goes(&self, source: &str) -> Result<bool> {
        let source = self.find(1, "source", source)?;
        Ok(source.map_or(Ok(None), |id| self.find(id, "count", LEFT_OUT))?.is_some())
    }
    /// When the hour began that this moment lies in.
    pub fn hour(&self, at: At) -> At {
        At(hours(&self.clock, at.0, at.0 + 1).first().map_or(at.0, |(begin, _)| *begin))
    }
    /// All hours that this time touches, as far as they are known.
    pub fn hours(&self, from: At, until: At) -> Vec<(At, At)> {
        hours(&self.clock, from.0, until.0).into_iter().map(|(begin, end)| (At(begin), At(end.min(self.alive.known.0)))).collect()
    }
    /// `hours`: when each of them began. `value`: which of its numbers is wanted, too. A number that is not
    /// added up by the settings has no seconds here.
    pub fn total(&self, source: &str, name: &str, value: Option<&str>, hours: &[At]) -> Result<Total> {
        let mut sum = Total::default();
        let Some(source) = self.find(1, "source", source)? else { return Ok(sum) };
        let place = match value {
            Some(value) => self.db().one("SELECT place FROM added WHERE source = ? AND name = ?", &[source.into(), value.into()], |row| row.number(0))?,
            None => None,
        };
        let numbers = place.map_or("0, 0, 0, 0".into(), |n| ["total", "over", "good", "none"].map(|p| part(p, n)).join(", "));
        let sql = format!("SELECT there, kept, {numbers} FROM {} WHERE hour = ? AND name = ?", table(source));
        // The newest look is in there with all of its time. Some of that may not have come yet.
        let (second, until) = newest(self.db(), source, self.alive.known.0, name, value)?;
        let ahead = super::hours::hours(&self.clock, self.alive.known.0, until);
        for hour in hours {
            let found = self.db().one(&sql, &[hour.0.into(), name.into()], |row| {
                Total { there: row.number(0), kept: row.number(1), total: join(row.number(2), row.number(3)), good: row.number(4), none: row.number(5) }
            })?;
            if let Some(total) = found {
                let not_yet = ahead.iter().filter(|(begin, _)| *begin == hour.0).map(|(begin, end)| until.min(*end) - self.alive.known.0.max(*begin)).sum::<i64>();
                sum = sum.plus(total, 1).plus(second, -not_yet);
            }
        }
        Ok(sum)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_moment_lies_in_one_hour_also_when_the_clock_was_set() {
        // A book that begins at 8000. At 12,000 the clock is set 100 seconds back, and at 12,500 right again.
        let clock = [(8000, 0), (12_000, 100), (12_500, 0)];
        assert_eq!(hours(&clock, 8000, 15_000), [(8000, 10_800), (10_800, 12_000), (12_000, 12_500), (12_500, 14_400), (14_400, 18_000)]);
        assert_eq!(hours(&clock, 12_100, 12_200), [(12_000, 12_500)]);
        assert_eq!((hours(&clock, 11_999, 12_001), hours(&clock, 9000, 9000)), (vec![(10_800, 12_000), (12_000, 12_500)], vec![]));
        // A full hour on the wall is at 14,500 on our line, if the clock stays 100 seconds behind.
        assert_eq!(hours(&clock[..2], 14_000, 14_501), [(12_000, 14_500), (14_500, 18_100)]);
    }
}
