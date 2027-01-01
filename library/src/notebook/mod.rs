//! The little notebook next to the book of facts. The book takes only whole looks. Here stands
//! what it cannot know: that a look has begun, that its end was not saved, who was told what, and
//! whom we leave alone for a while.
//!
//! Where both know something, the book is right.
mod file;
mod health;
mod holes;
pub use file::NotebookFile;
pub use health::{Health, InTrouble, LastLook};

use crate::ask::Rest;
use crate::book::Hole;
use crate::tell::{Message, Open};
use crate::time::{Clocks, Line};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};

#[derive(Clone, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Notes {
    /// The name of the book they belong to. Empty: it could not be opened so far.
    pub book: String,
    pub line: Option<Line>,
    /// Seconds from one look to the next, as the program had them that wrote this. The settings may be others by now.
    pub pace: i64,
    /// Everything before this moment is told in the book or has a hole below.
    pub end: Option<i64>,
    /// The book had told everything before this moment, as far as we know.
    pub saved: Option<i64>,
    /// What the book does not know yet. Each goes on until the next one, and the last one until `end`.
    pub holes: Vec<Hole>,
    /// The look that is going on.
    pub begun: Option<Begun>,
    /// The program ended as it should.
    pub goodbye: bool,
    /// So many looks have ended.
    pub looks: i64,
    /// What the clock on the wall showed when the last look began that asked somebody. Who is missing in `open` was missing then.
    pub looked: Option<i64>,
    /// Whom we leave alone for a while, by the name of the source.
    pub rests: BTreeMap<String, Rest>,
    /// Who has no number, and who was told about it.
    pub open: Vec<Open>,
    /// What has to go out, the oldest first.
    pub out: Vec<Message>,
    /// So many messages had no place here.
    pub dropped: i64,
}
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct Begun {
    pub at: i64,
    pub until: i64,
}

impl Notes {
    /// The text for the file. When it gets too long, the oldest messages have to go, and that is counted.
    pub fn text(&mut self, most: usize) -> Vec<u8> {
        loop {
            let text = serde_json::to_vec(self).unwrap_or_default();
            if text.len() <= most {
                return text;
            }
            let half = |n: usize| n.div_ceil(2);
            if self.out.is_empty() {
                // Then there are very many open troubles. Those that nobody was told about can be found again.
                let too_many = half(self.open.len().max(1));
                self.open.sort_by_key(|o| !o.told);
                self.open.truncate(self.open.len() - too_many.min(self.open.len()));
                if self.open.is_empty() {
                    self.holes.clear();
                }
            } else {
                let gone = half(self.out.len());
                self.out.drain(..gone);
                self.dropped += gone as i64;
            }
        }
    }
    /// This is the book from now on, and `line` is where its time line stands. Notes about another
    /// book do not fit to it. Only what was promised to people stays. Notes that never saw a book, because
    /// it could not be opened so far, belong to this one. In both cases their moments are those of another line.
    pub fn go_with(&mut self, book: &str, line: &Line, now: &Clocks) {
        let is_same_line = self.book == book;
        if self.book != book && !self.book.is_empty() {
            let old = std::mem::take(self);
            *self = Self { line: old.line, looks: old.looks, rests: old.rests, open: old.open, out: old.out, dropped: old.dropped, ..Self::default() };
        }
        self.book = book.into();
        if let Some(old) = self.line.replace(line.clone())
            && !is_same_line
        {
            // Both lines, looked at in the same moment.
            let moment = |mut line: Line| line.go_on(now.clone()).0.div_euclid(1000);
            self.move_by(moment(line.clone()) - moment(old));
        }
    }
    fn move_by(&mut self, seconds: i64) {
        let holes = self.holes.iter_mut().map(|h| &mut h.from);
        let open = self.open.iter_mut().map(|o| &mut o.since);
        let rests = self.rests.values_mut().map(|r| &mut r.until);
        let begun = self.begun.iter_mut().flat_map(|b| [&mut b.at, &mut b.until]);
        holes.chain(open).chain(rests).chain(begun).chain(&mut self.end).chain(&mut self.saved).for_each(|moment| *moment += seconds);
    }
    /// The book has whole looks that these notes never heard of. They were lost, somebody put back an old copy of them, or they are
    /// about another book.
    fn have_missed_looks(&self, covered: i64) -> bool {
        self.begun.map_or(self.end, |begun| Some(begun.until)) < Some(covered)
    }
    /// The same, or they only never heard that the last look was saved: the program ended right after that.
    pub fn have_missed_something(&self, covered: i64) -> bool {
        self.begun.map_or(self.end, |begun| Some(begun.at)) < Some(covered)
    }
    /// Then the book knows better who is missing, and since when: `still`. An old copy has nothing to add to that. But who was told of
    /// what stays when only the end of a look is missing, and also when the notes are about another book.
    pub fn believe(&mut self, still: Vec<Open>, covered: i64, is_ours: bool) {
        if is_ours && self.have_missed_looks(covered) {
            self.open.clear();
        }
        let known: HashSet<_> = self.open.iter().map(|o| (o.area, o.who.clone())).collect();
        self.open.extend(still.into_iter().filter(|o| !known.contains(&(o.area, o.who.clone()))));
    }
    /// The first moment that a look can have.
    pub fn free(&self) -> Option<i64> {
        self.begun.map(|b| b.at + 1).or(self.end)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::reasons::Kind;
    use crate::tell::Area;

    fn line(shift: i64, wall: i64) -> Line {
        Line { era: 0, shift, clocks: Clocks { wall: wall * 1000, steady: 0, awake: 0, boot: "a".into() } }
    }
    fn some(book: &str) -> Notes {
        let open = Open { area: Area::Numbers, who: "s".into(), trouble: Kind::Limit.into(), since: 90, wall: 90, from: 1, told: true, hidden: false };
        let hole = Hole { from: 100, gap: Kind::Lost.into() };
        Notes { book: book.into(), line: Some(line(0, 200)), end: Some(110), holes: vec![hole], open: vec![open], looks: 7, ..Notes::default() }
    }

    /// They were lost, they are an old copy, they never heard how the last look ended, or they are about another book.
    #[test]
    fn notes_that_have_missed_something_believe_the_book() {
        let mut notes = some("one");
        assert_eq!([110, 111].map(|covered| notes.have_missed_something(covered)), [false, true]);
        assert!(Notes::default().have_missed_something(0));
        notes.begun = Some(Begun { at: 110, until: 120 });
        assert_eq!([110, 120].map(|covered| notes.have_missed_something(covered)), [false, true]);
        let still = |who: &str, since: i64| Open { who: who.into(), since, wall: since, told: false, ..some("one").open[0].clone() };
        let after = |covered: i64, is_ours: bool| {
            let mut notes = notes.clone();
            notes.believe(vec![still("s", 300), still("t", 200)], covered, is_ours);
            notes.open.iter().map(|o| (o.who.clone(), o.since, o.told)).collect::<Vec<_>>()
        };
        assert_eq!(after(121, true), [("s".into(), 300, false), ("t".into(), 200, false)]);
        // Only the end of the last look is missing, or it is another book. Who has heard of "s" stays.
        assert_eq!([after(120, true), after(121, false)], [(); 2].map(|()| vec![("s".to_owned(), 90, true), ("t".to_owned(), 200, false)]));
    }

    #[test]
    fn notes_about_another_book_keep_only_what_was_promised() {
        let now = line(0, 200).clocks;
        let mut same = some("a");
        same.go_with("a", &line(0, 200), &now);
        assert_eq!(same, some("a"));
        // The other book stands on a line that is an hour ahead of ours.
        let mut other = some("b");
        other.go_with("a", &line(3600, 200), &now);
        assert_eq!((other.end, other.holes.len(), other.open[0].since, other.looks), (None, 0, 3690, 7));
        // It could not be opened at first. So what we wrote down belongs to it.
        let mut unknown = some("");
        unknown.go_with("a", &line(3600, 200), &now);
        assert_eq!((unknown.end, unknown.holes[0].from, unknown.open[0].since), (Some(3710), 3700, 3690));
    }

    /// Whoever was told that something began has to be told that it is over. The others are found again at the next look.
    #[test]
    fn when_there_is_too_much_the_troubles_that_somebody_was_told_of_stay() {
        let open = |n: i64| Open { who: format!("s{n}"), told: n % 2 == 0, ..some("a").open.remove(0) };
        let mut notes = Notes { open: (0..100).map(open).collect(), ..some("a") };
        let whole = notes.text(usize::MAX).len();
        assert_eq!(notes.open.len(), 100);
        assert!(notes.text(whole * 2 / 3).len() <= whole * 2 / 3);
        assert_eq!((notes.open.len(), notes.open.iter().filter(|o| o.told).count()), (50, 50));
    }

    #[test]
    fn when_there_is_too_much_the_oldest_messages_go_first() {
        let message = |n: i64| Message { id: n.to_string(), at: String::new(), text: "x".repeat(100), who: vec![], more: 0 };
        let mut notes = Notes { out: (0..100).map(message).collect(), ..some("a") };
        let text = notes.text(3000);
        assert!(text.len() <= 3000);
        assert_eq!((notes.out.last().unwrap().id.as_str(), notes.out.len() as i64 + notes.dropped), ("99", 100));
        assert_eq!(serde_json::from_slice::<Notes>(&text).unwrap(), notes);
    }
}
