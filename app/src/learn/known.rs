//! What has come to light about the lines of sources that are there. What somebody has looked over stays as it is, so it is only said.
use super::says::{COME_AND_GO, patience, some, stopped};
use crate::settings::Arriving;
use footprint_etl::database::{Habit, Proposal};
use footprint_etl::shape::Things;

/// All sources of one line, each with how its things come.
pub fn about(found: &Proposal, known: &[(&Arriving, Habit)], keep: i64) -> Vec<String> {
    let mut said = vec![];
    let new: Vec<&str> = found.fields.iter().map(|number| number.name.as_str()).filter(|name| !known.iter().any(|(known, _)| known.fields.iter().any(|field| field == name))).collect();
    if let Some((first, _)) = known.first().filter(|_| !new.is_empty()) {
        said.push(format!("{:?} also has {}. To keep that, add it to \"values\"", first.source, new.join(", ")));
    }
    // What a transform makes of the lines cannot be seen in them.
    known.iter().filter(|(one, _)| !one.is_transformed).for_each(|(one, habit)| said.extend(about_one(one, habit, keep)));
    said
}
fn about_one(one: &Arriving, habit: &Habit, keep: i64) -> Vec<String> {
    let (name, mut said) = (&one.source, vec![]);
    // A guess is of no use to somebody who has said it already.
    let needs = habit.needs().filter(|needs| needs.oldest > one.oldest && !(needs.is_guess && one.has_own_oldest));
    said.extend(needs.map(|needs| patience(name, needs, keep)));
    let oldest = needs.map_or(one.oldest, |needs| needs.oldest);
    match &one.things {
        Things::Learned { gone } => {
            let left: Vec<String> = habit.left(oldest).into_iter().filter(|name| !gone.contains(name)).collect();
            if let Some(who) = habit.come_and_go(oldest) {
                said.push(format!("{name:?}: {} of its {} things came or went in the time of which there are copies ({}). If that is usual, write {COME_AND_GO}, and give the source a new \"name\"", who.len(), habit.things(), some(&who)));
            } else if !left.is_empty() {
                said.push(format!("{}. Whoever is gone for good is not missed any more with \"things\": {{\"learned\": {{\"gone\": [{:?}]}}}}", stopped(name, &left, habit.things()), left[0]));
            }
            for number in habit.seldom().into_iter().filter(|seldom| one.fields.contains(&seldom.number)) {
                said.push(format!("{name:?}: {} was there only {} of {} times, or much older than the rest. Whoever has had it is missed in between. To end that, give it a source of its own, with {COME_AND_GO}", number.number, number.came, number.of));
            }
        }
        Things::Listed(names) => {
            for number in &one.fields {
                let without: Vec<String> = habit.without(number).into_iter().filter(|name| names.contains(name)).collect();
                if !without.is_empty() {
                    said.push(format!("{name:?}: {number} never came for {}. Whoever is on a list has to have all of its numbers, so that is missed. With \"things\": {{\"learned\": {{}}}} and a new \"name\" it is not", some(&without)));
                }
            }
        }
        Things::ComeAndGo(_) => (),
    }
    said
}

#[cfg(test)]
mod tests {
    use super::super::new::tests::hour;
    use super::*;

    fn mine(things: Things, oldest: i64) -> Arriving {
        let fields = ["v", "w"].map(Into::into).to_vec();
        Arriving { source: "mine".into(), script: "disks".into(), line: "d".into(), thing_from: vec!["n".into()], fields, things, oldest: oldest * 60_000, has_own_oldest: oldest != 11, is_transformed: false }
    }
    fn learned(gone: &[&str]) -> Things {
        Things::Learned { gone: gone.iter().map(|name| (*name).into()).collect() }
    }
    fn said(one: &Arriving, lines: impl Fn(i64) -> String) -> String {
        hour(lines, |found, habit| about(found, &[(one, habit(&[]))], 3_600_000).join("\n"))
    }

    #[test]
    fn a_new_number_is_named_and_nothing_else() {
        let lines = |_| "d,n=a v=1,w=1,x=1\nd,n=b v=1,w=1,y=1".to_owned();
        assert_eq!(said(&mine(learned(&[]), 11), lines), "\"mine\" also has x, y. To keep that, add it to \"values\"");
        // Another source of the same line has it. And who never had a number is not missed where things are learned.
        let other = Arriving { source: "other".into(), fields: vec!["x".into(), "y".into()], ..mine(learned(&[]), 11) };
        assert_eq!(hour(lines, |found, habit| about(found, &[(&mine(learned(&[]), 11), habit(&[])), (&other, habit(&[]))], 0)), [""; 0]);
        let now = hour(|_| "d,n=a v=1,w=1,x=1,y=1,z=1".into(), |found, habit| about(found, &[(&other, habit(&[])), (&mine(learned(&[]), 11), habit(&[]))], 0));
        assert_eq!(now, ["\"other\" also has z. To keep that, add it to \"values\""]);
    }
    /// Finding: the advice was wrong for somebody who had said already who is gone, or after how long it is too old.
    #[test]
    fn what_somebody_has_said_already_counts() {
        let lines = |n| if n < 6 { "d,n=a v=1,w=1\nd,n=b v=1,w=1" } else { "d,n=a v=1,w=1" }.to_owned();
        let all = said(&mine(learned(&[]), 11), lines);
        assert!(all.contains("1 of its 2 things has stopped coming (b)") && all.contains("{\"gone\": [\"b\"]}"), "{all}");
        assert_eq!([said(&mine(learned(&["b"]), 11), lines), said(&mine(learned(&[]), 35), lines)], ["", ""]);
        assert!(said(&mine(learned(&["a"]), 34), lines).contains("(b)"));
        // Things that come and go, a list, and lines that a transform changes: nobody has left there.
        let changed = Arriving { is_transformed: true, ..mine(learned(&[]), 11) };
        assert_eq!([said(&mine(Things::ComeAndGo(Default::default()), 11), lines), said(&mine(Things::Listed(vec!["a".into(), "b".into()]), 11), lines), said(&changed, lines)], [""; 3]);
    }
    #[test]
    fn lines_that_need_more_time_say_so() {
        let quarter = |n| if n % 3 == 0 { "d,n=a v=1,w=1" } else { "e,n=a v=1" }.to_owned();
        assert!(said(&mine(learned(&[]), 11), quarter).contains("\"oldest_s\": 1260"));
        assert!(said(&mine(Things::ComeAndGo(Default::default()), 20), quarter).contains("\"oldest_s\": 1260"));
        assert_eq!(said(&mine(learned(&[]), 21), quarter), "");
        // It came once. Whoever has said how often it comes knows more than we do.
        let once = |n| if n == 6 { "d,n=a v=1,w=1" } else { "e,n=a v=1" }.to_owned();
        assert!(said(&mine(learned(&[]), 11), once).contains("only once"));
        assert_eq!(said(&mine(learned(&[]), 40), once), "");
    }
    #[test]
    fn what_cannot_work_as_it_stands_is_said() {
        let jobs = said(&mine(learned(&[]), 11), |n| (n..n + 3).map(|k| format!("d,n=j{k:02} v=1,w=1")).collect::<Vec<_>>().join("\n"));
        assert!(jobs.contains("15 of its 15 things came or went") && jobs.contains("new \"name\"") && !jobs.contains("stopped"), "{jobs}");
        let seldom = |n: i64| format!("d,n=a v=1{}", if n % 12 == 0 { ",w=1" } else { "" });
        assert!(said(&mine(learned(&[]), 11), seldom).contains("w was there only 2 of 13 times"));
        let without_it = Arriving { fields: vec!["v".into()], ..mine(learned(&[]), 11) };
        assert!(!said(&without_it, seldom).contains("only 2"));
        // On a list everybody has to have everything.
        let lines = |_| "d,n=a v=1,w=1\nd,n=b v=1\nd,n=c v=1".to_owned();
        let all = said(&mine(Things::Listed(vec!["a".into(), "b".into()]), 11), lines);
        assert!(all.contains("w never came for b.") && !all.contains("v never"), "{all}");
        assert_eq!(said(&mine(learned(&[]), 11), lines), "");
    }
}
