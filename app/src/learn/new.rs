//! The source for lines that have none so far.
use super::says::{COME_AND_GO, got_older, not_each_time, only_some, patience, perhaps, seconds, some, stopped, strange, texts, version};
use footprint_etl::database::{Because, Habit, Lacks, Number, Patience, Proposal};
use serde_json::{Value, json};

/// More things than this are kept as such that come and go: each hour has one sum for all, and only the last day has each of them.
const MOST_LEARNED: usize = 2000;
/// Of those that come and go, the first 100 by each of so many numbers get a row of their own at each look.
const RANKED: usize = 3;
const BEFORE: &str = "That was before the looks begin, so nobody is told of it: look after it yourself.";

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
    let (no_numbers, no_names) = (line.found.texts.iter().collect::<Vec<_>>(), habit.strange());
    let is_expected = why_nobody.is_none();
    let left_out = [
        line.found.version.as_ref().map(|one| version(&name, one)),
        line.found.perhaps.as_ref().map(|one| perhaps(&name, one, is_expected)),
        (!line.found.only_some.is_empty()).then(|| only_some(&name, &line.found.only_some)),
        (!no_numbers.is_empty()).then(|| texts(&name, &no_numbers)),
        (!no_names.is_empty()).then(|| strange(&name, &no_names)),
    ];
    let left_out = left_out.into_iter().flatten();
    if let Some(why) = why_nobody {
        let things = if habit.things() > MOST_LEARNED { json!({"most": 100, "by": all.iter().take(RANKED).map(|number| [&number.name]).collect::<Vec<_>>()}) } else { json!({}) };
        let why = format!("{name:?}: {why}. So nobody is expected, and nobody is missed. If all of them always have to be there, write \"things\": {{\"learned\": {{}}}}");
        let said = [first(&all), why].into_iter().chain(more_time(&name, needs)).chain(left_out).collect();
        return vec![(source(line, &name, json!({"come_and_go": things}), &all, needs), said)];
    }
    let left = habit.left(oldest);
    let ended = (!left.is_empty()).then(|| format!("{}. {BEFORE} If such things end by themselves, write {COME_AND_GO}", stopped(&name, &left, habit.things())));
    let older = habit.got_older(oldest).map(|(who, enough)| got_older(&name, &who, habit.things(), oldest, enough));
    // What has stopped is not there when the looks begin, so for them it has never been there.
    let (lost, lacks): (Vec<Lacks>, Vec<Lacks>) = habit.lacks(oldest).into_iter().filter(|one| steady.iter().any(|number| number.name == one.number)).partition(|one| one.has_stopped);
    let lost: Vec<String> = lost.into_iter().map(|one| format!("{} of {}", one.number, one.who)).collect();
    let lost = (!lost.is_empty()).then(|| format!("{name:?}: some numbers have stopped coming ({}). {BEFORE}", some(&lost)));
    let lacks = (!lacks.is_empty()).then(|| not_each_time(&name, &lacks));
    let said = [first(&steady)].into_iter().chain(more_time(&name, needs)).chain(left_out).chain(older).chain(lacks).chain(ended).chain(lost).collect();
    let mut made = vec![(source(line, &name, json!({"learned": {}}), &steady, needs), said)];
    if !rare.is_empty() {
        let (other, habit) = (other(), again(&rare.iter().map(|number| number.name.clone()).collect::<Vec<_>>()));
        let needs = habit.needs();
        let how_often = seldom.iter().map(|one| format!("{} {} of {} times", one.number, one.came, one.of)).collect::<Vec<_>>().join(", ");
        let why = format!("{other:?} has {} of the same things. Most of the time it is not there, or much older than the rest ({how_often}), and whoever has had it would be missed then. So nobody is expected to have it", list(&rare));
        // One that broke long ago looks like one that comes seldom.
        let left = habit.left(needs.map_or(line.late_after, |needs| needs.oldest));
        let ended = (!left.is_empty()).then(|| format!("{}. {BEFORE}", stopped(&other, &left, habit.things())));
        made.push((source(line, &other, json!({"come_and_go": {}}), &rare, needs), [why].into_iter().chain(more_time(&other, needs)).chain(ended).collect()));
    }
    made
}
fn source(line: &Line, name: &str, things: Value, numbers: &[&Number], needs: Option<Patience>) -> Value {
    let what = |number: &&Number| json!({"name": number.name, "what": format!("{} of {}", number.name, line.found.line), "decimals": number.decimals});
    let mut made = json!({
        "name": name, "arrives": line.script, "line": line.found.line, "thing_from": line.found.thing_from, "things": things,
        "values": numbers.iter().map(what).collect::<Vec<_>>(),
    });
    if let Some(needs) = needs.filter(|needs| needs.because != Because::LongAgo) {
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
        let found = propose(&Influx, &rounds, (300_000, 660_000)).remove(0);
        of(&found, &|fields| habits(&Influx, &rounds, (300_000, 660_000), &[Wanted { line: &found.line, thing_from: &found.thing_from, fields }]).remove(0))
    }
    /// Each source in one line, and all that is said about it after its first sentence.
    fn made(lines: impl Fn(i64) -> String) -> Vec<(String, String)> {
        hour(lines, |found, habit| {
            let line = Line { script: "disks", found, habit: &habit(&[]), late_after: 660_000, keep: 3_600_000 };
            sources(&line, "d".into(), || "d now and then".into(), habit).into_iter().map(|(one, said)| {
                let values = one["values"].as_array().unwrap().iter().map(|value| value["name"].as_str().unwrap()).collect::<Vec<_>>().join(",");
                assert!(said[0].contains(&values.replace(',', ", ")), "{said:?}");
                assert_eq!((&one["arrives"], &one["line"], &one["thing_from"][0]), (&json!("disks"), &json!("d"), &json!("n")));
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
        // One number less in a single round takes it from nobody. And a system that is new is no reason to say anything.
        let [(source, said)] = &made(|n| things(0..2 + usize::from(n > 6), if n == 3 { "v=1" } else { "v=1,w=1" }))[..] else { panic!() };
        assert_eq!(source, "d {\"learned\":{}} v,w null");
        assert!(said.contains("That was so for w of k0000 12 of 13 times, w of k0001 12 of 13 times.") && said.lines().count() == 1, "{said}");
        // Is it broken, or has it ended? The lines do not say that.
        let [(source, said)] = &made(|n| things(0..if n < 3 { 5 } else { 1 }, "v=1"))[..] else { panic!() };
        assert_eq!(source, "d {\"learned\":{}} v null");
        assert!(said.contains("4 of its 5 things have stopped coming (k0001, k0002, k0003 and 1 more)") && said.contains("come_and_go") && said.contains("before the looks begin"), "{said}");
    }
    /// Findings: `learn` had counted all of this, and nobody heard of it.
    #[test]
    fn whoever_would_have_been_missed_is_named() {
        let only = |lines: &dyn Fn(i64) -> String| {
            let [(source, said)] = &made(lines)[..] else { panic!() };
            assert_eq!(said.lines().count(), 1, "{said}");
            format!("{source}: {said}")
        };
        // Two of four are slow.
        let slow = only(&|n| things(if n % 12 == 0 { 0..4 } else { 0..2 }, "v=1"));
        assert!(slow.contains("v null: ") && slow.contains("2 of its 4 things got older than 11 minutes, and then new ones came (k0002, k0003)") && slow.ends_with("\"oldest_s\": 3960"), "{slow}");
        // One of two has a number only once an hour. The other one has it each time.
        let heat = |is_there: fn(i64) -> bool| only(&move |n| format!("d,n=a v=1,w=1\nd,n=b v=1{}", if is_there(n) { ",w=1" } else { "" }));
        let seldom = heat(|n| n % 12 == 0);
        assert!(seldom.contains("v,w null: ") && seldom.contains("That was so for w of b 2 of 13 times."), "{seldom}");
        // It broke before the looks began.
        let broken = heat(|n| n < 7);
        assert!(broken.contains("some numbers have stopped coming (w of b)") && broken.contains("before the looks begin"), "{broken}");
    }
    /// Finding: it broke so long ago that it was there in less than half of the copies. Then it only looked like one that comes seldom.
    #[test]
    fn what_broke_long_ago_is_named_as_well() {
        let other = |is_there: fn(i64) -> bool| made(move |n| format!("d,n=a v=1{}", if is_there(n) { ",w=1" } else { "" })).remove(1).1;
        let (broken, seldom) = (other(|n| n < 5), other(|n| n % 6 == 0));
        assert!(broken.contains("w 5 of 13 times") && broken.contains("1 of its 1 things has stopped coming (a)") && broken.contains("before the looks begin"), "{broken}");
        assert!(seldom.contains("w 3 of 13 times") && !seldom.contains("stopped coming"), "{seldom}");
        // The last one came 25 minutes ago. That is late for the script, and not for a number that comes each half hour.
        let half_an_hour = other(|n| n % 6 == 1);
        assert!(half_an_hour.contains("w 2 of 13 times") && !half_an_hour.contains("stopped coming"), "{half_an_hour}");
    }
    #[test]
    fn what_is_left_out_is_named() {
        let [(source, said)] = &made(|n| format!("d,n=a,version={} v=1,state=\"ok\"\nd,n={} v=1", 1 + n / 7, "x".repeat(201)))[..] else { panic!() };
        assert_eq!(source, "d {\"learned\":{}} v null");
        let said: Vec<&str> = said.lines().collect();
        assert!(said.len() == 3 && said[0].contains("only some of its lines have version, so that is no part of the name. Lines that differ only in that are one thing"), "{said:?}");
        assert!(said[1].ends_with("left out: state") && said[2].contains("1 of its things has a name that cannot be used"), "{said:?}");
        let all = made(|n| format!("d,n=a,version={} v=1", 1 + n / 7)).remove(0).1;
        assert!(all.contains("version is taken for the number of a version") && all.contains("That makes 1 things, and with it there would be 2"), "{all}");
        // And what is not left out, although somebody could know better.
        let state = made(|n| format!("d,n=a,state={} v=1\nd,n=b,state=ok v=1", if n % 3 == 0 { "warn" } else { "ok" })).remove(0).1;
        assert!(state.contains("lines that differ only in state never came together") && state.contains("write \"thing_from\": [\"n\"]. That makes 2 things, and now there are 3"), "{state}");
        assert!(state.contains("somebody hears of it when one of them stays away"), "{state}");
        // One server has gone and another one has come. Nobody is expected there, so nobody hears of it.
        let servers = made(|n| format!("d,n=x,server={0} v=1\nd,n=y,server={0} v=1", if n < 7 { "s1" } else { "s2" })).remove(0).1;
        assert!(servers.contains("nobody is missed") && servers.contains("never came together. They are taken for different things. If server"), "{servers}");
        // Where nobody is expected it is named, too.
        let jobs = made(|n| format!("{}\nd,n=j v=1,state=\"ok\"", things(n as usize..n as usize + 3, "v=1"))).remove(0).1;
        assert!(jobs.contains("left out: state"), "{jobs}");
    }
    #[test]
    fn a_time_that_stands_still_is_a_guess() {
        let old = |age: i64| made(move |_| format!("d,n=a v=1 {}", 1_800_000_000_000 - age * 60_000));
        let [(source, said)] = &old(180)[..] else { panic!() };
        assert!(source.ends_with("v 29160") && said.contains("this is a guess") && !said.contains("keep_s"), "{source} {said}");
        // From ten years ago. Nobody waits so long because nobody has said anything.
        let [(source, said)] = &old(5_256_000)[..] else { panic!() };
        assert!(source.ends_with("v null") && said.contains("3650 days old"), "{source} {said}");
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
        // Nobody waits for them, but a number that is too old is not shown.
        let seldom = &made(|n| if n % 12 == 0 { things(0..2001, "v=1") } else { "e,n=a v=1".into() })[0].1;
        assert!(seldom.contains("more than 2000 things") && seldom.contains("\"oldest_s\": 3960"), "{seldom}");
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
