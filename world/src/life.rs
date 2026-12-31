//! The lives of the program, one after the other, until the world ends.
use crate::plan::{File, OneSource, Plan, What};
use crate::stage::{Invented, Stage, Stopped};
use footprint_etl::adapters::RowsFile;
use footprint_etl::ask::{Here, Source};
use footprint_etl::book::Book;
use footprint_etl::look::{Collector, Outcome, Ports};
use serde_json::json;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

/// When it could not start, somebody tries it again after so many thousandths of a second.
const TRY_AGAIN: i64 = 5000;

/// The answer: the settings of the last life.
pub fn lives(folder: &Path, plan: &Plan) -> Result<usize, String> {
    debug_assert!(matches!(plan.events.last().map(|e| &e.what), Some(What::End)));
    // SAFETY: the plan lives until the end of the program, longer than all threads that could still look at it.
    let plan: &'static Plan = unsafe { &*std::ptr::from_ref(plan) };
    let stage = Arc::new(Stage::new(folder, plan));
    if !folder.join("position.json").exists() && !stage.path(File::Facts).exists() {
        Book::create(&stage.path(File::Facts)).map_err(|e| e.to_string())?;
        RowsFile::create(&stage.path(File::Rows)).map_err(|e| e.to_string())?;
    }
    let mut again = stage.again();
    loop {
        if let Some(again) = again.take() {
            stage.go_on(&again);
        }
        if !stage.is_stopped() {
            one_life(&stage, plan);
        }
        match stage.stopped() {
            Some(Stopped::ForEver) => {
                stage.ask_health();
                return Ok(stage.settings());
            }
            Some(Stopped::Again(how)) => again = Some(how),
            // It could not start.
            None => (),
        }
    }
}

fn one_life(stage: &Arc<Stage<'static>>, plan: &'static Plan) {
    stage.ask_health();
    let setting = &plan.settings[stage.settings()];
    let settings = setting.settings();
    let source = |name: &String| Arc::new(Invented { stage: stage.clone(), name: name.clone() }) as Arc<dyn Source>;
    let stops = stage.clone();
    let ports = Ports {
        sources: setting.sources.iter().map(|s| source(&s.name)).collect(),
        calls: Arc::new(Here),
        time: stage.clone(),
        tell: stage.clone(),
        stop: Arc::new(move || stops.is_stopped()),
        rows: Some(Arc::new(RowsFile::new(stage.path(File::Rows), Duration::from_millis(1)))),
        transforms: setting.sources.iter().map(OneSource::transforms).collect(),
        observers: vec![stage.clone()],
        record: None,
    };
    let each = |outcome: &Outcome| {
        let refused = outcome.refused.as_ref().map(|gap| gap.trouble);
        stage.note("looks.jsonl", json!({"t": stage.now(), "at": outcome.at, "refused": refused, "broke": outcome.broke, "waiting": outcome.waiting}));
    };
    if let Err(error) = Collector::open(settings, ports, &stage.path(File::Facts)).and_then(|mut collector| collector.run(each)) {
        let error = error.replace(&*stage.path(File::Facts).to_string_lossy(), "HERE");
        stage.note("starts.jsonl", json!({"t": stage.now(), "error": error}));
        stage.pass(TRY_AGAIN, true);
    }
}
