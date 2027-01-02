//! The lines of InfluxDB: `name,label=value,label=value field=1i,field="some text" time`
use super::unit::Unit;
use crate::ask::{Failure, Stamp};
use crate::database::{Row, Value};
use std::borrow::Cow;

/// `unit`: of the times. Nothing: nobody has said it.
pub fn read<'a>(text: &'a [u8], unit: Option<Unit>, each: &mut dyn FnMut(Option<Row<'a>>)) -> Result<(), Failure> {
    let (mut is_text, mut is_something) = (false, false);
    for line in text.split(|byte| *byte == b'\n') {
        // One line that is no text says nothing about the others, so it is only one that cannot be used.
        let Some(line) = std::str::from_utf8(line).ok().filter(|line| !line.contains('\0')) else {
            each(None);
            is_something = true;
            continue;
        };
        // Some programs begin a text with a mark that nobody sees. It would be a part of the first name.
        let line = line.trim_start_matches('\u{feff}').trim();
        if line.is_empty() {
            continue;
        }
        is_text = true;
        if !line.starts_with('#') {
            each(row(line, unit));
        }
    }
    if is_something && !is_text { Err(Failure::NoText) } else { Ok(()) }
}

/// Nothing: nobody can say what this line is about.
fn row(line: &str, unit: Option<Unit>) -> Option<Row<'_>> {
    // A quote is an ordinary sign before the fields, so this end is found without them.
    let (head, rest) = line.split_at(find(line, b' ', false).unwrap_or(line.len()));
    let rest = rest.trim_start_matches(' ');
    let (fields, time) = rest.split_at(find(rest, b' ', true).unwrap_or(rest.len()));
    // All that comes after the fields.
    let time = time.trim_start_matches(' ');
    let mut head = split(head, b',', false);
    let name = head.next().filter(|name| !name.is_empty())?;
    let labels = head.map(pair).map(|pair| is_pair(&pair).then(|| (plain(pair.0), plain(pair.1)))).collect::<Option<_>>()?;
    // What is no pair stands here, too, without a value.
    let mut is_whole = true;
    let fields = split(fields, b',', true).map(pair).map(|pair| {
        is_whole &= is_pair(&pair);
        (plain(pair.0), value(pair.1))
    });
    let fields = fields.collect();
    let time = if time.is_empty() { Stamp::None } else { moment(time, unit).map_or(Stamp::Unreadable, Stamp::At) };
    Some(Row { name: plain(name), labels, fields, time, is_whole })
}
fn pair(part: &str) -> (&str, &str) {
    find(part, b'=', false).map_or((part, ""), |at| (&part[..at], &part[at + 1..]))
}
fn is_pair((name, value): &(&str, &str)) -> bool {
    !name.is_empty() && !value.is_empty()
}

fn value(text: &str) -> Value<'_> {
    let number = match text {
        "t" | "T" | "true" | "True" | "TRUE" => Some("1"),
        "f" | "F" | "false" | "False" | "FALSE" => Some("0"),
        // A whole number ends with its kind.
        _ => match text.strip_suffix(['i', 'u']) {
            Some(whole) => Some(whole).filter(|whole| !whole.contains(['.', 'e', 'E'])),
            None => Some(text).filter(|text| !text.starts_with('"')),
        },
    };
    Value { text: plain(text.trim_matches('"')), number: number.map(Cow::from) }
}

/// Seconds, or thousandths, millionths or billionths of them. When nobody says which, the length of the number does, for any time of
/// our days. The answer: thousandths of a second.
pub(super) fn moment(text: &str, unit: Option<Unit>) -> Option<i64> {
    let time = text.parse::<i64>().ok()?;
    if let Some(unit) = unit {
        return unit.thousandths(time);
    }
    match time.unsigned_abs() {
        ..100_000_000_000 => time.checked_mul(1000),
        ..100_000_000_000_000 => Some(time),
        ..100_000_000_000_000_000 => Some(time.div_euclid(1000)),
        _ => Some(time.div_euclid(1_000_000)),
    }
}

/// The first `mark` that has no backslash before it. With `texts` it must also be outside a quoted text,
/// and a text can only begin right after an equals sign.
fn find(line: &str, mark: u8, texts: bool) -> Option<usize> {
    let (mut inside, mut escaped, mut value) = (false, false, false);
    // All marks are signs of one byte, and no byte of another sign looks like one of them.
    for (at, byte) in line.bytes().enumerate() {
        if byte == mark && !inside && !escaped {
            return Some(at);
        }
        inside ^= texts && byte == b'"' && !escaped && (inside || value);
        value = byte == b'=' && !escaped;
        escaped = byte == b'\\' && !escaped;
    }
    None
}
fn split(line: &str, mark: u8, texts: bool) -> impl Iterator<Item = &str> {
    let mut rest = Some(line);
    std::iter::from_fn(move || {
        let line = rest?;
        let end = find(line, mark, texts);
        rest = end.map(|at| &line[at + 1..]);
        Some(&line[..end.unwrap_or(line.len())])
    })
}
/// Without the backslashes that protect a comma, a space and so on.
fn plain(text: &str) -> Cow<'_, str> {
    if !text.contains('\\') {
        return text.into();
    }
    let mut out = String::with_capacity(text.len());
    let mut signs = text.chars().peekable();
    while let Some(sign) = signs.next() {
        match (sign, signs.peek()) {
            ('\\', Some(' ' | ',' | '=' | '\\' | '"')) => out.extend(signs.next()),
            _ => out.push(sign),
        }
    }
    out.into()
}
