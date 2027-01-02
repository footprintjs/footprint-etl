//! WHY? A subflow for each new trouble. Equal troubles of one source share one.
use super::{Kind, Place, Why, rules};
use crate::steps::step;
use footprint_rs::{Error, Flow, Key, Result, Scope, Stage};
use serde_json::{Map, Value, json};

/// What the look hands over for one trouble.
const TROUBLE: Key<Trouble> = Key::new("item");
#[derive(serde::Serialize, serde::Deserialize)]
struct Trouble {
    kind: String,
    #[serde(default)]
    seen: Map<String, Value>,
}
const KIND: Key<String> = Key::new("kind");
const PLACE: Key<String> = Key::new("place");
const SEEN: Key<Map<String, Value>> = Key::new("seen");
const WHY: Key<String> = Key::new("why");

/// Reads `item` with the `kind` of trouble and what was `seen`. Writes `why`, `place` and `seen`.
pub fn why() -> Flow {
    let reasons: Vec<Stage> = Why::ALL.iter().map(|why| Stage::new(why.word(), move |s| s.put(WHY, why.word().into()))).collect();
    Flow::new()
        .then(step("what-did-we-see", what_did_we_see))
        .decide_rules("which-rule-fits", rules(), Why::Unknown.word(), reasons)
        .then(step("evidence", evidence))
}

fn what_did_we_see(s: &mut Scope<'_>) -> Result<()> {
    let trouble = s.value(TROUBLE)?;
    let kind = Kind::from_word(&trouble.kind).ok_or_else(|| Error("a kind of trouble that is not on our list".into()))?;
    s.put(KIND, kind.word().into())?;
    s.put(PLACE, kind.place().word().into())?;
    s.put(SEEN, trouble.seen)
}

/// The kind of trouble is part of the evidence. It is more exact than the reason.
fn evidence(s: &mut Scope<'_>) -> Result<()> {
    let kind = s.value(KIND)?;
    s.edit(SEEN, |seen| {
        seen.insert("kind".into(), json!(kind));
        Ok(())
    })
}

/// One trouble, as [`why`] wants it in `item`.
pub fn question(trouble: super::Trouble, facts: &super::Facts) -> Value {
    json!({"kind": trouble.kind, "seen": trouble.seen(facts)})
}
/// The answer of [`why`] out of its last state.
pub fn answer(state: &Value) -> Option<super::Reason> {
    Some(super::Reason {
        why: Why::from_word(state.get("why")?.as_str()?)?,
        place: Place::from_word(state.get("place")?.as_str()?)?,
        seen: state.get("seen")?.as_object()?.clone(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use footprint_rs::Options;

    fn ask(kind: &str, seen: Value) -> footprint_rs::Run {
        why().run_with(Options::default().with_initial(TROUBLE, Trouble { kind: kind.into(), seen: seen.as_object().unwrap().clone() }).unwrap()).unwrap()
    }

    #[test]
    fn each_kind_of_trouble_gets_its_reason_and_keeps_its_evidence() {
        let right = [
            ("limit", "no_answer", "timeout", "the_call"),
            ("still_hanging", "no_answer", "timeout", "the_call"),
            ("said_no_answer", "no_answer", "timeout", "the_call"),
            ("said_no_connection", "no_connection", "unavailable", "the_call"),
            ("said_refused", "refused", "not-permitted", "the_call"),
            ("said_busy", "busy", "unavailable", "the_call"),
            ("said_error", "error_answer", "unavailable", "the_call"),
            ("script_failed", "unknown", "not-collected", "the_call"),
            ("nothing_yet", "nothing_yet", "not-collected", "the_call"),
            ("never_came", "nothing_yet", "not-collected", "the_call"),
            ("no_answer_yet", "no_answer", "timeout", "the_call"),
            ("packed", "unreadable", "invalid-data", "the_answer"),
            ("door_closed", "our_error", "not-collected", "our_program"),
            ("door_ended", "our_error", "not-collected", "our_program"),
            ("not_sent_on", "our_error", "not-collected", "our_program"),
            ("not_noted", "our_error", "not-collected", "our_program"),
            ("not_kept", "our_error", "not-collected", "our_program"),
            ("too_long", "unreadable", "invalid-data", "the_answer"),
            ("no_text", "unreadable", "invalid-data", "the_answer"),
            ("no_lines", "empty", "no-match", "the_answer"),
            ("not_there", "not_in_answer", "no-match", "the_answer"),
            ("no_value", "not_in_answer", "no-match", "the_answer"),
            ("never_had", "nothing_yet", "not-collected", "the_answer"),
            ("no_number", "unreadable", "invalid-data", "the_answer"),
            ("no_time", "unreadable", "invalid-data", "the_answer"),
            ("different", "two_answers", "ambiguous", "the_answer"),
            ("old", "too_old", "stale", "the_answer"),
            ("ahead_of_us", "ahead", "invalid-data", "the_answer"),
            ("step", "our_error", "not-collected", "our_program"),
            ("not_started", "our_error", "not-collected", "our_program"),
            ("cut_off", "cut_off", "not-collected", "our_program"),
            ("silent", "no_sign_of_life", "not-collected", "our_program"),
            ("stopped", "nobody_asked", "not-collected", "our_program"),
            ("late", "nobody_asked", "not-collected", "our_program"),
            ("off_the_list", "nobody_asked", "not-collected", "our_program"),
            ("disk", "not_saved", "not-collected", "our_program"),
            ("lost", "not_saved", "not-collected", "our_program"),
            ("several", "unknown", "not-collected", "our_program"),
            ("transform_left_out", "our_transform", "not-collected", "our_program"),
            ("transform_new_name", "our_transform", "not-collected", "our_program"),
            ("transform_gave_none", "our_transform", "not-collected", "our_program"),
            ("transform_not_started", "our_transform", "not-collected", "our_program"),
            ("transform_failed", "our_transform", "not-collected", "our_program"),
            ("transform_limit", "our_transform", "not-collected", "our_program"),
            ("transform_unreadable", "our_transform", "not-collected", "our_program"),
        ];
        assert_eq!(right.len(), Kind::ALL.len());
        for (kind, why, shared, place) in right {
            let run = ask(kind, json!({"tries": 2}));
            let found = answer(&Value::Object(run.state.clone())).unwrap();
            assert_eq!((found.why.word(), found.why.shared(), found.place.word()), (why, shared, place), "{kind}");
            assert_eq!(Value::Object(found.seen), json!({"kind": kind, "tries": 2}));
        }
    }

    #[test]
    fn a_kind_that_nobody_knows_is_a_mistake_of_ours() {
        let options = Options::default().with_initial(TROUBLE, Trouble { kind: "password=123".into(), seen: Map::new() }).unwrap();
        let error = why().run_with(options).err().unwrap().to_string();
        assert!(!error.contains("123"), "{error}");
    }
}
