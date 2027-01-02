//! Sources out of the lines that came so far, so nobody has to write them.
//!
//! Whoever is expected and does not come is a trouble, and somebody hears of it. So nothing is expected that the lines did not show each
//! time. What is left out because of that is said here, with what to write for somebody who knows better.
use crate::Kit;
use crate::screen::answer;
use crate::settings::{self, App, Arriving, Passing};
use footprint_etl::database::{Number, Proposal, Sent, propose};
use footprint_etl::pass::{Rhythm, copies, copies_of, in_rounds};
use footprint_etl::shape::Things;
use serde_json::{Value, json};
use std::io::ErrorKind;
use std::path::Path;

/// More things than this are kept as such that come and go: each hour has one sum for all, and only the last day has each of them.
const MOST_LEARNED: usize = 2000;
/// Of those that come and go, the first 100 by each of so many numbers get a row of their own at each look.
const RANKED: usize = 3;
/// So many are named, and of the others only how many there are.
const NAMED: usize = 3;

/// What is there already stays as it is.
pub fn learn(kit: &Kit, settings: &Path, app: &App) -> Result<(), String> {
    let pass = app.pass.as_ref().ok_or("there is no \"pass\" in the settings")?;
    let path = app.more_sources.as_ref().ok_or("\"more_sources\" in the settings says into which file they go")?;
    let about = |error: std::io::Error| format!("{}: {}", path.display(), error.kind());
    let mut all: Vec<Value> = match std::fs::read(path) {
        Ok(text) => serde_json::from_slice(&text).map_err(|e| format!("{} is not understood at line {}", path.display(), e.line()))?,
        Err(error) if error.kind() == ErrorKind::NotFound => vec![],
        Err(error) => return Err(about(error)),
    };
    let mut names: Vec<String> = app.settings.shape.sources.iter().map(|source| source.name.clone()).collect();
    let (before, mut is_anybody_expected) = (all.len(), false);
    for (script, rhythm) in &pass.scripts {
        let say = |text: String| answer(format_args!("{script}: {text}"));
        for found in proposals(pass, script, *rhythm, &say)? {
            let known: Vec<_> = app.arriving.iter().filter(|known| known.script == *script && known.line == found.line).collect();
            if !known.is_empty() {
                let is_learned = |name: &str| app.settings.shape.sources.iter().any(|source| source.name == name && matches!(source.things, Things::Learned { .. }));
                about_known(&found, &known, is_learned).into_iter().try_for_each(say)?;
                continue;
            }
            if found.thing_from.is_empty() || found.fields.is_empty() {
                say(format!("{:?} has no {}, so it is left out", found.line, if found.fields.is_empty() { "numbers" } else { "labels that say whom it is about" }))?;
                continue;
            }
            let mut name = found.line.clone();
            while names.contains(&name) {
                name = format!("{name} from {script}");
            }
            let (source, said) = source(&name, script, &found);
            said.into_iter().try_for_each(say)?;
            is_anybody_expected |= source["things"].get("learned").is_some();
            all.push(source);
            names.push(name);
        }
    }
    if all.len() == before {
        return answer("There is nothing new.");
    }
    let mut half = path.clone().into_os_string();
    half.push(".part");
    let half = Path::new(&half);
    std::fs::write(half, format!("{:#}\n", Value::from(all))).map_err(about)?;
    // With a file that does not work nothing would start any more.
    if let Err(why) = settings::read_with(kit, settings, Some(half)) {
        let _ = std::fs::remove_file(half);
        return Err(format!("nothing was changed, because the sources would not work: {why}"));
    }
    std::fs::rename(half, path).map_err(about)?;
    if is_anybody_expected {
        answer(format_args!("\nWhere it says \"learned\", whoever comes is expected from then on. For things that end by themselves, like events or sessions, write {COME_AND_GO} there."))?;
    }
    answer(format_args!("\nThey stand in {}. Look them over, and start \"up\" again.", path.display()))
}
const COME_AND_GO: &str = "\"things\": {\"come_and_go\": {}}";

/// What the lines of one script could be.
fn proposals(pass: &Passing, script: &str, rhythm: Rhythm, say: &impl Fn(String) -> Result<(), String>) -> Result<Vec<Proposal>, String> {
    let all = copies(&copies_of(&pass.folder, script)).unwrap_or_default();
    let (those, texts): (Vec<_>, Vec<Vec<u8>>) = all.iter().filter(|copy| !copy.is_packed).filter_map(|copy| Some((copy.clone(), std::fs::read(&copy.path).ok()?))).unzip();
    if those.is_empty() {
        say(if all.is_empty() { "there is no copy of its lines so far" } else { "its lines are packed, and we do not unpack them. They go to the database, but there are no facts about them" }.into())?;
    }
    let rounds = in_rounds(&those, rhythm, |copy| copy.came);
    let rounds: Vec<Sent> = rounds.into_iter().map(|(its, (came, _))| Sent { came, texts: texts[its].iter().map(Vec::as_slice).collect() }).collect();
    Ok(propose(&*pass.kind, &rounds, rhythm.oldest()))
}

/// The source, and what somebody has to know about it.
fn source(name: &str, script: &str, found: &Proposal) -> (Value, Vec<String>) {
    let (always, sometimes): (Vec<&Number>, Vec<_>) = found.fields.iter().partition(|number| number.is_always_there);
    let is_large = found.things > MOST_LEARNED;
    let (is_changing, is_any_sure) = (!found.left.is_empty() && !found.joined.is_empty(), !always.is_empty());
    let is_learned = !is_large && !is_changing && is_any_sure;
    // Where nobody is expected, no number is either, so all of them can stay.
    let kept: Vec<&Number> = if is_learned { always } else { found.fields.iter().collect() };
    let things = match (is_learned, is_large) {
        (true, _) => json!({"learned": {}}),
        (_, true) => json!({"come_and_go": {"most": 100, "by": kept.iter().take(RANKED).map(|number| [&number.name]).collect::<Vec<_>>()}}),
        _ => json!({"come_and_go": {}}),
    };
    let values: Vec<Value> = kept.iter().map(|n| json!({"name": n.name, "what": format!("{} of {}", n.name, found.line), "decimals": n.decimals})).collect();
    let mut said = vec![format!("{name:?} has {} things, named by {}, with {}", found.things, found.thing_from.join(" and "), list(&kept))];
    if is_learned {
        if !sometimes.is_empty() {
            said.push(format!("{name:?}: not everybody had {} each time, so that is left out. Otherwise whoever has none would be reported as missing it", list(&sometimes)));
        }
        said.extend(stopped(name, found).map(|who| format!("{who}. If they have ended by themselves, write {COME_AND_GO}")));
    } else if !is_large {
        let why = if is_changing { format!("some have left ({}) and others have joined ({})", some(&found.left), some(&found.joined)) } else { "no number was there for everybody each time".into() };
        said.push(format!("{name:?}: {why}. So nobody is expected, and nobody is missed. If all of them always have to be there, write \"things\": {{\"learned\": {{}}}}"));
    }
    (json!({"name": name, "arrives": script, "line": found.line, "thing_from": found.thing_from, "things": things, "values": values}), said)
}
/// What somebody has looked over stays as it is. So we only say what has come to light since then.
fn about_known(found: &Proposal, known: &[&Arriving], is_learned: impl Fn(&str) -> bool) -> Vec<String> {
    let name = &known[0].source;
    let mut said = vec![];
    let new: Vec<&Number> = found.fields.iter().filter(|number| !known.iter().any(|known| known.fields.contains(&number.name))).collect();
    if !new.is_empty() {
        said.push(format!("{name:?} also has {}. To keep that, add it to \"values\"", list(&new)));
    }
    for one in known.iter().filter(|one| is_learned(&one.source)) {
        let name = &one.source;
        let sometimes: Vec<&Number> = found.fields.iter().filter(|number| !number.is_always_there && (one.fields.contains(&number.name) || new.contains(number))).collect();
        if !sometimes.is_empty() {
            said.push(format!("{name:?}: not everybody had {} each time. When that stands in \"values\", whoever has none is reported as missing it", list(&sometimes)));
        }
        said.extend(stopped(name, found).map(|who| format!("{who}. If they have ended by themselves, write {COME_AND_GO}, and give the source a new \"name\"")));
    }
    said
}
fn stopped(name: &str, found: &Proposal) -> Option<String> {
    (!found.left.is_empty()).then(|| format!("{name:?}: {} of its {} things have stopped coming ({})", found.left.len(), found.things, some(&found.left)))
}
fn list(numbers: &[&Number]) -> String {
    numbers.iter().map(|number| number.name.as_str()).collect::<Vec<_>>().join(", ")
}
fn some(names: &[String]) -> String {
    let first = names.iter().take(NAMED).map(String::as_str).collect::<Vec<_>>().join(", ");
    if names.len() > NAMED { format!("{first} and {} more", names.len() - NAMED) } else { first }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Numbers that were not always there have a `?` behind them.
    fn found(things: usize, fields: &[&str], left: &[&str], joined: &[&str]) -> Proposal {
        let fields = fields.iter().map(|name| Number { name: name.trim_end_matches('?').into(), decimals: 0, is_always_there: !name.ends_with('?') }).collect();
        let names = |names: &[&str]| names.iter().map(|name| (*name).to_owned()).collect();
        Proposal { line: "d".into(), thing_from: vec!["n".into()], fields, texts: vec![], things, left: names(left), joined: names(joined) }
    }
    /// The kind of its things, its numbers, and all that is said after the first sentence.
    fn learned(found: &Proposal) -> (Value, String, String) {
        let (source, said) = source("d", "disks", found);
        let values = source["values"].as_array().unwrap().iter().map(|value| value["name"].as_str().unwrap()).collect::<Vec<_>>().join(",");
        assert!(said[0].ends_with(&format!("with {}", values.replace(',', ", "))), "{said:?}");
        (source["things"].clone(), values, said[1..].join("\n"))
    }

    #[test]
    fn only_what_was_always_there_is_expected() {
        let list = json!({"learned": {}});
        assert_eq!(learned(&found(2, &["v", "w"], &[], &[])), (list.clone(), "v,w".into(), String::new()));
        let (things, values, said) = learned(&found(2, &["v", "w?"], &[], &[]));
        assert_eq!((things, values.as_str()), (list.clone(), "v"));
        assert!(said.contains("not everybody had w each time"), "{said}");
        // Is it broken, or has it ended? The lines do not say that. So it is asked.
        let (things, _, said) = learned(&found(5, &["v"], &["a", "b", "c", "e"], &[]));
        assert_eq!(things, list);
        assert!(said.contains("4 of its 5 things have stopped coming (a, b, c and 1 more)") && said.contains("come_and_go"), "{said}");
        // More systems than before are no sign that any can end.
        assert_eq!(learned(&found(5, &["v"], &[], &["a"])), (list, "v".into(), String::new()));
    }

    #[test]
    fn where_nothing_is_sure_nobody_is_expected_and_no_number_gets_lost() {
        let free = json!({"come_and_go": {}});
        let (things, values, said) = learned(&found(3, &["v", "w?"], &["a"], &["b"]));
        assert_eq!((things, values.as_str()), (free.clone(), "v,w"));
        assert!(said.contains("some have left (a) and others have joined (b)") && said.contains("\"learned\""), "{said}");
        let (things, values, said) = learned(&found(3, &["v?", "w?"], &[], &[]));
        assert_eq!((things, values.as_str()), (free, "v,w"));
        assert!(said.contains("no number was there for everybody each time"), "{said}");
        let many = json!({"come_and_go": {"most": 100, "by": [["a"], ["b"], ["c"]]}});
        assert_eq!(learned(&found(2001, &["a", "b?", "c", "d"], &[], &[])), (many, "a,b,c,d".into(), String::new()));
        assert_eq!(learned(&found(2000, &["a"], &[], &[])).0, json!({"learned": {}}));
    }

    /// Also for a file that an earlier version has made.
    #[test]
    fn what_comes_to_light_later_is_said() {
        let known = Arriving { source: "mine".into(), script: "disks".into(), line: "d".into(), fields: vec!["v".into(), "w".into()] };
        let said = |found: &Proposal, is_learned: bool| about_known(found, &[&known], |name| name == "mine" && is_learned).join("\n");
        assert_eq!(said(&found(2, &["v", "w"], &[], &["a"]), true), "");
        let now = found(3, &["v", "w?", "x", "y?"], &["a"], &[]);
        assert_eq!(said(&now, false), "\"mine\" also has x, y. To keep that, add it to \"values\"");
        let all = said(&now, true);
        assert!(all.contains("also has x, y") && all.contains("not everybody had w, y each time") && all.contains("1 of its 3 things have stopped coming (a)") && all.contains("new \"name\""), "{all}");
    }
}
