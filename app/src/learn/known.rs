//! What has come to light about the lines of sources that are there. What somebody has looked over stays as it is, so it is only said.
use super::says::{COME_AND_GO, got_older, not_each_time, patience, some, stopped, strange, texts};
use crate::settings::Arriving;
use footprint_etl::database::{Because, Habit, Lacks, Proposal, Text};
use footprint_etl::shape::Things;

/// All sources of one line, each with how its things come.
pub fn about(found: &Proposal, known: &[(&Arriving, Habit)], keep: i64) -> Vec<String> {
    let mut said = vec![];
    let new: Vec<&str> = found.fields.iter().map(|number| number.name.as_str()).filter(|name| !known.iter().any(|(known, _)| known.fields.iter().any(|field| field == name))).collect();
    if let Some((first, _)) = known.first().filter(|_| !new.is_empty()) {
        said.push(format!("{:?} also has {}. To keep that, add it to \"values\"", first.source, new.join(", ")));
    }
    // That a field is a text has been said before. But this one could be a number.
    let odd: Vec<&Text> = found.texts.iter().filter(|text| text.numbers > 0 && !known.iter().any(|(known, _)| known.fields.contains(&text.name))).collect();
    if let Some((first, _)) = known.first().filter(|_| !odd.is_empty()) {
        said.push(texts(&first.source, &odd));
    }
    // What a transform makes of the lines cannot be seen in them.
    known.iter().filter(|(one, _)| !one.is_transformed).for_each(|(one, habit)| said.extend(about_one(one, habit, keep)));
    said
}
fn about_one(one: &Arriving, habit: &Habit, keep: i64) -> Vec<String> {
    let (name, mut said) = (&one.source, vec![]);
    // A guess is of no use to somebody who has said it already.
    let needs = habit.needs_more_than(one.oldest).filter(|needs| needs.because == Because::Seen || !one.has_own_oldest);
    said.extend(needs.map(|needs| patience(name, needs, keep)));
    let no_names = habit.strange();
    said.extend((!no_names.is_empty()).then(|| strange(name, &no_names)));
    let oldest = needs.map_or(one.oldest, |needs| needs.oldest);
    let is_missed = |who: &String| match &one.things {
        Things::Learned { gone } => !gone.contains(who),
        Things::Listed(names) => names.contains(who),
        Things::ComeAndGo(_) => false,
    };
    if let Some(who) = habit.come_and_go(oldest).filter(|_| matches!(one.things, Things::Learned { .. })) {
        said.push(format!("{name:?}: {} of its {} things came or went in the time of which there are copies ({}). If that is usual, write {COME_AND_GO}, and give the source a new \"name\"", who.len(), habit.things(), some(&who)));
        return said;
    }
    if let Some((who, enough)) = habit.got_older(oldest) {
        let who: Vec<String> = who.into_iter().filter(is_missed).collect();
        said.extend((!who.is_empty()).then(|| got_older(name, &who, habit.things(), oldest, enough)));
    }
    let lacks: Vec<Lacks> = habit.lacks(oldest).into_iter().filter(|lacks| is_missed(&lacks.who) && one.fields.contains(&lacks.number)).collect();
    said.extend((!lacks.is_empty()).then(|| not_each_time(name, &lacks)));
    match &one.things {
        Things::Learned { .. } => {
            let left: Vec<String> = habit.left(oldest).into_iter().filter(is_missed).collect();
            if !left.is_empty() {
                said.push(format!("{}. Whoever is gone for good is not missed any more with \"things\": {{\"learned\": {{\"gone\": [{:?}]}}}}", stopped(name, &left, habit.things()), left[0]));
            }
        }
        Things::Listed(_) => {
            for number in &one.fields {
                let without: Vec<String> = habit.without(number).into_iter().filter(is_missed).collect();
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
    #[test]
    fn what_could_be_a_number_is_named() {
        let odd = |n: i64| format!("d,n=a v=1,w=1,state=\"ok\",x={}", if n > 8 { "1" } else { "\"no\"" });
        assert_eq!(said(&mine(learned(&[]), 11), odd), "\"mine\": no numbers that can be saved, so they are left out: x (a number 4 of 13 times)");
        let with_it = Arriving { fields: ["v", "w", "x"].map(Into::into).to_vec(), ..mine(Things::ComeAndGo(Default::default()), 11) };
        assert_eq!(said(&with_it, odd), "");
        let strange = |_| format!("d,n=a v=1,w=1\nd,n={} v=1", "x".repeat(201));
        assert!(said(&mine(learned(&[]), 11), strange).contains("1 of its things has a name that cannot be used"));
    }
    /// Finding: the advice was wrong for somebody who had said already who is gone, or after how long it is too old.
    #[test]
    fn what_somebody_has_said_already_counts() {
        let lines = |n| if n < 6 { "d,n=a v=1,w=1\nd,n=b v=1,w=1" } else { "d,n=a v=1,w=1" }.to_owned();
        let all = said(&mine(learned(&[]), 11), lines);
        assert!(all.contains("1 of its 2 things has stopped coming (b)") && all.contains("{\"gone\": [\"b\"]}"), "{all}");
        assert_eq!([said(&mine(learned(&["b"]), 11), lines), said(&mine(learned(&[]), 35), lines)], ["", ""]);
        assert!(said(&mine(learned(&["a"]), 31), lines).contains("(b)"));
        // Things that come and go, a list, and lines that a transform changes: nobody has left there.
        let changed = Arriving { is_transformed: true, ..mine(learned(&[]), 11) };
        assert_eq!([said(&mine(Things::ComeAndGo(Default::default()), 11), lines), said(&mine(Things::Listed(vec!["a".into(), "b".into()]), 11), lines), said(&changed, lines)], [""; 3]);
    }
    #[test]
    fn lines_that_need_more_time_say_so() {
        let quarter = |n| if n % 3 == 0 { "d,n=a v=1,w=1" } else { "e,n=a v=1" }.to_owned();
        assert!(said(&mine(learned(&[]), 11), quarter).contains("\"oldest_s\": 1260"));
        assert!(said(&mine(Things::ComeAndGo(Default::default()), 17), quarter).contains("\"oldest_s\": 1260"));
        // Finding: some minutes after its own proposal it said the same again, with one second more. They get 15 minutes old.
        assert_eq!([18, 21].map(|oldest| said(&mine(learned(&[]), oldest), quarter)), [""; 2]);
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
        assert!(said(&mine(learned(&[]), 11), seldom).contains("That was so for w of a 2 of 13 times."));
        let without_it = Arriving { fields: vec!["v".into()], ..mine(learned(&[]), 11) };
        assert!(!said(&without_it, seldom).contains("2 of 13"));
        assert_eq!([said(&mine(learned(&["a"]), 11), seldom), said(&mine(Things::ComeAndGo(Default::default()), 11), seldom)], ["", ""]);
        // One of three comes once an hour.
        let slow = |n: i64| if n % 12 == 0 { "d,n=a v=1,w=1\nd,n=b v=1,w=1\nd,n=c v=1,w=1" } else { "d,n=a v=1,w=1\nd,n=b v=1,w=1" }.to_owned();
        for one in [mine(learned(&["a"]), 11), mine(Things::Listed(vec!["c".into()]), 11)] {
            assert!(said(&one, slow).contains("1 of its 3 things got older than 11 minutes, and then new ones came (c)"), "{}", said(&one, slow));
        }
        assert_eq!([said(&mine(learned(&["c"]), 11), slow), said(&mine(Things::Listed(vec!["a".into(), "b".into()]), 11), slow)], ["", ""]);
        // On a list everybody has to have everything.
        let lines = |_| "d,n=a v=1,w=1\nd,n=b v=1\nd,n=c v=1".to_owned();
        let all = said(&mine(Things::Listed(vec!["a".into(), "b".into()]), 11), lines);
        assert!(all.contains("w never came for b.") && !all.contains("v never"), "{all}");
        assert_eq!(said(&mine(learned(&[]), 11), lines), "");
    }
}
