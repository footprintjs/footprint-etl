//! The flowchart of one look. Only the wiring. What the steps do is in the files next to it.
//!
//! ```text
//! begin ─▶ each source ─▶ compare ─▶ anything missing? ─yes─▶ WHY? ─▶ save ─▶ how did it end? ─▶ who has to
//!            │                              └──────no──────────────▶┘          hear it? ─▶ note ─▶ send
//!            └ time to ask? ─▶ ask ─▶ transform ─▶ sort ─▶ keep the rows
//!                                      └ one step for each transform of this source, if it has any
//! ```
use super::desk::Desk;
use super::{after, begin, news, source};
use crate::reasons::{self, Step};
use crate::steps::{nothing, step};
use crate::tell;
use crate::transform;
use footprint_rs::{ArrayMerge, FailurePolicy, Flow, Mapping, Operator, Predicate, Rule, Stage};
use serde_json::{Value, json};
use std::sync::Arc;

pub fn look(desk: &Arc<Desk>) -> Flow {
    Flow::new()
        .subflow_with("look", see_and_save(desk), Mapping::default())
        .catch_error(after::BROKE.name())
        .subflow_with("after", tell_and_note(desk), Mapping::fields(&[], &[]).input(after::hand_over))
        .catch_error(after::BROKE_AFTER.name())
        .then(step("last-word", after::last_word))
}

/// The plan of a look for a screen: its flowchart, and the ones that it runs once for each source and for each trouble.
/// The engine's own export shows only that there is one for each. So they stand here under the name of the step that runs them.
pub(super) fn plan(desk: &Arc<Desk>) -> Value {
    let sources = desk.settings.shape.sources.iter().enumerate();
    let with_transforms = sources.filter(|(place, _)| !transforms_of(desk, *place).is_empty()).map(|(place, source)| (source.name.clone(), one_source(transforms_of(desk, place)).to_spec()));
    json!({
        "look": look(desk).to_spec(),
        "sources": one_source(&[]).to_spec(),
        "sources_with_transforms": with_transforms.collect::<serde_json::Map<_, _>>(),
        "why": reasons::why().to_spec(),
        "patience": tell::patience(desk.settings.patience).to_spec(),
    })
}

fn see_and_save(desk: &Arc<Desk>) -> Flow {
    let (settings, theirs) = (&desk.settings, desk.clone());
    Flow::new()
        .then(step(Step::Begin.word(), begin::begin))
        .parallel_for_each("sources", begin::SOURCES.name(), "came", settings.asking.len(), FailurePolicy::BestEffort, move |_, place| Ok(one_source(transforms_of(&theirs, place))))
        .concurrency(settings.at_once)
        .item_output("sources", source::shown)
        .then(step(Step::Compare.word(), news::compare))
        .decide_rules("anything-missing", yes_if(news::MISSING.name()), "no", vec![why_each(), nothing("no")])
        .then(step(Step::Save.word(), news::save))
}

fn transforms_of(desk: &Desk, place: usize) -> &[transform::Step] {
    desk.ports.transforms.get(place).map_or(&[], |transforms| &transforms.steps)
}
/// A subflow for each source. When it breaks, only this source has no number.
pub(super) fn one_source(transforms: &[transform::Step]) -> Flow {
    let mut ask = Flow::new()
        .then(step(Step::TimeToAsk.word(), source::time_to_ask))
        .decide_rules(
            "now-or-later",
            vec![Rule::new(Step::LeaveAlone.word(), vec![Predicate::new(source::RESTS.name(), Operator::Gt, json!(0))]).label("it said no a moment ago")],
            Step::Ask.word(),
            vec![step(Step::LeaveAlone.word(), source::leave_alone), step(Step::Ask.word(), source::ask)],
        );
    if !transforms.is_empty() {
        ask = ask.subflow_with(Step::Transform.word(), all_transforms(transforms), Mapping::fields(&[("index", "index")], &[]));
    }
    let ask = ask
        .then(step(Step::Sort.word(), source::sort_it))
        .then(step(Step::KeepRows.word(), source::keep_rows));
    Flow::new()
        .subflow_with("source", ask, Mapping::fields(&[("item", "item"), ("index", "index")], &[]))
        .catch_error(source::BROKE.name())
        .then(step("came", source::came))
}

/// One step for each, in the order of the settings.
fn all_transforms(transforms: &[transform::Step]) -> Flow {
    transforms.iter().enumerate().fold(Flow::new(), |flow, (n, how)| {
        flow.then(step(format!("transform-{}", n + 1), move |s| source::transform(s, n)).named(how.name()))
    })
}

/// WHY? Once for each different trouble of each source.
pub(super) fn why_each() -> Stage {
    let each = Flow::new()
        .parallel_for_each("why", news::CASES.name(), news::REASONS.name(), 100_000, FailurePolicy::BestEffort, |_, _| Ok(reasons::why()))
        .concurrency(1)
        .item_output("why", |_, state| Ok(news::reason(state)));
    mount("yes", each, news::CASES.name(), news::REASONS.name())
}

fn tell_and_note(desk: &Arc<Desk>) -> Flow {
    let numbers = desk.settings.patience;
    let each = Flow::new()
        .parallel_for_each("patience", after::CASES.name(), after::VERDICTS.name(), 100_000, FailurePolicy::BestEffort, move |_, _| Ok(tell::patience(numbers)))
        .concurrency(1)
        .item_output("patience", |_, state| Ok(json!(state.contains_key(tell::TELL.name()))));
    Flow::new()
        .then(step(Step::HowDidItEnd.word(), after::how_did_it_end))
        .then(step(Step::WhoIsMissing.word(), after::who_is_missing))
        .decide_rules("anybody-new", yes_if(after::WAITING.name()), "no", vec![mount("yes", each, after::CASES.name(), after::VERDICTS.name()), nothing("no")])
        .then(step(Step::Words.word(), after::words))
        .then(step(Step::Note.word(), after::note))
        .then(step(Step::Send.word(), after::send))
}

pub(super) fn yes_if(count: &str) -> Vec<Rule> {
    vec![Rule::new("yes", vec![Predicate::new(count, Operator::Gt, json!(0))])]
}
/// A flowchart as one branch: one list goes in, one comes out.
fn mount(name: &'static str, flow: Flow, from: &'static str, into: &'static str) -> Stage {
    Stage::new(name, move |s| s.mount("each", &flow, &Mapping::fields(&[(from, from)], &[(into, into)]).arrays(ArrayMerge::Replace)))
}

/// Which step of ours broke? The library says where: `look/sources~2/source/sort#12`.
pub(super) fn step_of(broke: &Value) -> Step {
    let place = broke.get("stageId").and_then(Value::as_str).unwrap_or_default();
    place.rsplit('/').find_map(|part| Step::from_word(part.split(['#', '~']).next().unwrap_or_default())).unwrap_or(Step::Somewhere)
}
