//! The invented world while it goes on: its clocks, its events, its systems and its team.
use crate::plan::{Again, Edge, Event, File, Kill, Notebook, Plan, What};
use footprint_etl::adapters::RowsFile;
use footprint_etl::ask::{Answer, Failure, Field, Line, Source, Stamp};
use footprint_etl::book::{Book, Reader};
use footprint_etl::door::sqlite::{Db, How};
use footprint_etl::shape::Shape;
use footprint_etl::notebook::Health;
use footprint_etl::reasons::Kind;
use footprint_etl::tell::{Message, Tell};
use footprint_etl::time::{Clocks, Time};
use footprint_rs::{Event as Step, EventKind, Observer};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::collections::HashMap;
use std::fs::OpenOptions;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};
use std::time::Duration;

/// All that has to outlive a sudden death of this program, because in the invented world it goes on.
#[derive(Serialize, Deserialize, Clone)]
pub struct Position {
    pub t: i64,
    pub clocks: Clocks,
    next: usize,
    deaf: bool,
    held: Vec<File>,
    armed: Vec<Kill>,
    pub settings: usize,
    /// How it goes on.
    pub again: Option<Again>,
}
pub enum Stopped {
    Again(Again),
    ForEver,
}
struct State {
    position: Position,
    stopped: Option<Stopped>,
    /// The other program that holds a file.
    holders: HashMap<File, Db>,
}
pub struct Stage<'a> {
    folder: PathBuf,
    plan: &'a Plan,
    state: Mutex<State>,
}

unsafe extern "C" {
    fn getpid() -> i32;
    fn kill(pid: i32, signal: i32) -> i32;
}

impl Stage<'static> {
    /// Go on where the last life ended, or begin.
    pub fn new(folder: &Path, plan: &'static Plan) -> Self {
        let position = std::fs::read(folder.join("position.json")).ok().map(|text| serde_json::from_slice(&text).expect("the position can be read"));
        let position = position.unwrap_or_else(|| Position { t: 0, clocks: plan.start.clone(), next: 0, deaf: false, held: vec![], armed: vec![], settings: 0, again: None });
        let stage = Self { folder: folder.into(), plan, state: Mutex::new(State { position, stopped: None, holders: HashMap::new() }) };
        {
            let mut state = stage.state();
            for file in state.position.held.clone() {
                let holder = stage.hold(file);
                state.holders.insert(file, holder);
            }
        }
        stage
    }
}
impl Stage<'_> {
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }
    pub fn path(&self, file: File) -> PathBuf {
        self.folder.join(match file {
            File::Facts => "facts.db",
            File::Rows => "rows.db",
        })
    }
    pub fn stopped(&self) -> Option<Stopped> {
        self.state().stopped.take()
    }
    pub fn is_stopped(&self) -> bool {
        self.state().stopped.is_some()
    }
    pub fn again(&self) -> Option<Again> {
        self.state().position.again.take()
    }
    pub fn now(&self) -> i64 {
        self.state().position.t
    }
    pub fn settings(&self) -> usize {
        self.state().position.settings
    }

    /// The time between two lives, and what somebody did in it.
    pub fn go_on(&self, again: &Again) {
        self.ask_health();
        self.change_the_notes(again.notes);
        if again.restore {
            for end in ["-wal", "-shm"] {
                let _ = std::fs::remove_file(self.folder.join(format!("facts.db{end}")));
            }
            // A new file in this place, not new text in the old one.
            std::fs::remove_file(self.path(File::Facts)).expect("the facts can be deleted");
            std::fs::copy(self.folder.join("facts.copy"), self.path(File::Facts)).expect("the copy can be put back");
        }
        self.state().position.settings = again.settings;
        self.pass(again.pause, false);
        if let Some((name, steady)) = &again.boot {
            let clocks = &mut self.state().position.clocks;
            (clocks.boot, clocks.steady, clocks.awake) = (name.clone(), *steady, *steady);
        }
    }

    fn change_the_notes(&self, now: Notebook) {
        let (notes, old) = (self.folder.join("facts.db.notes"), self.folder.join("notes.copy"));
        if now != Notebook::There {
            // It may have died before it had any.
            let _ = std::fs::remove_file(&notes);
        }
        if now == Notebook::Old && old.exists() {
            std::fs::copy(&old, &notes).expect("the old notes can be put back");
        }
    }
    /// Another program asks whether ours still looks. It has only the notebook for that.
    pub fn ask_health(&self) {
        let health = Health::of(&self.folder.join("facts.db.notes"), &self.clocks()).expect("the notes can be read");
        self.note("health.jsonl", json!({"t": self.now(), "health": health}));
    }

    /// Time passes, and what is planned for it happens. `wakes`: the program waits here. A wish to stop ends that, and so does a
    /// notebook that is not there any more, because the real one wakes up several times in a second and looks after both. Whatever
    /// else is due by then has happened before.
    pub fn pass(&self, ms: i64, wakes: bool) {
        let mut rest = ms;
        loop {
            let event = {
                let mut state = self.state();
                let position = &mut state.position;
                let next = self.plan.events.get(position.next).filter(|e| e.t <= position.t + rest).cloned();
                let step = next.as_ref().map_or(rest, |e| (e.t - position.t).max(0));
                position.t += step;
                let c = &mut position.clocks;
                (c.wall, c.steady, c.awake) = (c.wall + step, c.steady + step, c.awake + step);
                rest -= step;
                position.next += usize::from(next.is_some());
                next
            };
            let Some(Event { what, .. }) = event else { return };
            let ends = matches!(what, What::Stop { .. } | What::End);
            if wakes && matches!(what, What::Notes { .. }) {
                rest = 0;
            }
            self.happen(what);
            if wakes && ends {
                return;
            }
        }
    }
    fn happen(&self, what: What) {
        match what {
            What::Wall { by } => self.state().position.clocks.wall += by,
            What::Nap { ms } => {
                let position = &mut self.state().position;
                position.t += ms;
                position.clocks.wall += ms;
                position.clocks.steady += ms;
            }
            What::Hold { file } => {
                let holder = self.hold(file);
                let mut state = self.state();
                state.holders.insert(file, holder);
                state.position.held.push(file);
            }
            What::Release { file } => {
                let mut state = self.state();
                state.position.held.retain(|f| *f != file);
                if let Some(holder) = state.holders.remove(&file) {
                    holder.run("ROLLBACK", &[]).expect("it can be let go");
                }
            }
            What::Away { file } => std::fs::rename(self.path(file), self.path(file).with_extension("away")).expect("it can be moved away"),
            What::Back { file } => std::fs::rename(self.path(file).with_extension("away"), self.path(file)).expect("it can be put back"),
            What::Deaf => self.state().position.deaf = true,
            What::Hears => self.state().position.deaf = false,
            What::Copy => {
                let copy = self.folder.join("facts.copy");
                let _ = std::fs::remove_file(&copy);
                let db = Db::open(&self.path(File::Facts), How::Write, Duration::ZERO).expect("the facts can be opened");
                db.run("VACUUM INTO ?", &[copy.to_str().expect("a plain path").into()]).expect("a copy can be made");
                let old = self.folder.join("notes.copy");
                let _ = std::fs::remove_file(&old);
                // Without notes there is nothing to copy.
                let _ = std::fs::copy(self.folder.join("facts.db.notes"), &old);
            }
            What::Notes { now } => self.change_the_notes(now),
            What::Forget { keep } => self.forget(keep),
            What::Stop { again } => self.state().stopped = Some(Stopped::Again(again)),
            What::End => self.state().stopped = Some(Stopped::ForEver),
            What::Kill { step, edge, skip, again } => self.state().position.armed.push(Kill { step, edge, skip, again }),
        }
    }
    fn hold(&self, file: File) -> Db {
        let db = Db::open(&self.path(file), How::Write, Duration::ZERO).expect("it can be opened");
        db.run("BEGIN IMMEDIATE", &[]).expect("it can be held");
        db
    }
    fn forget(&self, keep: i64) {
        let now = self.clocks();
        let covered = Reader::open(&self.path(File::Facts), Duration::ZERO).ok().and_then(|r| r.view(&now).unwrap().map(|v| v.alive.covered.0));
        let Some(covered) = covered else { return };
        // Old rows go whatever the settings are.
        let mut book = Book::open(&self.path(File::Facts), Shape { sources: vec![] }, Duration::ZERO).expect("the facts can be opened");
        let (limit, _) = book.forget(covered - keep).expect("old rows can go").expect("it is not empty");
        RowsFile::new(self.path(File::Rows), Duration::ZERO).forget(limit.0).expect("old rows can go");
    }

    /// A step begins or ends here. Does the plan kill us now?
    fn edge(&self, step: &str, edge: Edge) {
        let mut state = self.state();
        if matches!(state.stopped, Some(Stopped::ForEver)) {
            return;
        }
        let Some(n) = state.position.armed.iter().position(|k| k.step == step && k.edge == edge) else { return };
        if state.position.armed[n].skip > 0 {
            state.position.armed[n].skip -= 1;
            return;
        }
        state.position.again = Some(state.position.armed.remove(n).again);
        let text = serde_json::to_vec(&state.position).expect("a position is plain data");
        std::fs::write(self.folder.join("position.json"), text).expect("the position can be written");
        // SAFETY: both only take and give whole numbers. The second one does not come back.
        unsafe {
            kill(getpid(), 9);
        }
        loop {
            std::thread::park();
        }
    }

    pub fn note(&self, file: &str, what: serde_json::Value) {
        let mut file = OpenOptions::new().create(true).append(true).open(self.folder.join(file)).expect("a diary can be written");
        file.write_all(format!("{what}\n").as_bytes()).expect("a diary can be written");
    }
}

impl Time for Stage<'_> {
    fn clocks(&self) -> Clocks {
        self.state().position.clocks.clone()
    }
    fn steady(&self) -> i64 {
        self.state().position.clocks.steady
    }
    fn sleep(&self, ms: i64) {
        self.ask_health();
        self.edge("sleep", Edge::Start);
        self.pass(ms, true);
    }
}
impl Tell for Stage<'_> {
    fn tell(&self, message: &Message) -> bool {
        if self.state().position.deaf {
            return false;
        }
        self.note("heard.jsonl", json!({"t": self.now(), "message": message}));
        self.pass(self.plan.settings[self.settings()].telling as i64, false);
        self.edge("told", Edge::End);
        true
    }
}
impl Observer for Stage<'_> {
    fn observe(&self, event: &Step) {
        let edge = match event.kind {
            EventKind::StageStart => Edge::Start,
            EventKind::StageEnd => Edge::End,
            _ => return,
        };
        let name = event.runtime_stage_id.rsplit('/').next().and_then(|last| last.split(['#', '~']).next()).unwrap_or_default();
        self.edge(name, edge);
    }
}

/// One invented system.
pub struct Invented {
    pub stage: std::sync::Arc<Stage<'static>>,
    pub name: String,
}
impl Source for Invented {
    fn ask(&self, _: Duration) -> Result<Answer, Failure> {
        let stage = &self.stage;
        let now = stage.now();
        stage.note("asked.jsonl", json!([now, self.name]));
        let all = &stage.plan.answers[&self.name];
        let says = &all[all.partition_point(|(from, _)| *from <= now) - 1].1;
        stage.pass(says.took, false);
        stage.edge("asked", Edge::End);
        if let Some(word) = &says.fail {
            // Nothing of such a text may ever be seen again.
            return Err(says.failure(word).unwrap_or_else(|| panic!("password=hunter2")));
        }
        let wall = stage.clocks().wall;
        // One for each value of the settings, as a real one does it.
        let settings = &stage.plan.settings[stage.settings()];
        let values = settings.sources.iter().find(|s| s.name == self.name).map_or(0, |s| s.places());
        let lines = says.lines.iter().map(|line| Line {
            thing: line.n.as_str().into(),
            series: line.s.as_deref().map(Into::into),
            time: match &line.t {
                None => Stamp::None,
                Some(serde_json::Value::Number(off)) => Stamp::At(wall + off.as_i64().expect("a whole number")),
                Some(_) => Stamp::Unreadable,
            },
            why: line.w.as_deref().map(|w| Kind::from_word(w).expect("a word of the list")),
            values: line.v[..values].iter().map(|v| v.as_i64().map_or(if v.is_null() { Field::NotThere } else { Field::NoNumber }, Field::Number)).collect(),
        });
        Ok(Answer { lines: lines.collect() })
    }
}
