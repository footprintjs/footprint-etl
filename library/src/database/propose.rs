//! What could the settings for these lines be? Somebody who knows the systems looks it over. That is easier than writing it.
use super::habits::moments;
use super::{Database, Sent};
use crate::ask::number;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Proposal {
    /// The name that these lines begin with.
    pub line: String,
    /// The fewest labels that tell all of them apart. Empty: they have no label, so nobody can know whom they are about.
    pub thing_from: Vec<String>,
    /// The numbers of versions, which are left out of that. Mostly there are none.
    pub version: Option<Changing>,
    /// Labels that are in the name, and nobody can know whether they belong there: two things that are told apart only by them never came in
    /// the same round. Those can be two systems that take turns, or one whose label has changed.
    pub perhaps: Option<Changing>,
    /// Labels that only some of the lines have, so they are in no name.
    pub only_some: Vec<String>,
    /// The fields that are mostly numbers.
    pub fields: Vec<Number>,
    /// The other fields. We save only numbers.
    pub texts: Vec<Text>,
}
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Changing {
    pub labels: Vec<String>,
    /// The name without them.
    pub thing_from: Vec<String>,
    /// So many things there are without them, and so many with them.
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

/// `rounds`: what one script has sent to this database. `pace`: how often it comes, and after how long it is late.
pub fn propose(database: &dyn Database, rounds: &[Sent], pace: (i64, i64)) -> Vec<Proposal> {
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
    let at = moments(rounds, pace);
    all.into_iter().map(|(line, seen)| {
        let (series, only_some) = Labelled::of(&seen.series);
        let (thing_from, version, perhaps) = names(&series, &at, pace);
        // One word in place of a number does not make a text of it. The looks say so when it happens.
        let (numbers, texts): (Vec<_>, Vec<_>) = seen.fields.into_iter().partition(|(_, field)| field.numbers * 2 > field.of);
        let fields = numbers.into_iter().map(|(name, field)| Number { name, decimals: field.decimals }).collect();
        Proposal { line, thing_from, version, perhaps, only_some, fields, texts: texts.into_iter().map(|(name, field)| Text { name, numbers: field.numbers, of: field.of }).collect() }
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

/// Who is who? Two lines with other labels are about two things, and the fewest labels that tell all of them apart are the name. Somebody who
/// is two things for us is said to be gone one day, and somebody hears of that. But two who are one thing for us would never be missed. And
/// lines cannot prove that two are one. So there is only one way out: a label that says itself that it is a version, see [`is_replaced`].
///
/// Of another label that could be one it is only said, for somebody who knows. Not of one that sounds like a name.
struct Labelled<'a> {
    labels: Vec<&'a str>,
    /// Everybody by all of these labels, each with the rounds in which they came.
    all: BTreeMap<Vec<String>, BTreeSet<usize>>,
}
impl<'a> Labelled<'a> {
    /// Only labels that every line has. The others: those that are only in some.
    fn of(series: &'a BTreeMap<Labels, BTreeSet<usize>>) -> (Self, Vec<String>) {
        let every: BTreeSet<&str> = series.keys().flatten().map(|(label, _)| label.as_str()).collect();
        let (mut labels, some): (Vec<&str>, Vec<&str>) = every.into_iter().partition(|label| series.keys().all(|one| value(one, label).is_some()));
        let different = |label: &str| series.keys().map(|one| value(one, label)).collect::<BTreeSet<_>>().len();
        // Those with the most different values say the most about who it is.
        labels.sort_by_cached_key(|label| (sounds_like_a_version(label), !is_like_a_name(label), std::cmp::Reverse(different(label)), *label));
        let mut all: BTreeMap<Vec<String>, BTreeSet<usize>> = BTreeMap::new();
        for (one, rounds) in series {
            all.entry(labels.iter().map(|label| value(one, label).unwrap_or_default().to_owned()).collect()).or_default().extend(rounds);
        }
        (Self { labels, all }, some.into_iter().map(Into::into).collect())
    }
    /// The first name of so many labels with which all are told apart, or nearly: `may_be_one` gets the labels that would tell more of them
    /// apart, and for each thing the rounds of all that it would be then. First one label alone, then two and three together.
    fn named(&self, most: usize, may_be_one: impl Fn(&[String], &[&str], &[Vec<&BTreeSet<usize>>]) -> bool) -> Option<Changing> {
        // The number of a version alone is no name, unless there is nothing else.
        let least = self.labels.iter().filter(|label| !sounds_like_a_version(label)).count().max(1);
        let all: Vec<usize> = (0..self.labels.len()).collect();
        // Versions stand at the end, and each group begins with its first label.
        (1..=most.min(all.len())).flat_map(|size| groups(&all, size)).filter(|names| names[0] < least).find_map(|names| {
            let mut things: BTreeMap<Vec<&str>, Vec<(&Vec<String>, &BTreeSet<usize>)>> = BTreeMap::new();
            for (one, rounds) in &self.all {
                things.entry(names.iter().map(|n| one[*n].as_str()).collect()).or_default().push((one, rounds));
            }
            let is_same = |n: &usize| things.values().all(|those| those.iter().all(|(one, _)| one[*n] == those[0].0[*n]));
            let others: Vec<&str> = (0..self.labels.len()).filter(|n| !is_same(n)).map(|n| self.labels[n]).collect();
            let rounds: Vec<Vec<&BTreeSet<usize>>> = things.values().map(|those| those.iter().map(|(_, rounds)| *rounds).collect()).collect();
            let thing_from: Vec<String> = names.into_iter().map(|n| self.labels[n].into()).collect();
            may_be_one(&thing_from, &others, &rounds).then(|| Changing { labels: others.into_iter().map(Into::into).collect(), thing_from, without: rounds.len(), with: self.all.len() })
        })
    }
}
/// So many labels make a name. With more of them it is all there are.
const MOST_LABELS: usize = 3;
/// Who it is, which versions are left out of that, and what somebody could leave out who knows more.
fn names(series: &Labelled, at: &[i64], pace: (i64, i64)) -> (Vec<String>, Option<Changing>, Option<Changing>) {
    let named = series.named(MOST_LABELS, |_, others, things| others.iter().all(|label| is_a_version(label)) && things.iter().all(|those| is_replaced(those, at, pace)));
    let (thing_from, version) = named.map_or_else(|| (series.labels.iter().map(|label| (*label).into()).collect(), None), |one| (one.thing_from.clone(), Some(one).filter(|one| !one.labels.is_empty())));
    let most = thing_from.len().min(MOST_LABELS);
    let is_left_out = |label: &str| version.as_ref().is_some_and(|version| version.labels.iter().any(|one| one == label));
    let perhaps = series.named(most, |names, others, things| {
        let is_another = names != thing_from && !names.iter().any(|label| is_left_out(label)) && !others.iter().all(|label| is_left_out(label));
        is_another && !others.iter().any(|label| is_like_a_name(label)) && things.iter().all(|those| never_met(those))
    });
    // What is left out already is no part of the guess, and the things are counted as they are now.
    let with = version.as_ref().map_or(series.all.len(), |version| version.without);
    let perhaps = perhaps.map(|one| Changing { labels: one.labels.iter().filter(|label| !is_left_out(label)).cloned().collect(), with, ..one });
    (thing_from, version, perhaps)
}
/// An old version does not come back. So each one has come more than once, and never again since the next one came. And by now it has been away
/// for longer than ever before, and for longer than it may be late. `at`: when the rounds were.
fn is_replaced(those: &[&BTreeSet<usize>], at: &[i64], (every, late_after): (i64, i64)) -> bool {
    let mut those = those.to_vec();
    those.sort_by_key(|rounds| rounds.first());
    those.windows(2).all(|two| {
        let times: Vec<i64> = two[0].iter().map(|round| at[*round]).collect();
        let longest = times.windows(2).map(|two| two[1] - two[0]).max();
        two[0].last() < two[1].first() && longest.is_some_and(|longest| at[at.len() - 1] - times[times.len() - 1] > longest.max(every) + late_after - every)
    })
}
/// No two of them were in the same round.
fn never_met(those: &[&BTreeSet<usize>]) -> bool {
    those.iter().map(|rounds| rounds.len()).sum::<usize>() == those.iter().copied().flatten().collect::<BTreeSet<_>>().len()
}
fn is_like_a_name(label: &str) -> bool {
    let label = label.to_lowercase();
    LIKE_A_NAME.iter().any(|word| label.contains(word)) && !sounds_like_a_version(&label)
}
const VERSIONS: [&str; 3] = ["version", "firmware", "revision"];
/// Such a label stands at the end of a name. That is only the order, and nothing is left out because of it. So `osversion` is one, too.
fn sounds_like_a_version(label: &str) -> bool {
    let label = label.to_lowercase();
    VERSIONS.iter().any(|word| label.contains(word))
}
/// Only such a label can be left out. One of its words says so: `os_version`, `fw-revision`, `OSVersion`. But a `conversion` is something else.
fn is_a_version(label: &str) -> bool {
    let (mut words, mut before) = (String::new(), ' ');
    let mut signs = label.chars().peekable();
    while let Some(sign) = signs.next() {
        let is_new = !sign.is_alphanumeric() || sign.is_uppercase() && (!before.is_uppercase() || signs.peek().is_some_and(|next| next.is_lowercase()));
        words.extend(is_new.then_some(' ').into_iter().chain(sign.to_lowercase()));
        before = sign;
    }
    words.split(|sign: char| !sign.is_alphanumeric()).any(|word| VERSIONS.iter().any(|one| word.starts_with(one)))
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
        let pace = (300_000, 660_000);
        let fields = |p: &Proposal| p.fields.iter().map(|n| format!("{}:{}", n.name, n.decimals)).collect::<Vec<_>>().join(",");
        let texts = |p: &Proposal| p.texts.iter().map(|text| text.name.as_str()).collect::<Vec<_>>().join(",");
        propose(&crate::adapters::Influx, &rounds, pace).iter().map(|p| (p.line.clone(), p.thing_from.join(","), fields(p), texts(p))).collect()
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
        assert_eq!(propose(&crate::adapters::Influx, &rounds, (300_000, 660_000))[0].texts, [text("v", 0), text("x", 1)]);
    }

    /// The names, then which version was left out and what perhaps could be, each with both counts. `rounds`: the lines of each round, with `;`
    /// between them. It comes every five minutes, and is late after eleven.
    fn named(rounds: &[&str]) -> String {
        let texts: Vec<String> = rounds.iter().map(|text| text.split(';').filter(|text| !text.is_empty()).map(|labels| format!("d,{labels} v=1")).collect::<Vec<_>>().join("\n")).collect();
        let rounds: Vec<Sent> = texts.iter().enumerate().map(|(n, text)| Sent { came: n as i64 * 300_000, texts: vec![(text.as_bytes(), "ns")] }).collect();
        let found = propose(&crate::adapters::Influx, &rounds, (300_000, 660_000)).remove(0);
        let without = |word: &str, one: Option<Changing>| one.map_or(String::new(), |c| format!(" {word} {}: {} {}/{}", c.labels.join(","), c.thing_from.join(","), c.without, c.with));
        format!("{}{}{}", found.thing_from.join(","), without("without", found.version), without("perhaps without", found.perhaps))
    }
    /// Finding: after an update each system had a new version, and so it was somebody else.
    #[test]
    fn a_version_that_is_gone_is_no_part_of_the_name() {
        let (before, after) = ("host=a,version=1;host=b,version=1", "host=a,version=2;host=b,version=1");
        assert_eq!(named(&[before, before, after, after, after]), "host without version: host 2/3");
        // Two of them, one after the other. And a version has other words for itself, too.
        let twice = |firmware: u8, version: u8| format!("host=a,firmware={firmware},version={version}");
        let all = [twice(7, 1), twice(7, 1), twice(8, 2), twice(8, 2), twice(8, 3), twice(8, 3), twice(8, 3)];
        assert_eq!(named(&all.each_ref().map(String::as_str)), "host without version,firmware: host 1/3");
        // Twice in the same round: then it does tell two apart.
        assert_eq!(named(&[before, before, &format!("{before};{after}"), after, after, after]), "host,version");
        // The old one can stand later in the alphabet. What came first decides.
        let (nine, ten) = ("host=a,version=9", "host=a,version=10");
        assert_eq!(named(&[nine, nine, ten, ten, ten]), "host without version: host 1/2");
        // It is a word of the label.
        let says = ["version", "os_version_id", "fw-revision", "osVersion", "OSVersion", "VERSION", "Firmware"].map(is_a_version);
        assert_eq!(says, [true; 7]);
        assert_eq!(["conversion", "Conversion", "CONVERSION", "osversion", "host"].map(is_a_version), [false; 5]);
        // Of three versions each one has to be gone, and not only the last but one.
        let three = ["host=a,version=1", "host=a,version=2", "host=a,version=3"];
        assert_eq!(named(&[three[0], three[1], three[1], three[2], three[2], three[2], three[2]]), "host,version perhaps without version: host 1/3");
        // Only one comes at a time. The label with the most different values says who it is.
        assert_eq!(named(&["host=a,id=1", "host=a,id=2", "host=b,id=3"]), "id");
    }
    /// Finding: each server had another version, and with `osversion` they were named by it. After the next update both were one, and one of them
    /// could die: the message was about a version, and not about a server.
    #[test]
    fn nobody_is_named_by_his_version() {
        for label in ["version", "os_version", "osVersion", "OSVersion", "osversion", "FWVersion", "appfirmware"] {
            let both = format!("server=s1,{label}=18;server=s2,{label}=20");
            assert_eq!(named(&[&both, &both]), "server", "{label}");
            // It changes, and it is glued to another word. Then it is not left out, but it still is no name by itself.
            let (one, two) = (format!("server=s1,{label}=18"), format!("server=s1,{label}=20"));
            let changed = named(&[&one, &one, &two, &two]);
            assert_eq!(changed, format!("server,{label} perhaps without {label}: server 1/2"), "{label}");
        }
        assert_eq!(named(&["server=s1,nodeVersion=1", "server=s1,nodeVersion=2"]), "server,nodeVersion perhaps without nodeVersion: server 1/2");
        // The old one is gone for long enough. A version is left out then, and what only sounds like one is not.
        let gone = |label: &str| {
            let of = |n: u8| format!("host=a,{label}={n}");
            named(&[&of(1), &of(1), &of(2), &of(2), &of(2)])
        };
        assert_eq!([gone("OSVersion"), gone("osversion")], ["host without OSVersion: host 1/2", "host,osversion perhaps without osversion: host 1/2"]);
    }
    /// Until it has been away for long enough nobody knows whether it comes again. Then the two are two, and it is said.
    #[test]
    fn an_old_version_has_to_be_away_for_longer_than_ever() {
        let (one, two, both) = ("host=a,version=1", "host=a,version=2", "host,version perhaps without version: host 1/2");
        assert_eq!(named(&[one, one, two, two]), both);
        assert_eq!(named(&[one, one, two, two, two]), "host without version: host 1/2");
        // It came once, so nobody knows how often it comes.
        assert_eq!(named(&[one, two, two, two, two]), both);
        // Also when it is called the id of a version: that says nobody's name.
        let id = |n: u8| format!("host=a,version_id={n}");
        assert_eq!(named(&[&id(1), &id(1), &id(2), &id(2)]), "host,version_id perhaps without version_id: host 1/2");
        // It comes only in each third round. In the sixth it did not come again, and that is not late by itself.
        assert_eq!(named(&[one, "", "", one, two, "", "", ""]), both);
        assert_eq!(named(&[one, "", "", one, two, "", "", "", ""]), "host without version: host 1/2");
        // It was gone for long, and came back once. Now nobody knows whether that is over.
        assert_eq!(named(&[one, one, two, two, one, two, two, two, two]), both);
        // Each old one has to be gone.
        assert_eq!(named(&["host=a,version=1;host=b,version=1", "host=a,version=1;host=b,version=1", "host=a,version=2;host=b,version=1", "host=a,version=2;host=b,version=1", "host=a,version=2;host=b,version=2"]), "host,version perhaps without version: host 2/4");
    }
    /// Finding: somebody had just added a second system, and it was taken for a new version of the first one. So that one could die, and nobody
    /// heard of it. However long it is away: no line says that two are one.
    #[test]
    fn only_a_label_that_says_it_is_a_version_can_be_one() {
        let pools = |array: &str| format!("array={array},pool=p0;array={array},pool=p1");
        let (one, two) = (pools("a1"), pools("a2"));
        for rounds in [vec![&one, &one, &one, &two], vec![&one, &one, &two, &two, &two, &two, &two]] {
            assert_eq!(named(&rounds.into_iter().map(String::as_str).collect::<Vec<_>>()), "array,pool perhaps without array: pool 2/4");
        }
        // It comes and goes, so it is a state. That cannot be seen in the lines either.
        assert_eq!(named(&["slot=0,state=ok", "slot=0,state=warn", "slot=0,state=ok"]), "state perhaps without state: slot 1/2");
        // But these do say who it is, and these came together.
        assert_eq!(named(&["rack=1,host=a", "rack=1,host=b"]), "host");
        assert_eq!(named(&["slot=0,state=ok;slot=1,state=warn", "slot=0,state=ok;slot=1,state=ok;slot=0,state=warn;slot=1,state=warn"]), "slot,state");
        // With a version that is left out, the other label is still only perhaps one.
        let of = |kernel: u8, version: u8| format!("host=a,kernel={kernel},version={version}");
        let all = [of(1, 1), of(1, 1), of(1, 2), of(1, 2), of(1, 2), of(2, 2)];
        assert_eq!(named(&all.each_ref().map(String::as_str)), "kernel without version: kernel 2/3 perhaps without kernel: host 1/2");
        assert_eq!(named(&["version=1", "version=2"]), "version");
    }
    /// Of lines that differ only in a label that some do not have, all rounds count.
    #[test]
    fn who_came_back_with_one_more_label_came_back() {
        let (one, two, back) = ("host=a,version=1", "host=a,version=2", "host=a,version=1,x=1");
        assert_eq!(named(&[one, one, two, back, two, two, two]), "host,version perhaps without version: host 1/2");
    }
    /// All that are needed, and no more: what is the same everywhere tells nobody apart.
    #[test]
    fn a_name_can_have_three_labels() {
        let all: Vec<String> = (0..8).map(|n| format!("a={},b={},c={},room=x", n / 4, n / 2 % 2, n % 2)).collect();
        assert_eq!(named(&[&all.join(";")]), "a,b,c");
    }
    #[test]
    fn a_label_that_only_some_have_is_named() {
        let rounds = [Sent { came: 0, texts: vec![(b"d,site=x heat=9\nd,site=x,rack=r1 heat=1\nd,site=y heat=1", "ns")] }];
        let found = propose(&crate::adapters::Influx, &rounds, (300_000, 660_000)).remove(0);
        assert_eq!((found.thing_from, found.only_some), (vec!["site".to_owned()], vec!["rack".to_owned()]));
    }
    /// Finding: three systems that came one after the other were one thing. Two of them could die, and nobody heard of it.
    #[test]
    fn whoever_takes_turns_is_not_the_same_one() {
        let shelves = |rack: &str| format!("rack={rack},shelf=s0;rack={rack},shelf=s1");
        assert_eq!(named(&["a", "b", "c", "a", "b", "c"].map(shelves).each_ref().map(String::as_str)), "rack,shelf perhaps without rack: shelf 2/6");
        // Each of them stays for two rounds. But they come back.
        assert_eq!(named(&["a", "a", "b", "b", "a", "a"].map(shelves).each_ref().map(String::as_str)), "rack,shelf perhaps without rack: shelf 2/4");
        // So far each has come once. Nobody knows whether they come back.
        assert_eq!(named(&["a", "b", "c"].map(shelves).each_ref().map(String::as_str)), "rack,shelf perhaps without rack: shelf 2/6");
        // One of them takes turns, and the other has a new version.
        assert_eq!(named(&["p=0,x=1;p=1,x=1", "p=0,x=1;p=1,x=1", "p=0,x=2;p=1,x=2", "p=0,x=2;p=1,x=1"]), "p,x perhaps without x: p 2/4");
        // What sounds like a name is one, also when the old one never comes back: one host has died, and another has its disks.
        assert_eq!(named(&["host=a,disk=0", "host=a,disk=0", "host=b,disk=0"]), "host");
        assert_eq!(named(&["host=a,disk=0;host=a,disk=1", "host=a,disk=0;host=a,disk=1", "host=b,disk=0;host=b,disk=1"]), "host,disk");
        assert_eq!(named(&["disk=0,os_version_id=1", "disk=0,os_version_id=1", "disk=0,os_version_id=2", "disk=0,os_version_id=2", "disk=0,os_version_id=2"]), "disk without os_version_id: disk 1/2");
    }
    #[test]
    fn a_label_that_only_some_lines_have_is_no_name() {
        assert_eq!(named(&["disk=0,host=a;disk=1"]), "disk");
        assert_eq!(named(&["disk=1;disk=0,host=a"]), "disk");
    }
}
