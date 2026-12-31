//! One moment, one answer: the number that held then, or why there is none.
use super::{About, meaning, plain_number, way};
use crate::adapters::RowsReader;
use crate::book::{Holds, LEFT_OUT, NOT_USED, View};
use crate::door::sqlite::Result;
use crate::explained::explained;
use crate::reasons::Fact;
use crate::shape::Source;
use crate::time::{At, Wall};
use serde_json::{Map, Value, json};

explained! {
    Then {
        source: String = "the source that was asked about";
        #[serde(skip_serializing_if = "Option::is_none")]
        system: Option<String> = "the system in its answers, if one was asked about";
        #[serde(skip_serializing_if = "Option::is_none")]
        number: Option<String> = "which number of this system, if one was asked about";
        at: String = "the moment. When the clock showed it twice, there are two answers";
        what: String = "what the number means";
        unit: String = "its unit, if it has one";
        value: Value = "the number that stood at this moment. null: there was none";
        #[serde(skip_serializing_if = "Option::is_none")]
        came: Option<String> = "since when it stood: the first look that found it, and all later ones found the same. Where things come and go, it is the look of this moment";
        #[serde(skip_serializing_if = "Option::is_none")]
        left_out: Option<i64> = "where things come and go: how many got no row of their own at this moment";
        #[serde(skip_serializing_if = "Option::is_none")]
        not_used: Option<i64> = "for a whole source: how many lines of its answer were not used";
        #[serde(flatten, skip_serializing_if = "Option::is_none")]
        no_number: Option<NoNumber> = "why there was no number";
    }
}
explained! {
    NoNumber {
        why: &'static str = "why there was no number";
        means: &'static str = "the same in plain words";
        #[serde(skip_serializing_if = "Option::is_none")]
        noticed_in: Option<&'static str> = "where it was noticed. That is not the same as who is guilty";
        #[serde(skip_serializing_if = "Option::is_none")]
        from: Option<String> = "since when it was so";
        #[serde(skip_serializing_if = "Option::is_none")]
        until: Option<String> = "until when. With a beginning and without an end it still goes on";
        seen: Map<String, Value> = "the evidence: what was seen at its first look";
    }
}

crate::reasons::list! {
    /// Why there is no number, although nothing went wrong.
    Quiet {
        NotActive = "not_active", "the answer was complete and it was not in it, so it was not active";
        OrLeftOut = "not_active_or_left_out", "it was not active, or it was one of those that got no row of their own";
        OrNotUsed = "not_active_or_unreadable", "it was not active, or its line was one of those that could not be used";
        OrBoth = "not_active_or_left_out_or_unreadable", "it was not active, or it got no row of its own, or its line could not be used";
        WithoutANumber = "active_without_a_number", "it was active, but this number was missing or could not be used";
        NotAddedUp = "not_added_up", "it was active, but the settings do not say that this number is added up";
        NoRows = "rows_not_there", "somebody asked then, but the rows of that look are not there";
        NobodyAskedYet = "nobody_asked_yet", "nobody had asked for it yet at that time";
        BeforeTheFirstLook = "before_the_first_look", "our program did not look yet at that time";
        AfterTheLastLook = "after_the_last_look", "that time has come, but our program has not looked since then, or has not saved it yet";
        NotYet = "not_yet", "that time has not come yet";
        NoLongerKept = "no_longer_kept", "the rows from that time are deleted";
        NeverShown = "the_clock_never_showed", "the clock jumped over this moment";
        ShownTwice = "the_clock_showed_twice", "the clock was set back and showed this time twice, so both count";
    }
}

/// Mostly one answer. Two when the clock showed this moment twice.
pub fn then(view: &View, rows: Option<&RowsReader>, source: &Source, thing: Option<&str>, value: Option<&str>, at: Wall) -> Result<Vec<Then>> {
    let period = view.eras.period(at, Wall(at.0 + 1));
    let quiet = |word: Quiet| Some(NoNumber { why: word.word(), means: word.says(), noticed_in: None, from: None, until: None, seen: Map::new() });
    let (what, unit, decimals) = meaning(view, About { source: &source.name, thing, value })?;
    let empty = Then {
        source: source.name.clone(),
        system: thing.map(Into::into),
        number: value.map(Into::into),
        at: at.to_string(),
        what,
        unit,
        value: Value::Null,
        came: None,
        left_out: None,
        not_used: None,
        no_number: None,
    };
    if period.pieces.is_empty() {
        let words = [(period.before, Quiet::BeforeTheFirstLook), (period.after, Quiet::AfterTheLastLook), (period.not_yet, Quiet::NotYet)];
        let word = words.into_iter().find(|(seconds, _)| *seconds > 0).map_or(Quiet::NeverShown, |(_, word)| word);
        return Ok(vec![Then { no_number: quiet(word), ..empty }]);
    }
    period.pieces.iter().map(|(moment, _)| {
        if *moment < view.alive.kept_from {
            return Ok(Then { no_number: quiet(Quiet::NoLongerKept), ..empty.clone() });
        }
        one(view, rows, source, (thing, value), (*moment, decimals), &quiet, empty.clone())
    }).collect()
}

fn one(view: &View, rows: Option<&RowsReader>, source: &Source, (thing, value): (Option<&str>, Option<&str>), (at, decimals): (At, u32), quiet: &dyn Fn(Quiet) -> Option<NoNumber>, mut then: Then) -> Result<Then> {
    // Where things come and go, the facts know only the source. The rest stands in the rows.
    let in_rows = thing.filter(|_| source.crowd().is_some());
    let about = About { source: &source.name, thing: thing.filter(|_| in_rows.is_none()), value: value.filter(|_| in_rows.is_none()) };
    match view.holds(&way(view, about)?, at)? {
        Holds::Gap { from, until, why, place, seen } => {
            then.no_number = Some(NoNumber {
                why: why.word(),
                means: why.says(),
                noticed_in: Some(place.word()),
                from: Some(view.eras.wall(from).to_string()),
                until: until.map(|until| view.eras.wall_end(until).to_string()),
                seen,
            });
        }
        Holds::NobodyAskedYet => then.no_number = quiet(Quiet::NobodyAskedYet),
        Holds::Number { number, came } => match in_rows {
            Some(name) => in_crowd(view, rows, source, (name, value), (at, number), decimals, quiet, &mut then)?,
            None => {
                then.value = plain_number(number.into(), decimals);
                then.came = Some(view.eras.wall(came).to_string());
                if thing.is_none() {
                    let [left_out, not_used] = counts(view, &source.name, at)?;
                    (then.left_out, then.not_used) = (source.crowd().map(|_| left_out), Some(not_used));
                }
            }
        },
    }
    Ok(then)
}

/// How many got no row of their own at this moment, and how many lines were not used.
fn counts(view: &View, source: &str, at: At) -> Result<[i64; 2]> {
    let count = |name| {
        let way = view.way(&[("source", source), ("count", name)])?;
        Result::Ok(if let Holds::Number { number, .. } = view.holds(&way, at)? { number } else { 0 })
    };
    Ok([count(LEFT_OUT)?, count(NOT_USED)?])
}

/// The answer of the source was good. What does that say about this one name? The facts know that by the hour,
/// also for somebody who never got a row. The rows know its numbers.
#[allow(clippy::too_many_arguments)]
fn in_crowd(view: &View, rows: Option<&RowsReader>, source: &Source, (name, value): (&str, Option<&str>), (at, came): (At, i64), decimals: u32, quiet: &dyn Fn(Quiet) -> Option<NoNumber>, then: &mut Then) -> Result<()> {
    let hour = view.total(&source.name, name, None, &[view.hour(at)])?;
    let look = rows.map(|rows| rows.then(&source.name, name, at.0)).transpose()?.flatten();
    if look.is_none() && hour.kept > 0 {
        // It had a row in this hour, but nobody can say when: the rows of this look are not there.
        then.no_number = quiet(Quiet::NoRows);
        return Ok(());
    }
    let from = look.as_ref().map(|look| view.eras.wall(At(look.at)).to_string());
    // The newest look still speaks, so nobody knows its end yet.
    let until = look.as_ref().filter(|look| look.until <= view.alive.known.0).map(|look| view.eras.wall_end(At(look.until)).to_string());
    let Some(numbers) = look.and_then(|look| look.numbers) else {
        let [left_out, not_used] = counts(view, &source.name, at)?;
        // Whoever got a row each time that it came in this hour was not left out now either.
        let word = match (left_out > 0 && hour.there > hour.kept, not_used > 0) {
            (false, false) => Quiet::NotActive,
            (true, false) => Quiet::OrLeftOut,
            (false, true) => Quiet::OrNotUsed,
            (true, true) => Quiet::OrBoth,
        };
        let facts = [(Fact::Came, came), (Fact::LeftOut, left_out), (Fact::NotUsed, not_used), (Fact::ActiveS, hour.there), (Fact::WithARowS, hour.kept)];
        let seen = facts.into_iter().map(|(fact, n)| (fact.word().to_owned(), json!(n))).collect();
        then.no_number = quiet(word).map(|n| NoNumber { from, until, seen, ..n });
        return Ok(());
    };
    match value.map(|value| numbers.get(value)) {
        None => (then.value, then.came) = (json!(1), from),
        Some(Some(Value::Number(n))) => (then.value, then.came) = (plain_number(n.as_i64().unwrap_or(0).into(), decimals), from),
        // A word that says what was wrong with it. The reason comes from the same table as always.
        Some(Some(Value::String(word))) => {
            let kind = crate::reasons::Kind::from_word(word).unwrap_or(crate::reasons::Kind::NoNumber);
            let why = crate::reasons::why_of(kind);
            let seen = [("kind".to_owned(), json!(kind))].into_iter().collect();
            then.no_number = Some(NoNumber { why: why.word(), means: why.says(), noticed_in: Some(kind.place().word()), from, until, seen });
        }
        Some(_) => then.no_number = quiet(Quiet::NobodyAskedYet),
    }
    Ok(())
}
