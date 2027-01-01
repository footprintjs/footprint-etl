//! What the page shows. All of it was written down by others: the door's notes, the notebook of the looks, and the book.
use crate::settings::App;
use footprint_etl::adapters::{Delivered, RowsReader};
use footprint_etl::book::{Reader, View};
use footprint_etl::card::then;
use footprint_etl::notebook::{Health, troubles_by_source};
use footprint_etl::pass::{Done, Is, Notes, Opened, Rhythm, Round, Rounds};
use footprint_etl::shape::Things;
use footprint_etl::time::{RealTime, Time, Wall};
use serde_json::{Value, json};
use std::collections::BTreeMap;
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
        let door = pass.map(|pass| Opened::of(&pass.folder));
        let is = door.as_ref().map_or(Is::Closed, |door| door.is);
        // When the door is closed, nobody waits there any more. And while we cannot write, nobody knows how long ago it ended.
        let is_lost = is != Is::Open || pass.is_some_and(|pass| self.scripts.iter().any(|(name, rhythm, _)| self.waits_long(name, *rhythm, clocks.wall) && pass.at_the_door(name, *rhythm).cannot_keep().is_some()));
        let waits = |name: &str| self.notes.iter().flat_map(Notes::in_the_middle).filter(|begun| !is_lost && begun.from.as_deref() == Some(name)).map(|begun| begun.at).collect::<Vec<_>>();
        let health = Health::of(&beside(&self.app.book, ".notes"), &clocks);
        let troubles = troubles_by_source(&beside(&self.app.book, ".notes")).unwrap_or_default();
        let (sources, looked) = self.sources(&troubles);
        let value = json!({
            "now": clocks.wall,
            "pace_s": self.app.settings.pace,
            "door": pass.map(|pass| json!({"open": is == Is::Open, "hidden": matches!(is, Is::Hidden(_)), "listen": pass.listen, "database": pass.database, "strangers": self.strangers})),
            "scripts": self.scripts.iter().map(|(name, rhythm, rounds)| script(name, *rhythm, rounds, &waits(name), door.as_ref(), looked, clocks.wall)).collect::<Vec<_>>(),
            "collector": health.map_or_else(|error| json!({"unreadable": error.kind().to_string()}), |health| json!(health)),
            "troubles": troubles.values().sum::<usize>(),
            "sources": sources,
        });
        self.last = Some((Instant::now(), value.clone()));
        value
    }

    fn waits_long(&self, name: &str, rhythm: Rhythm, now: i64) -> bool {
        self.notes.iter().flat_map(Notes::in_the_middle).any(|begun| begun.from.as_deref() == Some(name) && now - begun.at > rhythm.together())
    }
    /// Ask the book about the last moment that it knows. Nothing: there is no book, or nothing in it.
    fn ask<T>(&self, question: impl FnOnce(&View, Option<&RowsReader>, Wall) -> Option<T>) -> Option<T> {
        let reader = Reader::open(&self.app.book, self.app.settings.busy).ok()?;
        let rows = self.app.rows.as_ref().and_then(|path| RowsReader::open(path, self.app.settings.busy).ok());
        let view = reader.view(&self.time.clocks()).ok()??;
        let last = Wall(view.eras.wall_end(view.alive.known).0 - 1);
        question(&view, rows.as_ref(), last)
    }
    /// Each source, and how many came at the last look, or why nobody knows that. And when that look was.
    fn sources(&self, troubles: &BTreeMap<String, usize>) -> (Value, Option<i64>) {
        let all = &self.app.settings.shape.sources;
        let at_the_door = |name: &str| self.app.arriving.iter().find(|known| known.source == name).map(|known| known.script.clone());
        let about_the_database = |name: &str| self.scripts.iter().find(|(script, ..)| Delivered::shape(script).name == name).map(|(script, ..)| script.clone());
        let (came, looked) = self.ask(|view, rows, at| {
            let of = |source: &footprint_etl::shape::Source, thing: Option<&str>, value: Option<&str>| then(view, rows, source, thing, value, at).ok().map(|answers| json!(answers.last()));
            let about = |source: &footprint_etl::shape::Source| {
                // How it goes with the database is about one script, and the reason stands there.
                let script = about_the_database(&source.name);
                let not_taken = script.as_deref().and_then(|script| of(source, Some(script), Some("not_taken")));
                let came = of(source, None, None).filter(|came| script.is_none() || !came["why"].is_null());
                (came.or_else(|| of(source, script.as_deref(), None)), not_taken)
            };
            Some((all.iter().map(about).collect::<Vec<_>>(), at.0))
        }).unzip();
        let line = |(n, source): (usize, &footprint_etl::shape::Source)| json!({
            "name": source.name,
            "script": at_the_door(&source.name),
            "database_for": about_the_database(&source.name),
            "expected": if let Things::Listed(names) = &source.things { Some(names.len()) } else { None },
            "troubles": troubles.get(&source.name).copied().unwrap_or(0),
            "came": came.as_ref().and_then(|came| came[n].0.clone()),
            "not_taken": came.as_ref().and_then(|came| came[n].1.as_ref()).map(|found| found["value"].clone()),
        });
        (all.iter().enumerate().map(line).collect(), looked)
    }
    /// Everybody in this source, and each of his numbers.
    pub fn source(&self, n: usize) -> Option<Value> {
        let source = self.app.settings.shape.sources.get(n)?;
        let things = self.ask(|view, rows, at| {
            let mut names = view.everybody(&source.name, THINGS + 1).ok()?;
            if let Things::Listed(listed) = &source.things {
                names = listed.iter().take(THINGS + 1).cloned().collect();
            }
            let is_all = names.len() <= THINGS;
            names.truncate(THINGS);
            let number = |thing: &str, value: Option<&str>| then(view, rows, source, Some(thing), value, at).ok().map(|answers| json!(answers.last()));
            let thing = |name: &String| json!({"name": name, "itself": number(name, None), "values": source.values.iter().map(|v| number(name, Some(&v.name))).collect::<Vec<_>>()});
            Some(json!({"at": at.to_string(), "is_all": is_all, "things": names.iter().map(thing).collect::<Vec<_>>()}))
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

/// It did not come for too long, or the database let it wait for too long. That is over, and our last look was before that. So what our
/// facts say about it is no news any more.
fn is_back(rhythm: Rhythm, rounds: &Rounds, looked: Option<i64>) -> bool {
    // A look says only in which second it was.
    let is_new = |round: &Round| looked.is_some_and(|at| round.until > at - 1000);
    let after_a_pause = rounds.all.iter().zip(rounds.all.iter().skip(1)).any(|(before, round)| is_new(round) && round.from - before.until > rhythm.oldest());
    after_a_pause || rounds.all.iter().any(|round| is_new(round) && round.slowest > rhythm.together())
}
/// `waits`: when those came that still wait for an answer. `looked`: when our last look was.
fn script(name: &str, rhythm: Rhythm, rounds: &Rounds, waits: &[i64], door: Option<&Opened>, looked: Option<i64>, now: i64) -> Value {
    let last = rounds.all.back();
    // Whoever waits for the database has come.
    let came = last.map(|round| round.until).into_iter().chain(waits.iter().copied()).max();
    let silent = came.map(|at| now - at);
    let oldest = waits.iter().min().map(|at| now - at);
    // Without the time in which the door was closed. Somebody who never came has his time since the door knows his name.
    let counts = |since: i64| now - since - door.map_or(0, |door| door.was_closed(since, now));
    let is_late = |since: Option<i64>| since.map(counts) > Some(rhythm.oldest());
    let state = match last {
        _ if door.is_some_and(|door| matches!(door.is, Is::Hidden(_))) => "hidden",
        _ if door.is_none_or(|door| door.is == Is::Closed) => "closed",
        _ if oldest > Some(rhythm.together()) => "hangs",
        None if came.is_none() && is_late(door.and_then(|door| door.expected(name))) => "never",
        None => "waiting",
        Some(_) if is_late(came) => "late",
        // The door was closed for a part of it, so it needs its time until it comes again.
        Some(_) if silent > Some(rhythm.oldest()) => "reopened",
        Some(round) if round.not_taken == round.count => "trouble",
        Some(round) if round.not_taken > 0 => "partly",
        Some(_) => "fine",
    };
    json!({
        "name": name, "every_s": rhythm.0 / 1000, "late_after_s": rhythm.oldest() / 1000, "state": state, "is_back": state == "fine" && is_back(rhythm, rounds, looked),
        "waits": waits.len(), "waits_s": oldest.map(|ms| ms.max(0) / 1000),
        "silent_s": silent.map(|ms| ms.max(0) / 1000),
        "rounds": rounds.all.iter().map(round).collect::<Vec<_>>(),
    })
}
fn round(round: &Round) -> Value {
    json!({
        "from": round.from, "until": round.until, "count": round.count, "lines": round.lines, "not_taken": round.not_taken, "slowest_ms": round.slowest,
        "means": round.trouble.map(|took| took.says()), "ours": round.trouble.is_some_and(|took| took.is_our_doing()),
        "passes": round.passes.iter().map(pass).collect::<Vec<_>>(),
    })
}
fn pass(done: &Done) -> Value {
    json!({"at": done.begun.at, "lines": done.begun.lines, "bytes": done.begun.bytes, "took": done.took.word(), "means": done.took.says(), "code": done.code, "ms": done.ms, "copy": done.copy})
}

#[cfg(test)]
mod tests {
    use super::*;
    use footprint_etl::pass::{Begun, Journal, Took};

    const RHYTHM: Rhythm = Rhythm(10_000);
    /// What is known about a door that was open in these times. The last one is now.
    fn door(name: &str, times: &[(i64, i64)], is_open: bool) -> Opened {
        let folder = std::env::temp_dir().join(format!("footprint-etl-state-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        let mut journal = None;
        for (from, until) in times {
            drop(journal.take());
            let one = Journal::open(&folder, 1000, &[("x".into(), RHYTHM)]).unwrap();
            one.begin(*from);
            (*from..*until).step_by(4000).chain([*until]).for_each(|now| one.tend(now, now == *until));
            journal = Some(one);
        }
        let journal = journal.filter(|_| is_open);
        let door = Opened::of(&folder);
        drop(journal);
        std::fs::remove_dir_all(&folder).unwrap();
        door
    }
    fn state(passes: &[(i64, Took)], waits: &[i64], door: &Opened, now: i64) -> String {
        let mut rounds = Rounds::new(RHYTHM, 5);
        for (at, took) in passes {
            let begun = Begun { id: at.to_string(), from: None, at: *at, lines: Some(1), bytes: 1 };
            rounds.add(Done { begun, took: *took, code: None, ms: 0, copy: true });
        }
        script("x", RHYTHM, &rounds, waits, Some(door), None, now)["state"].as_str().unwrap().to_owned()
    }

    #[test]
    fn how_a_script_is_doing() {
        let open = door("open", &[(0, 60_000)], true);
        let of = |passes: &[(i64, Took)], now: i64| state(passes, &[], &open, now);
        assert_eq!([30_000, 30_001].map(|now| of(&[], now)), ["waiting", "never"]);
        assert_eq!([30_000, 30_001].map(|now| of(&[(0, Took::Yes)], now)), ["fine", "late"]);
        assert_eq!(of(&[(0, Took::Yes), (1, Took::Busy)], 10), "partly");
        assert_eq!(of(&[(0, Took::Yes), (10_000, Took::Busy)], 10_001), "trouble");
        // It came, and the database does not answer. That is not its fault.
        let waits = |waits: &[i64], now: i64| state(&[(0, Took::Yes)], waits, &open, now);
        assert_eq!([10_000, 10_001].map(|now| waits(&[5000, 9000], now)), ["fine", "hangs"]);
        assert_eq!([waits(&[40_000], 41_000), state(&[], &[40_000], &open, 41_000)], ["fine", "waiting"]);
    }

    #[test]
    fn a_round_says_how_much_of_it_was_not_taken_and_why() {
        let (open, mut rounds) = (door("round", &[(0, 10)], true), Rounds::new(RHYTHM, 5));
        for (at, took, ms) in [(0, Took::Yes, 5), (1, Took::Busy, 70)] {
            let begun = Begun { id: at.to_string(), from: None, at, lines: Some(3), bytes: 1 };
            rounds.add(Done { begun, took, code: None, ms, copy: true });
        }
        let all = script("x", RHYTHM, &rounds, &[], Some(&open), None, 10);
        let round = &all["rounds"][0];
        assert_eq!(["count", "lines", "not_taken", "slowest_ms"].map(|name| round[name].as_i64()), [Some(2), Some(3), Some(1), Some(70)]);
        assert_eq!((&round["means"], &round["ours"]), (&json!(Took::Busy.says()), &json!(false)));
    }

    /// And neither when the door was closed. But that excuses only for as long as it was.
    #[test]
    fn a_closed_door_is_no_fault_of_a_script() {
        let of = |door: &Opened, now: i64| state(&[(0, Took::Yes)], &[], door, now);
        let closed = door("closed", &[(0, 10_000)], false);
        assert_eq!([of(&closed, 20_000), state(&[], &[], &closed, 90_000)], ["closed", "closed"]);
        let again = door("again", &[(0, 10_000), (100_000, 130_000)], true);
        assert_eq!([120_000, 120_001].map(|now| of(&again, now)), ["reopened", "late"]);
        let for_a_moment = door("moment", &[(0, 31_000), (31_500, 32_000)], true);
        assert_eq!(of(&for_a_moment, 32_000), "late", "it was late before that");
    }

    /// It comes again, and our next look is still to come. Then what we wrote down before is no trouble any more.
    #[test]
    fn what_our_last_look_said_can_be_over() {
        let (rhythm, open) = (RHYTHM, door("back", &[(0, 62_000)], true));
        let is_back = |passes: &[(i64, i64, Took)], looked: i64| {
            let mut rounds = Rounds::new(rhythm, 5);
            for (at, ms, took) in passes {
                let begun = Begun { id: at.to_string(), from: None, at: *at, lines: Some(1), bytes: 1 };
                rounds.add(Done { begun, took: *took, code: None, ms: *ms, copy: true });
            }
            script("x", rhythm, &rounds, &[], Some(&open), Some(looked), 62_000)["is_back"] == true
        };
        let paused = [(0, 5, Took::Yes), (60_000, 5, Took::Yes)];
        assert_eq!([55_000, 61_004, 61_005].map(|looked| is_back(&paused, looked)), [true, true, false]);
        // It hung, and then everything went quickly again.
        let hung = [(20_000, 5, Took::Yes), (30_000, 20_000, Took::Yes), (40_000, 10_000, Took::Yes), (60_000, 5, Took::Yes)];
        assert_eq!([45_000, 52_000].map(|looked| is_back(&hung, looked)), [true, false]);
        // It comes as always, or it is refused.
        assert!(!is_back(&[(40_000, 5, Took::Yes), (50_000, 5, Took::Yes), (60_000, 5, Took::Yes)], 45_000));
        assert!(!is_back(&[(0, 5, Took::Yes), (60_000, 5, Took::Busy)], 55_000));
    }
}
