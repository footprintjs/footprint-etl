//! The source for lines that have none so far.
use super::says::{COME_AND_GO, patience, seconds, some, stopped};
use footprint_etl::database::{Habit, Number, Patience, Proposal};
use serde_json::{Value, json};

/// More things than this are kept as such that come and go: each hour has one sum for all, and only the last day has each of them.
const MOST_LEARNED: usize = 2000;
/// Of those that come and go, the first 100 by each of so many numbers get a row of their own at each look.
const RANKED: usize = 3;

pub struct Line<'a> {
    pub script: &'a str,
    pub found: &'a Proposal,
    pub habit: &'a Habit,
    /// After this the script is late, and so long its copies are kept.
    pub late_after: i64,
    pub keep: i64,
}

/// One source, or two: numbers that are there only now and then get one of their own, where nobody is expected. Each with what somebody has
/// to know about it. `other`: a name for the second one. `again`: how lines with one of these numbers come.
pub fn sources(line: &Line, name: String, other: impl FnOnce() -> String, again: impl FnOnce(&[String]) -> Habit) -> Vec<(Value, Vec<String>)> {
    let (habit, all) = (line.habit, line.found.fields.iter().collect::<Vec<_>>());
    let needs = habit.needs();
    let oldest = needs.map_or(line.late_after, |needs| needs.oldest);
    let seldom = habit.seldom();
    let (rare, steady): (Vec<&Number>, Vec<&Number>) = all.iter().partition(|number| seldom.iter().any(|one| one.number == number.name));
    let why_nobody = if habit.things() > MOST_LEARNED {
        Some(format!("these are more than {MOST_LEARNED} things"))
    } else if let Some(who) = habit.come_and_go(oldest) {
        Some(format!("{} of its {} things came or went in the time of which there are copies ({})", who.len(), habit.things(), some(&who)))
    } else {
        steady.is_empty().then(|| "none of its numbers is there each time".into())
    };
    let first = |numbers: &[&Number]| format!("{name:?} has {} things, named by {}, with {}", habit.things(), line.found.thing_from.join(" and "), list(numbers));
    let more_time = |name: &str, needs: Option<Patience>| needs.map(|needs| patience(name, needs, line.keep));
    if let Some(why) = why_nobody {
        let things = if habit.things() > MOST_LEARNED { json!({"most": 100, "by": all.iter().take(RANKED).map(|number| [&number.name]).collect::<Vec<_>>()}) } else { json!({}) };
        let why = format!("{name:?}: {why}. So nobody is expected, and nobody is missed. If all of them always have to be there, write \"things\": {{\"learned\": {{}}}}");
        let said = [first(&all), why].into_iter().chain(more_time(&name, needs)).collect();
        return vec![(source(line, &name, json!({"come_and_go": things}), &all, needs), said)];
    }
    let left = habit.left(oldest);
    let ended = (!left.is_empty()).then(|| format!("{}. If such things end by themselves, write {COME_AND_GO}", stopped(&name, &left, habit.things())));
    let said = [first(&steady)].into_iter().chain(more_time(&name, needs)).chain(ended).collect();
    let mut made = vec![(source(line, &name, json!({"learned": {}}), &steady, needs), said)];
    if !rare.is_empty() {
        let (other, needs) = (other(), again(&rare.iter().map(|number| number.name.clone()).collect::<Vec<_>>()).needs());
        let how_often = seldom.iter().map(|one| format!("{} {} of {} times", one.number, one.came, one.of)).collect::<Vec<_>>().join(", ");
        let why = format!("{other:?} has {} of the same things. Most of the time it is not there, or much older than the rest ({how_often}), and whoever has had it would be missed then. So nobody is expected to have it", list(&rare));
        made.push((source(line, &other, json!({"come_and_go": {}}), &rare, needs), [why].into_iter().chain(more_time(&other, needs)).collect()));
    }
    made
}
fn source(line: &Line, name: &str, things: Value, numbers: &[&Number], needs: Option<Patience>) -> Value {
    let what = |number: &&Number| json!({"name": number.name, "what": format!("{} of {}", number.name, line.found.line), "decimals": number.decimals});
    let mut made = json!({
        "name": name, "arrives": line.script, "line": line.found.line, "thing_from": line.found.thing_from, "things": things,
        "values": numbers.iter().map(what).collect::<Vec<_>>(),
    });
    if let Some(needs) = needs {
        made["oldest_s"] = seconds(needs.oldest).into();
    }
    made
}
fn list(numbers: &[&Number]) -> String {
    numbers.iter().map(|number| number.name.as_str()).collect::<Vec<_>>().join(", ")
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use footprint_etl::adapters::Influx;
    use footprint_etl::database::{Sent, Wanted, habits, propose};

    /// A script comes every five minutes for an hour, and is late after eleven. `lines`: those of each round.
    pub fn hour<T>(lines: impl Fn(i64) -> String, of: impl FnOnce(&Proposal, &dyn Fn(&[String]) -> Habit) -> T) -> T {
        let texts: Vec<String> = (0..=12).map(lines).collect();
        let rounds: Vec<Sent> = texts.iter().enumerate().map(|(n, text)| Sent { came: 1_800_000_000_000 + n as i64 * 300_000, texts: vec![(text.as_bytes(), "ms")] }).collect();
        let found = propose(&Influx, &rounds).remove(0);
        of(&found, &|fields| habits(&Influx, &rounds, (300_000, 660_000), &[Wanted { line: &found.line, thing_from: &found.thing_from, fields }]).remove(0))
    }
    /// Each source in one line, and all that is said about it after its first sentence.
    fn made(lines: impl Fn(i64) -> String) -> Vec<(String, String)> {
        hour(lines, |found, habit| {
            let line = Line { script: "disks", found, habit: &habit(&[]), late_after: 660_000, keep: 3_600_000 };
            sources(&line, "d".into(), || "d now and then".into(), habit).into_iter().map(|(one, said)| {
                let values = one["values"].as_array().unwrap().iter().map(|value| value["name"].as_str().unwrap()).collect::<Vec<_>>().join(",");
                assert!(said[0].contains(&values.replace(',', ", ")), "{said:?}");
                assert_eq!((&one["arrives"], &one["line"], &one["thing_from"]), (&json!("disks"), &json!("d"), &json!(["n"])));
                let rest = if one["name"] == "d" { said[1..].join("\n") } else { said.join("\n") };
                (format!("{} {} {values} {}", one["name"].as_str().unwrap(), one["things"], one["oldest_s"]), rest)
            }).collect()
        })
    }
    fn things(names: impl IntoIterator<Item = usize>, fields: &str) -> String {
        names.into_iter().map(|n| format!("d,n=k{n:04} {fields}")).collect::<Vec<_>>().join("\n")
    }

    /// Finding: one of two never had `w`, and it was expected of both. Now the looks know that, so nothing has to be left out.
    #[test]
    fn everything_that_comes_each_time_is_learned() {
        assert_eq!(made(|_| "d,n=a v=1,w=1.25\nd,n=b v=1".into()), [("d {\"learned\":{}} v,w null".to_owned(), String::new())]);
        // One number less in a single round, and a system that is new: no reason to say anything.
        assert_eq!(made(|n| things(0..2 + usize::from(n > 6), if n == 3 { "v=1" } else { "v=1,w=1" })), [("d {\"learned\":{}} v,w null".to_owned(), String::new())]);
        // Is it broken, or has it ended? The lines do not say that.
        let [(source, said)] = &made(|n| things(0..if n < 3 { 5 } else { 1 }, "v=1"))[..] else { panic!() };
        assert_eq!(source, "d {\"learned\":{}} v null");
        assert!(said.contains("4 of its 5 things have stopped coming (k0001, k0002, k0003 and 1 more)") && said.contains("come_and_go"), "{said}");
    }
    #[test]
    fn where_most_come_and_go_nobody_is_expected() {
        let [(source, said)] = &made(|n| things(n as usize..n as usize + 3, "v=1,w=1"))[..] else { panic!() };
        assert_eq!(source, "d {\"come_and_go\":{}} v,w null");
        assert!(said.contains("15 of its 15 things came or went") && said.contains("(k0000, k0001, k0002 and 12 more)") && said.contains("\"learned\""), "{said}");
        // Two small outages are not enough for that.
        assert!(made(|n| things((0..9).filter(|k| !(*k == 7 && n < 4) && !(*k == 8 && n > 8)), "v=1"))[0].0.contains("learned"));
    }
    #[test]
    fn of_very_many_only_the_first_get_a_row() {
        let [(source, said)] = &made(|n| if n == 0 { things(0..2001, "a=1,b=1,c=1,d=1") } else { things(0..2001, "a=1,b=1,c=1") })[..] else { panic!() };
        assert_eq!(source, "d {\"come_and_go\":{\"by\":[[\"a\"],[\"b\"],[\"c\"]],\"most\":100}} a,b,c,d null");
        assert!(said.contains("more than 2000 things. So nobody is expected"), "{said}");
        assert!(made(|_| things(0..2000, "v=1"))[0].0.contains("learned"));
    }
    #[test]
    fn a_number_that_comes_now_and_then_gets_a_source_of_its_own() {
        let both = made(|n| if n % 12 == 0 { "d,n=a v=1,w=1\nd,n=b v=1" } else { "d,n=a v=1\nd,n=b v=1" }.into());
        assert_eq!(both.iter().map(|(source, _)| source.as_str()).collect::<Vec<_>>(), ["d {\"learned\":{}} v null", "d now and then {\"come_and_go\":{}} w 3960"]);
        assert_eq!(both[0].1, "");
        assert!(both[1].1.contains("(w 2 of 13 times)") && both[1].1.contains("\"oldest_s\": 3960"), "{}", both[1].1);
        // None of them is there most of the time.
        let [(source, said)] = &made(|n| format!("d,n=a {}=1", ["v", "w", "x"][n as usize % 3]))[..] else { panic!() };
        assert_eq!(source, "d {\"come_and_go\":{}} v,w,x null");
        assert!(said.contains("none of its numbers is there each time"), "{said}");
    }
    #[test]
    fn lines_that_come_seldom_are_expected_later() {
        let [(source, said)] = &made(|n| if n % 12 == 0 { "d,n=a v=1" } else { "e,n=a v=1" }.into())[..] else { panic!() };
        assert_eq!(source, "d {\"learned\":{}} v 3960");
        assert!(said.contains("\"oldest_s\": 3960, and \"keep_s\" in \"pass\""), "{said}");
        // By its own time nobody has left, although the script has come twice as long without it as it may.
        let quarter = made(|n| if n % 3 == 0 && n < 12 { "d,n=a v=1" } else { "e,n=a v=1" }.into());
        assert_eq!(quarter[0].0, "d {\"learned\":{}} v 1260");
        assert!(!quarter[0].1.contains("stopped"), "{}", quarter[0].1);
    }
}
