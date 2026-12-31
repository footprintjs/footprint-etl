//! One look at everything, as a flowchart. A timer outside starts it again and again, so no run of it
//! ever gets long, and its record shows step by step what happened.
//!
//! Everything about the app is a setting or a port. In here is nothing that knows an app.
mod after;
mod begin;
mod chart;
mod collector;
mod desk;
mod expected;
mod goodbye;
mod news;
mod source;
#[cfg(test)]
mod lost_notebook;
#[cfg(test)]
mod measure;
#[cfg(test)]
mod new_start;
#[cfg(test)]
pub(crate) mod tests;
#[cfg(test)]
mod with_transforms;
pub use chart::look;
pub use collector::{Collector, Outcome};
pub use desk::Desk;
use goodbye::goodbye;

use crate::ask::{Age, Calls, GRACE, Source};
use crate::facts::Crowd;
use crate::shape::{self, Shape};
use crate::tell::{Patience, Tell};
use crate::time::Time;
use crate::transform::Transforms;
use footprint_rs::{Observer, Run};
use std::sync::Arc;
use std::time::Duration;

#[derive(Clone, Debug)]
pub struct Settings {
    /// Seconds from one look to the next.
    pub pace: i64,
    pub shape: Shape,
    /// One for each source of the shape, in the same order.
    pub asking: Vec<Asking>,
    /// Somebody else may hold the file of the book for a moment. So long each look waits for it.
    pub busy: Duration,
    /// So many sources are asked at the same time. They mostly wait, so each can have its own thread.
    pub at_once: usize,
    /// So long a look waits for one message to go out, at most. Not longer than that, whatever the port for them does.
    pub telling: Duration,
    /// How long numbers may be missing until somebody hears of it.
    pub patience: Patience,
    /// Somebody hears of it when the clock was set by at least so many seconds.
    pub clock: i64,
}
/// How one source is asked.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Asking {
    pub limit: Duration,
    /// All tries together, so 1 means that there is no second one.
    pub tries: usize,
    /// Before each further try, in thousandths of a second.
    pub pause: i64,
    pub age: Age,
}

pub type Listener = dyn Fn(&Run, &Outcome) + Send + Sync;
/// All the ways out of here.
pub struct Ports {
    /// One for each source of the shape, in the same order.
    pub sources: Vec<Arc<dyn Source>>,
    pub calls: Arc<dyn Calls>,
    pub time: Arc<dyn Time>,
    pub tell: Arc<dyn Tell>,
    /// Does somebody want us to end?
    pub stop: Arc<dyn Fn() -> bool + Send + Sync>,
    /// Only where things come and go: the place for the rows of those who came.
    pub rows: Option<Arc<dyn Rows>>,
    /// What is done with an answer before it is sorted: one for each source of the shape, in the same order, or none at all.
    pub transforms: Vec<Transforms>,
    /// More recorders that want to listen.
    pub observers: Vec<Arc<dyn Observer>>,
    /// Gets the whole record of each look, and what came of it.
    pub record: Option<Arc<Listener>>,
}

/// The rows of those who come and go. They can stay in a database that the app has already.
///
/// They are written before the facts. So a look that the facts call saved has its rows, too. Rows of a look
/// that is not saved in the facts do not count.
pub trait Rows: Send + Sync {
    /// Written twice for the same moment, the second one counts. The error is a number of the database.
    fn keep(&self, source: &shape::Source, when: When, crowd: &Crowd, not_used: i64) -> Result<(), i64>;
}
/// From when until when a look counts, in seconds on our own line, and what the clock on the wall showed at its beginning.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct When {
    pub at: i64,
    pub until: i64,
    pub wall: i64,
}

impl Settings {
    /// Mistakes that would only show after days. So the loop does not even start with them.
    pub fn check(&self) -> Result<(), String> {
        self.check_with(&[])
    }
    /// The same for an app that has transforms.
    pub fn check_with(&self, transforms: &[Transforms]) -> Result<(), String> {
        let sources = &self.shape.sources;
        if self.pace < 1 {
            return Err("the pace must be at least one second".into());
        }
        if sources.is_empty() || sources.len() > 500 || self.asking.len() != sources.len() || self.at_once == 0 {
            return Err("it needs between 1 and 500 sources, for each of them how to ask it, and at least one that is asked at once".into());
        }
        if self.patience.misses < 1 || self.patience.seconds < 0 || self.clock < 1 {
            return Err("somebody can hear of it after one miss at the earliest, and when the clock was set by one second at least".into());
        }
        unique("source", sources.iter().map(|s| s.name.as_str()))?;
        for (source, asking) in sources.iter().zip(&self.asking) {
            let inside = |e: String| format!("in the source {:?}: {e}", source.name);
            unique("value", source.values.iter().map(|v| v.name.as_str())).map_err(inside)?;
            if source.values.iter().any(|v| v.decimals > 9) {
                return Err(inside("a value can have nine decimals at most".into()));
            }
            match &source.things {
                shape::Things::Listed(names) if names.is_empty() => return Err(inside("the list of things is empty".into())),
                shape::Things::Listed(names) => unique("thing", names.iter().map(String::as_str)).map_err(inside)?,
                shape::Things::Learned { .. } => (),
                shape::Things::ComeAndGo(keep) => {
                    if keep.by.iter().chain([&keep.add_up]).flatten().any(|n| *n >= source.values.len()) {
                        return Err(inside("a ranking or a total names a value that is not there".into()));
                    }
                    if keep.most.is_some() && keep.by.is_empty() {
                        return Err(inside("it says how many to keep, but not by which values".into()));
                    }
                }
            }
            if asking.tries == 0 || asking.limit.is_zero() || asking.pause < 0 || asking.age.oldest < 0 || asking.age.ahead < 0 {
                return Err(inside("it needs one try at least, a limit, and no time below zero".into()));
            }
        }
        if !transforms.is_empty() && transforms.len() != sources.len() {
            return Err("it needs transforms for each source, or none at all".into());
        }
        for (source, transforms) in sources.iter().zip(transforms) {
            transforms.check(&source.values).map_err(|e| format!("in the source {:?}: {e}", source.name))?;
        }
        // All tries of a look, the waiting for files that somebody else holds, and one message have to fit into its time.
        // If they did not, the looks after it would be missing.
        let all = self.longest(transforms);
        if all > i128::from(self.pace) * 1000 {
            return Err(format!("one look may take {:.1} seconds, and that is too long for a look every {} seconds", all as f64 / 1000.0, self.pace));
        }
        Ok(())
    }
    /// The longest time that a look can wait for others, in thousandths of a second. More messages than one go out only when there is
    /// time for them.
    fn longest(&self, transforms: &[Transforms]) -> i128 {
        let (busy, telling) = (self.busy.as_millis() as i128, self.telling.as_millis() as i128);
        let each = self.asking.iter().zip(&self.shape.sources).enumerate().map(|(place, (a, source))| {
            // A source gets a little longer than its limit, to end the call itself.
            let one = (a.limit + GRACE).as_millis() as i128 + i128::from(a.pause);
            // The rows of those who come and go have a file of their own, and somebody can hold that one, too.
            let transforms = transforms.get(place).map_or(0, |t| t.longest().as_millis() as i128);
            a.tries as i128 * one - i128::from(a.pause) + transforms + if source.crowd().is_some() { busy } else { 0 }
        });
        let (sum, longest, workers) = (each.clone().sum::<i128>(), each.max().unwrap_or(0), self.at_once as i128);
        // Whoever is asked last waits until one of the workers is free.
        busy + telling + if self.at_once >= self.asking.len() { longest } else { longest + (sum - longest) / workers }
    }
}
/// A name that is there twice would be two series with the same name.
pub(crate) fn unique<'a>(what: &str, names: impl Iterator<Item = &'a str>) -> Result<(), String> {
    let mut seen = std::collections::HashSet::new();
    for name in names {
        if !crate::names::is_usable(name) {
            return Err(format!("{name:?} cannot be the name of a {what}"));
        }
        if !seen.insert(name) {
            return Err(format!("the {what} {name:?} is there twice"));
        }
    }
    Ok(())
}
