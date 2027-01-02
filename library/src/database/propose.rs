//! What could the settings for these lines be? Somebody who knows the systems looks it over. That is easier than writing it.
use super::{Database, Sent};
use crate::ask::number;
use std::collections::{BTreeMap, BTreeSet, HashMap};

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Proposal {
    /// The name that these lines begin with.
    pub line: String,
    /// The fewest labels that tell all of them apart. Empty: they have no label, so nobody can know whom they are about.
    pub thing_from: Vec<String>,
    /// The fields with numbers.
    pub fields: Vec<Number>,
    /// The other fields. We save only numbers.
    pub texts: Vec<String>,
}
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Number {
    pub name: String,
    pub decimals: u32,
}
/// More decimals are seldom meant.
const MOST_DECIMALS: u32 = 3;
/// Labels with one of these words in them are mostly names.
const LIKE_A_NAME: [&str; 8] = ["name", "node", "host", "id", "serial", "address", "system", "device"];

type Labels = Vec<(String, String)>;
#[derive(Default)]
struct Seen {
    /// Each combination of labels once, with its number.
    series: BTreeMap<Labels, usize>,
    /// In which round was which of them?
    rounds: BTreeSet<(usize, usize)>,
    /// Nothing: at least once it was no number.
    fields: BTreeMap<String, Option<u32>>,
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
            let next = seen.series.len();
            seen.rounds.insert((round, *seen.series.entry(labels).or_insert(next)));
            for (field, value) in row.fields {
                let now = value.number.filter(|text| number(text, 0).is_some()).map(|text| decimals(&text));
                let before = seen.fields.entry(field.into_owned()).or_insert(now);
                *before = before.zip(now).map(|(before, now)| before.max(now));
            }
        });
    }
    all.into_iter().map(|(line, seen)| {
        let thing_from = names(&seen.series, &seen.rounds);
        let (numbers, texts): (Vec<_>, Vec<_>) = seen.fields.into_iter().partition(|(_, decimals)| decimals.is_some());
        let fields = numbers.into_iter().map(|(name, decimals)| Number { name, decimals: decimals.unwrap_or(0) }).collect();
        Proposal { line, thing_from, fields, texts: texts.into_iter().map(|(name, _)| name).collect() }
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
/// They have to tell apart who comes in the same round. Whatever changes from one round to the next, like the number of a version, makes
/// nobody somebody else.
fn names(series: &BTreeMap<Labels, usize>, rounds: &BTreeSet<(usize, usize)>) -> Vec<String> {
    let Some(first) = series.keys().next() else { return vec![] };
    let mut labels: Vec<&str> = first.iter().map(|(label, _)| label.as_str()).filter(|label| series.keys().all(|s| value(s, label).is_some())).collect();
    let different = |label: &str| series.keys().map(|s| value(s, label)).collect::<BTreeSet<_>>().len();
    let is_like_a_name = |label: &str| LIKE_A_NAME.iter().any(|word| label.to_lowercase().contains(word));
    // Those with the most different values say the most about who it is.
    labels.sort_by_cached_key(|label| (!is_like_a_name(label), std::cmp::Reverse(different(label)), *label));
    // So many come with these names, all rounds together.
    let count = |names: &[&str]| {
        let (mut known, mut of) = (HashMap::new(), vec![0; series.len()]);
        for (labels, n) in series {
            let next = known.len();
            of[*n] = *known.entry(names.iter().map(|name| value(labels, name)).collect::<Vec<_>>()).or_insert(next);
        }
        let mut all: Vec<(usize, usize)> = rounds.iter().map(|(round, n)| (*round, of[*n])).collect();
        all.sort_unstable();
        all.dedup();
        all.len()
    };
    let most = count(&labels);
    for size in 1..=3.min(labels.len()) {
        if let Some(found) = groups(&labels, size).into_iter().find(|names| count(names) == most) {
            return found.into_iter().map(Into::into).collect();
        }
    }
    labels.into_iter().map(Into::into).collect()
}
/// All groups of this size, in the order of the labels.
fn groups<'a>(labels: &[&'a str], size: usize) -> Vec<Vec<&'a str>> {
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
        propose(&crate::adapters::Influx, &rounds).iter().map(|p| (p.line.clone(), p.thing_from.join(","), fields(p), p.texts.join(","))).collect()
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

    #[test]
    fn a_field_that_was_once_no_number_is_a_text() {
        assert_eq!(of("d,n=a v=1,w=1\nd,n=a v=\"none\",w=1.5000"), [one("d", "n", "w:1", "v")]);
        assert_eq!(of("d,n=a v=\"none\",w=1\nd,n=a v=1,w=1"), [one("d", "n", "w:0", "v")]);
        assert_eq!(of("d,n=a v=1.23456789,w=1e-9"), [one("d", "n", "v:3,w:0", "")]);
        assert_eq!(of("all v=1\nb,n=a v=2"), [one("all", "", "v:0", ""), one("b", "n", "v:0", "")]);
        assert_eq!(of(""), []);
    }

    /// Finding: after an update each system had a new version, and so it was somebody else.
    #[test]
    fn what_changes_from_round_to_round_is_no_part_of_the_name() {
        let names = |rounds: &[&str]| in_rounds(rounds).remove(0).1;
        let (before, after) = ("d,host=a,version=1 v=1\nd,host=b,version=1 v=1", "d,host=a,version=2 v=1\nd,host=b,version=1 v=1");
        assert_eq!(names(&[before, after]), "host");
        // Twice in the same round: then it does tell two apart.
        assert_eq!(names(&[&format!("{before}\n{after}")]), "host,version");
        // Only one comes at a time. The label with the most different values says who it is.
        assert_eq!(names(&["d,host=a,id=1 v=1", "d,host=a,id=2 v=1", "d,host=b,id=3 v=1"]), "id");
    }
}
