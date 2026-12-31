//! What is new, why, and into the book with it.
use super::desk::desk;
use super::expected;
use crate::book::{Moment, News};
use crate::reasons::{self, Fact, Kind, Reason, Why};
use footprint_rs::{Key, Result, Scope, State};
use serde_json::{Map, Value, json};

/// New troubles that need a reason, each only once.
pub(super) const CASES: Key<Vec<Value>> = Key::new("cases");
/// How many there are.
pub(super) const MISSING: Key<usize> = Key::new("missing");
/// The reasons, in the same order.
pub(super) const REASONS: Key<Vec<Value>> = Key::new("reasons");
/// So many rows were written, or the trouble that kept them out of the book.
const SAVED: Key<Value> = Key::new("saved");
const ROWS: Key<usize> = Key::new("rows");

pub(super) fn compare(s: &mut Scope<'_>) -> Result<()> {
    let desk = desk(s)?;
    let mut now = desk.now();
    now.readings = (0..desk.settings.asking.len()).filter_map(|place| desk.slot(place).reading.take()).collect();
    if now.readings.len() != desk.settings.asking.len() {
        now.readings.clear();
        return Err(footprint_rs::Error("a source without a reading".into()));
    }
    let (at, holes) = (now.moment()?.at, desk.pocket().notes.holes.clone());
    if now.refused.is_none() {
        match desk.shelf().ask(|book| book.compare(at, holes, &now.readings)) {
            Ok(news) => {
                s.put(ROWS, news.rows.len())?;
                now.news = Some(news);
            }
            Err(gap) => now.refused = Some(gap),
        }
    }
    questions(s, now.news.as_ref())
}
/// Which new troubles need a reason?
pub(super) fn questions(s: &mut Scope<'_>, news: Option<&News>) -> Result<()> {
    let cases: Vec<_> = news.into_iter().flat_map(|news| &news.cases).map(|case| reasons::question(case.trouble, &case.facts())).collect();
    s.put(MISSING, cases.len())?;
    s.put(CASES, cases)
}

/// The answer of the subflow for one trouble.
pub(super) fn reason(state: &State) -> Value {
    let take = |name: &str| (name.to_owned(), state.get(name).cloned().unwrap_or_default());
    Value::Object(["why", "place", "seen"].map(take).into_iter().collect())
}

/// The reason for each of them, in the same order.
pub(super) fn reasons(s: &mut Scope<'_>, news: &News) -> Result<Vec<Reason>> {
    let answers = s.optional(REASONS)?.unwrap_or_default();
    Ok(news.cases.iter().enumerate().map(|(n, case)| {
        // Even if the search for the reason broke, what was seen gets into the book.
        answers.get(n).and_then(reasons::answer).unwrap_or_else(|| {
            let mut seen: Map<String, Value> = case.trouble.seen(&case.facts().with(Fact::WhyBroke, 1));
            seen.insert("kind".into(), json!(case.trouble.kind));
            Reason { why: Why::Unknown, place: case.trouble.kind.place(), seen }
        })
    }).collect())
}

pub(super) fn save(s: &mut Scope<'_>) -> Result<()> {
    let desk = desk(s)?;
    let mut now = desk.now();
    if let Some(news) = now.news.take() {
        let reasons = reasons(s, &news)?;
        let moment = now.moment()?;
        let moment = Moment { at: moment.at, until: moment.until, line: &moment.line };
        let saved = desk.shelf().ask(|book| {
            book.save(&moment, news, &reasons, &now.readings)?;
            // It may have learned somebody, and at the next look the book can be away.
            Ok(expected::from_the_book(&desk.settings, book).ok())
        });
        match saved {
            Ok(names) => (now.saved, now.expected) = (true, names.unwrap_or_else(|| std::mem::take(&mut now.expected))),
            Err(gap) => now.refused = Some(gap),
        }
    }
    let refused = now.refused.as_ref().map(|gap| gap.trouble);
    s.put(SAVED, if now.saved { json!(true) } else { json!(refused.unwrap_or(Kind::Several.into())) })
}
