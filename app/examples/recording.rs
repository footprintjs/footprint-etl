//! Runs an app for some seconds and writes down all that a live screen would get: each step while it happens,
//! and the whole record of each look. Only for trying out a screen.
//!
//! `recording SETTINGS SECONDS FOLDER`
// It needs only a part of them.
#[allow(dead_code)]
#[path = "../src/settings.rs"]
mod settings;
use footprint_etl::look::Collector;
use footprint_rs::{Event, EventKind};
use serde_json::json;
use std::fs::File;
use std::io::Write;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};

fn main() -> Result<(), String> {
    let words: Vec<String> = std::env::args().skip(1).collect();
    let [path, seconds, folder] = words.as_slice() else { return Err("recording SETTINGS SECONDS FOLDER".into()) };
    let seconds = Duration::from_secs(seconds.parse().map_err(|_| "no whole number of seconds")?);
    let file = |name: &str| File::create(Path::new(folder).join(name)).map(Mutex::new).map_err(|e| e.to_string());
    let (steps, looks) = (file("steps.jsonl")?, file("looks.jsonl")?);
    let app = settings::read(Path::new(path))?;
    let mut ports = app.ports();
    ports.observers.push(Arc::new(move |event: &Event| {
        if matches!(event.kind, EventKind::Read | EventKind::Write | EventKind::Touches | EventKind::Commit) {
            return;
        }
        let ms = SystemTime::UNIX_EPOCH.elapsed().map_or(0, |d| d.as_millis() as u64);
        let line = json!({"ms": ms, "run": event.run_id, "n": event.sequence, "step": event.runtime_stage_id, "is": event.kind, "data": event.data});
        let _ = writeln!(steps.lock().unwrap(), "{line}");
    }));
    ports.record = Some(Arc::new(move |run, outcome| {
        let gap = outcome.refused.as_ref().map(|g| g.trouble);
        let line = json!({"at": outcome.at, "refused": gap, "broke": outcome.broke.map(|s| s.word()), "waiting": outcome.waiting, "run": run});
        let _ = writeln!(looks.lock().unwrap(), "{line}");
    }));
    let begun = Instant::now();
    ports.stop = Arc::new(move || begun.elapsed() >= seconds);
    let mut collector = Collector::open(app.settings.clone(), ports, &app.book)?;
    std::fs::write(Path::new(folder).join("plan.json"), collector.plan().to_string()).map_err(|e| e.to_string())?;
    collector.run(|_| ())?;
    Ok(())
}
