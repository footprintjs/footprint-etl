//! After the look: how did it end, who has to hear of it, and what has to be remembered.
use super::chart::step_of;
use super::desk::{Desk, Now, desk};
use crate::book::Still;
use crate::facts::{Reading, State};
use crate::reasons::{Facts, Gap, Kind, Step, Trouble};
use crate::tell::{self, Area, BELOW, Case, Missing, Open, Shown};
use footprint_rs::{Key, Result, Scope, State as Fields};
use serde_json::Value;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;

/// What the flowchart keeps when the look breaks, and when the telling breaks.
pub(super) const BROKE: Key<Value> = Key::new("broke");
pub(super) const BROKE_AFTER: Key<Value> = Key::new("broke_after");
/// How long somebody has been missing. Each different case only once.
pub(super) const CASES: Key<Vec<Case>> = Key::new("cases");
pub(super) const WAITING: Key<usize> = Key::new("waiting");
/// Has it been long enough? In the same order.
pub(super) const VERDICTS: Key<Vec<bool>> = Key::new("verdicts");
/// So many messages wait to go out.
const OUT: Key<usize> = Key::new("out");

/// The part "after" gets only this from the look: the error, if it broke.
pub(super) fn hand_over(s: &mut Scope<'_>) -> Result<Fields> {
    let broke = s.optional(BROKE)?;
    Ok(broke.into_iter().map(|error| (BROKE.name().to_owned(), error)).collect())
}

pub(super) fn how_did_it_end(s: &mut Scope<'_>) -> Result<()> {
    let desk = desk(s)?;
    let broke = s.optional(BROKE)?.map(|error| step_of(&error));
    let mut now = desk.now();
    // Whatever is not in the book has a reason, also when no step told us one.
    if !now.saved && (broke.is_some() || now.refused.is_none()) {
        now.refused = Some(Gap::new(Trouble::in_step(broke.unwrap_or(Step::Somewhere)), Facts::default()));
    }
    end(&desk, &now, Step::Somewhere);
    Ok(())
}
/// The notebook hears how it ended. A second time changes nothing.
fn end(desk: &Desk, now: &Now, otherwise: Step) {
    let notes = &mut desk.pocket().notes;
    if now.saved {
        notes.is_saved();
    } else {
        notes.is_not_saved(now.refused.clone().unwrap_or_else(|| Gap::new(Trouble::in_step(otherwise), Facts::default())));
    }
}

pub(super) fn who_is_missing(s: &mut Scope<'_>) -> Result<()> {
    let desk = desk(s)?;
    let mut now = desk.now();
    let moment = now.moment()?.clone();
    let mut pocket = desk.pocket();
    let mut missing = numbers(&desk, &now);
    let mut own: Vec<Trouble> = now.refused.iter().map(|gap| gap.trouble).collect();
    own.extend(pocket.refused.then_some(Step::Note).or(pocket.broke).map(Trouble::in_step));
    for area in [Area::Database, Area::Program] {
        missing.extend(own.iter().find(|t| Area::of(**t) == area).map(|trouble| Missing { area, who: String::new(), trouble: *trouble }));
    }
    let notes = &mut pocket.notes;
    if !now.readings.is_empty() {
        notes.looked = Some(moment.wall);
    }
    let before = tell::Moment { at: moment.at, wall: moment.wall, looks: notes.looks - 1 };
    now.over = tell::compare(&mut notes.open, missing, before, |open| shows(&desk, &now, open));
    let mut cases: Vec<_> = waiting(&notes.open).map(|open| case(open, moment.at, notes.looks)).collect();
    cases.sort();
    cases.dedup();
    s.put(WAITING, cases.len())?;
    s.put(CASES, cases)
}
/// Those that somebody may have to hear about now.
fn waiting(open: &[Open]) -> impl Iterator<Item = &Open> {
    open.iter().filter(|open| is_waiting(open))
}
fn is_waiting(open: &Open) -> bool {
    !open.told && !open.hidden && !open.trouble.kind.is_calm()
}
/// Somebody has heard of it, and it is not over. But nobody misses it any more when it turned out that this one never had it.
fn is_still_missing(open: &Open) -> bool {
    open.told && !open.trouble.kind.is_calm()
}
/// A case is not about somebody: others can have been without a number for just as long, and nobody has to hear of them.
fn who_is_due(open: &[Open], due: &[Case], at: i64, looks: i64) -> Vec<bool> {
    open.iter().map(|open| is_waiting(open) && due.contains(&case(open, at, looks))).collect()
}
fn case(open: &Open, at: i64, looks: i64) -> Case {
    Case { area: open.area, misses: looks - open.from, seconds: at - open.since }
}

/// Everybody without a number. What hangs under somebody is not named separately.
fn numbers(desk: &Desk, now: &Now) -> Vec<Missing> {
    let mut missing = vec![];
    let mut add = |state: &State, name: &dyn Fn() -> String| {
        if let State::Gap(gap) = state {
            missing.push(Missing { area: area_of(gap.trouble), who: name(), trouble: gap.trouble });
        }
    };
    for (source, reading) in desk.settings.shape.sources.iter().zip(&now.readings) {
        add(&reading.state, &|| source.name.clone());
        for thing in &reading.things {
            add(&thing.state, &|| format!("{}{BELOW}{}", source.name, thing.name));
            for (value, state) in source.values.iter().zip(&thing.values) {
                add(state, &|| format!("{}{BELOW}{}{BELOW}{}", source.name, thing.name, value.name));
            }
        }
    }
    missing
}
/// It answered, but the place for its rows did not take them? That is not its fault.
fn area_of(trouble: Trouble) -> Area {
    if trouble.kind == Kind::Disk { Area::Rows } else { Area::Numbers }
}
/// The notebook got lost. The book still knows who had no number, and since when. `looks`: so many the notebook has seen so far.
pub(super) fn from_the_book(still: Vec<Still>, looks: i64) -> Vec<Open> {
    let missing = |s: Still| (Missing { area: area_of(s.trouble), who: s.who.join(&*BELOW.to_string()), trouble: s.trouble }, tell::Moment { at: s.since, wall: s.wall, looks });
    tell::from_before(still.into_iter().map(missing).collect())
}
fn place_of(desk: &Desk, who: &str) -> Option<usize> {
    let source = who.split(BELOW).next()?;
    desk.settings.shape.sources.iter().position(|s| s.name == source)
}
/// Does this look show how it is now? Without that, a trouble cannot be over.
fn shows(desk: &Desk, now: &Now, open: &Open) -> Shown {
    let tried = match open.area {
        // A look that is in the book went through all steps and through the database.
        Area::Program | Area::Database => now.saved,
        // The look broke before anybody was asked.
        Area::Numbers | Area::Rows if now.readings.is_empty() => false,
        Area::Numbers | Area::Rows if !is_still_asked(desk, now, open) => return Shown::OffTheList,
        // It answered, and yet there is no number, because its rows were not kept.
        Area::Numbers => !reading_of(desk, now, open).is_some_and(|r| matches!(&r.state, State::Gap(gap) if gap.trouble.kind == Kind::Disk)),
        // Without an answer there were no rows to keep.
        Area::Rows => reading_of(desk, now, open).is_some_and(|r| r.crowd.is_some()),
    };
    if tried { Shown::Tried } else { Shown::Nothing }
}
/// What came from its source at this look.
fn reading_of<'a>(desk: &Desk, now: &'a Now, open: &Open) -> Option<&'a Reading> {
    place_of(desk, &open.who).and_then(|place| now.readings.get(place))
}
/// Is the source, the thing and the value in the settings? Things that are learned stand in no settings. For them it counts who has
/// to come, or came just now. A silent source has no things, and yet each of them is asked for.
fn is_still_asked(desk: &Desk, now: &Now, open: &Open) -> bool {
    let Some(place) = place_of(desk, &open.who) else { return false };
    let source = &desk.settings.shape.sources[place];
    if open.area == Area::Rows {
        return source.crowd().is_some();
    }
    let has_to_come = |name: &str| now.expected.get(place).is_some_and(|all| all.place(name).is_some());
    let came = |name: &str| reading_of(desk, now, open).is_some_and(|r| r.things.iter().any(|t| *t.name == *name));
    let mut names = open.who.split(BELOW).skip(1);
    names.next().is_none_or(|name| has_to_come(name) || came(name)) && names.next().is_none_or(|name| source.values.iter().any(|v| v.name == name))
}

pub(super) fn words(s: &mut Scope<'_>) -> Result<()> {
    let desk = desk(s)?;
    let (cases, verdicts) = (s.value(CASES)?, s.optional(VERDICTS)?.unwrap_or_default());
    let now = desk.now();
    let moment = now.moment()?;
    let (at, wall) = (moment.at, moment.wall);
    let mut pocket = desk.pocket();
    let notes = &mut pocket.notes;
    let mut out = vec![];
    let looks = notes.looks;
    let due: Vec<Case> = cases.into_iter().zip(verdicts).filter(|(_, due)| *due).map(|(case, _)| case).collect();
    let new = who_is_due(&notes.open, &due, at, looks);
    for area in [Area::Program, Area::Database, Area::Rows, Area::Numbers] {
        let of = |open: &&Open| open.area == area && !open.hidden;
        let over: Vec<_> = now.over.iter().filter(of).filter(|o| o.told).collect();
        let still: Vec<_> = notes.open.iter().filter(of).filter(|o| is_still_missing(o)).collect();
        out.extend(tell::over(&over, &still, area, wall));
        let begins: Vec<_> = notes.open.iter().zip(&new).filter(|(_, new)| **new).map(|(open, _)| open).filter(of).collect();
        out.extend(tell::begins(&begins, area, wall));
    }
    for (open, new) in notes.open.iter_mut().zip(new) {
        open.told |= new;
    }
    notes.out.extend(out);
    s.put(OUT, notes.out.len())
}

pub(super) fn note(s: &mut Scope<'_>) -> Result<()> {
    desk(s)?.pocket().write();
    Ok(())
}

pub(super) fn send(s: &mut Scope<'_>) -> Result<()> {
    let desk = desk(s)?;
    send_all(&desk);
    s.put(OUT, desk.pocket().notes.out.len())
}
/// In their order. The first one that does not go out holds back the others, so nobody hears that
/// something is over before hearing that it began.
fn send_all(desk: &Desk) {
    let (end, telling) = (desk.now().moment.as_ref().map_or(i64::MAX, |m| m.end), desk.settings.telling.as_millis() as i64);
    let mut sent = 0;
    loop {
        // While it goes out, nothing is locked.
        let Some(next) = desk.pocket().notes.out.first().cloned() else { break };
        if !desk.ports.tell.tell(&next) {
            break;
        }
        desk.pocket().notes.out.remove(0);
        sent += 1;
        // At least one goes out at each look. Another one has to wait when it may not be out before the next look begins.
        if desk.ports.time.steady().saturating_add(telling) >= end {
            break;
        }
    }
    if sent > 0 {
        desk.pocket().write();
    }
}

/// When even the telling broke, this is done with as little as possible.
pub(super) fn last_word(s: &mut Scope<'_>) -> Result<()> {
    let desk: Arc<Desk> = desk(s)?;
    let broke = s.optional(BROKE_AFTER)?.map(|error| step_of(&error));
    desk.pocket().broke = broke;
    let Some(step) = broke else { return Ok(()) };
    let now = desk.now();
    end(&desk, &now, step);
    let moment = now.moment()?.clone();
    {
        let mut pocket = desk.pocket();
        let notes = &mut pocket.notes;
        let new = Open {
            area: Area::Program, who: String::new(), trouble: Trouble::in_step(step), since: moment.at, wall: moment.wall, from: notes.looks - 1, told: false, hidden: false,
        };
        let mut open = notes.open.iter().position(|o| o.area == Area::Program).map_or(new, |n| notes.open.remove(n));
        if !open.told {
            open.told = true;
            notes.out.extend(tell::begins(&[&open], Area::Program, moment.wall));
        }
        notes.open.push(open);
        pocket.write();
    }
    drop(now);
    if step != Step::Send {
        let _ = catch_unwind(AssertUnwindSafe(|| send_all(&desk)));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nobody_hears_of_what_is_no_trouble() {
        let open = |kind: Kind| Open { area: Area::Numbers, who: kind.word().into(), trouble: kind.into(), since: 0, wall: 0, from: 0, told: false, hidden: false };
        let told = Open { told: true, ..open(Kind::Limit) };
        let hidden = Open { hidden: true, ..open(Kind::Limit) };
        let all = [open(Kind::NothingYet), open(Kind::Packed), open(Kind::NeverHad), open(Kind::NeverCame), told, hidden];
        assert_eq!(waiting(&all).map(|open| open.who.as_str()).collect::<Vec<_>>(), ["never_came"]);
        // Finding: together with somebody who had been missing just as long, they were in the message all the same.
        assert_eq!(who_is_due(&all, &[case(&all[3], 60, 3)], 60, 3), [false, false, false, true, false, false]);
        assert_eq!(who_is_due(&all, &[case(&all[3], 60, 2)], 60, 3), [false; 6]);
        // Nobody had this number, and somebody heard of that. Then another one got it.
        let told = |kind| is_still_missing(&Open { told: true, ..open(kind) });
        assert_eq!([told(Kind::NoValue), told(Kind::NeverHad), is_still_missing(&open(Kind::NoValue))], [true, false, false]);
    }
}
