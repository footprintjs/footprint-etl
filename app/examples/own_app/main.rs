//! An app of its own around the library: another name, another database, and one script that it knows. This is all that it needs.
//! The checks run it, to see that nothing else has to change for another database.
mod shelf;
use footprint_etl_app::{Kit, Known, start};
use serde_json::json;
use std::process::ExitCode;
use std::sync::Arc;

fn main() -> ExitCode {
    let tell = json!({"file": "messages.jsonl", "misses": 1, "seconds": 0});
    start(Kit {
        name: "own-app",
        databases: vec![Arc::new(shelf::Shelf)],
        scripts: vec![Known { name: "disks", every_s: 300, late_after_s: Some(900), hint: "SHELF in disks.env" }],
        settings: [("pace_s".into(), json!(1)), ("busy_ms".into(), json!(100)), ("tell".into(), tell)].into_iter().collect(),
    })
}
