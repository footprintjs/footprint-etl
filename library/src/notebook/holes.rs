//! The time in which nobody looked, or nothing was saved. It always gets a reason right away,
//! by whoever was there. So the book never has to guess it later.
use super::{Begun, Notes};
use crate::book::Hole;
use crate::reasons::{Gap, Kind};

/// More different troubles in a row than this are told as "several".
const MOST: usize = 2000;

impl Notes {
    /// A book that was opened just now says whether somebody stopped the program. Whoever has the later sign of life is right about
    /// that. `are_later`: these notes have it. Nothing: they never saw a book, so only their moments can tell.
    pub fn how_it_ended(&mut self, covered: i64, is_stopped: bool, are_later: Option<bool>) {
        let went_on = || self.begun.is_some_and(|b| b.at >= covered) || self.end.is_some_and(|end| end > covered || self.goodbye && end == covered);
        if !are_later.unwrap_or_else(went_on) {
            self.goodbye = is_stopped;
        }
    }
    /// The book is right. What it has told already needs no reason from here. What it has lost gets one.
    pub fn trust(&mut self, covered: Option<i64>) {
        let Some(covered) = covered else {
            self.saved = None;
            return;
        };
        if self.begun.is_some_and(|b| b.at < covered) {
            // It was saved. The program only ended before it could note that.
            self.begun = None;
        }
        let end = self.end.unwrap_or(covered).max(covered);
        while self.holes.get(1).map_or(end, |h| h.from) <= covered && !self.holes.is_empty() {
            self.holes.remove(0);
        }
        if let Some(first) = self.holes.first_mut() {
            first.from = first.from.max(covered);
        }
        if self.saved.is_some_and(|saved| saved > covered) {
            self.holes.insert(0, Hole { from: covered, gap: Kind::Lost.into() });
        }
        (self.end, self.saved) = (Some(end), Some(covered));
    }

    /// Everything before this moment gets its reason. `meanwhile`: why nobody looked since the last look, if
    /// there is such a time.
    fn close(&mut self, at: i64, meanwhile: Gap) {
        if let Some(begun) = self.begun.take() {
            self.add(begun.at, Kind::CutOff.into());
            self.end = Some(begun.until.min(at));
        }
        if let Some(end) = self.end
            && end < at
        {
            self.add(end, meanwhile);
            self.end = Some(at);
        }
    }
    /// A look begins.
    pub fn begin(&mut self, at: i64, until: i64, meanwhile: Gap) {
        self.close(at, meanwhile);
        (self.end, self.begun, self.goodbye) = (Some(at), Some(Begun { at, until }), false);
    }
    /// Somebody stops the program. From here on that is the reason why nobody looks, and not before.
    pub fn say_goodbye(&mut self, at: i64, meanwhile: Gap) {
        self.close(at, meanwhile);
        self.goodbye = true;
        // Whoever starts it again may have repaired the password meanwhile.
        self.rests.clear();
    }

    /// The program has ended, and the book knows all of the time before that.
    pub fn is_told(&mut self) {
        self.holes.clear();
        self.saved = self.end;
    }
    /// The look is in the book, and with it everything that was missing there.
    pub fn is_saved(&mut self) {
        if let Some(begun) = self.begun.take() {
            self.looks += 1;
            self.holes.clear();
            (self.end, self.saved) = (Some(begun.until), Some(begun.until));
        }
    }
    pub fn is_not_saved(&mut self, why: Gap) {
        if let Some(begun) = self.begun.take() {
            self.looks += 1;
            self.add(begun.at, why);
            self.end = Some(begun.until);
        }
    }

    fn add(&mut self, from: i64, gap: Gap) {
        let last = self.holes.last().map(|h| h.gap.trouble);
        if last == Some(gap.trouble) || last == Some(Kind::Several.into()) {
            return;
        }
        let gap = if self.holes.len() + 1 < MOST { gap } else { Kind::Several.into() };
        self.holes.push(Hole { from, gap });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::reasons::Trouble;

    fn holes(notes: &Notes) -> Vec<(i64, &'static str)> {
        notes.holes.iter().map(|h| (h.from, h.gap.trouble.kind.word())).collect()
    }
    /// Look number one: 100 to 110, saved.
    fn one() -> Notes {
        let mut notes = Notes::default();
        notes.trust(None);
        notes.begin(100, 110, Kind::Silent.into());
        notes.is_saved();
        notes
    }

    #[test]
    fn a_look_right_after_the_other_leaves_no_hole() {
        let mut notes = one();
        notes.trust(Some(110));
        notes.begin(110, 120, Kind::Late.into());
        assert_eq!((holes(&notes), notes.end), (vec![], Some(110)));
        notes.is_saved();
        notes.trust(Some(120));
        notes.begin(125, 130, Kind::Late.into());
        assert_eq!(holes(&notes), [(120, "late")]);
        notes.is_saved();
        assert_eq!((holes(&notes), notes.saved, notes.begun), (vec![], Some(130), None));
    }

    #[test]
    fn a_look_that_was_cut_off_or_not_saved_is_told_by_the_next_one() {
        let mut notes = one();
        notes.begin(110, 120, Kind::Late.into());
        // It ended here. The next start is much later.
        notes.trust(Some(110));
        notes.begin(150, 160, Kind::Silent.into());
        assert_eq!(holes(&notes), [(110, "cut_off"), (120, "silent")]);
        notes.is_not_saved(Gap::new(Trouble::with_code(Kind::Disk, 13), Default::default()));
        notes.trust(Some(110));
        notes.begin(160, 170, Kind::Late.into());
        notes.is_not_saved(Gap::new(Trouble::with_code(Kind::Disk, 13), Default::default()));
        assert_eq!((holes(&notes), notes.end), (vec![(110, "cut_off"), (120, "silent"), (150, "disk")], Some(170)));
        // A quick start in the middle of a look.
        notes.begin(170, 180, Kind::Late.into());
        notes.begin(174, 180, Kind::Silent.into());
        assert_eq!(holes(&notes)[3..], [(170, "cut_off")]);
        assert_eq!(notes.end, Some(174));
    }

    #[test]
    fn the_book_is_right() {
        // It was saved, but that could not be noted any more.
        let mut notes = one();
        notes.begin(115, 120, Kind::Late.into());
        notes.trust(Some(120));
        assert_eq!((holes(&notes), notes.begun, notes.end, notes.saved), (vec![], None, Some(120), Some(120)));
        // The book has lost the last two looks.
        notes.trust(Some(100));
        notes.begin(130, 140, Kind::Silent.into());
        assert_eq!(holes(&notes), [(100, "lost"), (120, "silent")]);
        // An empty notebook next to an old book.
        let mut notes = Notes::default();
        notes.trust(Some(500));
        notes.begin(700, 710, Kind::Silent.into());
        assert_eq!(holes(&notes), [(500, "silent")]);
        // And the first look of all has nothing before it.
        let mut notes = Notes::default();
        notes.trust(None);
        notes.begin(700, 710, Kind::Silent.into());
        assert_eq!(holes(&notes), []);
    }

    /// Whoever has seen more of the end is right about it.
    #[test]
    fn how_it_ended_is_known_by_whoever_was_there() {
        let knows = |mut notes: Notes, is_stopped: bool, are_later: bool| {
            notes.how_it_ended(110, is_stopped, Some(are_later));
            notes.goodbye
        };
        let said_goodbye = Notes { goodbye: true, ..one() };
        for is_stopped in [true, false] {
            assert_eq!([knows(one(), is_stopped, true), knows(said_goodbye.clone(), is_stopped, true)], [false, true]);
            assert_eq!([knows(one(), is_stopped, false), knows(said_goodbye.clone(), is_stopped, false)], [is_stopped; 2]);
        }
        // These never saw a book. So their moments have to tell it.
        let ended = |mut notes: Notes, covered: i64, is_stopped: bool| {
            notes.how_it_ended(covered, is_stopped, None);
            notes.goodbye
        };
        let mut stopped = one();
        stopped.say_goodbye(115, Kind::Late.into());
        // They were lost, or an old copy was put back: then only the book knows it.
        for notes in [Notes::default(), one(), stopped.clone()] {
            assert_eq!([true, false].map(|is_stopped| ended(notes.clone(), 200, is_stopped)), [true, false]);
        }
        // The book could not be written at the end, or it is an old copy. Then only they know it.
        for covered in [115, 110, 50] {
            assert!(ended(stopped.clone(), covered, false), "{covered}");
        }
        assert!(!ended(one(), 100, true));
        // A look has begun after the stop, and the program crashed in it.
        let mut crashed = stopped.clone();
        crashed.begin(200, 210, Kind::Stopped.into());
        assert!(!ended(crashed, 115, true));
    }

    #[test]
    fn many_different_troubles_stay_a_short_list() {
        let mut notes = one();
        for n in 0..10_000 {
            notes.begin(n * 10 + 110, n * 10 + 120, Kind::Late.into());
            notes.is_not_saved(Gap::new(Trouble::with_code(Kind::Disk, n), Default::default()));
        }
        assert_eq!((notes.holes.len(), notes.holes[MOST - 1].gap.trouble.kind), (MOST, Kind::Several));
    }
}
