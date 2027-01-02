//! The book of facts: one table, one law. A row says what holds from its moment on, until the
//! next row of the same series. It is a number or a reason, never both, never nothing. A gap
//! further up hides what is below.
//!
//! Only the loop writes. Everybody else reads.
mod alike;
mod compare;
mod forget;
mod holds;
mod hours;
mod known;
mod save;
mod still;
mod sums;
mod tables;
mod totals;
mod tree;
mod view;
pub use compare::{Case, Hole, News};
pub use holds::{Change, Holds, Near};
pub use hours::Total;
pub use save::{Moment, PIECES};
pub use still::Still;
pub use sums::{join, split};
pub use tables::VERSION;
pub use tree::{LEFT_OUT, NOT_USED};
pub use view::{Alive, Gap, Way, Reader, Sums, View};

use crate::ask::Expected;
use crate::door::sqlite::{Db, How, Refused, Result};
use crate::facts::Reading;
use crate::shape::{Shape, Things};
use crate::time::{Clocks, Line};
use std::path::Path;
use std::time::Duration;
use tree::Tree;

/// Not from SQLite: another program wrote into our book.
pub const SOMEBODY_ELSE: i32 = -3;

pub struct Book {
    db: Db,
    shape: Shape,
    tree: Option<Tree>,
    born: String,
    /// Some value has a new meaning in words. It is written with the next look.
    new_words: bool,
}

/// Why a book cannot be used at all.
#[derive(Debug, PartialEq, Eq)]
pub enum Useless {
    Refused(Refused),
    /// It was made by another version of this library, or by somebody else.
    Version(i64),
    /// There is a book in this place already.
    ThereAlready,
    /// This value is saved in another unit, or with another count of decimals. Old and new numbers
    /// would not fit together.
    Meaning { source: String, value: String },
    /// The things of this source were on a list, and now they come and go, or the other way round. Not being
    /// there is a gap in the one and none in the other.
    AnotherKind { source: String },
}
impl From<Refused> for Useless {
    fn from(refused: Refused) -> Self {
        Self::Refused(refused)
    }
}
impl std::fmt::Display for Useless {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Refused(refused) => refused.fmt(f),
            Self::ThereAlready => f.write_str("there is one already"),
            Self::Version(found) => write!(f, "this is not a book of this version: found {found}, expected {VERSION}"),
            Self::Meaning { source, value } => write!(f, "the saved numbers of {value:?} in {source:?} have another unit or other decimals. Give the new ones a new name"),
            Self::AnotherKind { source } => write!(f, "in the source {source:?} things were on a list and now they come and go, or the other way round. Give it a new name"),
        }
    }
}

impl Book {
    /// Begin a new book. A file that is there already is left alone.
    pub fn create(path: &Path) -> std::result::Result<(), Useless> {
        let db = Db::open(path, How::Create, Duration::ZERO)?;
        if tables::version(&db)? == VERSION {
            return Err(Useless::ThereAlready);
        }
        tables::prepare(&db)?.map_err(Useless::Version)
    }
    /// `wait`: how long a file that somebody else holds is waited for. It must be there already: a
    /// misspelled path would begin a new book, and nobody would notice.
    pub fn open(path: &Path, shape: Shape, wait: Duration) -> std::result::Result<Self, Useless> {
        let db = Db::open(path, How::Write, wait)?;
        tables::check(&db)?.map_err(Useless::Version)?;
        db.get_ready()?;
        let born = db.one("SELECT born FROM book", &[], |row| row.text(0))?.unwrap_or_default();
        let mut book = Self { db, shape, tree: None, born, new_words: false };
        book.check_the_meaning()?;
        Ok(book)
    }
    /// The name of this book.
    pub fn born(&self) -> &str {
        &self.born
    }
    pub fn db(&self) -> &Db {
        &self.db
    }
    /// For each look: a file that could not be made ready when it was opened may be free by now.
    pub fn get_ready(&self) -> Result<()> {
        self.db.get_ready()
    }

    fn tree(&mut self) -> Result<&mut Tree> {
        if self.tree.is_none() {
            self.tree = Some(Tree::load(&self.db, &self.shape)?);
        }
        Ok(self.tree.as_mut().expect("it is there now"))
    }
    /// The end of what is told. Nothing: the book is empty.
    pub fn covered(&mut self) -> Result<Option<i64>> {
        Ok(self.tree()?.covered)
    }
    /// Who has to come from this source? Whoever is on a list of the settings has to come with all numbers.
    pub fn expected(&mut self, source: usize) -> Result<Expected> {
        self.tree()?;
        let (tree, its) = (self.tree.as_ref().expect("it is there now"), &self.shape.sources[source]);
        Ok(if matches!(its.things, Things::Learned { .. }) { tree.expected(source, &its.values) } else { tree.sources[source].order.clone().into() })
    }
    /// Where our own time line stood at the last look, or when somebody stopped the program after it. Nothing: the book is empty.
    pub fn line(&mut self) -> Result<Option<Line>> {
        let clock = self.tree()?.clock;
        let clocks = self.db.one("SELECT wall, steady, awake, boot FROM alive", &[], |row| Clocks { wall: row.number(0), steady: row.number(1), awake: row.number(2), boot: row.text(3) })?;
        Ok(clock.zip(clocks).map(|((_, era, shift), clocks)| Line { era, shift, clocks }))
    }

    /// Did somebody stop the program, and no look was saved since then?
    pub fn is_stopped(&self) -> Result<bool> {
        Ok(self.db.one("SELECT goodbye FROM alive", &[], |row| row.number(0))? == Some(1))
    }

    /// What is new? The answer has to be saved, or this look never was.
    pub fn compare(&mut self, at: i64, holes: Vec<Hole>, readings: &[Reading]) -> Result<News> {
        Ok(compare::compare(self.take_the_tree()?, &self.shape, at, holes, readings))
    }
    /// The same at the end of the program: only the time in which nobody looked, or nothing was saved. An empty book has nothing to
    /// say about the time before its first look.
    pub fn compare_the_end(&mut self, holes: Vec<Hole>) -> Result<Option<News>> {
        Ok(if self.covered()?.is_some() { Some(compare::compare_the_end(self.take_the_tree()?, holes)) } else { None })
    }
    fn take_the_tree(&mut self) -> Result<Tree> {
        self.tree()?;
        Ok(self.tree.take().expect("it is there now"))
    }

    /// Old and new numbers of one value must fit together, and so must old and new things of one source.
    fn check_the_meaning(&mut self) -> std::result::Result<(), Useless> {
        for source in &self.shape.sources {
            // Only where things come and go can somebody be left out.
            let other = if source.crowd().is_some() { "below.kind = 'thing'" } else { &format!("below.kind = 'count' AND below.name = '{LEFT_OUT}'") };
            let sql = format!("SELECT 1 FROM series s JOIN series below ON below.above = s.id AND {other} WHERE s.above = 1 AND s.kind = 'source' AND s.name = ? LIMIT 1");
            if self.db.one(&sql, &[source.name.as_str().into()], |_| ())?.is_some() {
                return Err(Useless::AnotherKind { source: source.name.clone() });
            }
            for value in &source.values {
                let key = [source.name.as_str().into(), value.name.as_str().into()];
                let old = self.db.one("SELECT unit, decimals, what FROM meaning WHERE source = ? AND name = ?", &key, |row| (row.text(0), row.number(1), row.text(2)))?;
                if old.as_ref().is_some_and(|(unit, decimals, _)| *unit != value.unit || *decimals != i64::from(value.decimals)) {
                    return Err(Useless::Meaning { source: source.name.clone(), value: value.name.clone() });
                }
                self.new_words |= old.is_none_or(|(.., what)| what != value.what);
            }
        }
        Ok(())
    }
    fn write_the_meaning(&self) -> Result<()> {
        for (source, value) in self.shape.sources.iter().flat_map(|s| s.values.iter().map(move |v| (s, v))) {
            let words = [source.name.as_str().into(), value.name.as_str().into(), value.what.as_str().into(), value.unit.as_str().into(), i64::from(value.decimals).into()];
            self.db.run("INSERT OR REPLACE INTO meaning VALUES (?, ?, ?, ?, ?)", &words)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod slow_tests;
#[cfg(test)]
pub(crate) mod tests;
