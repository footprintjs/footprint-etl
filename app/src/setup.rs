//! A folder with everything that is needed to stand between somebody's scripts and their database.
use crate::Kit;
use crate::screen::answer;
use crate::settings::{self, App};
use serde_json::{Value, json};
use std::io::{ErrorKind, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::path::Path;

const LISTEN: &str = "127.0.0.1:8087";
/// Not 8088 or 8089: one of the databases listens there itself.
const SHOW: &str = "127.0.0.1:8090";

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
        },
        "show": SHOW,
        "more_sources": "sources.json",
    });
    for (name, value) in &kit.settings {
        match (settings[name].as_object_mut(), value.as_object()) {
            // Most of "pass" is what somebody typed, so a kit can change one word of it and leave the others.
            (Some(ours), Some(theirs)) if name == "pass" => ours.extend(theirs.clone()),
            _ => settings[name] = value.clone(),
        }
    }
    // What somebody has typed counts more than what the kit says.
    let pass = settings["pass"].as_object_mut().ok_or("\"pass\" in the kit of this app has to hold names and values")?;
    pass.extend([("database".into(), json!(database)), ("scripts".into(), json!(scripts))]);
    if kit.databases.len() > 1 {
        // A later version of the app can have them in another order.
        pass.entry("kind").or_insert(kit.database(None)?.word().into());
    }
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
    answer(format_args!("\nStart it:   {} up {}", kit.name, typed(&path)))?;
    app.show.iter().try_for_each(|show| answer(format_args!("Look at it: http://{show}")))?;
    answer("")?;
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

#[cfg(test)]
mod tests {
    use super::*;
    use footprint_etl::adapters::Influx;
    use std::sync::Arc;

    /// Finding: a kit that only wanted another port threw away the address and the scripts that somebody had typed.
    #[test]
    fn a_kit_changes_one_word_and_what_was_typed_stays() {
        let folder = std::env::temp_dir().join(format!("footprint-etl-setup-{}", std::process::id()));
        let with = |settings: Value, databases: usize| {
            let _ = std::fs::remove_dir_all(&folder);
            let kit = Kit { settings: settings.as_object().unwrap().clone(), databases: (0..databases).map(|_| Arc::new(Influx) as _).collect(), ..Kit::default() };
            setup(&kit, &folder, "http://db.example:8086", &["disks=300"]).map(|()| serde_json::from_slice::<Value>(&std::fs::read(folder.join("settings.json")).unwrap()).unwrap())
        };
        let pass = json!({"listen": "127.0.0.1:1234", "database": "http://db.example:8086", "scripts": [{"name": "disks", "every_s": 300}]});
        let port = json!({"pass": {"listen": "127.0.0.1:1234", "database": "http://other:1", "scripts": []}, "show": null, "tell": {"program": {"command": ["/usr/bin/true"]}}});
        let made = with(port.clone(), 1).unwrap();
        assert_eq!((&made["pass"], &made["show"], &made["tell"]), (&pass, &Value::Null, &json!({"program": {"command": ["/usr/bin/true"]}})));
        // With more than one the settings say which.
        assert_eq!(with(port, 2).unwrap()["pass"]["kind"], "influxdb");
        // Our own words stay beside the one that it changes.
        let limit = with(json!({"pass": {"limit_s": 7}}), 1).unwrap();
        assert_eq!((&limit["pass"]["listen"], &limit["pass"]["limit_s"]), (&json!(LISTEN), &json!(7)));
        assert!(with(json!({"pass": 1}), 1).is_err());
        let _ = std::fs::remove_dir_all(&folder);
    }
}
