//! Two sources, one story: which system of the other source belongs to this row, and what did that
//! source say at that moment?
//!
//! Nothing of it is saved. Every answer is a few look-ups in the facts, so there is no second table that
//! could be behind, and nothing has to be corrected when a row comes later.
use crate::adapters::RowsReader;
use crate::book::{Holds, View};
use crate::card::{Then, plain_number, then};
use crate::door::sqlite::Result;
use crate::explained::explained;
use crate::names::plain;
use crate::shape::{Source, Things};
use crate::time::{At, Wall};
use serde_json::Value;

crate::reasons::list! {
    /// How sure is the connection, and by what?
    Link {
        SameName = "same_name", "exactly one there has this name, maybe written in another way";
        NameNotKnown = "name_not_known_there", "nobody there has this name";
        NameNotThereThen = "name_not_there_then", "things come and go there, and nobody with this name was there in that hour";
        NameFitsSeveral = "name_fits_several", "several there have this name, so nobody can know which one is meant";
        Near = "near_in_time", "there is no name, and this changed closest in time, so it is only a maybe";
        SeveralNear = "several_near_in_time", "there is no name, and several changed equally close in time";
        TooFar = "too_far_in_time", "there is no name, and nothing changed close enough in time";
        ChangesNotKept = "changes_not_kept", "things come and go there, and nobody writes down when their numbers change, so only a name can connect them";
        UnknownTime = "unknown_time", "nobody knows what was at this moment";
    }
}
impl Link {
    /// The word for it in the list that all our libraries share. Nothing: it is connected.
    pub const fn shared(self) -> Option<&'static str> {
        match self {
            Self::SameName | Self::Near => None,
            Self::NameNotKnown | Self::NameNotThereThen | Self::TooFar => Some("no-match"),
            Self::NameFitsSeveral | Self::SeveralNear => Some("ambiguous"),
            Self::ChangesNotKept | Self::UnknownTime => Some("not-collected"),
        }
    }
}

/// What the row knows about its partner.
#[derive(Clone, Copy, Debug)]
pub enum By<'a> {
    Name(&'a str),
    /// No name. A change of this value by at least `least`, not further away than so many seconds.
    Time { value: &'a str, seconds: i64, least: i64 },
}
explained! {
    Connection {
        answer: &'static str = "how they belong together, or why nobody can tell";
        means: &'static str = "the same in plain words";
        sure: bool = "true: a name connects them. A time alone is never sure";
        #[serde(skip_serializing_if = "Vec::is_empty")]
        systems: Vec<Partner> = "who fits, 20 of them at the most";
        #[serde(skip_serializing_if = "is_zero")]
        more_systems: usize = "so many more fit just as well";
        #[serde(skip_serializing_if = "Option::is_none")]
        systems_without_numbers_then: Option<i64> = "so many had no number near that time. One of them may have changed, and nobody saw it";
        #[serde(skip_serializing_if = "std::ops::Not::not")]
        can_still_change: bool = "true: the time after that moment has not come yet, so something closer may still come";
    }
}
explained! {
    Partner {
        system: String = "its name in the other source";
        #[serde(skip_serializing_if = "Option::is_none")]
        seconds_away: Option<i64> = "how many seconds lie between the moment and its change";
        #[serde(skip_serializing_if = "Option::is_none")]
        changed: Option<Changed> = "the change that was found";
        #[serde(skip_serializing_if = "Vec::is_empty")]
        then: Vec<Then> = "what the other source said about it at that moment: the number, or why there was none";
    }
}
explained! {
    Changed {
        at: String = "when the new number came";
        from: Value = "the number before";
        to: Value = "the number after";
    }
}
/// So many names are listed. For the rest the answer says how many there are.
const LISTED: usize = 20;
fn is_zero(n: &usize) -> bool {
    *n == 0
}

/// `value`: which number of the partner is wanted. Nothing: only whether it was there.
pub fn connect(view: &View, rows: Option<&RowsReader>, source: &Source, by: By, value: Option<&str>, at: Wall) -> Result<Connection> {
    match by {
        By::Name(name) => named(view, rows, source, name, value, at),
        By::Time { value: changed, seconds, least } => near(view, rows, source, (changed, seconds, least), value, at),
    }
}

fn named(view: &View, rows: Option<&RowsReader>, source: &Source, name: &str, value: Option<&str>, at: Wall) -> Result<Connection> {
    let mut found = view.names_like(&source.name, name)?;
    if let Things::Listed(list) = &source.things {
        // Whoever is on the list is known, also before the first answer.
        found.extend(list.iter().filter(|one| plain(one) == plain(name)).cloned());
        found.sort();
        found.dedup();
    }
    // Written in the same way counts more than anything else.
    if found.iter().any(|f| f == name) {
        found = vec![name.into()];
    }
    // First all names decide who can be meant. Only then comes the question whether this one was there.
    let link = match found.as_slice() {
        [_, _, ..] => Link::NameFitsSeveral,
        one if source.crowd().is_some() => came_then(view, source, one.first(), at)?,
        [_] => Link::SameName,
        [] => Link::NameNotKnown,
    };
    if found.is_empty() && link != Link::NameNotKnown {
        // What the other source says about this very name tells the rest: nobody looked, or it did not come.
        found.push(name.into());
    }
    let more_systems = found.len().saturating_sub(LISTED);
    let systems = found.into_iter().take(LISTED).map(|system| {
        let then = if link == Link::NameFitsSeveral { vec![] } else { then(view, rows, source, Some(&system), value, at)? };
        Ok(Partner { system, seconds_away: None, changed: None, then })
    });
    Ok(Connection { answer: link.word(), means: link.says(), sure: link == Link::SameName, systems: systems.collect::<Result<_>>()?, more_systems, systems_without_numbers_then: None, can_still_change: false })
}

/// Where things come and go: was the one with this name there in the hour of this moment? And if not, did anybody look?
fn came_then(view: &View, source: &Source, who: Option<&String>, at: Wall) -> Result<Link> {
    let mut link = Link::UnknownTime;
    let its_source = view.way(&[("source", &source.name)])?;
    for (moment, _) in view.eras.period(at, Wall(at.0 + 1)).pieces {
        if let Some(who) = who
            && view.total(&source.name, who, None, &[view.hour(moment)])?.there > 0
        {
            return Ok(Link::SameName);
        }
        if moment >= view.alive.kept_from && matches!(view.holds(&its_source, moment)?, Holds::Number { .. }) {
            link = Link::NameNotThereThen;
        }
    }
    Ok(link)
}

fn near(view: &View, rows: Option<&RowsReader>, source: &Source, (changed, seconds, least): (&str, i64, i64), value: Option<&str>, at: Wall) -> Result<Connection> {
    let answer = |link: Link, systems, without, can_still_change| Connection { answer: link.word(), means: link.says(), sure: false, systems, more_systems: 0, systems_without_numbers_then: without, can_still_change };
    if source.crowd().is_some() {
        return Ok(answer(Link::ChangesNotKept, vec![], None, false));
    }
    let moment = match view.eras.period(at, Wall(at.0 + 1)).pieces.as_slice() {
        [(moment, _)] if *moment >= view.alive.kept_from => *moment,
        // Not there, or there twice.
        _ => return Ok(answer(Link::UnknownTime, vec![], None, at.0 >= view.eras.wall(view.alive.known).0)),
    };
    let near = view.near(&source.name, changed, moment, seconds, least)?;
    let decimals = view.meaning(&source.name, changed)?.map_or(0, |(_, _, decimals)| decimals);
    let away = |at: At| (at.0 - moment.0).abs();
    let link = match near.closest.len() {
        0 => Link::TooFar,
        1 => Link::Near,
        _ => Link::SeveralNear,
    };
    // What is told ends here, whether it has come yet or not, and the next look can begin right there. What it finds may be just as close, or closer.
    let open = view.alive.covered.0 - moment.0;
    let can_still_change = open <= near.closest.first().map_or(seconds, |c| away(c.at));
    let more_systems = near.closest.len().saturating_sub(LISTED);
    let systems = near.closest.into_iter().take(LISTED).map(|change| {
        let number = |n: i64| plain_number(n.into(), decimals);
        Ok(Partner {
            seconds_away: Some(away(change.at)),
            changed: Some(Changed { at: view.eras.wall(change.at).to_string(), from: number(change.before), to: number(change.after) }),
            then: then(view, rows, source, Some(&change.thing), value, at)?,
            system: change.thing,
        })
    });
    Ok(Connection { more_systems, ..answer(link, systems.collect::<Result<_>>()?, Some(near.without), can_still_change) })
}

#[cfg(test)]
mod tests;
