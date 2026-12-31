//! Old rows may go, but only those that count no more. A number that stands still has one old
//! row, and it counts as long as it holds. So the last row before the limit always stays. The
//! database itself refuses to delete it.
//!
//! The limit is always the beginning of an hour. Whoever comes and goes has one sum for each hour,
//! and nobody can take a part out of a sum: a limit in the middle would take the whole hour away.
use super::hours::hours;
use super::{Book, totals};
use crate::door::sqlite::{Db, Result};
use crate::time::At;

/// So many rows at once, or so many series. In between the loop gets its turn.
const PORTION: i64 = 2000;
const SERIES: i64 = 500;

impl Book {
    /// Keep nothing from before the hour in which this moment lies. The hour of the last look always stays. The
    /// answer: from when on everything is kept now, and how many rows went. Nothing: the book is still empty.
    pub fn forget(&mut self, before: i64) -> Result<Option<(At, usize)>> {
        let Some(covered) = self.db.one("SELECT covered FROM alive", &[], |row| row.number(0))? else { return Ok(None) };
        let mut clock = vec![];
        self.db.each("SELECT at, shift FROM clock ORDER BY at", &[], |row| clock.push((row.number(0), row.number(1))))?;
        let last = before.min(covered - 1);
        let hour = hours(&clock, last, last + 1).first().map_or(last, |(begin, _)| *begin);
        // First the mark, then the rows. When this is cut off, the next time takes the rest, and
        // nobody asks for them in between.
        self.db.run("UPDATE alive SET kept_from = ?1 WHERE kept_from < ?1", &[hour.into()])?;
        let Some(limit) = self.db.one("SELECT kept_from FROM alive", &[], |row| row.number(0))? else { return Ok(None) };
        let (mut next, mut gone) = (Some(0), 0);
        while let Some(after) = next {
            let rows;
            (next, rows) = portion(&self.db, after, limit)?;
            gone += rows;
        }
        Ok(Some((At(limit), gone + totals::forget(&self.db, limit)?)))
    }
}

/// Clean up the next few series after this one. The answer: after which one it goes on, and how many rows went.
fn portion(db: &Db, after: i64, limit: i64) -> Result<(Option<i64>, usize)> {
    let mut series = vec![];
    db.each("SELECT id FROM series WHERE id > ? ORDER BY id LIMIT ?", &[after.into(), SERIES.into()], |row| series.push(row.number(0)))?;
    let (all, mut next, mut gone) = (db.begin()?, None, 0);
    for id in series {
        // Everything before the row that holds at the limit, but not more than one portion.
        let rows = all.run(
            "DELETE FROM said WHERE series = ?1 AND at < (SELECT at FROM said WHERE series = ?1 AND at <= ?2 ORDER BY at DESC LIMIT 1)
               AND at < ifnull((SELECT at FROM said WHERE series = ?1 ORDER BY at LIMIT 1 OFFSET ?3), ?2)",
            &[id.into(), limit.into(), PORTION.into()],
        )?;
        gone += rows;
        if rows as i64 == PORTION {
            // There may be more of this one.
            next = Some(id - 1);
            break;
        }
        for size in super::PIECES {
            gone += all.run("DELETE FROM pieces WHERE series = ? AND size = ? AND piece < ?", &[id.into(), size.into(), limit.div_euclid(size).into()])?;
        }
        next = Some(id);
        if gone as i64 >= PORTION {
            break;
        }
    }
    all.commit()?;
    Ok((next, gone))
}

#[cfg(test)]
mod tests {
    use super::super::tests::{numbers, open, save, shape};
    use super::*;
    use crate::scratch::Scratch;

    /// While old rows go, nobody else can write. So no step may take long, however much there is to do.
    #[test]
    fn a_lot_of_rows_goes_in_small_portions() {
        let folder = Scratch::new("portions");
        let mut book = open(&folder, shape(&["a"]));
        save(&mut book, 1000, vec![], vec![numbers(&[("a", 0)])]).unwrap();
        // As if this number had been a new one in each of the next 5000 seconds.
        let id = book.db.one("SELECT id FROM series WHERE kind = 'value'", &[], |row| row.number(0)).unwrap().unwrap();
        book.db.run("WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < 5000) INSERT INTO said (series, at, number, above, good, total, over) SELECT ?, 1000 + i, i, 0, 0, 0, 0 FROM n", &[id.into()]).unwrap();
        book.db.run("UPDATE alive SET covered = 10000, kept_from = 7200", &[]).unwrap();
        let (mut portions, mut next) = (vec![], Some(0));
        while let Some(after) = next {
            let rows;
            (next, rows) = portion(&book.db, after, 7200).unwrap();
            portions.push(rows);
        }
        // The last row stays, because it still holds. Three more are the lowest and the highest number of the first hour: of this
        // number, of its source and of its unused lines.
        assert_eq!(portions, [2002, 2000, 1001, 0]);
        assert_eq!(book.forget(9999).unwrap(), Some((At(7200), 0)));
    }

    #[test]
    fn an_empty_book_has_nothing_to_forget() {
        let folder = Scratch::new("nothing-to-forget");
        assert_eq!(open(&folder, shape(&["a"])).forget(5000).unwrap(), None);
    }
}
