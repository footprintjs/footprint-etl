//! What the rows say about a time. Two look-ups and a subtraction for each sum, so a month costs
//! what an hour costs.
use super::sums::{Last, Said, join};
use super::tables;
use super::tree::Level;
use super::{PIECES, Useless};
use crate::door::sqlite::{Db, How, Reading as Look, Result, Row};
use crate::reasons::{Kind, Place, Why};
use crate::time::{At, Clocks, Eras, Line};
use serde_json::{Map, Value, json};
use std::path::Path;
use std::time::Duration;

/// For everybody who only reads.
pub struct Reader {
    db: Db,
}
impl Reader {
    pub fn open(path: &Path, wait: Duration) -> std::result::Result<Self, Useless> {
        let db = Db::open(path, How::Read, wait)?;
        match tables::version(&db)? {
            tables::VERSION => Ok(Self { db }),
            other => Err(Useless::Version(other)),
        }
    }
    /// The book at this moment. The loop may go on writing, this view does not change. Nothing: the book is still empty.
    /// `now`: a look speaks until the next one is due, and that can be hours. But nobody can know what has not come yet.
    pub fn view(&self, now: &Clocks) -> Result<Option<View<'_>>> {
        let db = self.db.look()?;
        let mut rows = vec![];
        db.each("SELECT at, era, shift FROM clock ORDER BY at", &[], |row| rows.push((row.number(0), row.number(1), row.number(2))))?;
        let Some((at, era, shift)) = rows.last().copied() else { return Ok(None) };
        let alive = db.one("SELECT first, covered, kept_from, wall, steady, awake, boot FROM alive", &[], |row| {
            let line = Line { era, shift, clocks: Clocks { wall: row.number(3), steady: row.number(4), awake: row.number(5), boot: row.text(6) } };
            let covered = At(row.number(1));
            let alive = Alive { first: At(row.number(0)), covered, known: covered.min(line.has_come(now)), kept_from: At(row.number(2)) };
            (alive, line.shift_now(now))
        })?;
        let Some((alive, shift_now)) = alive else { return Ok(None) };
        let clock = rows.iter().map(|(at, _, shift)| (*at, *shift)).collect();
        // Whoever asks looks at the clocks, too, and no look at them is newer. The next look of our program will name the hours like this.
        rows.push((at, era, shift_now));
        let eras = Eras::new(rows, alive.known, now.next_second());
        Ok(Some(View { db, alive, eras, clock }))
    }
}
/// The sign of life.
pub struct Alive {
    pub first: At,
    /// Everything before this is told. No later look can begin before it.
    pub covered: At,
    /// And everything before this has come, too.
    pub known: At,
    pub kept_from: At,
}
pub struct View<'a> {
    db: Look<'a>,
    pub alive: Alive,
    pub eras: Eras,
    /// What the clock on the wall showed at the time, also when it was wrong: since when, and how far behind.
    pub(super) clock: Vec<(i64, i64)>,
}
/// From our program down to one series. Nothing stands for a name that never had a row.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Way {
    pub(super) path: Vec<Option<i64>>,
    /// What the last one is.
    level: Level,
}

/// The rows of one series that are in force at some moment, with the sums up to it.
#[derive(Clone, Debug)]
struct Here {
    row: Option<Last>,
    above: i64,
    good: i64,
    total: i128,
}

/// All sums of a time.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Sums {
    pub seconds: i64,
    pub good: i64,
    pub total: i128,
    pub low: Option<i64>,
    pub high: Option<i64>,
    /// For each reason: its seconds and its gaps.
    pub without: std::collections::BTreeMap<&'static str, (i64, i64)>,
    /// The first gaps in the order of time, no more than were asked for.
    pub gaps: Vec<Gap>,
}
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Gap {
    pub from: At,
    pub until: At,
    /// Since when, if it began before the time that was asked for.
    pub began: Option<At>,
    /// In how much of it nothing above it was missing, too.
    pub seconds: i64,
    pub why: Why,
    pub place: Place,
    pub seen: Map<String, Value>,
}

impl View<'_> {
    pub fn db(&self) -> &Db {
        &self.db
    }
    /// What a number of this source means: in words, its unit, and its count of decimals.
    pub fn meaning(&self, source: &str, value: &str) -> Result<Option<(String, String, u32)>> {
        self.db.one("SELECT what, unit, decimals FROM meaning WHERE source = ? AND name = ?", &[source.into(), value.into()], |row| (row.text(0), row.text(1), row.number(2) as u32))
    }
    pub fn find(&self, above: i64, kind: &str, name: &str) -> Result<Option<i64>> {
        self.db.one("SELECT id FROM series WHERE above = ? AND kind = ? AND name = ?", &[above.into(), kind.into(), name.into()], |row| row.number(0))
    }
    /// `names`: the kind and the name for each step down from our program.
    pub fn way(&self, names: &[(&str, &str)]) -> Result<Way> {
        let mut path = vec![Some(1)];
        for (kind, name) in names {
            let below = match path.last().copied().flatten() {
                Some(above) => self.find(above, kind, name)?,
                None => None,
            };
            path.push(below);
        }
        Ok(Way { path, level: names.last().and_then(|(kind, _)| Level::from_word(kind)).unwrap_or(Level::Program) })
    }

    /// What holds at this moment, for each series of the path.
    fn here(&self, way: &Way, at: At) -> Result<Vec<Here>> {
        let (mut all, mut above) = (vec![], at.0);
        for id in &way.path {
            let row = match id {
                Some(id) => self.db.one("SELECT at, number, seen, above, good, total, over FROM said WHERE series = ? AND at <= ? ORDER BY at DESC LIMIT 1", &[(*id).into(), at.0.into()], last)?,
                None => None,
            };
            let (good, total) = row.as_ref().map_or((0, 0), |l| (l.good_at(above), l.total_at(above)));
            all.push(Here { row, above, good, total });
            above = good;
        }
        Ok(all)
    }

    /// All sums between two moments, both of them kept and known. `most`: how many gaps to list.
    pub fn sums(&self, way: &Way, from: At, until: At, most: usize) -> Result<Sums> {
        let (a, b) = (self.here(way, from)?, self.here(way, until)?);
        let (Some(first), Some(last)) = (a.last(), b.last()) else { return Ok(Sums::default()) };
        let mut sums = Sums { seconds: until.0 - from.0, good: last.good - first.good, total: last.total - first.total, ..Sums::default() };
        for (level, id) in way.path.iter().enumerate() {
            let time = Time { from: from.0, until: until.0, above_from: a[level].above, above_until: b[level].above };
            self.not_asked_yet(*id, &time, &mut sums)?;
            if let Some(id) = id {
                self.reasons(*id, &time, &mut sums)?;
                self.gaps(*id, &time, a[level].row.as_ref(), most, &mut sums)?;
            }
        }
        sums.gaps.sort_by_key(|g| g.from);
        sums.gaps.truncate(most);
        match way.path.last() {
            Some(Some(id)) if way.level.can_change() => self.low_and_high(*id, from.0, until.0, a.last(), b.last(), &mut sums)?,
            _ if sums.good > 0 => sums.see(1, 1),
            _ => (),
        }
        Ok(sums)
    }

    /// Before its first row nobody asked for it. That is no row, so it is made here. But our program has a row for each
    /// moment, and a first row that knows of something before it is not the first one. Then somebody took rows away. That
    /// time gets no reason, so the sums do not add up.
    fn not_asked_yet(&self, id: Option<i64>, time: &Time, sums: &mut Sums) -> Result<()> {
        let first = match id {
            Some(id) => self.db.one("SELECT at, above, good + ifnull(nth, 1) FROM said WHERE series = ? ORDER BY at LIMIT 1", &[id.into()], |row| (row.number(0), row.number(1), row.number(2)))?,
            None => None,
        };
        let (until, above) = first.filter(|(at, ..)| *at < time.until).map_or((time.until, time.above_until), |(at, above, _)| (at, above));
        let seconds = above - time.above_from;
        let is_taken = id == Some(1) || first.is_some_and(|(.., before)| before > 1);
        if first.is_none_or(|(at, ..)| at > time.from) && seconds > 0 && !is_taken {
            sums.add(Why::NobodyAsked, seconds, 1);
            let seen = [("kind".to_owned(), json!(Kind::OffTheList.word()))].into_iter().collect();
            sums.gaps.push(Gap { from: At(time.from), until: At(until), began: None, seconds, why: Why::NobodyAsked, place: Place::OurProgram, seen });
        }
        Ok(())
    }

    /// For each reason that this series ever had: the seconds with it, and the number of gaps.
    fn reasons(&self, id: i64, time: &Time, sums: &mut Sums) -> Result<()> {
        let mut why = String::new();
        while let Some(next) = self.db.one("SELECT why FROM said INDEXED BY gaps_by_reason WHERE series = ? AND why > ? ORDER BY why LIMIT 1", &[id.into(), why.as_str().into()], |row| row.text(0))? {
            why = next;
            let (before, after) = (self.so_far(id, &why, time.from, time.above_from, false)?, self.so_far(id, &why, time.until, time.above_until, true)?);
            let seconds = after.seconds - before.seconds;
            if let (Some(word), true) = (Why::from_word(&why), seconds > 0) {
                // The gap that was there already at the beginning counts, too, if anything of it could be seen.
                let there = before.open.map_or(Ok(0), |at| self.visible(id, at, time))? > 0;
                sums.add(word, seconds, after.gaps - before.gaps + i64::from(there));
            }
        }
        Ok(())
    }
    /// The seconds with a reason up to a moment, and its gaps up to it. `without`: without a row right at the moment.
    fn so_far(&self, id: i64, why: &str, at: i64, above: i64, without: bool) -> Result<SoFar> {
        let cells = [id.into(), why.into(), (at - i64::from(without)).into()];
        let row = |row: &Row| (row.number(0), row.number(1), row.number(2), row.number(3));
        if let Some((begun, above_begun, same, nth)) = self.db.one("SELECT at, above, same, nth FROM said INDEXED BY gaps_by_reason WHERE series = ? AND why = ? AND at <= ? ORDER BY at DESC LIMIT 1", &cells, row)? {
            let next = self.next(id, begun)?.filter(|(next, _)| *next <= at);
            let seconds = next.map_or(above, |(_, above)| above) - above_begun;
            // Not one second of it could be seen until now, so it does not count yet.
            let is_seen = seconds > 0;
            return Ok(SoFar { seconds: same + seconds, gaps: nth - i64::from(!is_seen), open: (is_seen && next.is_none()).then_some(begun) });
        }
        // None before it, or it is deleted already. The next one knows what was before it.
        let later = self.db.one("SELECT at, above, same, nth FROM said INDEXED BY gaps_by_reason WHERE series = ? AND why = ? AND at > ? ORDER BY at LIMIT 1", &cells, row)?;
        Ok(later.map_or(SoFar::default(), |(_, _, same, nth)| SoFar { seconds: same, gaps: nth - 1, open: None }))
    }
    fn next(&self, id: i64, at: i64) -> Result<Option<(i64, i64)>> {
        self.db.one("SELECT at, above FROM said WHERE series = ? AND at > ? ORDER BY at LIMIT 1", &[id.into(), at.into()], |row| (row.number(0), row.number(1)))
    }
    /// In how many seconds of this time does the row of this moment hold, and nothing above it hides it?
    fn visible(&self, id: i64, at: i64, time: &Time) -> Result<i64> {
        let end = self.next(id, at)?.filter(|(next, _)| *next < time.until);
        Ok(end.map_or(time.above_until, |(_, above)| above) - time.above_from)
    }

    fn gaps(&self, id: i64, time: &Time, now: Option<&Last>, most: usize, sums: &mut Sums) -> Result<()> {
        let begin = match now {
            Some(Last { at, state: Said::Gap(_), .. }) => *at,
            _ => time.from + 1,
        };
        // One of them can be hidden all the time. Then the one that hides it is in the list instead, so nobody is missed.
        let mut page = vec![];
        self.db.each(
            "SELECT at, why, place, seen, above FROM said INDEXED BY gaps_in_time WHERE series = ? AND why IS NOT NULL AND at >= ? AND at < ? ORDER BY at LIMIT ?",
            &[id.into(), begin.into(), time.until.into(), (most as i64).into()],
            |row| page.push((row.number(0), row.text(1), row.text(2), row.text(3), row.number(4))),
        )?;
        for (at, why, place, seen, above) in page {
            let next = self.next(id, at)?.filter(|(next, _)| *next < time.until);
            let (until, above_until) = next.unwrap_or((time.until, time.above_until));
            let seconds = above_until - above.max(time.above_from);
            let (Some(why), Some(place), true) = (Why::from_word(&why), Place::from_word(&place), seconds > 0) else { continue };
            let seen = serde_json::from_str(&seen).unwrap_or_default();
            sums.gaps.push(Gap { from: At(at.max(time.from)), until: At(until), began: (at < time.from).then_some(At(at)), seconds, why, place, seen });
        }
        Ok(())
    }

    fn low_and_high(&self, id: i64, from: i64, until: i64, a: Option<&Here>, b: Option<&Here>, sums: &mut Sums) -> Result<()> {
        // The number that was there already at the beginning, if it could be seen at all.
        if let (Some(Here { row: Some(Last { at, state: Said::Number(n), .. }), above, .. }), Some(end)) = (a, b)
            && self.visible(id, *at, &Time { from, until, above_from: *above, above_until: end.above })? > 0
        {
            sums.see(*n, *n);
        }
        let mut rows = |from: i64, until: i64| -> Result<()> {
            if from < until
                && let Some((Some(low), Some(high))) =
                    self.db.one("SELECT min(number), max(number) FROM said WHERE series = ? AND at >= ? AND at < ?", &[id.into(), from.into(), until.into()], |row| (row.maybe(0), row.maybe(1)))?
            {
                sums.see(low, high);
            }
            Ok(())
        };
        // The rows only at both edges. What is between them stands ready in pieces.
        let from = from + 1;
        let (start, end) = (-(-from).div_euclid(PIECES[0]), until.div_euclid(PIECES[0]));
        if start >= end {
            return rows(from, until);
        }
        rows(from, start * PIECES[0])?;
        rows(end * PIECES[0], until)?;
        for (size, first, last) in cover(start, end) {
            let found = self.db.one("SELECT min(low), max(high) FROM pieces WHERE series = ? AND size = ? AND piece BETWEEN ? AND ?", &[id.into(), size.into(), first.into(), last.into()], |row| (row.maybe(0), row.maybe(1)))?;
            if let Some((Some(low), Some(high))) = found {
                sums.see(low, high);
            }
        }
        Ok(())
    }
}
struct Time {
    from: i64,
    until: i64,
    above_from: i64,
    above_until: i64,
}
#[derive(Default)]
struct SoFar {
    seconds: i64,
    gaps: i64,
    /// Since when the last of these gaps is there, if it still goes on.
    open: Option<i64>,
}
impl Sums {
    /// Together with a later time.
    pub fn join(&mut self, later: Self) {
        (self.seconds, self.good, self.total) = (self.seconds + later.seconds, self.good + later.good, self.total + later.total);
        if let (Some(low), Some(high)) = (later.low, later.high) {
            self.see(low, high);
        }
        for (why, (seconds, gaps)) in later.without {
            let sum = self.without.entry(why).or_default();
            *sum = (sum.0 + seconds, sum.1 + gaps);
        }
        self.gaps.extend(later.gaps);
    }
    fn add(&mut self, why: Why, seconds: i64, gaps: i64) {
        let sum = self.without.entry(why.word()).or_default();
        *sum = (sum.0 + seconds, sum.1 + gaps);
    }
    fn see(&mut self, low: i64, high: i64) {
        self.low = Some(self.low.map_or(low, |l| l.min(low)));
        self.high = Some(self.high.map_or(high, |h| h.max(high)));
    }
}
fn last(row: &Row) -> Last {
    // Only whether it is a gap matters here, not which one.
    let state = row.maybe(1).map_or(Said::Gap(Kind::Several.into()), Said::Number);
    Last { at: row.number(0), state, above: row.number(3), good: row.number(4), total: join(row.number(5), row.number(6)) }
}

/// The few pieces that cover the hours from `start` until `end`: large ones in the middle, small
/// ones at both sides. Each is a size and its first and last piece.
fn cover(mut start: i64, mut end: i64) -> Vec<(i64, i64, i64)> {
    let mut found = vec![];
    for (n, size) in PIECES.into_iter().enumerate() {
        if n + 1 == PIECES.len() {
            found.push((size, start, end - 1));
            break;
        }
        let (larger_start, larger_end) = (-(-start).div_euclid(4), end.div_euclid(4));
        if larger_start >= larger_end {
            found.push((size, start, end - 1));
            break;
        }
        found.extend([(size, start, larger_start * 4 - 1), (size, larger_end * 4, end - 1)]);
        (start, end) = (larger_start, larger_end);
    }
    found.retain(|(_, first, last)| first <= last);
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_few_pieces_cover_any_time_exactly_once() {
        for (start, end) in [(0, 1), (3, 5), (1, 64), (7, 727), (1000, 1720), (5, 9000), (-7, 9), (4095, 4097)] {
            let mut hours: Vec<i64> = vec![];
            let pieces = cover(start, end);
            assert!(pieces.iter().map(|(size, a, b)| if *size == PIECES[5] { 1 } else { b - a + 1 }).sum::<i64>() <= 31, "{pieces:?}");
            for (size, first, last) in pieces {
                hours.extend(first * size / 3600..(last + 1) * size / 3600);
            }
            hours.sort();
            assert_eq!(hours, (start..end).collect::<Vec<_>>());
        }
    }
}
