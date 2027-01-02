//! All of a look, or nothing of it.
use super::compare::{Case, News, Row, What};
use super::hours::hours;
use super::sums::{Said, next, split};
use super::totals::Totals;
use super::tree::Tree;
use super::{Book, SOMEBODY_ELSE};
use crate::door::sqlite::{Db, Refused, Result};
use crate::facts::Reading;
use crate::reasons::Reason;
use crate::time::Line;

/// The lengths of the pieces for which the lowest and the highest number stand ready, in seconds: from an
/// hour to about six weeks. Each is four of the one before, so few of them cover any time.
pub const PIECES: [i64; 6] = [3600, 14_400, 57_600, 230_400, 921_600, 3_686_400];

/// The moment of a look, how long it counts, and the clocks as they were.
pub struct Moment<'a> {
    pub at: i64,
    pub until: i64,
    pub line: &'a Line,
}

impl Book {
    /// `reasons`: one for each case of the news, in their order. `readings`: one for each source, for those who come and go.
    pub fn save(&mut self, moment: &Moment, news: News, reasons: &[Reason], readings: &[Reading]) -> Result<()> {
        let News { mut tree, rows, cases } = news;
        let all = self.db.begin()?;
        only_we_write(&all, &tree)?;
        let first = rows.first().map_or(moment.at, |row| row.at.min(moment.at));
        write(&all, &mut tree, rows, &cases, reasons)?;
        let clock = the_clock(&all, &mut tree, first, moment)?;
        let hours: Vec<_> = hours(&[clock], moment.at, moment.until).into_iter().map(|(begin, end)| (begin, end.min(moment.until) - begin.max(moment.at))).collect();
        for (source, reading) in readings.iter().enumerate() {
            let Some(keep) = self.shape.sources[source].crowd() else { continue };
            // Its table is there as soon as the source is, also when it never answers. So a reader always finds it.
            if tree.sources[source].totals.is_none() {
                let id = tree.enter(&all, tree.sources[source].at)?;
                let names: Vec<_> = keep.add_up.iter().map(|n| (*n, self.shape.sources[source].values[*n].name.as_str())).collect();
                tree.sources[source].totals = Some(Totals::prepare(&all, id, &names)?);
            }
            if let (Some(totals), Some(crowd)) = (&tree.sources[source].totals, &reading.crowd) {
                totals.add(&all, &hours, moment.until, crowd)?;
            }
        }
        if self.new_words {
            self.write_the_meaning()?;
        }
        sign_of_life(&all, &mut tree, first, moment, false)?;
        all.commit()?;
        self.new_words = false;
        self.tree = Some(tree);
        Ok(())
    }

    /// Somebody stops the program, and everything until this moment is told with that. So the next start knows it from here, too.
    pub fn say_goodbye(&mut self, moment: &Moment, news: News, reasons: &[Reason]) -> Result<()> {
        let News { mut tree, rows, cases } = news;
        let all = self.db.begin()?;
        only_we_write(&all, &tree)?;
        write(&all, &mut tree, rows, &cases, reasons)?;
        the_clock(&all, &mut tree, moment.at, moment)?;
        sign_of_life(&all, &mut tree, moment.at, moment, true)?;
        all.commit()?;
        self.tree = Some(tree);
        Ok(())
    }
}

/// Only one program may write. If somebody else did, our memory is wrong.
fn only_we_write(db: &Db, tree: &Tree) -> Result<()> {
    if db.one("SELECT covered FROM alive", &[], |row| row.number(0))? == tree.covered { Ok(()) } else { Err(Refused(SOMEBODY_ELSE)) }
}
fn write(db: &Db, tree: &mut Tree, rows: Vec<Row>, cases: &[Case], reasons: &[Reason]) -> Result<()> {
    for row in rows {
        let id = tree.enter(db, row.who)?;
        let state = match &row.what {
            What::Number(n) => Said::Number(*n),
            What::Gap(case, _) => Said::Gap(cases[*case].trouble),
        };
        let above = tree.good_above(row.who, row.at);
        let now = next(tree.all[row.who].last.as_ref(), row.at, above, state);
        let (total, over) = split(now.total);
        let start = [id.into(), row.at.into()];
        let sums = [above.into(), now.good.into(), total.into(), over.into()];
        match row.what {
            What::Number(n) => {
                tree.has_a_number(row.who);
                db.run("INSERT INTO said (series, at, above, good, total, over, number) VALUES (?, ?, ?, ?, ?, ?, ?)", &[&start[..], &sums, &[n.into()]].concat())?;
                if tree.all[row.who].level.can_change() {
                    pieces(db, id, row.at, n)?;
                }
            }
            What::Gap(case, facts) => {
                // What all of its case have in common, and what was seen at this one.
                let reason = &reasons[case];
                let mut seen = reason.seen.clone();
                seen.extend(facts.to_map());
                let (same, nth) = so_far(db, id, reason.why.word(), above)?;
                let seen = serde_json::Value::Object(seen).to_string();
                let gap = [reason.why.word().into(), reason.place.word().into(), seen.as_str().into(), same.into(), nth.into()];
                db.run("INSERT INTO said (series, at, above, good, total, over, why, place, seen, same, nth) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)", &[&start[..], &sums, &gap].concat())?;
            }
        }
        tree.all[row.who].last = Some(now);
    }
    Ok(())
}

/// The seconds with this reason before now, and the how manieth gap with it this is. One that something further up hid
/// all the time does not count: nobody ever sees it.
fn so_far(db: &Db, id: i64, why: &str, above: i64) -> Result<(i64, i64)> {
    let Some((at, begun, same, nth)) = db.one(
        "SELECT at, above, same, nth FROM said WHERE series = ? AND why = ? ORDER BY at DESC LIMIT 1",
        &[id.into(), why.into()],
        |row| (row.number(0), row.number(1), row.number(2), row.number(3)),
    )?
    else {
        return Ok((0, 1));
    };
    let ended = db.one("SELECT above FROM said WHERE series = ? AND at > ? ORDER BY at LIMIT 1", &[id.into(), at.into()], |row| row.number(0))?;
    let seconds = ended.unwrap_or(above) - begun;
    Ok((same + seconds, nth + i64::from(seconds > 0)))
}

fn pieces(db: &Db, id: i64, at: i64, number: i64) -> Result<()> {
    for size in PIECES {
        db.run(
            "INSERT INTO pieces VALUES (?, ?, ?, ?, ?) ON CONFLICT DO UPDATE SET low = min(low, excluded.low), high = max(high, excluded.high)
             WHERE excluded.low < low OR excluded.high > high",
            &[id.into(), size.into(), at.div_euclid(size).into(), number.into(), number.into()],
        )?;
    }
    Ok(())
}

/// How far the clock on the wall is behind, and since when. A new row only when it was set. A new book begins with one. After a goodbye
/// the next look can have the same moment. Then no time lies between the two, and the newer one counts.
fn the_clock(db: &Db, tree: &mut Tree, first: i64, moment: &Moment) -> Result<(i64, i64)> {
    let (era, shift) = (moment.line.era, moment.line.shift);
    match tree.clock {
        Some((since, old_era, old_shift)) if (old_era, old_shift) == (era, shift) => Ok((since, shift)),
        old => {
            let since = if old.is_some() { moment.at } else { first };
            db.run("INSERT OR REPLACE INTO clock VALUES (?, ?, ?)", &[since.into(), era.into(), shift.into()])?;
            tree.clock = Some((since, era, shift));
            Ok((since, shift))
        }
    }
}
/// `first`: where a new book begins. In an old one that stands already. `is_last`: somebody stops the program now.
fn sign_of_life(db: &Db, tree: &mut Tree, first: i64, moment: &Moment, is_last: bool) -> Result<()> {
    let clocks = &moment.line.clocks;
    db.run(
        "INSERT INTO alive VALUES (1, ?, ?, ?, ?, ?, ?, ?, ?) ON CONFLICT DO UPDATE SET covered = excluded.covered,
           goodbye = excluded.goodbye, wall = excluded.wall, steady = excluded.steady, awake = excluded.awake, boot = excluded.boot",
        &[first.into(), moment.until.into(), first.into(), i64::from(is_last).into(), clocks.wall.into(), clocks.steady.into(), clocks.awake.into(), clocks.boot.as_str().into()],
    )?;
    tree.covered = Some(moment.until);
    Ok(())
}
