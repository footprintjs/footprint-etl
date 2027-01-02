//! From what was noticed to the reason. One table, the first rule that fits.
use super::{Kind, Why};
use footprint_rs::{Operator, Predicate, Rule};
use serde_json::json;

const TABLE: &[(Why, &[Kind])] = &[
    (Why::NoAnswer, &[Kind::Limit, Kind::StillHanging, Kind::SaidNoAnswer, Kind::NoAnswerYet]),
    (Why::NoConnection, &[Kind::SaidNoConnection]),
    (Why::Refused, &[Kind::SaidRefused]),
    (Why::Busy, &[Kind::SaidBusy]),
    (Why::ErrorAnswer, &[Kind::SaidError]),
    (Why::Empty, &[Kind::NoLines]),
    (Why::NotInAnswer, &[Kind::NotThere, Kind::NoValue]),
    (Why::Unreadable, &[Kind::TooLong, Kind::NoText, Kind::Packed, Kind::NoNumber, Kind::NoTime]),
    (Why::TwoAnswers, &[Kind::Different]),
    (Why::TooOld, &[Kind::Old]),
    (Why::Ahead, &[Kind::AheadOfUs]),
    (Why::OurError, &[Kind::Step, Kind::NotStarted, Kind::DoorClosed, Kind::DoorEnded, Kind::NotSentOn, Kind::NotNoted, Kind::NotKept]),
    (Why::OurTransform, &[Kind::TransformLeftOut, Kind::TransformNewName, Kind::TransformGaveNone, Kind::TransformNotStarted, Kind::TransformFailed,
        Kind::TransformLimit, Kind::TransformUnreadable]),
    (Why::CutOff, &[Kind::CutOff]),
    (Why::NoSignOfLife, &[Kind::Silent]),
    (Why::NotSaved, &[Kind::Disk, Kind::Lost]),
    (Why::NothingYet, &[Kind::NothingYet, Kind::NeverCame, Kind::NeverHad]),
    (Why::NobodyAsked, &[Kind::Stopped, Kind::Late, Kind::OffTheList]),
    // Whatever is left is unknown: a script that failed without a word, or too many troubles.
];

/// The same without a flowchart, for a word that is saved in a row.
pub fn why_of(kind: Kind) -> Why {
    TABLE.iter().find(|(_, kinds)| kinds.contains(&kind)).map_or(Why::Unknown, |(why, _)| *why)
}
/// As rules of the flowchart library, so the record of a look shows which one fitted.
pub fn rules() -> Vec<Rule> {
    TABLE
        .iter()
        .map(|(why, kinds)| {
            let kinds: Vec<_> = kinds.iter().map(|k| k.word()).collect();
            Rule::new(why.word(), vec![Predicate::new("kind", Operator::In, json!(kinds))]).label(why.says())
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_kind_has_one_reason_at_most() {
        let all: Vec<_> = TABLE.iter().flat_map(|(_, kinds)| *kinds).collect();
        for kind in Kind::ALL {
            let times = all.iter().filter(|k| **k == kind).count();
            assert_eq!(times, usize::from(!matches!(kind, Kind::ScriptFailed | Kind::Several)), "{kind:?}");
        }
        for why in Why::ALL {
            assert_eq!(TABLE.iter().filter(|(w, _)| w == why).count(), usize::from(*why != Why::Unknown), "{why:?}");
        }
    }
}
