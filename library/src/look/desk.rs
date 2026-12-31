//! What the steps of a look share. The large things stay here. The record of the look gets only
//! words and counts, so it stays small.
use super::expected::Names;
use super::{Ports, Settings};
use crate::ask::{Answer, Failure, Recorder, Rest};
use crate::book::{Book, News, Useless};
use crate::door::sqlite::{self, Refused};
use crate::door::system::{FileId, file_at};
use crate::facts::Reading;
use crate::notebook::{NotebookFile, Notes};
use crate::reasons::{Fact, Facts, Gap, Kind, Step, Trouble};
use crate::tell::Open;
use crate::time::Line;
use footprint_rs::{Result, Scope};
use std::io::ErrorKind;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard};

pub struct Desk {
    pub settings: Settings,
    pub ports: Ports,
    pub recorder: Arc<Recorder>,
    shelf: Mutex<Shelf>,
    pocket: Mutex<Pocket>,
    now: Mutex<Now>,
    slots: Vec<Mutex<Slot>>,
}
/// A step that crashed must not take the desk with it.
fn lock<T>(what: &Mutex<T>) -> MutexGuard<'_, T> {
    what.lock().unwrap_or_else(|e| e.into_inner())
}
impl Desk {
    pub(super) fn new(settings: Settings, ports: Ports, shelf: Shelf, pocket: Pocket) -> Self {
        let slots = settings.asking.iter().map(|_| Mutex::default()).collect();
        Self { settings, ports, recorder: Arc::default(), shelf: Mutex::new(shelf), pocket: Mutex::new(pocket), now: Mutex::default(), slots }
    }
    pub(super) fn shelf(&self) -> MutexGuard<'_, Shelf> {
        lock(&self.shelf)
    }
    pub(super) fn pocket(&self) -> MutexGuard<'_, Pocket> {
        lock(&self.pocket)
    }
    pub(super) fn now(&self) -> MutexGuard<'_, Now> {
        lock(&self.now)
    }
    pub(super) fn slot(&self, source: usize) -> MutexGuard<'_, Slot> {
        lock(&self.slots[source])
    }
    /// Nothing of the look before is left, except who is expected: the book may not be there to say it.
    pub(super) fn clear(&self, moment: At) {
        let mut now = self.now();
        *now = Now { moment: Some(moment), expected: std::mem::take(&mut now.expected), ..Now::default() };
        for slot in &self.slots {
            *lock(slot) = Slot::default();
        }
    }
}
/// The desk, for a step.
pub(super) fn desk(s: &mut Scope<'_>) -> Result<Arc<Desk>> {
    s.resource::<Arc<Desk>>().cloned()
}

/// When a look is, and what is known before it begins.
#[derive(Clone, Debug)]
pub(super) struct At {
    pub at: i64,
    pub until: i64,
    /// What the clock on the wall shows, in seconds.
    pub wall: i64,
    /// The end of the look on the steady clock, in thousandths of a second. No try begins after it.
    pub end: i64,
    pub line: Line,
    /// Why nobody looked since the last look, if there is such a time.
    pub meanwhile: Gap,
    /// The last moment with a sign of life, on our own line and on the wall. Nothing when somebody
    /// stopped the program, and when there never was one.
    pub last_sign: Option<(i64, i64)>,
    /// By so many seconds the clock was set since the last look.
    pub set: i64,
    /// The book cannot even be opened.
    pub refused: Option<Gap>,
}
/// The look that is going on.
#[derive(Default)]
pub(super) struct Now {
    pub moment: Option<At>,
    /// Who has to come from each source, in the order of their names.
    pub expected: Names,
    /// Empty as long as nobody was asked.
    pub readings: Vec<Reading>,
    pub news: Option<News>,
    /// Why this look is not in the book.
    pub refused: Option<Gap>,
    pub saved: bool,
    /// Troubles that are over.
    pub over: Vec<Open>,
}
impl Now {
    pub fn moment(&self) -> Result<&At> {
        self.moment.as_ref().ok_or_else(|| footprint_rs::Error("a look without a moment".into()))
    }
}
/// What came from one source.
#[derive(Default)]
pub(super) struct Slot {
    pub answer: Option<std::result::Result<Answer, Failure>>,
    /// A transform has given other names.
    pub new_names: bool,
    /// When it came, on the clock on the wall, in thousandths of a second.
    pub came: i64,
    pub reading: Option<Reading>,
}

/// The book of facts at its place.
pub(super) struct Shelf {
    path: PathBuf,
    settings: Settings,
    open: Option<(Book, FileId)>,
    /// The notebook knows this book. Until then it is a new one.
    is_known: bool,
}
impl Shelf {
    pub fn new(path: PathBuf, settings: Settings) -> Self {
        Self { path, settings, open: None, is_known: false }
    }
    /// One book, one program.
    pub fn another_has_it(&self) -> String {
        format!("another program is writing into {}", self.path.display())
    }
    /// Is the file at this place still the one that we opened? Somebody can delete it or put another one
    /// there, and then all that we write would go where nobody can see it. `true`: this is another one.
    pub fn look_again(&mut self) -> std::result::Result<(&mut Book, bool), Useless> {
        let now = file_at(&self.path);
        if self.open.as_ref().is_some_and(|(_, opened)| Some(*opened) != now) {
            self.open = None;
        }
        if self.open.is_none() {
            let book = Book::open(&self.path, self.settings.shape.clone(), self.settings.busy)?;
            (self.open, self.is_known) = (Some((book, now.ok_or(Refused(14))?)), false);
        }
        let book = &mut self.open.as_mut().expect("it is open now").0;
        book.get_ready()?;
        Ok((book, !self.is_known))
    }
    /// The notebook has taken over all that this book knows better.
    pub fn is_known(&mut self) {
        self.is_known = true;
    }
    /// For the rest of the look it stays the same book, or none.
    pub fn ask<T>(&mut self, what: impl FnOnce(&mut Book) -> sqlite::Result<T>) -> std::result::Result<T, Gap> {
        match &mut self.open {
            Some((book, opened)) if file_at(&self.path) == Some(*opened) => what(book).map_err(refusal),
            _ => Err(refusal(Refused(14))),
        }
    }
}
/// Is the place in trouble? Then it may go well again by itself. Anything else is a mistake of ours.
pub(super) fn refusal(refused: Refused) -> Gap {
    if refused.is_the_place() {
        Gap::new(Trouble::with_code(Kind::Disk, refused.0), Facts::default())
    } else {
        Gap::new(Trouble::in_step(Step::Save), Facts::default().with(Fact::DatabaseSaid, refused.0.into()))
    }
}
impl From<Useless> for Gap {
    fn from(useless: Useless) -> Self {
        match useless {
            Useless::Refused(refused) => refusal(refused),
            _ => Gap::new(Trouble::in_step(Step::Save), Facts::default()),
        }
    }
}

/// The little notebook, in the memory and in its file.
pub(super) struct Pocket {
    pub notes: Notes,
    file: NotebookFile,
    /// Its file did not take the last text.
    pub refused: bool,
    /// Another program has it now, and looks after the book.
    is_taken: bool,
    /// At the last look, telling or noting broke at this step.
    pub broke: Option<Step>,
}
impl Pocket {
    pub fn new(notes: Notes, file: NotebookFile) -> Self {
        Self { notes, file, refused: false, is_taken: false, broke: None }
    }
    /// From now on its file can only be read, or written again.
    #[cfg(test)]
    pub fn hold(&mut self, path: &std::path::Path, held: bool) {
        self.file = NotebookFile::held(path, held);
    }
    pub fn write(&mut self) {
        let text = self.notes.text(NotebookFile::MOST);
        let done = self.file.write(&text);
        self.refused = done.is_err();
        self.is_taken = done.is_err_and(|error| error.kind() == ErrorKind::WouldBlock);
    }
    /// Somebody may have deleted its file, or put another one there. Then ours goes there again, unless another program was faster.
    pub fn is_taken(&mut self) -> bool {
        if !self.file.is_there() {
            self.write();
        }
        self.is_taken
    }
    /// How long this source is left alone, or not at all. The disk hears of it at once, because the program
    /// may end before the look does.
    pub fn leave_alone(&mut self, source: &str, rest: Option<Rest>) {
        let before = match rest {
            Some(rest) => self.notes.rests.insert(source.into(), rest),
            None => self.notes.rests.remove(source),
        };
        if before != rest {
            self.write();
        }
    }
}
