//! All transforms of one answer, and then the sorting, outside of a look: for the first try of new settings.
use super::{Transforms, with_new_names};
use crate::ask::{Age, Answer, Clock, Expected, sort};
use crate::facts::Reading;
use crate::reasons::{Facts, Gap, Step, Trouble};
use crate::shape::Source;
use crate::steps::step;
use footprint_rs::{Error, Flow, Options};
use std::sync::{Arc, Mutex};

impl Transforms {
    /// The same as [`sort`] for an answer that these transforms change first. A look comes to the same reading.
    pub fn then_sort(&self, answer: Answer, source: &Source, expected: &Expected, age: Age, now: i64) -> Reading {
        if self.steps.is_empty() || answer.lines.is_empty() {
            return sort(answer, source, expected, age, now);
        }
        let desk = Arc::new(Mutex::new(Ok((answer, false))));
        let flow = (0..self.steps.len()).fold(Flow::new(), |flow, n| {
            let (all, desk) = (self.clone(), desk.clone());
            flow.then(step(format!("transform-{}", n + 1), move |s| {
                let mut desk = desk.lock().map_err(|_| Error("it crashed before".into()))?;
                if let Ok((answer, before)) = &mut *desk
                    && !answer.lines.is_empty()
                {
                    let before = *before;
                    *desk = all.apply(n, s, std::mem::take(answer), Clock { age, now }).map(|(answer, new_names)| (answer, before || new_names));
                }
                Ok(())
            }))
        });
        let done = flow.run_with(Options::default());
        let done = match (done, desk.lock()) {
            (Ok(_), Ok(mut desk)) => std::mem::replace(&mut *desk, Ok(Default::default())),
            _ => Err(Gap::new(Trouble::in_step(Step::Transform), Facts::default())),
        };
        match done {
            Err(gap) => gap.into(),
            Ok((answer, new_names)) => {
                let reading = sort(answer, source, expected, age, now);
                if new_names { with_new_names(reading) } else { reading }
            }
        }
    }
}
