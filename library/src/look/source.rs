//! One source at one look: is it time to ask? Ask, sort the answer, keep the rows.
use super::When;
use super::chart::step_of;
use super::desk::{Desk, desk};
use crate::ask::{Clock, Failure, WAITED, rest, sort};
use crate::facts::{Reading, State};
use crate::reasons::{Fact, Facts, Gap, Kind, Step, Trouble};
use crate::transform::with_new_names;
use footprint_rs::{Context, Error, FailureKind, Key, Result, Retry, Scope, State as Fields};
use serde_json::{Value, json};
use std::sync::Arc;

/// The place of the source in the settings.
const PLACE: Key<usize> = Key::new("index");
/// For so many seconds it is still left alone.
pub(super) const RESTS: Key<i64> = Key::new("rests");
/// What the flowchart keeps when a step of this source breaks.
pub(super) const BROKE: Key<Value> = Key::new("broke");
/// What came of it, for the record of the look: how many things, or the word for the trouble.
const CAME: Key<Value> = Key::new("came");

fn at_the_desk(s: &mut Scope<'_>) -> Result<(Arc<Desk>, usize)> {
    Ok((desk(s)?, s.value(PLACE)?))
}

pub(super) fn time_to_ask(s: &mut Scope<'_>) -> Result<()> {
    let (desk, place) = at_the_desk(s)?;
    let at = desk.now().moment()?.at;
    let until = desk.pocket().notes.rests.get(&desk.settings.shape.sources[place].name).map(|r| r.until);
    s.put(RESTS, until.map_or(0, |until| (until - at).max(0)))
}

pub(super) fn leave_alone(s: &mut Scope<'_>) -> Result<()> {
    let (desk, place) = at_the_desk(s)?;
    let facts = Facts::default().with(Fact::Asked, 0).with(Fact::RestsS, s.value(RESTS)?);
    let kind = desk.pocket().notes.rests.get(&desk.settings.shape.sources[place].name).map(|r| r.kind);
    let kind = kind.ok_or_else(|| Error("nobody said that it rests".into()))?;
    desk.slot(place).reading = Some(Gap::new(kind, facts).into());
    Ok(())
}

pub(super) fn ask(s: &mut Scope<'_>) -> Result<()> {
    let (desk, place) = at_the_desk(s)?;
    let (name, asking) = (&desk.settings.shape.sources[place].name, desk.settings.asking[place]);
    let time = &desk.ports.time;
    let (at, end) = desk.now().moment().map(|m| (m.at, m.end))?;
    // Whoever refused us last time counts as refused again until we know better. The program may die in the
    // middle of this call, or a step of ours may break. Whoever then starts it again and again would try
    // the login each time.
    let before = desk.pocket().notes.rests.get(name).copied();
    if before.is_some_and(|r| r.kind == Kind::SaidRefused) {
        desk.pocket().leave_alone(name, rest(before, Some(Failure::SaidRefused), at, desk.settings.pace));
    }
    let (begun, mut failure) = (time.steady(), None);
    let answer = s.call(name, &Retry::new(asking.tries), |context: &Context| {
        if context.attempt().number > 1 {
            time.wait(asking.pause);
        }
        // Whatever comes back later than this belongs to another moment. The computer may have slept meanwhile.
        let before = time.steady();
        let answer = desk.ports.calls.call(place, &desk.ports.sources[place], asking.limit);
        let took = time.steady() - before;
        let answer = match answer {
            None => {
                failure = None;
                return Err(Error::new(FailureKind::Declared, "it crashed"));
            }
            // It is our own try of a moment ago that hangs. What was seen there stays the reason.
            Some(Err(Failure::StillHanging)) if failure.is_some() => return Err(Error::new(FailureKind::Declared, Kind::StillHanging.word())),
            Some(_) if took > asking.limit.as_millis() as i64 + SLACK => Err(Failure::Limit),
            Some(answer) => answer,
        };
        answer.map_err(|why| {
            failure = Some(why);
            let again = why.may_go_away() && time.steady() + asking.pause < end;
            if again { Error(why.kind().word().into()) } else { Error::new(FailureKind::Declared, why.kind().word()) }
        })
    });
    s.metric(WAITED, json!({name: time.steady() - begun}));
    let answer = match (answer, failure) {
        (Ok(answer), _) => Ok(answer),
        (Err(_), Some(failure)) => Err(failure),
        (Err(error), None) => return Err(error),
    };
    desk.pocket().leave_alone(name, rest(before, answer.as_ref().err().copied(), at, desk.settings.pace));
    let mut slot = desk.slot(place);
    slot.came = time.clocks().wall;
    slot.answer = Some(answer);
    Ok(())
}
/// So much longer than its limit a call may take until its answer is here, in thousandths of a second.
const SLACK: i64 = 1500;

/// The transform number `n` of this source, counted from 0. When it breaks, the source has no number at this look. It is not asked
/// again for that, and not left alone either, because it did nothing wrong.
pub(super) fn transform(s: &mut Scope<'_>, n: usize) -> Result<()> {
    let (desk, place) = at_the_desk(s)?;
    let transforms = &desk.ports.transforms[place];
    let (answer, now) = {
        let mut slot = desk.slot(place);
        match slot.answer.take() {
            Some(Ok(answer)) if !answer.lines.is_empty() => (answer, slot.came),
            // Nobody was asked, or there was no answer, or an earlier transform broke.
            other => {
                slot.answer = other;
                return Ok(());
            }
        }
    };
    // Nobody holds the slot meanwhile. This can take its time.
    let done = transforms.apply(n, s, answer, Clock { age: desk.settings.asking[place].age, now });
    let mut slot = desk.slot(place);
    match done {
        Ok((answer, new_names)) => (slot.answer, slot.new_names) = (Some(Ok(answer)), slot.new_names || new_names),
        Err(gap) => slot.reading = Some(gap.into()),
    }
    Ok(())
}

pub(super) fn sort_it(s: &mut Scope<'_>) -> Result<()> {
    let (desk, place) = at_the_desk(s)?;
    let source = &desk.settings.shape.sources[place];
    let expected = desk.now().expected.get(place).cloned().unwrap_or_default();
    let mut slot = desk.slot(place);
    if slot.reading.is_some() {
        // Nobody was asked, and it stands there already why.
        return Ok(());
    }
    let reading = match slot.answer.take() {
        Some(Ok(answer)) => {
            let reading = sort(answer, source, &expected, desk.settings.asking[place].age, slot.came);
            if slot.new_names { with_new_names(reading) } else { reading }
        }
        Some(Err(failure)) => failure.gap(desk.recorder.facts(&source.name)).into(),
        None => return Err(Error("there is no answer to sort".into())),
    };
    slot.reading = Some(reading);
    Ok(())
}

/// Only where things come and go. The facts come after the rows, so facts without rows cannot be.
pub(super) fn keep_rows(s: &mut Scope<'_>) -> Result<()> {
    let (desk, place) = at_the_desk(s)?;
    let Some(rows) = &desk.ports.rows else { return Ok(()) };
    let when = desk.now().moment().map(|m| When { at: m.at, until: m.until, wall: m.wall })?;
    let mut slot = desk.slot(place);
    if let Some(Reading { crowd: Some(crowd), not_used, .. }) = &slot.reading
        && let Err(code) = rows.keep(&desk.settings.shape.sources[place], when, crowd, *not_used)
    {
        slot.reading = Some(Gap::new(Trouble::with_code(Kind::Disk, code), Facts::default()).into());
    }
    Ok(())
}

/// Whatever happened to it, now there is a reading.
pub(super) fn came(s: &mut Scope<'_>) -> Result<()> {
    let (desk, place) = at_the_desk(s)?;
    let broke = s.optional(BROKE)?.map(|error| step_of(&error));
    let mut slot = desk.slot(place);
    if let Some(step) = broke.or(slot.reading.is_none().then_some(Step::Somewhere)) {
        slot.reading = Some(Gap::new(Trouble::in_step(step), Facts::default()).into());
    }
    let shown = match slot.reading.as_ref().map(|r| &r.state) {
        Some(State::Number(n)) => json!(n),
        Some(State::Gap(gap)) => json!(gap.trouble),
        None => Value::Null,
    };
    s.put(CAME, shown)
}
/// This much of the subflow stands in the record of the look.
pub(super) fn shown(_: usize, state: &Fields) -> Result<Value> {
    Ok(state.get(CAME.name()).cloned().unwrap_or_default())
}
