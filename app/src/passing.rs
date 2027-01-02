//! The command that opens the door between somebody's own scripts and their database.
use crate::screen::{Lines, begin_the_loop};
use crate::settings::Passing;
use footprint_etl::pass::{Door, Journal, listen};
use footprint_etl::time::RealTime;
use std::io::Write;
use std::os::unix::fs::OpenOptionsExt;
use std::sync::Arc;
use std::time::Duration;

/// The door stays open until somebody ends it. It needs nothing of all the rest.
pub fn open(name: &'static str, pass: &Passing, stop: &dyn Fn() -> bool) -> Result<(), String> {
    let record = pass.folder.join("last-trouble.json");
    let door = Arc::new(Door {
        name,
        scripts: pass.scripts.iter().map(|(name, _)| name.clone()).collect(),
        most_bytes: pass.most_bytes,
        database: pass.kind.clone(),
        journal: Arc::new(Journal::open(&pass.folder, pass.keep, &pass.scripts)?),
        onward: Arc::new(pass.onward()?),
        time: Arc::new(RealTime::default()),
        record: Some(Arc::new(move |run| {
            if let Ok(text) = serde_json::to_vec_pretty(run) {
                let _ = std::fs::OpenOptions::new().write(true).create(true).truncate(true).mode(0o600).open(&record).and_then(|mut file| file.write_all(&text));
            }
        })),
    });
    let listener = listen(&pass.listen)?;
    let lines: &Lines = begin_the_loop();
    lines.say(format_args!("The door is open at {}. Everything goes on to {}.", pass.listen, pass.database));
    if pass.scripts.first().is_some_and(|(name, rhythm)| pass.at_the_door(name, *rhythm).cannot_keep().is_some()) {
        lines.say(format_args!("But we cannot write into {}, so there are no facts about what comes. Does it belong to another user?", pass.folder.display()));
    }
    // A script whose lines are on the way to the database may hear its answer.
    let end = door.run(&listener, stop, Duration::from_secs(20));
    lines.end();
    end
}
