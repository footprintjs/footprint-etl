//! A folder with everything that is needed to stand between somebody's scripts and their database.
use crate::Kit;
use crate::screen::answer;
use crate::settings::{self, App};
use footprint_etl::database::{Proposal, propose};
use footprint_etl::pass::{copies, copies_of};
use serde_json::{Value, json};
use std::io::{ErrorKind, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::path::Path;

const LISTEN: &str = "127.0.0.1:8087";
/// Not 8088 or 8089: one of the databases listens there itself.
const SHOW: &str = "127.0.0.1:8090";
/// More things than this are kept as such that come and go: each hour has one sum for all, and only the last day has each of them.
const MOST_LEARNED: usize = 2000;
/// Of those that come and go, the first 100 by each of so many numbers get a row of their own at each look.
const RANKED: usize = 3;

/// `scripts`: each with the seconds between two of its starts, `disks=300`. For a script that the kit knows its name is enough, and without
/// any it is all of those.
pub fn setup(kit: &Kit, folder: &Path, database: &str, scripts: &[&str]) -> Result<(), String> {
    let all: Vec<&str> = kit.scripts.iter().map(|known| known.name).collect();
    let scripts = if scripts.is_empty() { &all } else { scripts };
    let with = |name: &str, every: i64, late: Option<i64>| {
        let mut one = json!({"name": name, "every_s": every});
        if let Some(late) = late {
            one["late_after_s"] = late.into();
        }
        (one, every)
    };
    let one = |text: &&str| kit.known(text).map(|known| with(known.name, known.every_s, known.late_after_s)).or_else(|| {
        let (name, every) = text.split_once('=')?;
        Some(with(name, every.parse().ok()?, None))
    }).ok_or_else(|| {
        // It can be the address of the database, in the wrong place, and a login in it.
        let text = if text.contains('@') { "what you wrote for a script".into() } else { format!("{text:?}") };
        format!("{text} is not like disks=300: the name of a script, and the seconds between two of its starts")
    });
    let (scripts, rhythms): (Vec<Value>, Vec<i64>) = scripts.iter().map(one).collect::<Result<Vec<_>, _>>()?.into_iter().unzip();
    let pace = rhythms.iter().min().ok_or("it needs at least one script, like disks=300")?.clamp(&5, &60);
    let mut settings = json!({
        "pace_s": pace,
        "book": "facts.db",
        "rows": "rows.db",
        "record": "last-trouble.json",
        "tell": {"file": "messages.jsonl"},
        "pass": {
            "listen": LISTEN,
            "database": database,
            "scripts": scripts,
        },
        "show": SHOW,
        "more_sources": "sources.json",
    });
    kit.settings.iter().for_each(|(name, value)| settings[name] = value.clone());
    let path = folder.join("settings.json");
    let about = |error: std::io::Error| format!("{}: {}", path.display(), error.kind());
    std::fs::create_dir_all(folder).map_err(about)?;
    // What is there already stays as it is.
    let mut file = std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(&path).map_err(|error| match error.kind() {
        ErrorKind::AlreadyExists => format!("{} is there already, and it stays as it is. For one more script, write it into \"scripts\" there, and start \"up\" again", path.display()),
        _ => about(error),
    })?;
    file.write_all(format!("{settings:#}\n").as_bytes()).map_err(about)?;
    let app = settings::read(kit, &path).and_then(|app| crate::commands::new(&app).map(|()| app)).inspect_err(|_| {
        // We have just made it, and it does not work.
        let _ = std::fs::remove_file(&path);
    })?;
    answer(format_args!("\nStart it:   {} up {}\nLook at it: http://{}\n", kit.name, typed(&path), app.show.as_deref().unwrap_or("")))?;
    addresses(kit, &app)
}
/// A path as it has to be typed, also with a space in it.
fn typed(path: &Path) -> String {
    let path = path.display().to_string();
    let is_plain = path.bytes().all(|b| b.is_ascii_alphanumeric() || b"/._-+".contains(&b));
    if is_plain { path } else { format!("'{}'", path.replace('\'', "'\\''")) }
}
/// What changes in the scripts, and how everything is as before again.
pub fn addresses(kit: &Kit, app: &App) -> Result<(), String> {
    let pass = app.pass.as_ref().ok_or("there is no \"pass\" in the settings")?;
    answer("In the settings of each script only the address of the database changes:")?;
    pass.scripts.iter().try_for_each(|(name, _)| {
        answer(format_args!("  {name}: {}", pass.address(name)))?;
        kit.known(name).filter(|known| !known.hint.is_empty()).map_or(Ok(()), |known| answer(format_args!("    {}", known.hint)))
    })?;
    answer(format_args!("A login that stands in the address stays there: http://name:word@{}/from/...", pass.listen))?;
    answer(format_args!("To go back, write the old address there again: {}", pass.database))
}

/// Make sources out of the lines that came so far, so nobody has to write them. What is there already stays as it is.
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
    let before = all.len();
    for (script, _) in &pass.scripts {
        let copies = copies(&copies_of(&pass.folder, script)).unwrap_or_default();
        let texts: Vec<Vec<u8>> = copies.iter().filter(|copy| !copy.is_packed).filter_map(|copy| std::fs::read(&copy.path).ok()).collect();
        if texts.is_empty() {
            answer(format_args!("{script}: {}", if copies.is_empty() { "nothing has come so far" } else { "its lines are packed, and we do not unpack them. They go to the database, but there are no facts about them" }))?;
        }
        for found in propose(&*pass.kind, texts.iter().map(Vec::as_slice)) {
            let known: Vec<_> = app.arriving.iter().filter(|known| known.script == *script && known.line == found.line).collect();
            if let Some(first) = known.first() {
                let new: Vec<&str> = found.fields.iter().map(|(field, _)| field.as_str()).filter(|field| !known.iter().any(|known| known.fields.iter().any(|f| f == field))).collect();
                if !new.is_empty() {
                    answer(format_args!("{script}: {:?} also has {}. Whoever wants to keep that adds it to \"values\" himself", first.source, new.join(", ")))?;
                }
                continue;
            }
            if found.thing_from.is_empty() || found.fields.is_empty() {
                answer(format_args!("{script}: {:?} has no {}, so it is left out", found.line, if found.fields.is_empty() { "numbers" } else { "labels that say whom it is about" }))?;
                continue;
            }
            let mut name = found.line.clone();
            while names.contains(&name) {
                name = format!("{name} from {script}");
            }
            answer(format_args!("{script}: {name:?} has {} things, named by {}, with {}", found.things, found.thing_from.join(" and "), found.fields.iter().map(|(field, _)| field.as_str()).collect::<Vec<_>>().join(", ")))?;
            all.push(source(&name, script, &found));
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
    answer(format_args!("\nThey stand in {}. Look them over, and start \"up\" again.", path.display()))
}
fn source(name: &str, script: &str, found: &Proposal) -> Value {
    let values = found.fields.iter().map(|(field, decimals)| json!({"name": field, "what": format!("{field} of {}", found.line), "decimals": decimals}));
    let things = if found.things > MOST_LEARNED { json!({"come_and_go": {"most": 100, "by": found.fields.iter().take(RANKED).map(|(field, _)| [field]).collect::<Vec<_>>()}}) } else { json!({"learned": {}}) };
    json!({"name": name, "arrives": script, "line": found.line, "thing_from": found.thing_from, "things": things, "values": values.collect::<Vec<_>>()})
}
