//! Change what came, before it is sorted and saved: with ready steps, or with an app's own.
//!
//! Each source can have a list of transforms. In the flowchart of a look they are a subflow of their own, one step for each. An
//! app's own transform is a function ([`Transform`]), a flowchart ([`Step::flow`]) or a program in any language
//! ([`crate::adapters::TransformProgram`]).
//!
//! What a transform loses is never the fault of the source. So whatever it gives back is compared with what went in: see `honest`.
mod compute;
mod honest;
pub(crate) mod json;
mod once;
pub use compute::{Compute, Factor, Formula};
pub(crate) use honest::with_new_names;

use crate::ask::{Answer, Clock, Field, Line};
use crate::reasons::{Detail, Fact, Facts, Gap, Kind, Trouble};
use footprint_rs::{ArrayMerge, Flow, Mapping, Scope};
use serde_json::Value;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;
use std::time::Duration;

/// A function of an app. It has to come to its end by itself: nobody can end it from outside.
pub trait Transform: Send + Sync {
    /// All lines of one answer go in, and the lines that count from now on come out. `values` of a line has one place for each of
    /// the `columns`.
    fn apply(&self, lines: Vec<Line>, columns: &[Column]) -> Result<Vec<Line>, Broke>;
    /// So long it can take at most. The settings are refused when a look has no time for it.
    fn longest(&self) -> Duration {
        Duration::ZERO
    }
}
/// What stands in one place of a line.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Column {
    pub name: String,
    pub decimals: u32,
    /// It does not come from the source. A transform makes it.
    pub made: bool,
}

/// The transforms of one source.
#[derive(Clone, Default)]
pub struct Transforms {
    /// What stands in each place of a line: first the values that are saved, in their order, then whatever else the transforms need.
    /// The source has to give a place for each of them.
    pub columns: Vec<Column>,
    pub steps: Vec<Step>,
}
#[derive(Clone)]
pub struct Step {
    how: How,
    /// It gives other names than it got, for example a sum for each group. Then nobody can say who was left out.
    new_names: bool,
}
#[derive(Clone)]
enum How {
    Compute(Compute),
    Own(Arc<dyn Transform>),
    Flow(Arc<Flow>, Duration),
}
impl Transforms {
    /// Mistakes that would only show while it runs.
    pub(crate) fn check(&self, values: &[crate::shape::Value]) -> Result<(), String> {
        if self.steps.is_empty() {
            return if self.columns.is_empty() { Ok(()) } else { Err("it has places for transforms, and no transform".into()) };
        }
        let first = self.columns.iter().map(|c| (&c.name, c.decimals)).take(values.len());
        if !first.eq(values.iter().map(|v| (&v.name, v.decimals))) {
            return Err("the first places of a line for its transforms must be its values".into());
        }
        crate::look::unique("value", self.columns.iter().map(|c| c.name.as_str()))?;
        let mut open: Vec<bool> = self.columns.iter().map(|c| c.made).collect();
        for step in &self.steps {
            let How::Compute(compute) = &step.how else {
                // Nobody can see from outside which ones it makes.
                open.fill(false);
                continue;
            };
            for formula in &compute.0 {
                let places = formula.from.iter().map(|(place, decimals, _)| (*place, *decimals)).chain([formula.into]);
                for (place, decimals) in places {
                    if self.columns.get(place).is_none_or(|c| c.decimals != decimals) {
                        return Err("a formula names a place that is not there, or with other decimals".into());
                    }
                }
                if formula.from.is_empty() {
                    return Err("a formula needs at least one number that goes in".into());
                }
                if let Some((place, ..)) = formula.from.iter().find(|(place, ..)| open[*place]) {
                    return Err(format!("{:?} is used before a transform has made it", self.columns[*place].name));
                }
            }
            compute.0.iter().for_each(|formula| open[formula.into.0] = false);
        }
        match open.iter().position(|open| *open) {
            Some(place) => Err(format!("{:?} is made by a transform, and there is none that makes it", self.columns[place].name)),
            None => Ok(()),
        }
    }
    /// So long all of them together can take at most.
    pub(crate) fn longest(&self) -> Duration {
        self.steps.iter().map(Step::longest).sum()
    }
    /// The step number `n`, counted from 0. With the answer comes whether it has other names now.
    /// `s`: the step of the flowchart that does it. An app's own flowchart runs inside of it.
    pub(crate) fn apply(&self, n: usize, s: &mut Scope<'_>, mut answer: Answer, clock: Clock) -> Result<(Answer, bool), Gap> {
        if n == 0 {
            for line in &mut answer.lines {
                line.values.resize(self.columns.len(), Field::NotThere);
                for (field, _) in line.values.iter_mut().zip(&self.columns).filter(|(_, column)| column.made) {
                    *field = Field::NotThere;
                }
            }
        }
        // Only after the last one of an app is it clear that nobody has made a value. What `compute` lacks is seen there.
        let is_last = |n: usize| self.steps.iter().rposition(|step| !matches!(step.how, How::Compute(_))) == Some(n);
        let (mut answer, new_names) = self.steps[n].apply(s, &self.columns, answer, clock).map_err(|broke| broke.gap(n + 1))?;
        if is_last(n) {
            honest::nobody_made(&mut answer.lines, &self.columns);
        }
        Ok((answer, new_names))
    }
}
impl Step {
    pub fn compute(compute: Compute) -> Self {
        Self { how: How::Compute(compute), new_names: false }
    }
    pub fn own(transform: Arc<dyn Transform>) -> Self {
        Self { how: How::Own(transform), new_names: false }
    }
    /// A flowchart that reads `came` and writes `lines`, each a list of objects as in [`crate::adapters::TransformProgram`]. All of
    /// them stand in the record of the look then, so this is for answers that are not large. `longest`: how long it can take at most.
    /// It has to keep to that by itself.
    pub fn flow(flow: Flow, longest: Duration) -> Self {
        Self { how: How::Flow(Arc::new(flow), longest), new_names: false }
    }
    pub fn with_new_names(self) -> Self {
        Self { new_names: true, ..self }
    }
    /// How it is called in the picture of the flowchart.
    pub(crate) fn name(&self) -> &'static str {
        match self.how {
            How::Compute(_) => "compute",
            How::Own(_) => "your own",
            How::Flow(..) => "your flowchart",
        }
    }
    fn longest(&self) -> Duration {
        match &self.how {
            How::Compute(_) => Duration::ZERO,
            How::Own(own) => own.longest(),
            How::Flow(_, longest) => *longest,
        }
    }

    fn apply(&self, s: &mut Scope<'_>, columns: &[Column], mut answer: Answer, clock: Clock) -> Result<(Answer, bool), Broke> {
        // A line about nobody can only be counted, and what is wrong with an earlier transform stays wrong.
        let is_aside = |l: &Line| l.thing.is_empty() || matches!(l.why, Some(Kind::TransformLeftOut | Kind::TransformNewName));
        let (aside, before): (Vec<Line>, Vec<Line>) = std::mem::take(&mut answer.lines).into_iter().partition(is_aside);
        if before.iter().all(|l| l.why.is_some()) {
            // Nobody has a number. Then there is nothing to change.
            let is_somebody = !before.is_empty() || aside.iter().any(|l| !l.thing.is_empty());
            return Ok((Answer { lines: [before, aside].concat(), ..answer }, self.new_names && is_somebody));
        }
        let lines = match &self.how {
            How::Compute(compute) => compute.apply(before),
            How::Own(own) => {
                let after = caught(|| own.apply(before.clone(), columns))?;
                honest::compared(before, after, columns, self.new_names, clock)?
            }
            How::Flow(flow, _) => {
                let after = caught(|| run(s, flow, &before, columns))?;
                honest::compared(before, after, columns, self.new_names, clock)?
            }
        };
        let lines = honest::with_earlier(lines, aside);
        let whole = if self.new_names { answer.whole.with_names(lines.iter().map(|line| &line.thing)) } else { answer.whole };
        Ok((Answer { lines, whole, ..answer }, self.new_names))
    }
}
/// It is somebody else's code, so it may also crash. Nothing of what a crash says is kept.
fn caught(what: impl FnOnce() -> Result<Vec<Line>, Broke>) -> Result<Vec<Line>, Broke> {
    catch_unwind(AssertUnwindSafe(what)).unwrap_or(Err(Broke::Failed { code: None }))
}
fn run(s: &mut Scope<'_>, flow: &Flow, before: &[Line], columns: &[Column]) -> Result<Vec<Line>, Broke> {
    // What a flowchart is given it can only read. So what it writes has another name.
    const CAME: &str = "came";
    const LINES: &str = "lines";
    let given: Vec<Value> = before.iter().map(|line| json::give(line, columns)).collect();
    let failed = |_| Broke::Failed { code: None };
    s.set(CAME, given).map_err(failed)?;
    s.mount("own", flow, &Mapping::fields(&[(CAME, CAME)], &[(LINES, LINES)]).arrays(ArrayMerge::Replace)).map_err(failed)?;
    let after = s.get(LINES).and_then(Value::as_array).ok_or(Broke::Unreadable { line: 0 })?;
    after.iter().zip(1..).map(|(line, n)| json::take(line, columns).ok_or(Broke::Unreadable { line: n })).collect()
}

/// Why there is nothing after a transform.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Broke {
    /// It could not even be started: the error number of the system.
    NotStarted { code: i64 },
    /// It ended with this number, or it crashed.
    Failed { code: Option<i64> },
    /// Our own time limit ended it.
    Limit,
    TooLong { most: i64 },
    /// So many lines from the beginning stood something that nobody can read. 0: there was no list of lines at all.
    Unreadable { line: i64 },
    /// Lines went in, and none came out.
    Nothing,
}
impl Broke {
    /// `n`: which transform it was, counted from 1.
    pub(crate) fn gap(self, n: usize) -> Gap {
        let facts = Facts::default().with(Fact::Transform, n as i64);
        let (kind, code, facts) = match self {
            Self::NotStarted { code } => (Kind::TransformNotStarted, Some(code), facts),
            Self::Failed { code } => (Kind::TransformFailed, code, facts),
            Self::Limit => (Kind::TransformLimit, None, facts),
            Self::TooLong { most } => (Kind::TransformUnreadable, None, facts.with(Fact::MostBytes, most)),
            Self::Nothing => (Kind::TransformGaveNone, None, facts),
            Self::Unreadable { line } => (Kind::TransformUnreadable, None, facts.with(Fact::AtLine, line)),
        };
        Gap::new(Trouble { kind, detail: code.map(Detail::Code) }, facts)
    }
}


#[cfg(test)]
mod tests;
