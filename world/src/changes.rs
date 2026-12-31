//! The transforms of a plan, done by the library's own `compute` and by functions like those an app would write.
use crate::plan::OneValue;
use footprint_etl::ask::{Field, Line, Stamp};
use footprint_etl::reasons::Kind;
use footprint_etl::transform::{Broke, Column, Compute, Factor, Formula, Step, Transform, Transforms};
use serde::Deserialize;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

#[derive(Deserialize)]
pub struct Changes {
    /// How many decimals the places have that are only read.
    pub extra: Vec<u32>,
    made: Vec<usize>,
    steps: Vec<Change>,
}
#[derive(Deserialize, Clone)]
#[serde(tag = "do", rename_all = "snake_case")]
enum Change {
    /// Where the number goes, and out of which places with which factors it is made.
    Compute { all: Vec<(usize, Vec<(usize, String)>)> },
    Drop { names: Vec<String> },
    Lose { names: Vec<String>, place: usize },
    Spoil { names: Vec<String>, place: usize },
    NoTime { names: Vec<String> },
    Shift { names: Vec<String>, ms: i64 },
    /// Only the first line of each name.
    First,
    /// `first_time`: with the time of the first line.
    Total { name: String, new_names: bool, first_time: bool },
    /// All lines of a name into one, with the newest time or with none.
    Merge { names: Vec<String>, time: bool },
    /// One more line, with a 7 in this place.
    Twice { names: Vec<String>, place: usize },
    Rename { names: Vec<String>, new_names: bool },
    /// Numbers for whoever has only a word.
    Answers { names: Vec<String> },
    Says { names: Vec<String>, word: String },
    Breaks { every: usize, how: String, number: Option<i64> },
}
impl Changes {
    pub fn transforms(&self, values: &[OneValue]) -> Transforms {
        let own = values.iter().map(|v| (v.name.clone(), v.decimals));
        let extra = self.extra.iter().enumerate().map(|(n, decimals)| (format!("only read {n}"), *decimals));
        let columns: Vec<Column> = own.chain(extra).enumerate().map(|(n, (name, decimals))| Column { name, decimals, made: self.made.contains(&n) }).collect();
        let steps = self.steps.iter().map(|change| match change {
            Change::Compute { all } => {
                let place = |n: usize| (n, columns[n].decimals);
                let part = |(n, factor): &(usize, String)| (*n, columns[*n].decimals, Factor::read(factor).expect("a factor"));
                Step::compute(Compute(all.iter().map(|(into, from)| Formula { into: place(*into), from: from.iter().map(part).collect() }).collect()))
            }
            Change::Total { new_names: true, .. } | Change::Rename { new_names: true, .. } => Step::own(Arc::new(change.clone())).with_new_names(),
            _ => Step::own(Arc::new(change.clone())),
        });
        Transforms { steps: steps.collect(), columns }
    }
}
impl Transform for Change {
    fn apply(&self, mut lines: Vec<Line>, columns: &[Column]) -> Result<Vec<Line>, Broke> {
        let of = |names: &[String], line: &Line| names.iter().any(|name| **name == *line.thing);
        match self {
            Self::Compute { .. } => unreachable!("the library does that"),
            Self::Drop { names } => lines.retain(|line| !of(names, line)),
            Self::Lose { names, place } => lines.iter_mut().filter(|l| of(names, l)).for_each(|l| l.values[*place] = Field::NotThere),
            Self::Spoil { names, place } => lines.iter_mut().filter(|l| of(names, l)).for_each(|l| l.values[*place] = Field::NoNumber),
            Self::NoTime { names } => lines.iter_mut().filter(|l| of(names, l)).for_each(|l| l.time = Stamp::None),
            Self::Shift { names, ms } => {
                for line in lines.iter_mut().filter(|l| of(names, l)) {
                    if let Stamp::At(at) = &mut line.time {
                        *at += ms;
                    }
                }
            }
            Self::First => {
                let mut seen = HashSet::new();
                lines.retain(|line| seen.insert(line.thing.clone()));
            }
            Self::Merge { names, time } => {
                let (mut done, mut place) = (Vec::<Line>::new(), HashMap::new());
                for line in lines {
                    if line.why.is_some() || !of(names, &line) {
                        done.push(line);
                        continue;
                    }
                    let place = *place.entry(line.thing.clone()).or_insert_with(|| {
                        let none = vec![Field::NotThere; columns.len()];
                        done.push(Line { thing: line.thing.clone(), series: None, time: Stamp::None, why: None, values: none });
                        done.len() - 1
                    });
                    let all = &mut done[place];
                    all.time = match (all.time, line.time) {
                        (Stamp::At(a), Stamp::At(b)) if *time => Stamp::At(a.max(b)),
                        (Stamp::None, Stamp::At(b)) if *time => Stamp::At(b),
                        (known, _) => known,
                    };
                    for (known, field) in all.values.iter_mut().zip(line.values).filter(|(_, field)| *field != Field::NotThere) {
                        *known = field;
                    }
                }
                return Ok(done);
            }
            Self::Twice { names, place } => {
                let mut more: Vec<Line> = lines.iter().filter(|l| l.why.is_none() && of(names, l)).cloned().collect();
                more.iter_mut().for_each(|l| l.values[*place] = Field::Number(7));
                lines.append(&mut more);
            }
            Self::Rename { names, .. } => lines.iter_mut().filter(|l| of(names, l)).for_each(|l| l.thing = format!("new {}", l.thing).into()),
            Self::Answers { names } => {
                for line in lines.iter_mut().filter(|l| l.why.is_some() && of(names, l)) {
                    (line.why, line.values) = (None, vec![Field::Number(1); columns.len()]);
                }
            }
            Self::Total { name, first_time, .. } => {
                lines.retain(|line| line.why.is_none());
                if lines.is_empty() {
                    return Ok(lines);
                }
                let values = (0..columns.len()).map(|n| total(lines.iter().map(|line| &line.values[n]))).collect();
                let time = match lines[0].time {
                    time @ (Stamp::At(_) | Stamp::Unreadable) if *first_time => time,
                    _ => Stamp::None,
                };
                return Ok(vec![Line { thing: name.as_str().into(), series: None, time, why: None, values }]);
            }
            Self::Says { names, word } => {
                for line in lines.iter_mut().filter(|l| of(names, l)) {
                    line.why = Some(Kind::from_word(word).expect("a word of the list"));
                    line.values.fill(Field::NotThere);
                }
            }
            Self::Breaks { every, how, number } => {
                if lines.len() % every == 0 {
                    let n = number.unwrap_or(0);
                    return Err(match how.as_str() {
                        "limit" => Broke::Limit,
                        "failed" => Broke::Failed { code: *number },
                        "not_started" => Broke::NotStarted { code: n },
                        "too_long" => Broke::TooLong { most: n },
                        "unreadable" => Broke::Unreadable { line: n },
                        // Nothing of such a text may ever be seen again.
                        _ => panic!("password=hunter2"),
                    });
                }
            }
        }
        Ok(lines)
    }
}
fn total<'a>(fields: impl Iterator<Item = &'a Field> + Clone) -> Field {
    let numbers = || fields.clone().filter_map(|f| if let Field::Number(n) = f { Some(i128::from(*n)) } else { None });
    if numbers().next().is_some() {
        return i64::try_from(numbers().sum::<i128>()).map_or(Field::NoNumber, Field::Number);
    }
    if fields.clone().any(|f| matches!(f, Field::NoNumber)) { Field::NoNumber } else { Field::NotThere }
}
