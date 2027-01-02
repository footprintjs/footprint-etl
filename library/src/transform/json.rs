//! A line as an object of JSON, for an app's own program or flowchart, and back.
//!
//! ```json
//! {"thing": "one", "at_ms": 1798621200000, "values": {"free": 56.1, "total": 100}}
//! ```
//!
//! `at_ms` is missing when the line carries no time, and `null` when nobody can read it. A value is missing when it is not there, and
//! `null` when it is no number. `series` tells several lines about one thing apart, and `why` is the word of the source for why it has
//! nothing. A number that many languages would round goes out as a text, and a text with a number may come back.
use super::Column;
use crate::ask::{Failure, Field, Line, Stamp, number};
use crate::card::plain_number;
use crate::reasons::Kind;
use serde_json::{Map, Value, json};

/// Beyond this many languages round whole numbers without a word.
const EXACT: u64 = 1 << 53;

pub fn give(line: &Line, columns: &[Column]) -> Value {
    let mut all = Map::new();
    all.insert("thing".into(), json!(&*line.thing));
    if let Some(series) = &line.series {
        all.insert("series".into(), json!(series));
    }
    match line.time {
        Stamp::None => (),
        Stamp::Unreadable => drop(all.insert("at_ms".into(), Value::Null)),
        Stamp::At(time) => drop(all.insert("at_ms".into(), json!(time))),
    }
    if let Some(why) = line.why {
        all.insert("why".into(), json!(why.word()));
    }
    let values = columns.iter().zip(&line.values).filter_map(|(column, field)| {
        let value = match field {
            Field::NotThere => return None,
            Field::NoNumber | Field::NotMade | Field::Packed | Field::NotRead => Value::Null,
            Field::Number(n) => shown(*n, column.decimals),
        };
        Some((column.name.clone(), value))
    });
    all.insert("values".into(), Value::Object(values.collect()));
    Value::Object(all)
}
fn shown(n: i64, decimals: u32) -> Value {
    match plain_number(n.into(), decimals) {
        Value::Number(whole) if whole.as_i64().is_some_and(|n| n.unsigned_abs() > EXACT) => json!(whole.to_string()),
        shown => shown,
    }
}
/// Also `5.0`, as some languages write it.
fn whole(value: &Value) -> Option<i64> {
    number(&value.as_number()?.to_string(), 3).filter(|n| n % 1000 == 0).map(|n| n / 1000)
}

/// Nothing: it is not such an object, or something in it has a name that nobody knows.
pub fn take(line: &Value, columns: &[Column]) -> Option<Line> {
    let all = line.as_object()?;
    if all.keys().any(|key| !["thing", "series", "at_ms", "why", "values"].contains(&key.as_str())) {
        return None;
    }
    let time = match all.get("at_ms") {
        None => Stamp::None,
        Some(Value::Null) => Stamp::Unreadable,
        Some(time) => Stamp::At(whole(time)?),
    };
    let word = |word: &Value| Kind::from_word(word.as_str()?).filter(|kind| Failure::from_kind(*kind).is_some());
    let why = match all.get("why") {
        None => None,
        Some(why) => Some(word(why)?),
    };
    let series = match all.get("series") {
        None => None,
        Some(series) => Some(series.as_str()?.into()),
    };
    let mut values = vec![Field::NotThere; columns.len()];
    let given = match all.get("values") {
        None => &Map::new(),
        Some(values) => values.as_object()?,
    };
    for (name, value) in given {
        let place = columns.iter().position(|column| column.name == *name)?;
        let decimals = columns[place].decimals;
        values[place] = match value {
            Value::Number(n) => number(&n.to_string(), decimals),
            Value::String(text) => number(text, decimals),
            Value::Bool(yes) => number(if *yes { "1" } else { "0" }, decimals),
            _ => None,
        }.map_or(Field::NoNumber, Field::Number);
    }
    Some(Line { thing: all.get("thing")?.as_str()?.into(), series, time, why, values })
}
