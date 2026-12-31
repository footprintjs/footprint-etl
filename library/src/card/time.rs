//! The time of a card: as it was asked for, or widened to whole hours.
use crate::book::View;
use crate::time::{At, Wall};

pub(super) struct Time {
    pub from: Wall,
    pub to: Wall,
    /// What of it is told and still kept.
    pub pieces: Vec<(At, At)>,
    pub before: i64,
    pub after: i64,
    pub not_yet: i64,
    pub no_longer_kept: i64,
    /// Time that the clock on the wall jumped over (more than 0) or showed twice (less than 0).
    pub never_shown: i64,
}
impl Time {
    pub fn asked(view: &View, from: Wall, to: Wall) -> Self {
        let period = view.eras.period(from, to);
        let mut time = Self { from, to, pieces: vec![], before: period.before, after: period.after, not_yet: period.not_yet, no_longer_kept: 0, never_shown: period.never_shown };
        for (begin, end) in period.pieces {
            let kept = At(begin.0.max(view.alive.kept_from.0).min(end.0));
            time.no_longer_kept += kept.0 - begin.0;
            if kept < end {
                time.pieces.push((kept, end));
            }
        }
        time
    }
    /// All hours that this time touches. An hour is kept or deleted as a whole.
    pub fn whole_hours(view: &View, from: Wall, to: Wall) -> Self {
        let period = view.eras.period(from, to);
        let mut hours: Vec<_> = period.pieces.iter().flat_map(|(begin, end)| view.hours(*begin, *end)).collect();
        hours.dedup();
        let (Some(first), Some(last)) = (hours.iter().map(|h| view.eras.wall(h.0).0).min(), hours.iter().map(|h| view.eras.wall_end(h.1).0).max()) else {
            return Self::asked(view, from, to);
        };
        let (from, to) = (Wall(first - period.before), Wall(last + period.after + period.not_yet));
        let known: i64 = hours.iter().map(|(begin, end)| end.0 - begin.0).sum();
        let (gone, pieces): (Vec<_>, Vec<_>) = hours.into_iter().partition(|(begin, _)| *begin < view.alive.kept_from);
        Self {
            from,
            to,
            pieces,
            before: period.before,
            after: period.after,
            not_yet: period.not_yet,
            no_longer_kept: gone.iter().map(|(begin, end)| end.0 - begin.0).sum(),
            never_shown: to.0 - from.0 - period.before - period.after - period.not_yet - known,
        }
    }
}
