//! The lines that a script prints, in the format of InfluxDB:
//! `name,label=value,label=value field=1i,field="some text" time`
use crate::pass::Unit;
use crate::ask::{Answer, Failure, Field, Line, Stamp, number};
use crate::reasons::Kind;
use std::borrow::Cow;
use std::collections::BTreeMap;

/// Where in a line the things and their numbers are.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Format {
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
    /// Everything that the text says. When it says nothing about any thing, but why, then that is the answer.
    pub fn read(&self, text: &[u8]) -> Result<Answer, Failure> {
        self.read_in(text, None)
    }
    /// The same, when somebody has said in which unit its times are.
    pub fn read_in(&self, text: &[u8], unit: Option<Unit>) -> Result<Answer, Failure> {
        let (lines, said) = self.lines(text, unit)?;
        match said {
            Some(why) if lines.is_empty() => Err(why),
            // Together with numbers it is one more line that is about nothing we know.
            Some(_) => Ok(Answer { lines: lines.into_iter().chain([self.unusable()]).collect() }),
            None => Ok(Answer { lines }),
        }
    }
    /// What a script said that failed.
    pub fn said(&self, text: &[u8]) -> Option<Failure> {
        self.lines(text, None).ok()?.1
    }

    fn lines(&self, text: &[u8], unit: Option<Unit>) -> Result<(Vec<Line>, Option<Failure>), Failure> {
        let (mut lines, mut said) = (vec![], None);
        let (mut is_text, mut is_something) = (false, false);
        for line in text.split(|byte| *byte == b'\n') {
            // One line that is no text says nothing about the others, so it is only one that cannot be used.
            let Some(line) = std::str::from_utf8(line).ok().filter(|line| !line.contains('\0')) else {
                lines.push(self.unusable());
                is_something = true;
                continue;
            };
            // Some programs begin a text with a mark that nobody sees. It would be a part of the first name.
            let line = line.trim_start_matches('\u{feff}').trim();
            if line.is_empty() {
                continue;
            }
            is_text = true;
            if line.starts_with('#') {
                continue;
            }
            let parts = Parts::read(line);
            // Only a whole line with another name is surely none of ours. Whatever cannot be read is counted. Otherwise somebody who
            // came would be "not there".
            let Some(parts) = parts.filter(|p| plain(p.name) == self.line || p.is_whole()) else {
                lines.push(self.unusable());
                continue;
            };
            if plain(parts.name) != self.line {
                continue;
            }
            let why = self.says.as_ref().and_then(|says| says.kind(&parts));
            let thing = self.thing(&parts);
            match (why, &self.says) {
                (Some(kind), Some(says)) if thing == Thing::Nobody => said = said.or(says.failure(kind, &parts)),
                _ => lines.push(self.line(&parts, thing, why, unit)),
            }
        }
        if is_something && !is_text { Err(Failure::NoText) } else { Ok((lines, said)) }
    }

    fn line(&self, parts: &Parts, thing: Thing, why: Option<Kind>, unit: Option<Unit>) -> Line {
        let is_name = |label: &str| self.thing_from.iter().any(|l| *l == plain(label));
        let is_said = |label: &str| self.says.as_ref().is_some_and(|s| s.field == plain(label));
        let mut others: Vec<_> = parts.labels.iter().filter(|(label, _)| !is_name(label) && !is_said(label)).map(|(label, value)| format!("{label}={value}")).collect();
        others.sort();
        let value = |(field, decimals): &(String, u32)| match parts.field(field) {
            None => Field::NotThere,
            // In a broken line nobody knows where a number ends: the 1 of "1,5" is none.
            Some(text) => number(text, *decimals).filter(|_| parts.is_whole()).map_or(Field::NoNumber, Field::Number),
        };
        Line {
            thing: if let Thing::Named(name) = thing { name.into() } else { "".into() },
            series: (!others.is_empty()).then(|| others.join(",").into()),
            time: parts.time.map_or(Stamp::None, |t| moment(t, unit).map_or(Stamp::Unreadable, Stamp::At)),
            why,
            values: self.fields.iter().map(value).collect(),
        }
    }
    /// It has no name, so nobody can use it, but it is counted.
    pub(super) fn unusable(&self) -> Line {
        Line { thing: "".into(), series: None, time: Stamp::None, why: None, values: vec![Field::NotThere; self.fields.len()] }
    }

    fn thing(&self, parts: &Parts) -> Thing {
        let names: Vec<_> = self.thing_from.iter().map(|label| parts.label(label)).collect();
        if names.iter().all(Option::is_none) {
            return Thing::Nobody;
        }
        // "a / b" and "c" would look like "a" and "b / c".
        let is_clear = |name: &Option<Cow<str>>| name.as_ref().is_some_and(|n| names.len() == 1 || !n.contains(BETWEEN));
        if names.iter().all(is_clear) { Thing::Named(names.into_iter().flatten().collect::<Vec<_>>().join(BETWEEN)) } else { Thing::Unclear }
    }
}
#[derive(PartialEq, Eq)]
enum Thing {
    Named(String),
    /// Only a part of its name is there, or the name could be two names.
    Unclear,
    /// The line is not about a thing.
    Nobody,
}
impl Says {
    fn kind(&self, parts: &Parts) -> Option<Kind> {
        let word = parts.field(&self.field).map(|text| plain(text.trim_matches('"'))).or_else(|| parts.label(&self.field))?;
        self.words.get(&*word).copied()
    }
    fn failure(&self, kind: Kind, parts: &Parts) -> Option<Failure> {
        let after = self.after.as_ref().and_then(|field| parts.field(field)).and_then(|text| number(text, 0)).filter(|n| *n >= 0);
        match Failure::from_kind(kind)? {
            Failure::SaidBusy { .. } => Some(Failure::SaidBusy { after }),
            other => Some(other),
        }
    }
}

/// One line in its parts, as they are written.
pub(super) struct Parts<'a> {
    pub name: &'a str,
    pub labels: Vec<(&'a str, &'a str)>,
    /// What is no pair stands here, too, without a value.
    pub fields: Vec<(&'a str, &'a str)>,
    /// All that comes after the fields.
    time: Option<&'a str>,
}
impl<'a> Parts<'a> {
    /// Nothing: nobody can say what this line is about.
    pub fn read(line: &'a str) -> Option<Self> {
        // A quote is an ordinary sign before the fields, so this end is found without them.
        let (head, rest) = line.split_at(find(line, b' ', false).unwrap_or(line.len()));
        let rest = rest.trim_start_matches(' ');
        let (fields, time) = rest.split_at(find(rest, b' ', true).unwrap_or(rest.len()));
        let time = time.trim_start_matches(' ');
        let pair = |part: &'a str| find(part, b'=', false).map_or((part, ""), |at| (&part[..at], &part[at + 1..]));
        let mut head = split(head, b',', false);
        let name = head.next().filter(|name| !name.is_empty())?;
        let labels: Vec<_> = head.map(pair).collect();
        labels.iter().all(is_pair).then(|| Self { name, labels, fields: split(fields, b',', true).map(pair).collect(), time: (!time.is_empty()).then_some(time) })
    }
    /// Has each of its fields a name and a value?
    pub fn is_whole(&self) -> bool {
        self.fields.iter().all(is_pair)
    }
    fn label(&self, name: &str) -> Option<Cow<'a, str>> {
        self.labels.iter().find(|(label, _)| plain(label) == name).map(|(_, value)| plain(value))
    }
    fn field(&self, name: &str) -> Option<&'a str> {
        self.fields.iter().find(|(field, _)| plain(field) == name).map(|(_, value)| *value)
    }
}

fn is_pair((name, value): &(&str, &str)) -> bool {
    !name.is_empty() && !value.is_empty()
}

/// Seconds, or thousandths, millionths or billionths of them. When nobody says which, the length of the number does, for any time of
/// our days. The answer: thousandths of a second.
fn moment(text: &str, unit: Option<Unit>) -> Option<i64> {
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
pub(super) fn plain(text: &str) -> Cow<'_, str> {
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

#[cfg(test)]
mod tests {
    use super::*;

    fn format(thing_from: &[&str]) -> Format {
        let words = [("timeout", Kind::SaidNoAnswer), ("auth", Kind::SaidRefused), ("busy", Kind::SaidBusy)].map(|(word, kind)| (word.to_owned(), kind)).into();
        Format {
            line: "load".into(),
            thing_from: thing_from.iter().map(|l| (*l).to_owned()).collect(),
            fields: vec![("cpu".into(), 1), ("free".into(), 0)],
            says: Some(Says { field: "error".into(), words, after: Some("retry".into()) }),
        }
    }
    fn read(text: &str) -> Result<Vec<Line>, Failure> {
        format(&["node"]).read(text.as_bytes()).map(|a| a.lines)
    }
    fn line(thing: &str, cpu: Field, free: Field) -> Line {
        Line { thing: thing.into(), series: None, time: Stamp::None, why: None, values: vec![cpu, free] }
    }
    use Field::{NoNumber, NotThere, Number as N};

    #[test]
    fn a_line_is_read_as_influx_writes_it() {
        assert_eq!(read("load,node=n1 cpu=41.25,free=7i 1798621200000000000\n"), Ok(vec![Line { time: Stamp::At(1_798_621_200_000), ..line("n1", N(413), N(7)) }]));
        assert_eq!(read("\n# a remark\nother,node=n1 cpu=1\nload,node=n2 cpu=1\r\n"), Ok(vec![line("n2", N(10), NotThere)]));
        // Commas, spaces and equals signs that belong to a name or to a text.
        let tricky = r#"load,node=a\ b\,c\=d cpu="1,free=5 x=\" 7",free=3"#;
        assert_eq!(read(tricky), Ok(vec![line("a b,c=d", NoNumber, N(3))]));
        assert_eq!(read("load,node=Müller free=3 yesterday"), Ok(vec![Line { time: Stamp::Unreadable, ..line("Müller", NotThere, N(3)) }]));
        // Other labels tell two series apart, whatever their order is.
        let series = |text: &str| read(text).unwrap()[0].series.clone();
        assert_eq!(series("load,node=n,disc=1,room=2 cpu=1"), series("load,room=2,disc=1,node=n cpu=1"));
        assert_ne!(series("load,node=n,disc=1 cpu=1"), series("load,node=n,disc=2 cpu=1"));
    }

    #[test]
    fn the_time_may_be_in_four_units() {
        for text in ["1798621200", "1798621200000", "1798621200000000", "1798621200000000000"] {
            assert_eq!(moment(text, None), Some(1_798_621_200_000), "{text}");
        }
        assert_eq!((moment("1.5", None), moment("", None)), (None, None));
    }

    #[test]
    fn what_cannot_be_read_is_counted_and_not_lost() {
        for text in ["load,node cpu=1", "hello", "hello again", ",node=n cpu=1", "load,node= cpu=1", "load,disc=1 cpu=1", "lo ad,node=n1 cpu=1"] {
            assert_eq!(read(text).map(|lines| lines.iter().map(|l| l.thing.to_string()).collect::<Vec<_>>()), Ok(vec![String::new()]), "{text}");
        }
        assert_eq!(read(""), Ok(vec![]));
        assert_eq!(read("other,node=n1 cpu=1 5 6"), Ok(vec![]), "a whole line of somebody else");
        assert_eq!(format(&["node"]).read(&[0xff, 0xfe]), Err(Failure::NoText));
    }

    /// Finding: with "1,5" for one and a half, the system was "not in the answer". Its line was there, and nobody could read it.
    #[test]
    fn a_broken_line_is_still_about_its_thing_but_none_of_its_numbers_counts() {
        let values = |text: &str| read(text).unwrap().iter().map(|l| (l.thing.to_string(), l.values.clone())).collect::<Vec<_>>();
        let n1 = |cpu: Field, free: Field| vec![("n1".to_owned(), vec![cpu, free])];
        assert_eq!(values("load,node=n1 cpu=41,5,free=7"), n1(NoNumber, NoNumber));
        assert_eq!(values("load,node=n1 cpu=41,5 1798621200"), n1(NoNumber, NotThere));
        for text in ["load,node=n1 cpu=", "load,node=n1 cpu", "load,node=n1 cpu=1,"] {
            assert_eq!(values(text), n1(NoNumber, NotThere), "{text}");
        }
        for text in ["load,node=n1", "load,node=n1 =1", "load,node=n1 7"] {
            assert_eq!(values(text), n1(NotThere, NotThere), "{text}");
        }
        // Two times, or a time with a space in it: then nobody knows how old the number is.
        assert_eq!(read("load,node=n1 cpu=1 2026-12-30 10:00"), Ok(vec![Line { time: Stamp::Unreadable, ..line("n1", N(10), NotThere) }]));
    }

    /// Finding: some programs begin a text with a mark that nobody sees. The first system was "not in the answer" because of it. When
    /// somebody puts two such texts together, it stands in the middle, too.
    #[test]
    fn a_mark_at_the_beginning_of_a_text_belongs_to_no_name() {
        assert_eq!(read("\u{feff}load,node=n1 free=1\n\u{feff}load,node=n2 free=2"), Ok(vec![line("n1", NotThere, N(1)), line("n2", NotThere, N(2))]));
    }

    /// Finding: one name with a letter as old programs write it took the numbers of all systems away.
    #[test]
    fn a_line_that_is_no_text_takes_nothing_from_the_others() {
        let names = |text: &[u8]| format(&["node"]).read(text).map(|answer| answer.lines.iter().map(|l| l.thing.to_string()).collect::<Vec<_>>());
        assert_eq!(names(b"load,node=n1 cpu=1\nload,node=M\xfcller cpu=2\r\nload,node=n3 cpu=3"), Ok(["n1", "", "n3"].map(Into::into).to_vec()));
        assert_eq!(names(b"load,node=n1 cpu=1\nload,node=n2\0 cpu=2"), Ok(["n1", ""].map(Into::into).to_vec()));
        assert_eq!(names(b"# only a comment\n\xff"), Ok(vec![String::new()]));
        // Two bytes for each sign. Not one of its lines is text.
        let wide: Vec<u8> = "\u{feff}load,node=n1 cpu=1\nload,node=n2 cpu=2\n".encode_utf16().flat_map(u16::to_le_bytes).collect();
        assert_eq!(names(&wide), Err(Failure::NoText));
        assert_eq!(format(&["node"]).said(b"\xff\nload error=\"timeout\""), Some(Failure::SaidNoAnswer));
    }

    #[test]
    fn a_name_can_have_several_parts_but_never_be_two_names() {
        let thing = |text: &str| format(&["user", "node"]).read(text.as_bytes()).unwrap().lines[0].thing.to_string();
        assert_eq!(thing("load,node=n,user=u cpu=1"), "u / n");
        assert_eq!(thing(r"load,node=n\ /\ m,user=u cpu=1"), "");
        assert_eq!(thing("load,node=n cpu=1"), "");
    }

    #[test]
    fn the_script_can_say_why() {
        assert_eq!(read(r#"load,node=n1 error="auth""#), Ok(vec![Line { why: Some(Kind::SaidRefused), ..line("n1", NotThere, NotThere) }]));
        assert_eq!(read("load,node=n1,error=timeout cpu=1").unwrap()[0].why, Some(Kind::SaidNoAnswer));
        // A word that we do not know says nothing.
        assert_eq!(read(r#"load,node=n1 error="no",cpu=1"#), Ok(vec![line("n1", N(10), NotThere)]));
        // About all of the answer.
        assert_eq!(read(r#"load error="auth""#), Err(Failure::SaidRefused));
        assert_eq!(read(r#"load error="busy",retry=60i"#), Err(Failure::SaidBusy { after: Some(60) }));
        assert_eq!(read("load error=\"busy\"\nload,node=n1 cpu=1").unwrap().len(), 2);
        assert_eq!(format(&["node"]).said(b"load,node=n1 cpu=1\nload error=\"timeout\""), Some(Failure::SaidNoAnswer));
    }
}
