//! The timer around the flowchart. It decides only when the next look is. That needs no record: the
//! moment of each look stands in the book.
use super::after::from_the_book;
use super::begin::what_was_before;
use super::desk::{At, Desk, Pocket, Shelf};
use super::{Ports, Settings, chart, goodbye, look};
use crate::book::Useless;
use crate::notebook::{NotebookFile, Notes};
use crate::facts::State;
use crate::reasons::{Detail, Fact, Facts, Gap, Kind, Step, Trouble};
use crate::shape::Things;
use crate::time::{Clocks, Line};
use footprint_rs::{Flow, Options, Retention};
use std::io::ErrorKind;
use std::path::Path;
use std::sync::Arc;

pub struct Collector {
    pub(super) desk: Arc<Desk>,
    chart: Flow,
    line: Line,
    /// The line at the last sign of life: at the beginning of the last look, or what was noted before we started.
    before: Option<Line>,
    /// How long the last look took, in thousandths of a second. Nothing: there was none since we started.
    took: Option<i64>,
    /// We gave no sign of life since we started.
    is_first: bool,
    /// By so many seconds the clock was set since the last look.
    set: i64,
}
/// What came of a look.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Outcome {
    pub at: i64,
    /// Nothing: it is in the book.
    pub refused: Option<Gap>,
    /// A step of ours that broke at this look, the first one.
    pub broke: Option<Step>,
    /// So many messages still wait to go out.
    pub waiting: usize,
}

/// How a look runs, and who listens to it.
pub(super) fn options(desk: &Arc<Desk>) -> Options {
    let mut options = Options { max_concurrency: desk.settings.at_once, ..Options::default() }.with_resource(desk.clone());
    options.observers.push(desk.recorder.clone());
    options.observers.extend(desk.ports.observers.iter().cloned());
    if desk.ports.observers.is_empty() {
        // Our own recorder needs only the calls. Nobody else wants to hear of each value that a step reads or writes.
        (options.capture.reads, options.capture.writes) = (Retention::Off, Retention::Off);
    }
    options
}

impl Collector {
    /// `book` must be there already. The little notebook is a file next to it.
    pub fn open(settings: Settings, ports: Ports, book: &Path) -> Result<Self, String> {
        settings.check_with(&ports.transforms)?;
        if ports.sources.len() != settings.asking.len() {
            return Err("it needs one way to ask for each source".into());
        }
        if ports.rows.is_none() && settings.shape.sources.iter().any(|s| matches!(s.things, Things::ComeAndGo(_))) {
            return Err("where things come and go, it needs a place for their rows".into());
        }
        let shelf = Shelf::new(book.into(), settings.clone());
        if !book.is_file() {
            return Err(format!("there is no book at {}. A new one has to be begun first", book.display()));
        }
        let mut name = book.as_os_str().to_owned();
        name.push(".notes");
        let (file, text) = NotebookFile::open(Path::new(&name), settings.busy).map_err(|error| match error.kind() {
            ErrorKind::WouldBlock => shelf.another_has_it(),
            _ => format!("the notes next to {} cannot be opened: {error}", book.display()),
        })?;
        // Notes that nobody can read are like none. The book knows all that is important.
        let notes: Notes = text.and_then(|text| serde_json::from_slice(&text).ok()).unwrap_or_default();
        let line = notes.line.clone();
        let now = ports.time.clocks();
        let desk = Arc::new(Desk::new(settings, ports, shelf, Pocket::new(notes, file)));
        let mut collector = Self { chart: look(&desk), desk, line: line.clone().unwrap_or(Line::new(now)), before: line, took: None, is_first: true, set: 0 };
        // A place in trouble can get well again while we look. A wrong book cannot.
        match collector.take_the_book() {
            Ok(()) => Ok(collector),
            Err(Useless::Refused(refused)) if refused.is_the_place() => Ok(collector),
            Err(useless) => Err(format!("the book at {} cannot be used: {useless}", book.display())),
        }
    }

    /// The flowcharts of a look as data, for a screen that wants to draw them.
    pub fn plan(&self) -> serde_json::Value {
        chart::plan(&self.desk)
    }

    /// Is the book there, and is it the same as before? What it says is right.
    fn take_the_book(&mut self) -> Result<(), Useless> {
        let mut shelf = self.desk.shelf();
        let (book, is_new) = shelf.look_again()?;
        let covered = book.covered()?;
        let mut pocket = self.desk.pocket();
        let notes = &mut pocket.notes;
        if is_new {
            let is_ours = notes.book == book.born();
            // Whatever can fail comes before the notes are changed.
            let (now, is_stopped) = (self.desk.ports.time.clocks(), book.is_stopped()?);
            let still = if !is_ours || covered.is_some_and(|covered| notes.have_missed_something(covered)) { book.still()? } else { vec![] };
            let (ours, theirs) = (notes.line.clone(), book.line()?);
            // Whoever has the later sign of life knows more about the clocks, and about how the program ended.
            let are_later = is_ours.then(|| ours.as_ref().zip(theirs.as_ref()).is_some_and(|(ours, theirs)| ours.is_as_new_as(theirs)));
            let line = match (ours, theirs) {
                (Some(ours), Some(_)) if are_later == Some(true) => ours,
                (_, Some(theirs)) => theirs,
                (Some(ours), None) => ours,
                (None, None) => Line::new(now.clone()),
            };
            if notes.line.as_ref() != Some(&line) || !is_ours {
                self.before = Some(line.clone()).filter(|_| covered.is_some() || self.before.is_some());
                self.line = line.clone();
            }
            notes.go_with(book.born(), &line, &now);
            if let Some(covered) = covered {
                if notes.have_missed_something(covered) {
                    notes.believe(from_the_book(still, notes.looks), covered, is_ours);
                }
                notes.how_it_ended(covered, is_stopped, are_later);
            }
        }
        notes.trust(covered);
        drop(pocket);
        shelf.is_known();
        Ok(())
    }

    /// Our own line, up to now. In thousandths of a second.
    fn go_on(&mut self) -> i64 {
        let (now, set) = self.line.go_on(self.desk.ports.time.clocks());
        self.set += set.map_or(0, |s| s.0);
        now
    }
    fn free(&self) -> i64 {
        self.desk.pocket().notes.free().unwrap_or(i64::MIN / 2000)
    }

    /// Wait for the next look. Nothing: somebody wants us to end, or another program does it now.
    pub(super) fn wait(&mut self) -> Option<At> {
        loop {
            if (self.desk.ports.stop)() || self.desk.pocket().is_taken() {
                return None;
            }
            let (now, free) = (self.go_on(), self.free());
            if now < free * 1000 {
                if self.is_first {
                    self.say_hello(now);
                }
                self.desk.ports.time.sleep(free * 1000 - now);
                continue;
            }
            let refused = self.take_the_book().err().map(Gap::from);
            // The book may know more than the notes.
            let (now, free) = (self.go_on(), self.free());
            if now >= free * 1000 {
                return Some(self.moment(now, refused));
            }
        }
    }

    fn moment(&self, now: i64, refused: Option<Gap>) -> At {
        let (pace, line) = (self.desk.settings.pace, self.line.clone());
        let at = now.div_euclid(1000);
        // A look lasts until the clock on the wall shows a full pace.
        let until = at + pace - (at - line.shift).rem_euclid(pace);
        let pocket = self.desk.pocket();
        let notes = &pocket.notes;
        let since = |line: &Line, clocks: &Clocks| {
            let restarted = Facts::default().with(Fact::ComputerRestarted, i64::from(!line.is_same_start(clocks)));
            line.slept(clocks).map_or(restarted.clone(), |slept| restarted.with(Fact::SleptS, slept))
        };
        let facts = self.before.as_ref().map(|before| since(before, &line.clocks)).unwrap_or_default();
        let facts = if let Some(took) = self.took { facts.with(Fact::TookMs, took) } else { facts };
        let why = match (self.is_first, notes.goodbye) {
            (false, _) => Kind::Late,
            (true, true) => Kind::Stopped,
            (true, false) => Kind::Silent,
        };
        let last_sign = notes.begun.map(|b| b.at).or(notes.end).filter(|_| !(self.is_first && notes.goodbye));
        let last_sign = last_sign.map(|from| (from, from - self.before.as_ref().map_or(line.shift, |b| b.shift)));
        let end = line.clocks.steady + until * 1000 - now;
        At { at, until, wall: at - line.shift, end, line, meanwhile: Gap::new(why, facts), last_sign, set: self.set, refused }
    }

    /// One look. The flowchart catches what breaks in it. This is for the case that the flowchart itself breaks.
    pub(super) fn look(&mut self, moment: At) -> Outcome {
        let time = self.desk.ports.time.clone();
        let begun = time.steady();
        (self.before, self.set, self.is_first) = (Some(moment.line.clone()), 0, false);
        let at = moment.at;
        self.desk.clear(moment);
        let run = self.chart.run_with(options(&self.desk));
        self.took = Some(time.steady() - begun);
        let mut now = self.desk.now();
        let mut outcome = Outcome { at, refused: now.refused.take(), broke: None, waiting: 0 };
        let of_a_step = |gap: &Gap| if let Some(Detail::Step(step)) = gap.trouble.detail { Some(step) } else { None };
        outcome.broke = now.readings.iter().find_map(|r| if let State::Gap(gap) = &r.state { of_a_step(gap) } else { None });
        drop(now);
        let mut pocket = self.desk.pocket();
        if run.is_err() {
            let gap = outcome.refused.take().unwrap_or(Trouble::in_step(Step::Somewhere).into());
            pocket.notes.is_not_saved(gap.clone());
            pocket.write();
            outcome.refused = Some(gap);
        }
        outcome.broke = outcome.broke.or(outcome.refused.as_ref().and_then(of_a_step)).or(pocket.broke);
        outcome.waiting = pocket.notes.out.len();
        drop(pocket);
        if let (Ok(run), Some(record)) = (run, &self.desk.ports.record) {
            record(&run, &outcome);
        }
        outcome
    }

    /// Look again and again, until somebody wants us to end. An error: another program looks after this book now.
    pub fn run(&mut self, mut each: impl FnMut(&Outcome)) -> Result<(), String> {
        while let Some(moment) = self.wait() {
            let outcome = self.look(moment);
            each(&outcome);
        }
        if self.desk.pocket().is_taken() {
            // No goodbye: somebody still looks.
            return Err(self.desk.shelf().another_has_it());
        }
        self.say_goodbye();
        Ok(())
    }
    /// We begin in the time that is told already, so there is nothing to look at yet, and that can last for hours. But from here on
    /// nobody may think that we are still stopped. If we end before our first look, the next start knows that we were here.
    fn say_hello(&mut self, now: i64) {
        let moment = self.moment(now, None);
        let mut pocket = self.desk.pocket();
        what_was_before(&self.desk.settings, &moment, &mut pocket.notes);
        pocket.notes.goodbye = false;
        pocket.write();
        drop(pocket);
        (self.before, self.set, self.is_first) = (Some(moment.line), 0, false);
    }
    /// So the next start knows that this was no accident, and since when. The notebook hears it first, and then the book: one of the
    /// two can get lost, or cannot be written.
    fn say_goodbye(&mut self) {
        let is_there = self.take_the_book().is_ok();
        // Not in the middle of what is told already.
        let now = self.go_on().max(self.free() * 1000);
        let moment = self.moment(now, None);
        let mut pocket = self.desk.pocket();
        what_was_before(&self.desk.settings, &moment, &mut pocket.notes);
        pocket.notes.say_goodbye(moment.at, moment.meanwhile.clone());
        pocket.write();
        drop(pocket);
        if is_there {
            self.desk.clear(moment);
            // Whatever breaks in it: the notebook knows it already.
            let _ = goodbye().run_with(options(&self.desk));
        }
    }
}
