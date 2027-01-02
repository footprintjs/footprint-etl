//! What could the settings for these lines be? Somebody who knows the systems looks it over. That is easier than writing it.
use super::Database;
use super::habits::habits;
use crate::ask::number;
use std::collections::{BTreeMap, BTreeSet};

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
    /// So many different things there were.
    pub things: usize,
    /// Those who have not come for longer than the script may take to come again. They would be missing now.
    pub left: Vec<String>,
    /// Those who came for the first time when the script had already come for as long as that.
    pub joined: Vec<String>,
}
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Number {
    pub name: String,
    pub decimals: u32,
    /// Everybody had it each time. Whoever expects one that is not would miss it although nothing is wrong.
    pub is_always_there: bool,
}
/// What a script sent in one of its rounds, in as many pieces as you like.
pub struct Sent<'a> {
    /// When it came, in thousandths of a second.
    pub came: i64,
    pub texts: Vec<&'a [u8]>,
}
/// More decimals are seldom meant.
const MOST_DECIMALS: u32 = 3;
/// Labels with one of these words in them are mostly names.
const LIKE_A_NAME: [&str; 8] = ["name", "node", "host", "id", "serial", "address", "system", "device"];

#[derive(Default)]
struct Seen {
    /// Each combination of labels once.
    series: BTreeSet<Vec<(String, String)>>,
    /// Nothing: at least once it was no number.
    fields: BTreeMap<String, Option<u32>>,
}

/// `rounds`: what one script has sent to this database, the oldest first. `late_after`: when nothing has come for so long, it is missing.
pub fn propose(database: &dyn Database, rounds: &[Sent], late_after: i64) -> Vec<Proposal> {
    let mut all: BTreeMap<String, Seen> = BTreeMap::new();
    for text in rounds.iter().flat_map(|round| &round.texts) {
        // A text of which nothing can be read says nothing about the others.
        let _ = database.read(text, None, &mut |row| {
            let Some(row) = row.filter(|row| row.is_whole) else { return };
            let seen = all.entry(row.name.into_owned()).or_default();
            let mut labels: Vec<_> = row.labels.into_iter().map(|(label, value)| (label.into_owned(), value.into_owned())).collect();
            labels.sort();
            seen.series.insert(labels);
            for (field, value) in row.fields {
                let now = value.number.filter(|text| number(text, 0).is_some()).map(|text| decimals(&text));
                let before = seen.fields.entry(field.into_owned()).or_insert(now);
                *before = before.zip(now).map(|(before, now)| before.max(now));
            }
        });
    }
    let named: BTreeMap<String, Vec<String>> = all.iter().map(|(line, seen)| (line.clone(), names(&seen.series))).collect();
    let mut habits = habits(database, rounds, &named);
    let (first, last) = (rounds.first().map_or(0, |round| round.came), rounds.last().map_or(0, |round| round.came));
    all.into_iter().map(|(line, seen)| {
        let habit = habits.remove(&line).unwrap_or_default();
        let (numbers, texts): (Vec<_>, Vec<_>) = seen.fields.into_iter().partition(|(_, decimals)| decimals.is_some());
        Proposal {
            thing_from: named[&line].clone(),
            things: habit.things.len(),
            left: habit.who(|(_, newest)| last - newest > late_after),
            joined: habit.who(|(begun, _)| begun - first > late_after),
            fields: numbers.into_iter().map(|(name, decimals)| Number { is_always_there: habit.is_always_there(&name), decimals: decimals.unwrap_or(0), name }).collect(),
            texts: texts.into_iter().map(|(name, _)| name).collect(),
            line,
        }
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
fn names(series: &BTreeSet<Vec<(String, String)>>) -> Vec<String> {
    let Some(first) = series.first() else { return vec![] };
    let mut labels: Vec<&str> = first.iter().map(|(label, _)| label.as_str()).filter(|label| series.iter().all(|s| value(s, label).is_some())).collect();
    let count = |names: &[&str]| series.iter().map(|s| names.iter().map(|name| value(s, name)).collect::<Vec<_>>()).collect::<BTreeSet<_>>().len();
    let is_like_a_name = |label: &str| LIKE_A_NAME.iter().any(|word| label.to_lowercase().contains(word));
    // Those with the most different values say the most about who it is.
    labels.sort_by_key(|label| (!is_like_a_name(label), std::cmp::Reverse(count(&[label])), *label));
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

    fn of(text: &str) -> Vec<(String, String, String, String, usize)> {
        let fields = |p: &Proposal| p.fields.iter().map(|n| format!("{}:{}", n.name, n.decimals)).collect::<Vec<_>>().join(",");
        propose(&crate::adapters::Influx, &[Sent { came: 0, texts: vec![text.as_bytes()] }], 1).iter().map(|p| (p.line.clone(), p.thing_from.join(","), fields(p), p.texts.join(","), p.things)).collect()
    }
    fn one(line: &str, names: &str, fields: &str, texts: &str, things: usize) -> (String, String, String, String, usize) {
        (line.into(), names.into(), fields.into(), texts.into(), things)
    }

    #[test]
    fn the_fewest_labels_that_tell_everybody_apart_are_the_name() {
        assert_eq!(of("d,site=x,node=a free=1i,state=\"ok\" 5\nd,site=x,node=b free=2.25,hot=t\n# no\nnonsense"), [one("d", "node", "free:2,hot:0", "state", 2)]);
        // One alone is not enough, and a label that is always the same says nothing.
        let pairs = "d,site=x,port=1,node=a v=1\nd,site=x,port=2,node=a v=1\nd,site=x,port=1,node=b v=1";
        assert_eq!(of(pairs), [one("d", "node,port", "v:0", "", 3)]);
        // Both would do. The one that sounds like a name is better.
        assert_eq!(of("d,colour=red,host=a v=1\nd,colour=blue,host=b v=1"), [one("d", "host", "v:0", "", 2)]);
        // Not everybody has this label.
        assert_eq!(of("d,host=a,zone=1 v=1\nd,host=b v=1"), [one("d", "host", "v:0", "", 2)]);
    }

    #[test]
    fn a_field_that_was_once_no_number_is_a_text() {
        assert_eq!(of("d,n=a v=1,w=1\nd,n=a v=\"none\",w=1.5000"), [one("d", "n", "w:1", "v", 1)]);
        assert_eq!(of("d,n=a v=\"none\",w=1\nd,n=a v=1,w=1"), [one("d", "n", "w:0", "v", 1)]);
        assert_eq!(of("d,n=a v=1.23456789,w=1e-9"), [one("d", "n", "v:3,w:0", "", 1)]);
        assert_eq!(of("all v=1\nb,n=a v=2"), [one("all", "", "v:0", "", 0), one("b", "n", "v:0", "", 1)]);
        assert_eq!(of(""), []);
    }

    /// Of the lines named `d`: the numbers that were always there, who has left, and who joined. A round comes every minute, and after two
    /// minutes and a half its things are missing.
    fn shows(rounds: &[&[&str]]) -> [String; 3] {
        let rounds: Vec<Sent> = rounds.iter().enumerate().map(|(n, texts)| Sent { came: n as i64 * 60_000, texts: texts.iter().map(|text| text.as_bytes()).collect() }).collect();
        let found = propose(&crate::adapters::Influx, &rounds, 150_000);
        let d = found.iter().find(|p| p.line == "d").unwrap();
        [d.fields.iter().filter(|n| n.is_always_there).map(|n| n.name.as_str()).collect::<Vec<_>>().join(","), d.left.join(","), d.joined.join(",")]
    }

    /// Finding: a system that never had a number was reported as missing it, although nothing was wrong.
    #[test]
    fn a_number_that_was_missing_once_is_not_always_there() {
        assert_eq!(shows(&[&["d,n=a v=1,w=1\nd,n=b v=1"]])[0], "v");
        // It was there at first, and then it was not. An earlier round does not help later either.
        assert_eq!(shows(&[&["d,n=a v=1,w=1"], &["d,n=a v=1"]])[0], "v");
        assert_eq!(shows(&[&["d,n=a v=1"], &["d,n=a v=1,w=1"]])[0], "v");
        // One line for each number, and the second half in a second piece: together they are one round.
        assert_eq!(shows(&[&["d,n=a v=1\nd,n=a w=1"], &["d,n=a v=1", "d,n=a w=1"]])[0], "v,w");
        // Whoever does not come at all does not say what the others have. And other lines have nothing to do with it.
        assert_eq!(shows(&[&["d,n=a v=1\nd,n=b v=1"], &["d,n=a v=1\ne,n=b w=1"]])[0], "v");
        assert_eq!(shows(&[&["d,n=a v=1\nd,n=b w=1"]])[0], "");
    }

    #[test]
    fn who_has_left_and_who_joined_goes_by_the_time_after_which_they_are_missing() {
        let (ab, a, ac) = (&["d,n=a v=1\nd,n=b v=1"][..], &["d,n=a v=1"][..], &["d,n=a v=1", "d,n=c v=1"][..]);
        assert_eq!(shows(&[ab, a, a])[1..], ["", ""]);
        assert_eq!(shows(&[ab, a, a, a])[1..], ["b", ""]);
        // Away for a while and there again: that was a gap, and nobody has left.
        assert_eq!(shows(&[ab, a, a, a, ab])[1..], ["", ""]);
        assert_eq!(shows(&[a, a, ac])[1..], ["", ""]);
        assert_eq!(shows(&[a, a, a, ac])[1..], ["", "c"]);
        // A name of two labels, as the looks write it.
        assert_eq!(shows(&[&["d,n=a,p=1 v=1\nd,n=a,p=2 v=1\nd,n=b,p=1 v=1"], &["d,n=a,p=1 v=1"], &["d,n=a,p=1 v=1"], &["d,n=a,p=1 v=1"]])[1], "a / 2,b / 1");
    }
}
