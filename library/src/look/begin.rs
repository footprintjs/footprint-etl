//! Where a look begins. The notebook hears of it before anybody is asked. If the program ends in
//! the middle, the next start knows that there was a look.
use super::desk::{At, desk};
use super::{Settings, expected};
use crate::notebook::Notes;
use crate::tell;
use footprint_rs::{Key, Result, Scope};

pub(super) const AT: Key<i64> = Key::new("at");
pub(super) const UNTIL: Key<i64> = Key::new("until");
/// The names of all sources. Each gets a subflow of its own.
pub(super) const SOURCES: Key<Vec<String>> = Key::new("sources");

pub(super) fn begin(s: &mut Scope<'_>) -> Result<()> {
    let desk = desk(s)?;
    let mut now = desk.now();
    let moment = now.moment()?.clone();
    s.put(AT, moment.at)?;
    s.put(UNTIL, moment.until)?;
    {
        let mut pocket = desk.pocket();
        what_was_before(&desk.settings, &moment, &mut pocket.notes);
        pocket.notes.begin(moment.at, moment.until, moment.meanwhile);
        pocket.write();
    }
    let sources = &desk.settings.shape.sources;
    let known = if let Some(gap) = moment.refused { Err(gap) } else { desk.shelf().ask(|book| expected::from_the_book(&desk.settings, book)) };
    match known {
        Ok(names) => now.expected = names,
        Err(gap) => {
            now.expected = expected::without_the_book(&desk.settings.shape, &now.expected, &desk.pocket().notes.open);
            now.refused = Some(gap);
        }
    }
    s.put(SOURCES, sources.iter().map(|source| source.name.clone()).collect())
}
/// What has to be told of the time before this moment. It gets into the notebook with the same stroke as
/// the moment itself. So it cannot be forgotten when this look is cut off.
pub(super) fn what_was_before(settings: &Settings, moment: &At, notes: &mut Notes) {
    let (at, wall, patience) = (moment.at, moment.wall, settings.patience);
    if notes.dropped > 0 {
        notes.out.push(tell::dropped(std::mem::take(&mut notes.dropped), at, wall));
    }
    if let Some((from, wall_from)) = moment.last_sign
        && at - from >= patience.seconds.max(patience.misses.saturating_mul(settings.pace))
    {
        notes.out.push(tell::silent(from, wall_from, wall));
    }
    if moment.set.abs() >= settings.clock {
        let restarted = notes.line.as_ref().is_some_and(|line| line.era != moment.line.era);
        notes.out.push(tell::clock_was_set(moment.set, restarted, at, wall));
    }
    (notes.line, notes.pace) = (Some(moment.line.clone()), settings.pace);
}
