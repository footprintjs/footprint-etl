//! After the last life: the questions of the plan, answered by the library.
use crate::plan::{File, Plan, Question, Setting};
use footprint_etl::adapters::RowsReader;
use footprint_etl::book::{Reader, View};
use footprint_etl::card::{About, card, then};
use footprint_etl::connect::{By, connect};
use footprint_etl::time::Wall;
use serde_json::{Value, json};
use std::path::Path;
use std::time::Duration;

pub fn answer_all(folder: &Path, plan: &Plan, last: &Setting) -> Result<(), String> {
    let file = |file: File| folder.join(if file == File::Facts { "facts.db" } else { "rows.db" });
    let reader = Reader::open(&file(File::Facts), Duration::ZERO).map_err(|e| e.to_string())?;
    let rows = RowsReader::open(&file(File::Rows), Duration::ZERO).map_err(|e| e.to_string())?;
    let answers: Vec<Value> = plan.questions.iter().map(|asked| match reader.view(&asked.now) {
        Ok(Some(view)) => answer(&view, &rows, last, &asked.question).unwrap_or_else(|error| json!({"error": error})),
        Ok(None) => json!("empty"),
        Err(error) => json!({"error": error.to_string()}),
    }).collect();
    std::fs::write(folder.join("answers.json"), serde_json::to_vec(&answers).map_err(|e| e.to_string())?).map_err(|e| e.to_string())
}

/// `last`: the settings that count now. What was in others is still in the book.
fn answer(view: &View, rows: &RowsReader, last: &Setting, question: &Question) -> Result<Value, String> {
    let say = |e: footprint_etl::door::sqlite::Refused| e.to_string();
    let json = |value: Result<Value, serde_json::Error>| value.map_err(|e| e.to_string());
    let (Question::Card { source: name, .. } | Question::Then { source: name, .. } | Question::Name { source: name, .. } | Question::Near { source: name, .. }) = question;
    let today = last.sources.iter().find(|s| s.name == *name).map(|s| s.shape());
    let Some(source) = view.source(name, today.as_ref()).map_err(say)? else { return Ok(json!("nobody ever heard of it")) };
    match question {
        Question::Card { thing, value, from, to, .. } => {
            let about = About { source: name, thing: thing.as_deref(), value: value.as_deref() };
            json(serde_json::to_value(card(view, about, Wall(*from), Wall(*to)).map_err(say)?))
        }
        Question::Then { thing, value, at, .. } => {
            json(serde_json::to_value(then(view, Some(rows), &source, thing.as_deref(), value.as_deref(), Wall(*at)).map_err(say)?))
        }
        Question::Name { name, value, at, .. } => {
            json(serde_json::to_value(connect(view, Some(rows), &source, By::Name(name), value.as_deref(), Wall(*at)).map_err(say)?))
        }
        Question::Near { changed, seconds, least, value, at, .. } => {
            let by = By::Time { value: changed, seconds: *seconds, least: *least };
            json(serde_json::to_value(connect(view, Some(rows), &source, by, value.as_deref(), Wall(*at)).map_err(say)?))
        }
    }
}
