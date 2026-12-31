//! The settings of an app, one JSON file. Everything that makes one app differ from another is in
//! here, so the library knows no app.
//!
//! The file can hold a password. So no message about a mistake repeats any of its text.
use footprint_etl::adapters::{Format, Notices, Program, RowsFile, Says, Script, TellProgram, TransformProgram};
use footprint_etl::ask::{Age, Failure, InTime, Source};
use footprint_etl::look::{Asking, Ports, Rows, Settings};
use footprint_etl::reasons::Kind;
use footprint_etl::shape::{self, Keep, Shape, Things};
use footprint_etl::tell::{Message, Patience, Tell};
use footprint_etl::time::RealTime;
use footprint_etl::transform::{Column, Compute, Factor, Formula, Step, Transforms};
use serde::Deserialize;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    pace_s: i64,
    book: PathBuf,
    /// Only where things come and go.
    rows: Option<PathBuf>,
    /// The record of the last look that had trouble.
    record: Option<PathBuf>,
    #[serde(default = "one_second")]
    busy_ms: u64,
    /// Nothing: all of them.
    at_once: Option<usize>,
    tell: Telling,
    sources: Vec<OneSource>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Telling {
    #[serde(default = "three")]
    misses: i64,
    #[serde(default = "ten_minutes")]
    seconds: i64,
    #[serde(default = "one_minute")]
    clock_s: i64,
    file: Option<PathBuf>,
    program: Option<OneProgram>,
    /// So long the program may take for one message.
    #[serde(default = "one_minute")]
    limit_s: i64,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct OneProgram {
    command: Vec<String>,
    folder: Option<PathBuf>,
    #[serde(default)]
    settings: BTreeMap<String, String>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct OneSource {
    name: String,
    program: OneProgram,
    limit_ms: u64,
    #[serde(default = "one")]
    tries: usize,
    #[serde(default)]
    pause_ms: i64,
    #[serde(default = "ten_minutes")]
    oldest_s: i64,
    #[serde(default = "one_minute")]
    ahead_s: i64,
    #[serde(default = "two_million")]
    most_bytes: usize,
    /// What the script means by the number it ends with.
    #[serde(default)]
    exit_codes: BTreeMap<i32, Kind>,
    says: Option<OneSays>,
    line: String,
    thing_from: Vec<String>,
    things: OneThings,
    values: Vec<OneValue>,
    /// What else is read, only for the transforms. It is not saved.
    #[serde(default)]
    reads: Vec<OneRead>,
    /// What is done with an answer before it is sorted and saved, in this order.
    #[serde(default)]
    transforms: Vec<OneTransform>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct OneRead {
    name: String,
    field: Option<String>,
    #[serde(default)]
    decimals: u32,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "snake_case")]
enum OneTransform {
    /// For each number that comes out: which ones go in, each with its factor.
    Compute(BTreeMap<String, BTreeMap<String, OneFactor>>),
    Program {
        command: Vec<String>,
        folder: Option<PathBuf>,
        #[serde(default)]
        settings: BTreeMap<String, String>,
        limit_ms: u64,
        #[serde(default = "two_million")]
        most_bytes: usize,
        /// It gives other names than it gets, for example a sum for each group.
        #[serde(default)]
        new_names: bool,
    },
}
/// `-1`, `1e-9`, or as a text when it is long.
#[derive(Deserialize)]
#[serde(untagged)]
enum OneFactor {
    Number(serde_json::Number),
    Text(String),
}
impl OneFactor {
    /// A longer number with a point has been rounded already when we get it.
    const EXACT: usize = 15;
    fn ready(&self, name: &str) -> Result<Factor, String> {
        let text = match self {
            Self::Text(text) => text.clone(),
            Self::Number(number) => number.to_string(),
        };
        let digits = text.split(['e', 'E']).next().unwrap_or("").bytes().filter(u8::is_ascii_digit).skip_while(|digit| *digit == b'0').count();
        if matches!(self, Self::Number(number) if number.is_f64()) && digits > Self::EXACT {
            return Err(format!("the factor for {name:?} is too long for a number, so write it as a text: \"0.123\""));
        }
        Factor::read(&text).ok_or_else(|| format!("the factor for {name:?} is no number, or has too many digits"))
    }
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct OneSays {
    field: String,
    words: BTreeMap<String, Kind>,
    after: Option<String>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "snake_case")]
enum OneThings {
    Listed(Vec<String>),
    Learned {
        #[serde(default)]
        gone: Vec<String>,
    },
    ComeAndGo {
        most: Option<usize>,
        #[serde(default)]
        by: Vec<Vec<String>>,
        #[serde(default)]
        add_up: Vec<String>,
    },
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct OneValue {
    name: String,
    /// The same as the name, if it is not there.
    field: Option<String>,
    /// The source does not give it. A transform makes it.
    #[serde(default)]
    made: bool,
    what: String,
    #[serde(default)]
    unit: String,
    #[serde(default)]
    decimals: u32,
}
fn one() -> usize {
    1
}
fn three() -> i64 {
    3
}
fn one_minute() -> i64 {
    60
}
fn ten_minutes() -> i64 {
    600
}
fn one_second() -> u64 {
    1000
}
fn two_million() -> usize {
    2 * 1024 * 1024
}

pub struct App {
    pub settings: Settings,
    pub book: PathBuf,
    pub rows: Option<PathBuf>,
    pub record: Option<PathBuf>,
    pub sources: Vec<Arc<dyn Source>>,
    pub transforms: Vec<Transforms>,
    tell: Arc<dyn Tell>,
}

pub fn read(path: &Path) -> Result<App, String> {
    let text = std::fs::read(path).map_err(|e| format!("the settings {} cannot be read: {}", path.display(), e.kind()))?;
    let file: File = serde_json::from_slice(&text).map_err(|e| format!("the settings {} are not understood at line {}, column {}", path.display(), e.line(), e.column()))?;
    let folder = std::path::absolute(path).map_err(|e| e.kind().to_string())?.parent().unwrap_or(Path::new("/")).to_owned();
    let (mut shapes, mut asking, mut sources, mut transforms) = (vec![], vec![], Vec::<Arc<dyn Source>>::new(), vec![]);
    for source in file.sources {
        let name = source.name.clone();
        let (shape, how, script, changes) = one_source(source, &folder).map_err(|e| format!("in the source {name:?}: {e}"))?;
        shapes.push(shape);
        asking.push(how);
        sources.push(Arc::new(script));
        transforms.push(changes);
    }
    // The looks wait a fifth of their pace for a program, but not more than two seconds. A file has it at once.
    let telling = if file.tell.program.is_some() { Duration::from_millis((file.pace_s.unsigned_abs().saturating_mul(200)).min(2000)) } else { Duration::ZERO };
    let settings = Settings {
        pace: file.pace_s,
        shape: Shape { sources: shapes },
        at_once: file.at_once.unwrap_or(asking.len()),
        asking,
        busy: Duration::from_millis(file.busy_ms),
        telling,
        patience: Patience { misses: file.tell.misses, seconds: file.tell.seconds },
        clock: file.tell.clock_s,
    };
    settings.check_with(&transforms)?;
    let is_crowd = settings.shape.sources.iter().any(|s| s.crowd().is_some());
    if is_crowd && file.rows.is_none() {
        return Err("where things come and go, it needs a file for their rows".into());
    }
    let mut tell: Vec<Box<dyn Tell>> = vec![];
    if let Some(path) = file.tell.file {
        tell.push(Box::new(Notices(folder.join(path))));
    }
    if let Some(program) = file.tell.program {
        let limit = u64::try_from(file.tell.limit_s).ok().filter(|s| *s > 0).ok_or("the program for the messages needs some time")?;
        tell.push(Box::new(TellProgram::new(program.ready(&folder)?, telling, Duration::from_secs(limit))));
    }
    let [tell] = <[_; 1]>::try_from(tell).map_err(|_| "messages need a file or a program, and only one of the two")?;
    Ok(App {
        settings,
        book: folder.join(file.book),
        rows: file.rows.map(|p| folder.join(p)),
        record: file.record.map(|p| folder.join(p)),
        sources,
        transforms,
        tell: Arc::new(Teller(tell)),
    })
}
struct Teller(Box<dyn Tell>);
impl Tell for Teller {
    fn tell(&self, message: &Message) -> bool {
        self.0.tell(message)
    }
}

impl OneProgram {
    fn ready(self, folder: &Path) -> Result<Program, String> {
        if self.command.is_empty() {
            return Err("its command is empty".into());
        }
        let folder = self.folder.map_or(folder.to_owned(), |f| folder.join(f));
        Ok(Program { command: self.command, folder, settings: self.settings })
    }
}

/// The places of a line, and what is done with it. Without a transform there is nothing of both.
fn transforms(columns: Vec<Column>, steps: Vec<OneTransform>, folder: &Path) -> Result<Transforms, String> {
    if steps.is_empty() {
        return if columns.iter().any(|c| c.made) { Err("a value is made, but there is no transform".into()) } else { Ok(Transforms::default()) };
    }
    let place = |name: &String| columns.iter().position(|c| c.name == *name).map(|n| (n, columns[n].decimals)).ok_or_else(|| format!("{name:?} is neither one of its values nor of what it reads"));
    let formula = |(into, from): (&String, &BTreeMap<String, OneFactor>)| {
        let from = from.iter().map(|(name, factor)| {
            let (n, decimals) = place(name)?;
            Ok((n, decimals, factor.ready(name)?))
        });
        Ok(Formula { into: place(into)?, from: from.collect::<Result<_, String>>()? })
    };
    let steps = steps.into_iter().map(|step| match step {
        OneTransform::Compute(all) => Ok(Step::compute(Compute(all.iter().map(formula).collect::<Result<_, String>>()?))),
        OneTransform::Program { command, folder: own, settings, limit_ms, most_bytes, new_names } => {
            if limit_ms == 0 {
                return Err("the program of a transform needs some time".into());
            }
            let program = OneProgram { command, folder: own, settings }.ready(folder)?;
            let step = Step::own(Arc::new(TransformProgram { program, limit: Duration::from_millis(limit_ms), most_bytes }));
            Ok(if new_names { step.with_new_names() } else { step })
        }
    });
    Ok(Transforms { steps: steps.collect::<Result<_, String>>()?, columns })
}

fn one_source(source: OneSource, folder: &Path) -> Result<(shape::Source, Asking, Script, Transforms), String> {
    if source.thing_from.is_empty() || source.values.is_empty() {
        return Err("it needs a label with the name of the thing, and at least one value".into());
    }
    let place = |name: &String| source.values.iter().position(|v| v.name == *name).ok_or_else(|| format!("{name:?} is not one of its values"));
    let places = |names: &Vec<String>| names.iter().map(place).collect::<Result<Vec<_>, _>>();
    let things = match &source.things {
        OneThings::Listed(names) => Things::Listed(names.clone()),
        OneThings::Learned { gone } => Things::Learned { gone: gone.clone() },
        OneThings::ComeAndGo { most, by, add_up } => {
            Things::ComeAndGo(Keep { most: *most, by: by.iter().map(places).collect::<Result<_, _>>()?, add_up: places(add_up)? })
        }
    };
    let failure = |kind: Kind| Failure::from_kind(kind).ok_or_else(|| format!("a script cannot say {:?}", kind.word()));
    let exit_codes = source.exit_codes.into_iter().map(|(code, kind)| Ok((code, failure(kind)?))).collect::<Result<_, String>>()?;
    if let Some(says) = &source.says {
        says.words.values().try_for_each(|kind| failure(*kind).map(|_| ()))?;
    }
    let asking = Asking {
        limit: Duration::from_millis(source.limit_ms),
        tries: source.tries,
        pause: source.pause_ms,
        age: Age { oldest: source.oldest_s.saturating_mul(1000), ahead: source.ahead_s.saturating_mul(1000) },
    };
    if source.values.iter().any(|v| v.made && v.field.is_some()) {
        return Err("a value that a transform makes has no field in the source".into());
    }
    if source.reads.iter().any(|r| r.decimals > 9) {
        return Err("what it reads can have nine decimals at most".into());
    }
    if source.transforms.is_empty() && !source.reads.is_empty() {
        return Err("it reads more than it saves, but there is no transform for it".into());
    }
    let values = source.values.iter().map(|v| (Column { name: v.name.clone(), decimals: v.decimals, made: v.made }, &v.field));
    let reads = source.reads.iter().map(|r| (Column { name: r.name.clone(), decimals: r.decimals, made: false }, &r.field));
    let (columns, fields): (Vec<_>, Vec<_>) = values.chain(reads).map(|(column, field)| {
        let field = (field.clone().unwrap_or(column.name.clone()), column.decimals);
        (column, field)
    }).unzip();
    let format = Format {
        line: source.line,
        thing_from: source.thing_from,
        fields,
        says: source.says.map(|s| Says { field: s.field, words: s.words, after: s.after }),
    };
    let values = source.values.into_iter().map(|v| shape::Value { name: v.name, what: v.what, unit: v.unit, decimals: v.decimals }).collect();
    let script = Script { program: source.program.ready(folder)?, format, exit_codes, most_bytes: source.most_bytes };
    Ok((shape::Source { name: source.name, things, values }, asking, script, transforms(columns, source.transforms, folder)?))
}

impl App {
    /// Everything that a look needs from outside.
    pub fn ports(&self) -> Ports {
        let stop = footprint_etl::door::system::listen_for_the_end();
        let record = self.record.clone();
        Ports {
            sources: self.sources.clone(),
            calls: Arc::new(InTime::default()),
            time: Arc::new(RealTime::default()),
            tell: self.tell.clone(),
            stop: Arc::new(|| stop.load(std::sync::atomic::Ordering::Relaxed)),
            rows: self.rows.clone().map(|path| Arc::new(RowsFile::new(path, self.settings.busy)) as Arc<dyn Rows>),
            transforms: self.transforms.clone(),
        observers: vec![],
            record: record.map(|path| {
                let write: Arc<footprint_etl::look::Listener> = Arc::new(move |run, outcome| {
                    if (outcome.refused.is_some() || outcome.broke.is_some())
                        && let Ok(text) = serde_json::to_vec_pretty(run)
                    {
                        let _ = std::fs::write(&path, text);
                    }
                });
                write
            }),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};
    use std::sync::atomic::{AtomicU32, Ordering};

    /// The settings of an app whose messages go through a program, changed a little.
    fn with(change: impl FnOnce(&mut Value)) -> Result<App, String> {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let mut settings = json!({
            "pace_s": 60, "book": "facts.db", "busy_ms": 1, "tell": {"program": {"command": ["/usr/bin/true"]}},
            "sources": [{
                "name": "s", "program": {"command": ["/usr/bin/true"]}, "limit_ms": 100, "line": "l", "thing_from": ["n"],
                "things": {"listed": ["a"]}, "values": [{"name": "v", "what": "a number"}],
            }],
        });
        change(&mut settings);
        let path = std::env::temp_dir().join(format!("footprint-etl-settings-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed)));
        std::fs::write(&path, settings.to_string()).unwrap();
        let app = read(&path);
        std::fs::remove_file(&path).unwrap();
        app
    }

    /// Without the upper end, a look every eight hours would wait more than an hour for a mail program that hangs.
    #[test]
    fn a_look_waits_for_the_message_program_a_fifth_of_its_pace_and_two_seconds_at_the_most() {
        let waits = |pace: i64| with(|s| s["pace_s"] = json!(pace)).map(|app| app.settings.telling.as_millis());
        assert_eq!([1, 5, 10, 11, 28_800].map(waits), [200, 1000, 2000, 2000, 2000].map(Ok));
        assert_eq!(with(|s| s["tell"] = json!({"file": "notices.jsonl"})).map(|app| app.settings.telling), Ok(Duration::ZERO));
    }

    #[test]
    fn a_message_program_without_any_time_is_refused() {
        let error = |limit: i64| with(|s| s["tell"]["limit_s"] = json!(limit)).err();
        let no_time = Some("the program for the messages needs some time".to_owned());
        assert_eq!([0, -1, 1].map(error), [no_time.clone(), no_time, None]);
    }
}
