//! What the page shows. All of it was written down by others: the door's notes, the notebook of the looks, and the book.
use crate::settings::App;
use footprint_etl::adapters::{Delivered, RowsReader};
use footprint_etl::book::{Reader, View};
use footprint_etl::card::then;
use footprint_etl::notebook::{Health, troubles_by_source};
use footprint_etl::pass::{Done, Notes, Rhythm, Round, Rounds, is_open};
use footprint_etl::shape::Things;
use footprint_etl::time::{RealTime, Time, Wall};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// So many rounds of a script are shown.
const ROUNDS: usize = 30;
/// So many things of a source are listed.
const THINGS: usize = 200;
/// However many windows ask, the files are read once in this time.
const FRESH: Duration = Duration::from_millis(500);

pub struct State<'a> {
    app: &'a App,
    time: RealTime,
    notes: Option<Notes>,
    scripts: Vec<(String, Rhythm, Rounds)>,
    /// What came without a name of ours, since this screen began.
    strangers: usize,
    last: Option<(Instant, Value)>,
}
impl<'a> State<'a> {
    pub fn new(app: &'a App) -> Self {
        let scripts = app.pass.iter().flat_map(|pass| &pass.scripts);
        Self {
            app,
            time: RealTime::default(),
            notes: app.pass.as_ref().map(|pass| Notes::of(&pass.folder)),
            scripts: scripts.map(|(name, rhythm)| (name.clone(), *rhythm, Rounds::new(*rhythm, ROUNDS))).collect(),
            strangers: 0,
            last: None,
        }
    }

    pub fn now(&mut self) -> Value {
        if let Some((_, value)) = self.last.as_ref().filter(|(at, _)| at.elapsed() < FRESH) {
            return value.clone();
        }
        for done in self.notes.iter_mut().flat_map(Notes::news) {
            match self.scripts.iter_mut().find(|(name, ..)| Some(name) == done.begun.from.as_ref()) {
                Some((.., rounds)) => rounds.add(done),
                None => self.strangers += 1,
            }
        }
        let clocks = self.time.clocks();
        let pass = self.app.pass.as_ref();
        let open = pass.is_some_and(|pass| is_open(&pass.folder));
        let middle = |name: &str| self.notes.iter().flat_map(Notes::in_the_middle).filter(|begun| open && begun.from.as_deref() == Some(name)).count();
        let health = Health::of(&beside(&self.app.book, ".notes"), &clocks);
        let value = json!({
            "now": clocks.wall,
            "pace_s": self.app.settings.pace,
            "door": pass.map(|pass| json!({"open": open, "listen": pass.listen, "database": pass.database, "strangers": self.strangers})),
            "scripts": self.scripts.iter().map(|(name, rhythm, rounds)| script(name, *rhythm, rounds, middle(name), clocks.wall)).collect::<Vec<_>>(),
            "collector": health.map_or_else(|error| json!({"unreadable": error.kind().to_string()}), |health| json!(health)),
            "sources": self.sources(),
        });
        self.last = Some((Instant::now(), value.clone()));
        value
    }

    /// Ask the book about the last moment that it knows. Nothing: there is no book, or nothing in it.
    fn ask<T>(&self, question: impl FnOnce(&View, Option<&RowsReader>, Wall) -> Option<T>) -> Option<T> {
        let reader = Reader::open(&self.app.book, self.app.settings.busy).ok()?;
        let rows = self.app.rows.as_ref().and_then(|path| RowsReader::open(path, self.app.settings.busy).ok());
        let view = reader.view(&self.time.clocks()).ok()??;
        let last = Wall(view.eras.wall_end(view.alive.known).0 - 1);
        question(&view, rows.as_ref(), last)
    }
    /// Each source, and how many came at the last look, or why nobody knows that.
    fn sources(&self) -> Value {
        let all = &self.app.settings.shape.sources;
        let at_the_door = |name: &str| self.app.arriving.iter().find(|(own, ..)| own == name).map(|(_, script, _)| script.clone());
        let about_the_database = |name: &str| self.scripts.iter().find(|(script, ..)| Delivered::shape(script).name == name).map(|(script, ..)| script.clone());
        let troubles = troubles_by_source(&beside(&self.app.book, ".notes")).unwrap_or_default();
        let came = self.ask(|view, rows, at| Some(all.iter().map(|source| then(view, rows, source, None, None, at).ok().map(|answers| json!(answers.last()))).collect::<Vec<_>>()));
        let line = |(n, source): (usize, &footprint_etl::shape::Source)| json!({
            "name": source.name,
            "script": at_the_door(&source.name),
            "database_for": about_the_database(&source.name),
            "expected": if let Things::Listed(names) = &source.things { Some(names.len()) } else { None },
            "troubles": troubles.get(&source.name).copied().unwrap_or(0),
            "came": came.as_ref().and_then(|came| came[n].clone()),
        });
        all.iter().enumerate().map(line).collect()
    }
    /// Everybody in this source, and each of his numbers.
    pub fn source(&self, n: usize) -> Option<Value> {
        let source = self.app.settings.shape.sources.get(n)?;
        let things = self.ask(|view, rows, at| {
            let mut names = view.everybody(&source.name, THINGS).ok()?;
            if let Things::Listed(listed) = &source.things {
                names = listed.iter().take(THINGS).cloned().collect();
            }
            let number = |thing: &str, value: Option<&str>| then(view, rows, source, Some(thing), value, at).ok().map(|answers| json!(answers.last()));
            let thing = |name: &String| json!({"name": name, "itself": number(name, None), "values": source.values.iter().map(|v| number(name, Some(&v.name))).collect::<Vec<_>>()});
            Some(json!({"at": at.to_string(), "things": names.iter().map(thing).collect::<Vec<_>>()}))
        });
        let values: Vec<_> = source.values.iter().map(|v| json!({"name": v.name, "what": v.what, "unit": v.unit})).collect();
        Some(json!({"name": source.name, "values": values, "last": things}))
    }
}
fn beside(path: &Path, ending: &str) -> PathBuf {
    let mut path = path.as_os_str().to_owned();
    path.push(ending);
    path.into()
}

fn script(name: &str, rhythm: Rhythm, rounds: &Rounds, middle: usize, now: i64) -> Value {
    let last = rounds.all.back();
    let silent = last.map(|round| now - round.until);
    let state = match last {
        None => "waiting",
        Some(_) if silent > Some(rhythm.oldest()) => "late",
        Some(round) if round.not_taken == round.count => "trouble",
        Some(round) if round.not_taken > 0 => "partly",
        Some(_) => "fine",
    };
    json!({
        "name": name, "every_s": rhythm.0 / 1000, "late_after_s": rhythm.oldest() / 1000, "state": state, "in_the_middle": middle,
        "silent_s": silent.map(|ms| ms.max(0) / 1000),
        "rounds": rounds.all.iter().map(round).collect::<Vec<_>>(),
    })
}
fn round(round: &Round) -> Value {
    json!({
        "from": round.from, "until": round.until, "count": round.count, "lines": round.lines, "not_taken": round.not_taken, "slowest_ms": round.slowest,
        "means": round.trouble.map(|took| took.says()),
        "passes": round.passes.iter().map(pass).collect::<Vec<_>>(),
    })
}
fn pass(done: &Done) -> Value {
    json!({"at": done.begun.at, "lines": done.begun.lines, "bytes": done.begun.bytes, "took": done.took.word(), "means": done.took.says(), "code": done.code, "ms": done.ms, "copy": done.copy})
}

#[cfg(test)]
mod tests {
    use super::*;
    use footprint_etl::pass::{Begun, Took};

    #[test]
    fn how_a_script_is_doing() {
        let rhythm = Rhythm(10_000);
        let state = |passes: &[(i64, Took)], now: i64| {
            let mut rounds = Rounds::new(rhythm, 5);
            for (at, took) in passes {
                let begun = Begun { id: at.to_string(), from: None, at: *at, lines: Some(1), bytes: 1 };
                rounds.add(Done { begun, took: *took, code: None, ms: 0, copy: true });
            }
            script("x", rhythm, &rounds, 0, now)["state"].as_str().unwrap().to_owned()
        };
        assert_eq!(state(&[], 0), "waiting");
        assert_eq!(state(&[(0, Took::Yes)], 30_000), "fine");
        assert_eq!(state(&[(0, Took::Yes)], 30_001), "late");
        assert_eq!(state(&[(0, Took::Yes), (1, Took::Busy)], 10), "partly");
        assert_eq!(state(&[(0, Took::Yes), (10_000, Took::Busy)], 10_001), "trouble");
    }
}
