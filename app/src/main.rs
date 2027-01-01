//! The command line. Each command is a few lines around the library.
mod check;
mod passing;
mod screen;
mod service;
mod settings;
mod setup;
mod show;
mod up;
use check::check;
use footprint_etl::adapters::{RowsFile, RowsReader};
use footprint_etl::book::{Book, Reader, View};
use footprint_etl::card::{About, card, then};
use footprint_etl::connect::{By, connect};
use footprint_etl::door::sqlite::Refused;
use footprint_etl::look::Collector;
use footprint_etl::notebook::Health;
use footprint_etl::shape::{Source, Things};
use footprint_etl::time::{RealTime, Time, Wall, read};
use serde_json::{Value, json};
use screen::{answer, trouble};
use settings::App;
use std::path::Path;
use std::process::ExitCode;

const HELP: &str = "\
To stand between your scripts and their InfluxDB:
footprint-etl setup FOLDER DATABASE SCRIPT=SECONDS...           begin a folder. DATABASE is its address, SECONDS how often the script runs
footprint-etl up SETTINGS                                       start everything: pass, run and show, until Ctrl-C
footprint-etl learn SETTINGS                                    make sources out of the lines that came so far
footprint-etl addresses SETTINGS                                what to write into the settings of each script, and how to go back
footprint-etl service SETTINGS                                  show the file that lets this computer start it on its own
footprint-etl pass SETTINGS                                     only the door between the scripts and the database
footprint-etl show SETTINGS                                     only the live screen

To look, and to ask:
footprint-etl new SETTINGS                                      begin the empty files
footprint-etl check SETTINGS                                    ask each source once and save nothing
footprint-etl run SETTINGS                                      look again and again, until Ctrl-C
footprint-etl card SETTINGS FROM TO SOURCE [SYSTEM [NUMBER]]    one period
footprint-etl then SETTINGS AT SOURCE [SYSTEM [NUMBER]]         one moment
footprint-etl connect SETTINGS AT SOURCE NUMBER name NAME       which system there has this name, and what was its number then?
footprint-etl connect SETTINGS AT SOURCE NUMBER time SECONDS CHANGE
                                                                nobody knows the name: whose number changed closest in time, by at least CHANGE?
footprint-etl health SETTINGS                                   does it still look? Ends with 1 when it does not
footprint-etl forget SETTINGS BEFORE                            keep nothing from before the hour of this time
footprint-etl words                                             what the fields and words in the answers mean, for an LLM or a screen
Times look like 2026-12-30T16:15 or 2026-12-30T16:15:00+01:00.";

fn main() -> ExitCode {
    footprint_etl::crash_quietly(screen::crashed);
    // Whoever started us may ignore the end of children. Then nobody would learn how a script ended.
    footprint_etl::door::system::hear_the_children();
    let words: Vec<String> = std::env::args().skip(1).collect();
    let words: Vec<&str> = words.iter().map(String::as_str).collect();
    match command(&words) {
        Ok(code) => code,
        Err(why) => {
            trouble(why);
            ExitCode::from(2)
        }
    }
}

fn command(words: &[&str]) -> Result<ExitCode, String> {
    let (command, path, rest) = match words {
        ["words"] => {
            answer(format_args!("{:#}", footprint_etl::legend()))?;
            return Ok(ExitCode::SUCCESS);
        }
        ["setup", folder, database, scripts @ ..] => return setup::setup(Path::new(folder), database, scripts).map(|()| ExitCode::SUCCESS),
        [command, path, rest @ ..] => (*command, Path::new(path), rest),
        _ => return Err(HELP.into()),
    };
    let rest = match rest {
        [up::HELD] if matches!(command, "pass" | "run" | "show") => {
            up::end_when_let_go(footprint_etl::door::system::listen_for_the_end());
            &[]
        }
        rest => rest,
    };
    // These two go on, whatever is wrong with the rest of the settings.
    match (command, rest) {
        ("up", []) => return up::up(path).map(|()| ExitCode::SUCCESS),
        ("pass", []) => {
            let stop = footprint_etl::door::system::listen_for_the_end();
            let pass = settings::wanted(path)?.pass.ok_or("there is no \"pass\" in the settings")?;
            return passing::open(&pass, &|| stop.load(std::sync::atomic::Ordering::Relaxed)).map(|()| ExitCode::SUCCESS);
        }
        _ => (),
    }
    let app = settings::read(path)?;
    match (command, rest) {
        ("show", []) => show::show(&app)?,
        ("learn", []) => setup::learn(path, &app)?,
        ("addresses", []) => setup::addresses(&app)?,
        ("service", []) => service::service(path)?,
        ("new", []) => new(&app)?,
        ("check", []) => return Ok(ExitCode::from(u8::from(!check(&app)?))),
        ("run", []) => run(&app)?,
        ("card", [from, to, about @ ..]) => {
            let (from, to) = (read(from)?, read(to)?);
            if to <= from {
                return Err("the end is not after the beginning".into());
            }
            ask(&app, about, |view, _, (source, thing, value)| {
                known(view, source, thing)?;
                card(view, About { source: &source.name, thing, value }, from, to).map(|c| json!(c)).map_err(say)
            })?;
        }
        ("then", [at, about @ ..]) => {
            let at = read(at)?;
            ask(&app, about, |view, rows, (source, thing, value)| {
                known(view, source, thing)?;
                then(view, rows, source, thing, value, at).map(|t| json!(t)).map_err(say)
            })?;
        }
        ("connect", [at, source, number, how, by @ ..]) => {
            let at = read(at)?;
            let whole = |text: &str| text.parse::<i64>().ok().filter(|n| *n >= 0).ok_or(format!("{text:?} is no whole number"));
            ask(&app, &[source, "", number], |view, rows, (source, _, number)| {
                let by = match (*how, by) {
                    ("name", [name]) => By::Name(name),
                    ("time", [seconds, change]) => By::Time { value: number.unwrap_or_default(), seconds: whole(seconds)?, least: change_of(source, number, change)? },
                    _ => return Err(HELP.into()),
                };
                connect(view, rows, source, by, number, at).map(|c| json!(c)).map_err(say)
            })?;
        }
        ("health", []) => return health(&app),
        ("forget", [before]) => forget(&app, read(before)?)?,
        _ => return Err(HELP.into()),
    }
    Ok(ExitCode::SUCCESS)
}

/// Which source, which system, which number.
type Names<'a, S> = (S, Option<&'a str>, Option<&'a str>);
/// A misspelled name is refused. Otherwise it would look like a system that nobody ever asked. But the book also knows
/// what is no longer in the settings, and that can still be asked for.
fn names<'a>(app: &App, view: &View, words: &[&'a str]) -> Result<Names<'a, Source>, String> {
    let (source, thing, value) = match words {
        [source] => (source, None, None),
        [source, thing] => (source, Some(*thing), None),
        [source, thing, value] => (source, Some(*thing), Some(*value)),
        _ => return Err(HELP.into()),
    };
    let today = app.settings.shape.sources.iter().find(|s| s.name == **source);
    let source = view.source(source, today).map_err(say)?.ok_or(format!("neither the settings nor the book have a source {source:?}"))?;
    if let Some(value) = value.filter(|v| !source.values.iter().any(|x| x.name == **v)) {
        return Err(format!("the source {:?} has no number {value:?}", source.name));
    }
    Ok((source, thing, value))
}
/// A misspelled system would look like one that nobody ever asked. Where things come and go, "it was not there"
/// is a good answer for a name that fits nobody.
fn known(view: &View, source: &Source, thing: Option<&str>) -> Result<(), String> {
    let Some(name) = thing else { return Ok(()) };
    let like = view.names_like(&source.name, name).map_err(say)?;
    let listed = matches!(&source.things, Things::Listed(names) if names.iter().any(|n| n == name));
    match like.as_slice() {
        _ if listed || like.iter().any(|n| n == name) => Ok(()),
        [] if source.crowd().is_some() => Ok(()),
        [] => Err(format!("nobody in the source {:?} was ever called {name:?}", source.name)),
        names => Err(format!("nobody in the source {:?} was ever called {name:?}. Is it one of these? {names:?}", source.name)),
    }
}
fn say(refused: Refused) -> String {
    refused.to_string()
}
/// `0.5` with one decimal is 5, as it is saved.
fn change_of(source: &Source, value: Option<&str>, text: &str) -> Result<i64, String> {
    let decimals = source.values.iter().find(|v| Some(v.name.as_str()) == value).map_or(0, |v| v.decimals);
    footprint_etl::ask::number(text, decimals).filter(|n| *n > 0).ok_or(format!("{text:?} is no change"))
}

fn new(app: &App) -> Result<(), String> {
    let there = |path: &Path| format!("{} is there already, and it stays as it is", path.display());
    if let Some(path) = [Some(&app.book), app.rows.as_ref()].into_iter().flatten().find(|p| p.exists()) {
        return Err(there(path));
    }
    Book::create(&app.book).map_err(|e| format!("{}: {e}", app.book.display()))?;
    if let Some(path) = &app.rows {
        RowsFile::create(path).map_err(|e| format!("{}: {e}", path.display()))?;
    }
    answer(format_args!("Ready: {}", app.book.display()))
}

fn run(app: &App) -> Result<(), String> {
    let mut collector = Collector::open(app.settings.clone(), app.ports(), &app.book)?;
    let lines = screen::begin_the_loop();
    lines.say(format_args!("It looks every {} seconds.", app.settings.pace));
    let mut before = None;
    let end = collector.run(|outcome| {
        // One line when something of our own begins or ends. The rest stands in the book.
        let now = (outcome.refused.as_ref().map(|g| g.trouble), outcome.broke);
        if before != Some(now) && (before.is_some() || now != (None, None)) {
            let time = Wall(RealTime::default().clocks().wall.div_euclid(1000));
            match now {
                (None, None) => lines.say(format_args!("{time}: all is well again")),
                (Some(t), _) => lines.say(format_args!("{time}: this look is not saved, because {} {}", t.kind.says(), Value::Object(t.seen(&Default::default())))),
                (None, Some(step)) => lines.say(format_args!("{time}: a step of ours broke: {}", step.says())),
            }
        }
        before = Some(now);
    });
    if end.is_ok() {
        lines.say("Goodbye.");
    }
    lines.end();
    end
}

/// Read only. The loop may go on meanwhile. `about`: the names from the command line.
fn ask(app: &App, about: &[&str], question: impl FnOnce(&View, Option<&RowsReader>, Names<&Source>) -> Result<Value, String>) -> Result<(), String> {
    let reader = Reader::open(&app.book, app.settings.busy).map_err(|e| format!("{}: {e}", app.book.display()))?;
    let rows = app.rows.as_ref().map(|path| RowsReader::open(path, app.settings.busy).map_err(|e| format!("{}: {e}", path.display()))).transpose()?;
    let view = reader.view(&RealTime::default().clocks()).map_err(say)?.ok_or("the book is still empty")?;
    let (source, thing, value) = names(app, &view, about)?;
    answer(format_args!("{:#}", question(&view, rows.as_ref(), (&source, thing, value))?))
}

fn health(app: &App) -> Result<ExitCode, String> {
    let mut path = app.book.clone().into_os_string();
    path.push(".notes");
    let health = Health::of(Path::new(&path), || RealTime::default().clocks()).map_err(|e| format!("the notes cannot be read: {}", e.kind()))?;
    answer(format_args!("{:#}", json!(health)))?;
    Ok(ExitCode::from(u8::from(!health.looks)))
}

fn forget(app: &App, before: Wall) -> Result<(), String> {
    const EMPTY: &str = "the book is still empty";
    let reader = Reader::open(&app.book, app.settings.busy).map_err(|e| e.to_string())?;
    let view = reader.view(&RealTime::default().clocks()).map_err(say)?.ok_or(EMPTY)?;
    // The first moment on our line that is not before this time. Without one all of the book is older, and a slip of
    // the pen would empty it.
    let first = view.eras.period(before, Wall(i64::MAX / 4)).pieces.first().map(|(at, _)| at.0);
    let limit = first.ok_or_else(|| format!("nothing is deleted: the book ends at {}. It knows nothing from {before} on", view.eras.wall_end(view.alive.known)))?;
    let eras = view.eras.clone();
    drop(view);
    let mut book = Book::open(&app.book, app.settings.shape.clone(), app.settings.busy).map_err(|e| e.to_string())?;
    let (kept_from, mut gone) = book.forget(limit).map_err(say)?.ok_or(EMPTY)?;
    if let Some(path) = &app.rows {
        gone += RowsFile::new(path.clone(), app.settings.busy).forget(kept_from.0).map_err(say)?;
    }
    answer(format_args!("{gone} rows are gone. Everything is kept from {} on.", eras.wall(kept_from)))
}
