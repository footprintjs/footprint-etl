//! An invented database. It is different from InfluxDB wherever it can be: it has another way to save, one JSON text for all lines, and
//! times as people write them. An adapter for a real one looks like this, too.
//!
//! `PUT /shelf` with `[{"is": "load", "who": {"node": "one"}, "has": {"cpu": 41.5, "state": "ok"}, "when": "2026-12-30T10:00:05+00:00"}]`
use footprint_etl::ask::{Failure, Stamp};
use footprint_etl::database::{Database, Row, Value};
use footprint_etl::time;
use serde_json::Value as Json;

#[derive(Debug)]
pub struct Shelf;

/// How it means its times.
const CLOCK: &str = "clock";
const MINUTES: &str = "minutes";

impl Database for Shelf {
    fn word(&self) -> &'static str {
        "shelf"
    }
    fn title(&self) -> &'static str {
        "Shelf"
    }
    fn saves(&self, method: &str, target: &str) -> Option<&'static str> {
        let (path, asks) = target.split_once('?').unwrap_or((target, ""));
        (method == "PUT" && path == "/shelf").then_some(if asks == "when=minutes" { MINUTES } else { CLOCK })
    }
    fn count(&self, body: &[u8]) -> usize {
        serde_json::from_slice::<Vec<Json>>(body).map_or(0, |all| all.len())
    }
    fn read<'a>(&self, text: &'a [u8], times: Option<&str>, each: &mut dyn FnMut(Option<Row<'a>>)) -> Result<(), Failure> {
        let all: Vec<Json> = serde_json::from_slice(text).map_err(|_| Failure::NoText)?;
        all.iter().for_each(|one| each(row(one, times == Some(MINUTES))));
        Ok(())
    }
    fn check(&self, address: &str) -> Result<(), String> {
        if address.ends_with("/shelf") { Err("the address of the database ends before \"/shelf\"".into()) } else { Ok(()) }
    }
}
/// Nothing: it does not say what it is, or about whom.
fn row(one: &Json, is_minutes: bool) -> Option<Row<'static>> {
    let labels = one["who"].as_object()?.iter().map(|(label, value)| Some((label.clone().into(), value.as_str()?.to_owned().into())));
    let value = |value: &Json| {
        let text = value.as_str().map_or_else(|| value.to_string(), str::to_owned);
        Value { number: value.is_number().then(|| text.clone().into()), text: text.into() }
    };
    let time = match &one["when"] {
        Json::Null => Stamp::None,
        when if is_minutes => when.as_i64().and_then(|minutes| minutes.checked_mul(60_000)).map_or(Stamp::Unreadable, Stamp::At),
        when => when.as_str().and_then(|text| time::read(text).ok()).map_or(Stamp::Unreadable, |at| Stamp::At(at.0 * 1000)),
    };
    Some(Row {
        name: one["is"].as_str()?.to_owned().into(),
        labels: labels.collect::<Option<_>>()?,
        fields: one["has"].as_object()?.iter().map(|(field, has)| (field.clone().into(), value(has))).collect(),
        time,
        is_whole: true,
    })
}
