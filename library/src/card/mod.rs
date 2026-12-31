//! One question, one card: a few ready rows put together, for a person or for an LLM. Nothing in
//! it is guessed, and its parts add up to the whole time that was asked for.
mod numbers;
mod then;
mod time;
pub use numbers::{minutes, plain_number};
pub use then::{NoNumber, Quiet, Then, then};

use crate::book::{LEFT_OUT, NOT_USED, Sums, View, Way};
use crate::door::sqlite::Result;
use crate::explained::explained;
use crate::time::{At, Wall};
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;

/// So many gaps are listed one by one. For the rest the card says how many there are.
pub const LISTED: usize = 20;

/// What a card can be about: a source, a thing in its answers, or one value of that.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct About<'a> {
    pub source: &'a str,
    pub thing: Option<&'a str>,
    pub value: Option<&'a str>,
}

explained! {
    Card {
        source: String = "the source that this card is about";
        #[serde(skip_serializing_if = "Option::is_none")]
        system: Option<String> = "the system in its answers, if the card is about one";
        #[serde(skip_serializing_if = "Option::is_none")]
        number: Option<String> = "which number of this system, if the card is about one";
        what: String = "what the number means";
        unit: String = "its unit, if it has one";
        from: String = "the beginning of the time, as the clock of this computer shows it";
        to: String = "the end of the time";
        #[serde(skip_serializing_if = "std::ops::Not::not")]
        only_whole_hours: bool = "whoever comes and goes is known only by whole hours, so from and to are a little wider than asked for. They are hours of world time, so in a zone that is half an hour off they begin at half past";
        minutes_with_a_number: String = "how long there was a number. 5:15 is five minutes and fifteen seconds";
        mean: Value = "the mean of this time. Each number counts as long as it stood";
        #[serde(skip_serializing_if = "Option::is_none")]
        lowest: Option<Value> = "the lowest number of this time. Nobody writes it down for somebody who comes and goes, so it is not there then";
        #[serde(skip_serializing_if = "Option::is_none")]
        highest: Option<Value> = "the highest number of this time, in the same way";
        minutes_without_a_number: BTreeMap<&'static str, String> = "how long there was none, for each reason";
        #[serde(skip_serializing_if = "Option::is_none")]
        minutes_active_without_a_row: Option<String> = "so long it was active, but one of those that got no row of their own. The mean counts this time, too";
        #[serde(skip_serializing_if = "Option::is_none")]
        left_out: Option<Count> = "where things come and go: how many at a time got no row of their own";
        #[serde(skip_serializing_if = "Option::is_none")]
        not_used: Option<Count> = "for a whole source: how many lines of an answer were not used, because nobody asked for their system, or because of their name or their time";
        minutes_nobody_can_know: BTreeMap<&'static str, String> = "how long nobody can say anything, and why";
        adds_up: bool = "true: all these minutes together are exactly the time of the card. false: somebody took something out of the book by hand";
        gaps: Vec<GapOnCard> = "the first 20 times without a number, in their order";
        more_gaps: i64 = "so many more there are";
    }
}
explained! {
    Count {
        mean: Value = "how many it was on average";
        lowest: Value = "the fewest at a time";
        highest: Value = "the most at a time";
    }
}
explained! {
    GapOnCard {
        from: String = "where it begins in the time of the card";
        until: String = "where it ends in the time of the card";
        #[serde(skip_serializing_if = "Option::is_none")]
        began: Option<String> = "when it really began, if that was before the time of the card";
        minutes: String = "how long it was, without the time in which something further up was missing, too: that has a gap of its own";
        why: &'static str = "the reason";
        means: &'static str = "the same in plain words";
        noticed_in: &'static str = "where it was noticed. That is not the same as who is guilty";
        first_look: Map<String, Value> = "the evidence: what was seen at its first look";
    }
}

/// What the number means, its unit and its decimals. That does not depend on the time that somebody asks about.
fn meaning(view: &View, about: About) -> Result<(String, String, u32)> {
    Ok(match about.value {
        Some(value) => view.meaning(about.source, value)?.unwrap_or(("we never heard of this number".into(), String::new(), 0)),
        None if about.thing.is_some() => ("1 means that it was in the answer".into(), String::new(), 0),
        None => ("how many different things were in the answer".into(), "things".into(), 0),
    })
}

pub fn card(view: &View, about: About, from: Wall, to: Wall) -> Result<Card> {
    let (what, unit, decimals) = meaning(view, about)?;
    let crowd = view.comes_and_goes(about.source)?;
    let guest = about.thing.filter(|_| crowd);
    let time = if guest.is_some() { time::Time::whole_hours(view, from, to) } else { time::Time::asked(view, from, to) };
    let sums = |way: Way| {
        let mut all = Sums::default();
        for (begin, end) in &time.pieces {
            all.join(view.sums(&way, *begin, *end, LISTED)?);
        }
        Result::Ok(all)
    };
    // The facts know somebody who comes and goes only by the source and by its hours.
    let mut all = sums(way(view, if guest.is_some() { About { thing: None, value: None, ..about } } else { about })?)?;
    let without_a_row = guest.map(|name| only_this_one(view, about, name, &time.pieces, &mut all)).transpose()?;
    let count = |name: &str| {
        let sums = sums(view.way(&[("source", about.source), ("count", name)])?)?;
        let edge = |n: Option<i64>| n.map_or(Value::Null, |n| json!(n));
        Result::Ok(Count { mean: numbers::mean(sums.total, sums.good, 0), lowest: edge(sums.low), highest: edge(sums.high) })
    };
    let whole = about.thing.is_none();
    let left_out = (whole && crowd).then(|| count(LEFT_OUT)).transpose()?;
    let not_used = whole.then(|| count(NOT_USED)).transpose()?;
    let gaps: i64 = all.without.values().map(|(_, gaps)| gaps).sum();
    let unknown = [
        (Quiet::BeforeTheFirstLook, time.before),
        (Quiet::AfterTheLastLook, time.after),
        (Quiet::NotYet, time.not_yet),
        (Quiet::NoLongerKept, time.no_longer_kept),
    ];
    let parts: Vec<i64> = all.without.values().map(|(seconds, _)| *seconds).chain(unknown.iter().map(|(_, seconds)| *seconds)).chain([all.good]).collect();
    let together = parts.iter().sum::<i64>() + time.never_shown;
    let mut nobody_can_know: BTreeMap<_, _> = unknown.into_iter().map(|(word, seconds)| (word.word(), minutes(seconds))).collect();
    // Only when the clock on the wall was wrong: it jumped over a time, or showed it twice.
    if time.never_shown != 0 {
        let word = if time.never_shown > 0 { Quiet::NeverShown } else { Quiet::ShownTwice };
        nobody_can_know.insert(word.word(), minutes(time.never_shown.abs()));
    }
    let edge = |n: Option<i64>| n.map_or(Value::Null, |n| plain_number(n.into(), decimals));
    Ok(Card {
        source: about.source.into(),
        system: about.thing.map(Into::into),
        number: about.value.map(Into::into),
        what,
        unit,
        from: time.from.to_string(),
        to: time.to.to_string(),
        only_whole_hours: guest.is_some(),
        minutes_with_a_number: minutes(all.good),
        mean: numbers::mean(all.total, all.good, decimals),
        lowest: guest.is_none().then(|| edge(all.low)),
        highest: guest.is_none().then(|| edge(all.high)),
        minutes_without_a_number: all.without.iter().map(|(why, (seconds, _))| (*why, minutes(*seconds))).collect(),
        minutes_active_without_a_row: without_a_row.filter(|seconds| *seconds > 0).map(minutes),
        left_out,
        not_used,
        minutes_nobody_can_know: nobody_can_know,
        adds_up: together == time.to.0 - time.from.0 && parts.iter().all(|seconds| *seconds >= 0),
        more_gaps: gaps - all.gaps.len().min(LISTED) as i64,
        gaps: all.gaps.iter().take(LISTED).map(|gap| on_card(view, gap)).collect(),
    })
}

/// From all that the source says to this one name: the time in which the source had a number, split up by
/// what the name did then. The answer: the seconds in which it was active and got no row.
fn only_this_one(view: &View, about: About, name: &str, hours: &[(At, At)], all: &mut Sums) -> Result<i64> {
    let begins: Vec<_> = hours.iter().map(|(begin, _)| *begin).collect();
    let one = view.total(about.source, name, about.value, &begins)?;
    let mut without = |word: Quiet, seconds: i64| {
        if seconds != 0 {
            all.without.insert(word.word(), (seconds, 0));
        }
    };
    without(Quiet::NotActive, all.good - one.there);
    if about.value.is_some() {
        without(Quiet::WithoutANumber, one.none);
        without(Quiet::NotAddedUp, one.there - one.good - one.none);
    }
    // Without a value the question is only whether it was there, and 1 means yes.
    (all.good, all.total) = if about.value.is_some() { (one.good, one.total) } else { (one.there, one.there.into()) };
    Ok(one.there - one.kept)
}

pub fn way(view: &View, about: About) -> Result<Way> {
    let names = [Some(("source", about.source)), about.thing.map(|t| ("thing", t)), about.value.map(|v| ("value", v))];
    view.way(&names.into_iter().flatten().collect::<Vec<_>>())
}

fn on_card(view: &View, gap: &crate::book::Gap) -> GapOnCard {
    GapOnCard {
        from: view.eras.wall(gap.from).to_string(),
        until: view.eras.wall_end(gap.until).to_string(),
        began: gap.began.map(|at| view.eras.wall(at).to_string()),
        minutes: minutes(gap.seconds),
        why: gap.why.word(),
        means: gap.why.says(),
        noticed_in: gap.place.word(),
        first_look: gap.seen.clone(),
    }
}

/// The gaps of a card in the words that all our libraries share, for a check that refuses a claim
/// when something is missing.
pub fn shared_words(card: &Card) -> Value {
    json!(card
        .gaps
        .iter()
        .filter_map(|gap| crate::reasons::Why::from_word(gap.why).map(|why| json!({"reason": why.shared(), "why": gap.why, "from": gap.from, "until": gap.until})))
        .collect::<Vec<_>>())
}

#[cfg(test)]
mod so_long_ago;
#[cfg(test)]
mod tests;
