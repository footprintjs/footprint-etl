//! One moment instead of a period: what holds then. A few look-ups, however long the book is.
use super::view::{View, Way};
use crate::door::sqlite::{Result, Row};
use crate::reasons::{Place, Why};
use crate::time::At;
use serde_json::{Map, Value};

#[derive(Clone, PartialEq, Debug)]
pub enum Holds {
    /// The number, and since when it stands there.
    Number { number: i64, came: At },
    /// The topmost gap, because it hides everything under it.
    Gap { from: At, until: Option<At>, why: Why, place: Place, seen: Map<String, Value> },
    /// It had no row yet, or never got one.
    NobodyAskedYet,
}
/// The number changed here.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Change {
    pub at: At,
    pub thing: String,
    pub before: i64,
    pub after: i64,
}
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Near {
    /// Those with the smallest distance in time. Several can have the same one.
    pub closest: Vec<Change>,
    /// So many things had no number somewhere in this time. A change in there would have no moment.
    pub without: i64,
}

impl View<'_> {
    pub fn holds(&self, way: &Way, at: At) -> Result<Holds> {
        let mut last = Holds::NobodyAskedYet;
        for id in &way.path {
            let Some(id) = *id else { return Ok(Holds::NobodyAskedYet) };
            let sql = "SELECT at, number, why, place, seen FROM said WHERE series = ? AND at <= ? ORDER BY at DESC LIMIT 1";
            let gap = |row: &Row| (Why::from_word(&row.text(2)).unwrap_or(Why::Unknown), Place::from_word(&row.text(3)).unwrap_or(Place::OurProgram), serde_json::from_str(&row.text(4)).unwrap_or_default());
            let found = self.db().one(sql, &[id.into(), at.0.into()], |row| (At(row.number(0)), row.maybe(1).ok_or_else(|| gap(row))))?;
            last = match found {
                None => return Ok(Holds::NobodyAskedYet),
                Some((came, Ok(number))) => Holds::Number { number, came },
                Some((from, Err((why, place, seen)))) => {
                    let until = self.db().one("SELECT at FROM said WHERE series = ? AND at > ? ORDER BY at LIMIT 1", &[id.into(), at.0.into()], |row| At(row.number(0)))?;
                    return Ok(Holds::Gap { from, until, why, place, seen });
                }
            };
        }
        Ok(last)
    }

    /// Which number of this source changed closest to this moment, by at least `least`, and not further away than `limit` seconds?
    pub fn near(&self, source: &str, value: &str, at: At, limit: i64, least: i64) -> Result<Near> {
        let (from, until) = (at.0 - limit, at.0 + limit);
        let mut near = Near::default();
        let Some(source) = self.find(1, "source", source)? else { return Ok(near) };
        let mut series = vec![];
        let sql = "SELECT t.name, t.id, v.id FROM series t LEFT JOIN series v ON v.above = t.id AND v.kind = 'value' AND v.name = ? WHERE t.above = ? AND t.kind = 'thing' ORDER BY t.name";
        self.db().each(sql, &[value.into(), source.into()], |row| series.push((row.text(0), row.number(1), row.maybe(2))))?;
        // While something above it had no number, nobody saw a change. And of what is deleted nobody can say anything.
        let kept_from = self.alive.kept_from.0;
        let mut above = if from <= kept_from { vec![(i64::MIN, kept_from)] } else { vec![] };
        above.extend(gaps(&self.rows(1, from, until)?, from));
        above.extend(gaps(&self.rows(source, from, until)?, from));
        for (thing, id, value) in series {
            // A value that never came has no rows at all.
            let rows = value.map_or(Ok(vec![]), |value| self.rows(value, from, until))?;
            let mut hidden = above.clone();
            hidden.extend(gaps(&self.rows(id, from, until)?, from));
            hidden.extend(gaps(&rows, from));
            near.without += i64::from(!hidden.is_empty());
            for pair in rows.windows(2) {
                let ((_, Some(before)), (moment, Some(after))) = (pair[0], pair[1]) else { continue };
                // Right after a gap it is another number, but nobody knows when it changed.
                let was_seen = !hidden.iter().any(|(begin, end)| *begin < moment && moment <= *end);
                if moment < from || !was_seen || after.abs_diff(before) < least.unsigned_abs() {
                    continue;
                }
                let away = |c: &Change| (c.at.0 - at.0).abs();
                let change = Change { at: At(moment), thing: thing.clone(), before, after };
                match near.closest.first().map(&away) {
                    Some(best) if best < away(&change) => (),
                    Some(best) if best == away(&change) => near.closest.push(change),
                    _ => near.closest = vec![change],
                }
            }
        }
        Ok(near)
    }
    /// The rows of one series in this time, and the one that holds when it begins.
    fn rows(&self, series: i64, from: i64, until: i64) -> Result<Vec<(i64, Option<i64>)>> {
        let mut rows = vec![];
        let sql = "SELECT at, number FROM said WHERE series = ?1 AND at <= ?3 AND at >= ifnull((SELECT max(at) FROM said WHERE series = ?1 AND at < ?2), ?2) ORDER BY at";
        self.db().each(sql, &[series.into(), from.into(), until.into()], |row| rows.push((row.number(0), row.maybe(1))))?;
        Ok(rows)
    }
}
/// The times without a number, from their first moment until the next row. The time before the first row
/// is one of them if it reaches `from`: a change at this very moment needs a number before it, too.
fn gaps(rows: &[(i64, Option<i64>)], from: i64) -> Vec<(i64, i64)> {
    let ends = rows.iter().skip(1).map(|(at, _)| *at).chain([i64::MAX]);
    let first = rows.first().map_or(i64::MAX, |(at, _)| *at);
    let before = (first >= from).then_some((i64::MIN, first));
    before.into_iter().chain(rows.iter().zip(ends).filter(|((_, number), _)| number.is_none()).map(|((at, _), end)| (*at, end))).collect()
}
