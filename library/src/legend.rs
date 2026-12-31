//! All fields and all words that can stand in an answer or in a message, with what they mean. A screen needs them, and an
//! LLM that reads the answers: this is the text for its tool description.
use crate::card::{Card, Count, GapOnCard, NoNumber, Quiet, Then};
use crate::connect::{Changed, Connection, Link, Partner};
use crate::notebook::{Health, InTrouble};
use crate::reasons::{Fact, Kind, Place, Step, Why, why_of};
use crate::tell::{About, Area, Message};
use serde_json::{Map, Value, json};

/// What is the same everywhere.
const HOW_TO_READ: &[&str] = &[
    "A time looks like 2026-12-30T16:15:00+01:00, as the clock of this computer shows it.",
    "A length like 5:15 is five minutes and fifteen seconds. 0:10 is ten seconds, and 90:00 is an hour and a half.",
    "A field that is not there says nothing. Only a reason says that something was missing.",
    "Never say why a number is missing unless its why says so. When it is unknown, nobody knows it.",
];
type Fields = &'static [(&'static str, &'static str)];

pub fn legend() -> Value {
    let list = |words: Vec<(&str, Value)>| -> Map<String, Value> { words.into_iter().map(|(word, says)| (word.into(), says)).collect() };
    // `inside`: a field whose own fields stand in its place.
    let fields = |fields: Fields, inside: &str, its: Fields| -> Map<String, Value> { fields.iter().filter(|(name, _)| *name != inside).chain(its).map(|(name, says)| ((*name).into(), (*says).into())).collect() };
    let trouble = [("kind", "what was noticed"), ("step", "which of our steps broke"), ("code", "the number that the script ended with, or the error number of the database")];
    json!({
        "how_to_read": HOW_TO_READ,
        "fields": {
            "card": fields(Card::FIELDS, "", &[]),
            "card, left_out and not_used": fields(Count::FIELDS, "", &[]),
            "card, each of the gaps": fields(GapOnCard::FIELDS, "", &[]),
            "then": fields(Then::FIELDS, "no_number", NoNumber::FIELDS),
            "connect": fields(Connection::FIELDS, "", &[]),
            "connect, each of the systems": fields(Partner::FIELDS, "", &[]),
            "connect, what changed": fields(Changed::FIELDS, "", &[]),
            "health": fields(Health::FIELDS, "", &[]),
            "health, each of the troubles": fields(InTrouble::FIELDS, "who", About::FIELDS),
            "message": fields(Message::FIELDS, "", &[]),
            "message, each of who": fields(About::FIELDS, "", &[]),
        },
        "why": list(Why::ALL.iter().map(|w| (w.word(), json!({"says": w.says(), "shared": w.shared()}))).collect()),
        "kind": list(Kind::ALL.iter().map(|k| (k.word(), json!({"says": k.says(), "why": why_of(*k), "noticed": k.place().says()}))).collect()),
        "noticed_in": list(Place::ALL.iter().map(|p| (p.word(), p.says().into())).collect()),
        "no_number_although_nothing_went_wrong": list(Quiet::ALL.iter().map(|q| (q.word(), q.says().into())).collect()),
        "connection": list(Link::ALL.iter().map(|l| (l.word(), l.says().into())).collect()),
        "seen": list(Fact::ALL.iter().map(|f| (f.word(), f.says().into())).chain(trouble.map(|(word, says)| (word, says.into()))).collect()),
        "step": list(Step::ALL.iter().map(|s| (s.word(), s.says().into())).collect()),
        "about": list(Area::ALL.iter().map(|a| (a.word(), a.says().into())).collect()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    #[test]
    fn each_kind_of_trouble_leads_to_a_reason_that_is_explained_too() {
        let legend = legend();
        let kinds = legend["kind"].as_object().unwrap();
        assert_eq!(kinds.len(), Kind::ALL.len());
        for (word, about) in kinds {
            let why = about["why"].as_str().unwrap();
            assert!(legend["why"][why]["says"].is_string(), "{word}: {why}");
        }
        // Only here nobody can know more.
        let unknown: Vec<_> = kinds.iter().filter(|(_, about)| about["why"] == "unknown").map(|(word, _)| word.as_str()).collect();
        assert_eq!(unknown, ["script_failed", "several"]);
        assert_eq!(kinds["said_refused"], json!({"says": "the script said that it was refused", "why": "refused", "noticed": "while asking"}));
        // Quiet words and reasons stand at the same place of an answer. So none of them may be in both lists.
        for word in legend["no_number_although_nothing_went_wrong"].as_object().unwrap().keys() {
            assert!(legend["why"].get(word).is_none() && kinds.get(word).is_none(), "{word} means two things");
        }
    }

    #[test]
    fn no_word_of_a_fixed_list_is_left_out() {
        let legend = legend();
        let lists = [
            ("why", Why::ALL.len()), ("noticed_in", Place::ALL.len()), ("no_number_although_nothing_went_wrong", Quiet::ALL.len()), ("connection", Link::ALL.len()),
            ("step", Step::ALL.len()), ("about", Area::ALL.len()), ("seen", Fact::ALL.len() + 3),
        ];
        for (name, many) in lists {
            assert_eq!(legend[name].as_object().unwrap().len(), many, "{name}");
        }
    }

    /// Finding: the words were explained, and most fields were not. An LLM had to guess that "0:10" is ten seconds. Here each
    /// kind of answer is filled in completely, and what comes out has to be just what is explained.
    #[test]
    fn each_field_of_an_answer_is_explained_and_nothing_else() {
        let (text, number) = (String::new, || Value::Null);
        let count = || Count { mean: number(), lowest: number(), highest: number() };
        let gap = GapOnCard { from: text(), until: text(), began: Some(text()), minutes: text(), why: "", means: "", noticed_in: "", first_look: Map::new() };
        let card = Card {
            source: text(), system: Some(text()), number: Some(text()), what: text(), unit: text(), from: text(), to: text(), only_whole_hours: true, minutes_with_a_number: text(),
            mean: number(), lowest: Some(number()), highest: Some(number()), minutes_without_a_number: [].into(), minutes_active_without_a_row: Some(text()),
            left_out: Some(count()), not_used: Some(count()), minutes_nobody_can_know: [].into(), adds_up: true, gaps: vec![gap], more_gaps: 1,
        };
        let no_number = NoNumber { why: "", means: "", noticed_in: Some(""), from: Some(text()), until: Some(text()), seen: Map::new() };
        let then = Then {
            source: text(), system: Some(text()), number: Some(text()), at: text(), what: text(), unit: text(), value: number(), came: Some(text()), left_out: Some(1), not_used: Some(1),
            no_number: Some(no_number),
        };
        let partner = Partner { system: text(), seconds_away: Some(1), changed: Some(Changed { at: text(), from: number(), to: number() }), then: vec![then.clone()] };
        let connection = Connection { answer: "", means: "", sure: true, systems: vec![partner], more_systems: 1, systems_without_numbers_then: Some(1), can_still_change: true };
        let who = About { who: "s".into(), source: "s".into(), system: Some(text()), number: Some(text()), since: text(), kind: Kind::Limit };
        let message = Message { id: text(), at: text(), text: text(), who: vec![who.clone()], more: 1 };
        let health = Health {
            looks: true, runs: true, stopped_by_somebody: true, last_sign_s_ago: None, saved_until: None, messages_waiting: 1, troubles: 1,
            the_first_of_them: vec![InTrouble { about: Area::Numbers, who }],
        };
        let (card, connection, health, message) = (json!(card), json!(connection), json!(health), json!(message));
        let answers = [
            ("card", &card), ("card, left_out and not_used", &card["left_out"]), ("card, each of the gaps", &card["gaps"][0]), ("then", &json!(then)),
            ("connect", &connection), ("connect, each of the systems", &connection["systems"][0]), ("connect, what changed", &connection["systems"][0]["changed"]),
            ("health", &health), ("health, each of the troubles", &health["the_first_of_them"][0]), ("message", &message), ("message, each of who", &message["who"][0]),
        ];
        let legend = legend();
        let names = |fields: &Value| fields.as_object().unwrap().keys().cloned().collect::<BTreeSet<_>>();
        assert_eq!(names(&legend["fields"]), answers.iter().map(|(name, _)| (*name).to_owned()).collect());
        for (name, answer) in answers {
            assert_eq!(names(answer), names(&legend["fields"][name]), "{name}");
        }
    }
}
