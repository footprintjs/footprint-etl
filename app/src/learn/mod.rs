//! Sources out of the lines that came so far, so nobody has to write them.
//!
//! Whoever is expected and does not come is a trouble, and somebody hears of it. So what the lines show about how they come decides what is
//! expected, and it is said here, with what to write for somebody who knows better.
mod known;
mod new;
mod says;

use crate::Kit;
use crate::screen::{answer, visible};
use crate::settings::{self, App, Arriving, Passing};
use footprint_etl::database::{Proposal, Sent, Wanted, habits, propose};
use footprint_etl::names::is_usable;
use footprint_etl::pass::{Copy, Rhythm, copies, copies_of, in_rounds};
use serde_json::Value;
use std::io::ErrorKind;
use std::path::Path;

/// What is there already stays as it is.
pub fn learn(kit: &Kit, settings: &Path, app: &App) -> Result<(), String> {
    let pass = app.pass.as_ref().ok_or("there is no \"pass\" in the settings")?;
    let path = app.more_sources.as_ref().ok_or("\"more_sources\" in the settings says into which file they go")?;
    let about = |error: std::io::Error| format!("{}: {}", path.display(), error.kind());
    let mut all: Vec<Value> = match there(std::fs::read(path), path)? {
        Some(text) => serde_json::from_slice(&text).map_err(|e| format!("{} is not understood at line {}", path.display(), e.line()))?,
        None => vec![],
    };
    let mut names: Vec<String> = app.settings.shape.sources.iter().map(|source| source.name.clone()).collect();
    let before = all.len();
    for (script, rhythm) in &pass.scripts {
        // The names come from outside.
        let say = |text: String| answer(format_args!("{script}: {}", visible(&text)));
        all.extend(one_script(pass, script, *rhythm, &app.arriving, &mut names, &say)?);
    }
    if all.len() == before {
        return answer("There is nothing new.");
    }
    let is_anybody_expected = all[before..].iter().any(|source| source["things"].get("learned").is_some());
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
        answer(format_args!("\nWhere it says \"learned\", whoever comes is expected from then on. For things that end by themselves, like events or sessions, write {} there.", says::COME_AND_GO))?;
    }
    answer(format_args!("\nThey stand in {}. Look them over, and start \"up\" again.", path.display()))
}

/// The new sources. What is to be said about its lines is said on the way. `names`: those that are taken.
fn one_script(pass: &Passing, script: &str, rhythm: Rhythm, arriving: &[Arriving], names: &mut Vec<String>, say: &impl Fn(String) -> Result<(), String>) -> Result<Vec<Value>, String> {
    let (copies, texts) = what_came(pass, script, say)?;
    let rounds: Vec<Sent> = in_rounds(&copies, rhythm, |copy| copy.came).into_iter().map(|(its, (came, _))| {
        Sent { came, texts: its.map(|n| (texts[n].as_slice(), copies[n].times.as_str())).collect() }
    }).collect();
    let pace = (rhythm.every, rhythm.oldest());
    let mut found = propose(&*pass.kind, &rounds, pace);
    for one in &mut found {
        // With such a name the settings would not work, and then nothing else would be learned either.
        let (fields, strange): (Vec<_>, Vec<_>) = std::mem::take(&mut one.fields).into_iter().partition(|number| is_usable(&number.name));
        one.fields = fields;
        strange.iter().try_for_each(|number| say(format!("{:?}: {:?} cannot be the name of a number, so it is left out", one.line, number.name)))?;
    }
    let known = |found: &Proposal| arriving.iter().filter(|known| known.script == *script && known.line == found.line).collect::<Vec<_>>();
    // Who is meant by these lines? For sources that are there somebody has looked that over already.
    let wanted: Vec<Wanted> = found.iter().flat_map(|found| {
        let known = known(found);
        let new = known.is_empty().then_some(&found.thing_from);
        known.into_iter().map(|known| &known.thing_from).chain(new).map(|thing_from| Wanted { line: &found.line, thing_from, fields: &[] }).collect::<Vec<_>>()
    }).collect();
    let mut all = habits(&*pass.kind, &rounds, pace, &wanted).into_iter();
    let mut sources = vec![];
    for found in &found {
        let known = known(found);
        if !known.is_empty() {
            let habits: Vec<_> = known.into_iter().zip(all.by_ref()).collect();
            known::about(found, &habits, pass.keep).into_iter().try_for_each(say)?;
            continue;
        }
        let habit = all.next().unwrap_or_default();
        let missing = match () {
            () if !is_usable(&found.line) => "name that can be used",
            () if found.fields.is_empty() => "numbers",
            () if habit.strange().is_empty() => "labels that say whom it is about",
            () => "thing with a name that can be used",
        };
        if habit.things() == 0 || found.fields.is_empty() || !is_usable(&found.line) {
            say(format!("{:?} has no {missing}, so it is left out", found.line))?;
            continue;
        }
        let line = new::Line { script, found, habit: &habit, late_after: rhythm.oldest(), keep: pass.keep };
        let first = free(names, &found.line, "", script);
        let again = |fields: &[String]| habits(&*pass.kind, &rounds, pace, &[Wanted { line: &found.line, thing_from: &found.thing_from, fields }]).remove(0);
        for (source, said) in new::sources(&line, first, || free(names, &found.line, " now and then", script), again) {
            said.into_iter().try_for_each(say)?;
            sources.push(source);
        }
    }
    Ok(sources)
}
/// The copies that are not packed, and what is in them. One that we cannot read is no round without any lines.
fn what_came(pass: &Passing, script: &str, say: &impl Fn(String) -> Result<(), String>) -> Result<(Vec<Copy>, Vec<Vec<u8>>), String> {
    let folder = copies_of(&pass.folder, script);
    let all = there(copies(&folder), &folder)?.unwrap_or_default();
    let mut those = (vec![], vec![]);
    for copy in all.iter().filter(|copy| !copy.is_packed) {
        if let Some(text) = there(std::fs::read(&copy.path), &copy.path)? {
            those.0.push(copy.clone());
            those.1.push(text);
        }
    }
    if those.0.is_empty() {
        say(if all.is_empty() { "there is no copy of its lines so far" } else { "its lines are packed, and we do not unpack them. They go to the database, but there are no facts about them" }.into())?;
    }
    Ok(those)
}
/// Nothing: it is not there, or the door has just tidied it away.
fn there<T>(read: std::io::Result<T>, path: &Path) -> Result<Option<T>, String> {
    match read {
        Ok(read) => Ok(Some(read)),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
        Err(error) => Err(format!("{}: {}", path.display(), error.kind())),
    }
}
/// A name that nobody has so far, and that can be used. From now on it is taken. `tail`: what has to stand at its end.
fn free(names: &mut Vec<String>, name: &str, tail: &str, script: &str) -> String {
    let fits = |tail: &str| {
        let end = (0..=name.len()).rev().find(|end| name.is_char_boundary(*end) && is_usable(&format!("{}{tail}", &name[..*end])));
        format!("{}{tail}", &name[..end.unwrap_or(0)])
    };
    let others = [tail.to_owned(), format!("{tail} from {script}")].into_iter().chain((2..).map(|n| format!("{tail} {n}")));
    let free = others.map(|tail| fits(&tail)).find(|name| is_usable(name) && !names.contains(name)).unwrap_or_default();
    names.push(free.clone());
    free
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_sources_never_have_the_same_name() {
        let mut names = vec!["disk".to_owned()];
        assert_eq!(["load", "disk", "disk", "load"].map(|name| free(&mut names, name, "", "a")), ["load", "disk from a", "disk 2", "load from a"]);
        // Finding: one long name, and nothing was learned at all. Its end is what tells the two apart. "é" has two parts.
        let long = "é".repeat(100);
        assert_eq!(free(&mut names, &long, "", "a"), long);
        assert_eq!(free(&mut names, &long, " now and then", "a"), format!("{} now and then", "é".repeat(93)));
        assert_eq!(free(&mut names, &long, "", &"s".repeat(200)), format!("{} 2", "é".repeat(99)));
    }
}
