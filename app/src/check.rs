//! The first try of the settings: ask each source once, say what came and what did not, and save nothing.
use crate::screen::answer;
use crate::settings::App;
use footprint_etl::ask::{Calls, InTime};
use footprint_etl::facts::{Reading, State};
use footprint_etl::reasons::{Facts, Gap, Step, Trouble};
use footprint_etl::shape::{Source, Things};
use footprint_etl::time::{RealTime, Time};
use serde_json::Value;
use std::sync::Arc;

/// So many missing numbers of one source are listed.
const LISTED: usize = 20;

/// `true`: there is a number for everything.
pub fn check(app: &App) -> Result<bool, String> {
    let (calls, time, mut good) = (InTime::default(), RealTime::default(), true);
    for (place, source) in app.settings.shape.sources.iter().enumerate() {
        let asking = app.settings.asking[place];
        let reading = match calls.call(place, &app.sources[place], asking.limit) {
            None => Gap::from(Trouble::in_step(Step::Ask)).into(),
            Some(Err(failure)) => failure.gap(Facts::default()).into(),
            Some(Ok(came)) => {
                let now = time.clocks().wall;
                app.transforms[place].then_sort(came, source, &on_the_list(source).into(), asking.age, now)
            }
        };
        let missing = missing(source, &reading);
        answer(format_args!("{}: {}", source.name, says(source, &reading)))?;
        missing.iter().take(LISTED).try_for_each(answer)?;
        if missing.len() > LISTED {
            answer(format_args!("  and {} more", missing.len() - LISTED))?;
        }
        good &= matches!(reading.state, State::Number(_)) && missing.is_empty();
    }
    Ok(good)
}

fn on_the_list(source: &Source) -> Vec<Arc<str>> {
    let Things::Listed(names) = &source.things else { return vec![] };
    let mut all: Vec<Arc<str>> = names.iter().map(|name| name.as_str().into()).collect();
    all.sort();
    all
}

fn why(gap: &Gap) -> String {
    format!("no number: {} ({})", gap.trouble.kind.says(), Value::Object(gap.trouble.seen(&gap.facts)))
}

/// About the source itself. A line that nobody could use is no trouble, but somebody may wonder where it is.
fn says(source: &Source, reading: &Reading) -> String {
    let came = match (&reading.state, &source.things) {
        // Others may have come, too. Those stand in the evidence.
        (State::Number(n), Things::Listed(names)) => format!("{n} of {} came", names.len()),
        (State::Number(n), _) => format!("{n} came"),
        (State::Gap(gap), _) => why(gap),
    };
    if reading.not_used > 0 { format!("{came}, lines not used: {}", reading.not_used) } else { came }
}

/// One line for everything in it that has no number.
fn missing(source: &Source, reading: &Reading) -> Vec<String> {
    let mut missing = vec![];
    for thing in &reading.things {
        if let State::Gap(gap) = &thing.state {
            missing.push(format!("  {}: {}", thing.name, why(gap)));
        }
        for (value, state) in source.values.iter().zip(&thing.values) {
            if let State::Gap(gap) = state {
                missing.push(format!("  {}, {}: {}", thing.name, value.name, why(gap)));
            }
        }
    }
    for one in reading.crowd.iter().flat_map(|crowd| &crowd.members) {
        for (value, number) in source.values.iter().zip(&one.values) {
            if let Err(kind) = number {
                missing.push(format!("  {}, {}: {}", one.name, value.name, why(&(*kind).into())));
            }
        }
    }
    missing
}
