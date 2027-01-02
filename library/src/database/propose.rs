//! What could the settings for these lines be? Somebody who knows the systems looks it over. That is easier than writing it.
use super::{Database, Sent};
use crate::ask::number;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Proposal {
    /// The name that these lines begin with.
    pub line: String,
    /// The fewest labels that tell all of them apart. Empty: they have no label, so nobody can know whom they are about.
    pub thing_from: Vec<String>,
    /// Labels that would make more things, and that are left out because they change like the number of a version. Mostly empty.
    pub changing: Option<Changing>,
    /// The fields that are mostly numbers.
    pub fields: Vec<Number>,
    /// The other fields. We save only numbers.
    pub texts: Vec<Text>,
}
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Changing {
    pub labels: Vec<String>,
    /// So many things there are without them, and so many there would be.
    pub without: usize,
    pub with: usize,
}
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Number {
    pub name: String,
    pub decimals: u32,
}
/// A field of which at least half of the values are no numbers that we can save.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Text {
    pub name: String,
    /// So often it was a number, and so often it came.
    pub numbers: usize,
    pub of: usize,
}
/// More decimals are seldom meant.
const MOST_DECIMALS: u32 = 3;
/// Labels with one of these words in them are mostly names.
const LIKE_A_NAME: [&str; 8] = ["name", "node", "host", "id", "serial", "address", "system", "device"];

type Labels = Vec<(String, String)>;
#[derive(Default)]
struct Seen {
    /// Each combination of labels once, and the rounds in which it came.
    series: BTreeMap<Labels, BTreeSet<usize>>,
    fields: BTreeMap<String, Field>,
}
#[derive(Default)]
struct Field {
    numbers: usize,
    of: usize,
    decimals: u32,
}

/// `rounds`: what one script has sent to this database.
pub fn propose(database: &dyn Database, rounds: &[Sent]) -> Vec<Proposal> {
    let mut all: BTreeMap<String, Seen> = BTreeMap::new();
    for (round, (text, times)) in rounds.iter().enumerate().flat_map(|(n, round)| round.texts.iter().map(move |text| (n, *text))) {
        // A text of which nothing can be read says nothing about the others.
        let _ = database.read(text, Some(times), &mut |row| {
            let Some(row) = row.filter(|row| row.is_whole) else { return };
            let seen = all.entry(row.name.into_owned()).or_default();
            let mut labels: Labels = row.labels.into_iter().map(|(label, value)| (label.into_owned(), value.into_owned())).collect();
            labels.sort();
            seen.series.entry(labels).or_default().insert(round);
            for (field, value) in row.fields {
                let field = seen.fields.entry(field.into_owned()).or_default();
                field.of += 1;
                if let Some(text) = value.number.filter(|text| number(text, 0).is_some()) {
                    (field.numbers, field.decimals) = (field.numbers + 1, field.decimals.max(decimals(&text)));
                }
            }
        });
    }
    all.into_iter().map(|(line, seen)| {
        let (thing_from, changing) = names(&seen.series);
        // One word in place of a number does not make a text of it. The looks say so when it happens.
        let (numbers, texts): (Vec<_>, Vec<_>) = seen.fields.into_iter().partition(|(_, field)| field.numbers * 2 > field.of);
        let fields = numbers.into_iter().map(|(name, field)| Number { name, decimals: field.decimals }).collect();
        Proposal { line, thing_from, changing, fields, texts: texts.into_iter().map(|(name, field)| Text { name, numbers: field.numbers, of: field.of }).collect() }
    }).collect()
}
fn decimals(text: &str) -> u32 {
    let front = text.split(['e', 'E']).next().unwrap_or(text);
    let after = front.split_once('.').map_or("", |(_, after)| after).trim_end_matches('0').len();
    u32::try_from(after).unwrap_or(MOST_DECIMALS).min(MOST_DECIMALS)
}
fn value<'a>(labels: &'a [(String, String)], name: &str) -> Option<&'a str> {
    labels.iter().find(|(label, _)| label == name).map(|(_, value)| value.as_str())
}

/// Only labels that every line has. First one alone, then two and three together, and then all of them.
///
/// Two lines with other labels are about two things. There is one way out of that, and the lines have to prove it: see [`changes`].
/// Somebody who is two things for us is said to be gone one day. But two who are one thing for us would never be missed.
fn names(series: &BTreeMap<Labels, BTreeSet<usize>>) -> (Vec<String>, Option<Changing>) {
    let Some(first) = series.keys().next() else { return (vec![], None) };
    let mut labels: Vec<&str> = first.iter().map(|(label, _)| label.as_str()).filter(|label| series.keys().all(|s| value(s, label).is_some())).collect();
    let different = |label: &str| series.keys().map(|s| value(s, label)).collect::<BTreeSet<_>>().len();
    // Those with the most different values say the most about who it is.
    labels.sort_by_cached_key(|label| (is_a_version(label), !is_like_a_name(label), std::cmp::Reverse(different(label)), *label));
    let of = |names: &[&str], labels: &Labels| names.iter().map(|name| value(labels, name).unwrap_or_default().to_owned()).collect::<Vec<_>>();
    // Everybody by all of their labels, each with the rounds in which they came.
    let mut all: BTreeMap<Vec<String>, BTreeSet<usize>> = BTreeMap::new();
    for (one, rounds) in series {
        all.entry(of(&labels, one)).or_default().extend(rounds);
    }
    for size in 1..=3.min(labels.len()) {
        for names in groups(&(0..labels.len()).collect::<Vec<_>>(), size) {
            let mut things: BTreeMap<Vec<&str>, Vec<(&Vec<String>, &BTreeSet<usize>)>> = BTreeMap::new();
            for (one, rounds) in &all {
                things.entry(names.iter().map(|n| one[*n].as_str()).collect()).or_default().push((one, rounds));
            }
            let is_same = |n: &usize| things.values().all(|those| those.iter().all(|(one, _)| one[*n] == those[0].0[*n]));
            let others: Vec<&str> = (0..labels.len()).filter(|n| !is_same(n)).map(|n| labels[n]).collect();
            if others.is_empty() || !others.iter().any(|label| is_like_a_name(label)) && changes(things.values().map(|those| those.iter().map(|(_, rounds)| *rounds).collect())) {
                let changing = (!others.is_empty()).then(|| Changing { labels: others.into_iter().map(Into::into).collect(), without: things.len(), with: all.len() });
                return (names.into_iter().map(|n| labels[n].into()).collect(), changing);
            }
        }
    }
    (labels.into_iter().map(Into::into).collect(), None)
}
/// The number of a version is no name, although two things can have two of them: it changes from one round to the next, and an old one does
/// not come back. Whoever takes turns with others does come back. And most of the old ones have to have been there for at least two rounds.
/// Otherwise they can be systems of which each has come once so far.
///
/// `things`: for each thing the rounds of each of its different labels.
fn changes<'a>(things: impl Iterator<Item = Vec<&'a BTreeSet<usize>>>) -> bool {
    let (mut old, mut stayed) = (0, 0);
    for mut all in things {
        all.sort_by_key(|rounds| rounds.first());
        if all.windows(2).any(|two| two[0].last() >= two[1].first()) {
            return false;
        }
        let before = &all[..all.len() - 1];
        (old, stayed) = (old + before.len(), stayed + before.iter().filter(|rounds| rounds.len() > 1).count());
    }
    stayed * 2 > old
}
fn is_like_a_name(label: &str) -> bool {
    let label = label.to_lowercase();
    LIKE_A_NAME.iter().any(|word| label.contains(word)) && !is_a_version(&label)
}
fn is_a_version(label: &str) -> bool {
    label.to_lowercase().contains("version")
}
/// All groups of this size, in the order of the labels.
fn groups(labels: &[usize], size: usize) -> Vec<Vec<usize>> {
    if size == 0 {
        return vec![vec![]];
    }
    let begin = |at: usize| groups(&labels[at + 1..], size - 1).into_iter().map(move |rest| [vec![labels[at]], rest].concat());
    (0..labels.len()).flat_map(begin).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What one round says: the line, its names, its numbers with their decimals, and its other fields.
    fn of(text: &str) -> Vec<(String, String, String, String)> {
        in_rounds(&[text])
    }
    fn in_rounds(texts: &[&str]) -> Vec<(String, String, String, String)> {
        let rounds: Vec<Sent> = texts.iter().map(|text| Sent { came: 0, texts: vec![(text.as_bytes(), "ns")] }).collect();
        let fields = |p: &Proposal| p.fields.iter().map(|n| format!("{}:{}", n.name, n.decimals)).collect::<Vec<_>>().join(",");
        let texts = |p: &Proposal| p.texts.iter().map(|text| text.name.as_str()).collect::<Vec<_>>().join(",");
        propose(&crate::adapters::Influx, &rounds).iter().map(|p| (p.line.clone(), p.thing_from.join(","), fields(p), texts(p))).collect()
    }
    fn one(line: &str, names: &str, fields: &str, texts: &str) -> (String, String, String, String) {
        (line.into(), names.into(), fields.into(), texts.into())
    }

    #[test]
    fn the_fewest_labels_that_tell_everybody_apart_are_the_name() {
        assert_eq!(of("d,site=x,node=a free=1i,state=\"ok\" 5\nd,site=x,node=b free=2.25,hot=t\n# no\nnonsense"), [one("d", "node", "free:2,hot:0", "state")]);
        // One alone is not enough, and a label that is always the same says nothing.
        let pairs = "d,site=x,port=1,node=a v=1\nd,site=x,port=2,node=a v=1\nd,site=x,port=1,node=b v=1";
        assert_eq!(of(pairs), [one("d", "node,port", "v:0", "")]);
        // Both would do. The one that sounds like a name is better.
        assert_eq!(of("d,colour=red,host=a v=1\nd,colour=blue,host=b v=1"), [one("d", "host", "v:0", "")]);
        // Not everybody has this label.
        assert_eq!(of("d,host=a,zone=1 v=1\nd,host=b v=1"), [one("d", "host", "v:0", "")]);
    }

    /// Finding: one word among 26 numbers, and the number was left out for everybody.
    #[test]
    fn a_field_is_what_most_of_its_values_are() {
        assert_eq!(of("d,n=a v=1,w=1\nd,n=a v=\"none\",w=1.5000"), [one("d", "n", "w:1", "v")]);
        assert_eq!(of("d,n=a v=\"none\",w=1\nd,n=a v=1,w=1\nd,n=a v=2.5"), [one("d", "n", "v:1,w:0", "")]);
        assert_eq!(of("d,n=a v=1.23456789,w=1e-9"), [one("d", "n", "v:3,w:0", "")]);
        assert_eq!(of("all v=1\nb,n=a v=2"), [one("all", "", "v:0", ""), one("b", "n", "v:0", "")]);
        assert_eq!(of(""), []);
        // It is a number, but none that we can save.
        let rounds = [Sent { came: 0, texts: vec![(b"d,n=a v=1e300,w=1,x=1\nd,n=a v=1e300,w=1,x=\"no\"", "ns")] }];
        let text = |name: &str, numbers| Text { name: name.into(), numbers, of: 2 };
        assert_eq!(propose(&crate::adapters::Influx, &rounds)[0].texts, [text("v", 0), text("x", 1)]);
    }

    /// The names, and what was left out of them, with both counts. `rounds`: the lines of each round, with `;` between them.
    fn named(rounds: &[&str]) -> String {
        let texts: Vec<String> = rounds.iter().map(|text| text.split(';').map(|labels| format!("d,{labels} v=1")).collect::<Vec<_>>().join("\n")).collect();
        let rounds: Vec<Sent> = texts.iter().map(|text| Sent { came: 0, texts: vec![(text.as_bytes(), "ns")] }).collect();
        let found = propose(&crate::adapters::Influx, &rounds).remove(0);
        let changing = found.changing.map(|c| format!(" without {} {}/{}", c.labels.join(","), c.without, c.with));
        format!("{}{}", found.thing_from.join(","), changing.unwrap_or_default())
    }
    /// Finding: after an update each system had a new version, and so it was somebody else.
    #[test]
    fn what_changes_for_good_is_no_part_of_the_name() {
        let (before, after) = ("host=a,version=1;host=b,version=1", "host=a,version=2;host=b,version=1");
        assert_eq!(named(&[before, before, after]), "host without version 2/3");
        // Two labels can change together, and one after the other.
        assert_eq!(named(&["host=a,build=7,version=1", "host=a,build=7,version=1", "host=a,build=8,version=2", "host=a,build=8,version=2", "host=a,build=9,version=2"]), "host without build,version 1/3");
        // Twice in the same round: then it does tell two apart.
        assert_eq!(named(&[before, before, &format!("{before};{after}")]), "host,version");
        // The version before the update was there once, so nobody knows that it is one. With a few more systems it is known.
        assert_eq!(named(&[before, after]), "host,version");
        let some = |versions: [u8; 3]| ["a", "b", "c"].iter().zip(versions).map(|(host, version)| format!("host={host},version={version}")).collect::<Vec<_>>().join(";");
        assert_eq!(named(&[&some([1, 1, 1]), &some([2, 1, 1]), &some([2, 2, 2])]), "host without version 3/6");
        assert_eq!(named(&[&some([1, 1, 1]), &some([2, 2, 1]), &some([2, 2, 2])]), "host,version");
        // Half of the old ones are not most of them.
        assert_eq!(named(&[before, after, "host=a,version=2;host=b,version=2"]), "host,version");
        // Only one comes at a time. The label with the most different values says who it is.
        assert_eq!(named(&["host=a,id=1", "host=a,id=2", "host=b,id=3"]), "id");
    }
    /// Finding: three systems that came one after the other were one thing. Two of them could die, and nobody heard of it.
    #[test]
    fn whoever_takes_turns_is_not_the_same_one() {
        let shelves = |rack: &str| format!("rack={rack},shelf=s0;rack={rack},shelf=s1");
        assert_eq!(named(&["a", "b", "c", "a", "b", "c"].map(shelves).each_ref().map(String::as_str)), "rack,shelf");
        // Each of them stays for two rounds. But they come back.
        assert_eq!(named(&["a", "a", "b", "b", "a", "a"].map(shelves).each_ref().map(String::as_str)), "rack,shelf");
        // So far each has come once. Nobody knows whether they come back.
        assert_eq!(named(&["a", "b", "c"].map(shelves).each_ref().map(String::as_str)), "rack,shelf");
        // One of them takes turns, and the other has a new version.
        assert_eq!(named(&["p=0,x=1;p=1,x=1", "p=0,x=1;p=1,x=1", "p=0,x=2;p=1,x=2", "p=0,x=2;p=1,x=1"]), "x,p".split(',').rev().collect::<Vec<_>>().join(","));
        // What sounds like a name is one, also when the old one never comes back: one host has died, and another has its disks.
        assert_eq!(named(&["host=a,disk=0", "host=a,disk=0", "host=b,disk=0"]), "host");
        assert_eq!(named(&["host=a,disk=0;host=a,disk=1", "host=a,disk=0;host=a,disk=1", "host=b,disk=0;host=b,disk=1"]), "host,disk");
        assert_eq!(named(&["disk=0,os_version_id=1", "disk=0,os_version_id=1", "disk=0,os_version_id=2"]), "disk without os_version_id 1/2");
    }
    #[test]
    fn a_label_that_only_some_lines_have_is_no_name() {
        assert_eq!(named(&["disk=0,host=a;disk=1"]), "disk");
        assert_eq!(named(&["disk=1;disk=0,host=a"]), "disk");
    }
}
