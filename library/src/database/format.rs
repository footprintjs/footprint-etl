//! Where the things and their numbers are in the lines of a script, whichever database they are for.
use super::{Database, Row};
use crate::ask::{Answer, Failure, Field, Line, Stamp, number};
use crate::reasons::Kind;
use std::borrow::Cow;
use std::collections::BTreeMap;
use std::sync::Arc;

#[derive(Clone, Debug)]
pub struct Format {
    /// Whose language the lines are in.
    pub database: Arc<dyn Database>,
    /// Only lines with this name.
    pub line: String,
    /// The labels that together are the name of a thing. Several are put together as `a / b`.
    /// All other labels tell different series of the same thing apart.
    pub thing_from: Vec<String>,
    /// For each value of the source: its field, and how many decimals are kept.
    pub fields: Vec<(String, u32)>,
    pub says: Option<Says>,
}
/// A script often knows why it has no number, and it can say so with a word.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Says {
    /// The field or the label with that word.
    pub field: String,
    /// Its words, and what they are among ours.
    pub words: BTreeMap<String, Kind>,
    /// The field with the number of seconds after which it wants to be asked again.
    pub after: Option<String>,
}
const BETWEEN: &str = " / ";

impl Format {
    /// Everything that the text says. When it says nothing about any thing, but why, then that is the answer. `times`: the word of the
    /// database for how they are meant. Nothing: a script has printed this.
    pub fn read(&self, text: &[u8], times: Option<&str>) -> Result<Answer, Failure> {
        let (lines, said) = self.lines(text, times)?;
        match said {
            Some(why) if lines.is_empty() => Err(why),
            // Together with numbers it is one more line that is about nothing we know.
            Some(_) => Ok(Answer::of(lines.into_iter().chain([self.unusable()]).collect())),
            None => Ok(Answer::of(lines)),
        }
    }
    /// What a script said that failed.
    pub fn said(&self, text: &[u8]) -> Option<Failure> {
        self.lines(text, None).ok()?.1
    }

    fn lines(&self, text: &[u8], times: Option<&str>) -> Result<(Vec<Line>, Option<Failure>), Failure> {
        let (mut lines, mut said) = (vec![], None);
        self.database.read(text, times, &mut |row| {
            // Only a whole line with another name is surely none of ours. Whatever cannot be read is counted. Otherwise somebody who
            // came would be "not there".
            let Some(row) = row.filter(|row| row.name == self.line || row.is_whole) else {
                lines.push(self.unusable());
                return;
            };
            if row.name != self.line {
                return;
            }
            let why = self.says.as_ref().and_then(|says| says.kind(&row));
            let thing = thing(&row, &self.thing_from);
            match (why, &self.says) {
                (Some(kind), Some(says)) if thing == Thing::Nobody => said = said.or(says.failure(kind, &row)),
                _ => lines.push(self.line(&row, thing, why)),
            }
        })?;
        Ok((lines, said))
    }

    fn line(&self, row: &Row, thing: Thing, why: Option<Kind>) -> Line {
        let is_name = |label: &str| self.thing_from.iter().any(|l| l == label);
        let is_said = |label: &str| self.says.as_ref().is_some_and(|s| s.field == label);
        let others = row.labels.iter().filter(|(label, _)| !is_name(label) && !is_said(label));
        let mut others: Vec<_> = others.map(|(label, value)| format!("{}={}", protected(label), protected(value))).collect();
        others.sort();
        let value = |(field, decimals): &(String, u32)| match row.field(field) {
            None => Field::NotThere,
            // In a broken line nobody knows where a number ends: the 1 of "1,5" is none.
            Some(value) => value.number.as_ref().and_then(|text| number(text, *decimals)).filter(|_| row.is_whole).map_or(Field::NoNumber, Field::Number),
        };
        Line {
            thing: if let Thing::Named(name) = thing { name.into() } else { "".into() },
            series: (!others.is_empty()).then(|| others.join(",").into()),
            time: row.time,
            why,
            values: self.fields.iter().map(value).collect(),
        }
    }
    /// It has no name, so nobody can use it, but it is counted.
    pub(crate) fn unusable(&self) -> Line {
        Line { thing: "".into(), series: None, time: Stamp::None, why: None, values: vec![Field::NotThere; self.fields.len()] }
    }
}
/// Whom is this line about? `thing_from`: the labels that together are its name.
pub(super) fn thing(row: &Row, thing_from: &[String]) -> Thing {
    let names: Vec<_> = thing_from.iter().map(|label| row.label(label)).collect();
    if names.iter().all(Option::is_none) {
        return Thing::Nobody;
    }
    // "a / b" and "c" would look like "a" and "b / c".
    let is_clear = |name: &Option<&str>| name.is_some_and(|n| names.len() == 1 || !n.contains(BETWEEN));
    if names.iter().all(is_clear) { Thing::Named(names.into_iter().flatten().collect::<Vec<_>>().join(BETWEEN)) } else { Thing::Unclear }
}
/// So that the value `1,b=2` does not look like one more label.
fn protected(text: &str) -> Cow<'_, str> {
    if !text.contains(['\\', ',', '=', ' ']) {
        return text.into();
    }
    text.chars().flat_map(|sign| matches!(sign, '\\' | ',' | '=' | ' ').then_some('\\').into_iter().chain([sign])).collect::<String>().into()
}
#[derive(PartialEq, Eq)]
pub(super) enum Thing {
    Named(String),
    /// Only a part of its name is there, or the name could be two names.
    Unclear,
    /// The line is not about a thing.
    Nobody,
}
impl Says {
    fn kind(&self, row: &Row) -> Option<Kind> {
        let word = row.field(&self.field).map(|value| &*value.text).or_else(|| row.label(&self.field))?;
        self.words.get(word).copied()
    }
    fn failure(&self, kind: Kind, row: &Row) -> Option<Failure> {
        let after = self.after.as_ref().and_then(|field| row.field(field)?.number.as_ref()).and_then(|text| number(text, 0)).filter(|n| *n >= 0);
        match Failure::from_kind(kind)? {
            Failure::SaidBusy { .. } => Some(Failure::SaidBusy { after }),
            other => Some(other),
        }
    }
}
