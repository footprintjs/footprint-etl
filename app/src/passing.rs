//! The command that opens the door between somebody's own scripts and their database.
use crate::screen::{Lines, begin_the_loop};
use crate::settings::App;
use footprint_etl::pass::{Door, Journal, listen};
use footprint_etl::time::RealTime;
use std::sync::Arc;
use std::time::Duration;

/// The door stays open until somebody ends it.
pub fn open(app: &App, stop: &dyn Fn() -> bool) -> Result<(), String> {
    let pass = app.pass.as_ref().ok_or("there is no \"pass\" in the settings")?;
    let record = pass.folder.join("last-trouble.json");
    let door = Arc::new(Door {
        scripts: pass.scripts.iter().map(|(name, _)| name.clone()).collect(),
        most_bytes: pass.most_bytes,
        journal: Arc::new(Journal::open(&pass.folder, pass.keep)?),
        onward: Arc::new(pass.onward()?),
        time: Arc::new(RealTime::default()),
        record: Some(Arc::new(move |run| {
            if let Ok(text) = serde_json::to_vec_pretty(run) {
                let _ = std::fs::write(&record, text);
            }
        })),
    });
    let listener = listen(&pass.listen)?;
    let lines: &Lines = begin_the_loop();
    lines.say(format_args!("The door is open at {}. Everything goes on to {}.", pass.listen, pass.database()));
    // A script whose lines are on the way to the database may hear its answer.
    let end = door.run(&listener, stop, Duration::from_secs(20));
    lines.end();
    end
}
