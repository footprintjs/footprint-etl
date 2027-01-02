//! The settings of the door between somebody's own scripts and their database.
use super::OneProgram;
use crate::Kit;
use footprint_etl::adapters::Program;
use footprint_etl::database::Database;
use footprint_etl::pass::{AtTheDoor, Onward, Rhythm, is_script, is_this_computer};
use footprint_etl::time::RealTime;
use serde::Deserialize;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OnePass {
    /// Where the scripts find us: `127.0.0.1:8087`.
    listen: String,
    /// Where the database is, as it stood in the settings of the scripts until now. Without a login: each script says its own.
    database: String,
    /// Which kind of database it is, by the word of its adapter. Nothing: the first one that the app knows.
    kind: Option<String>,
    /// Whom to believe that it is the right database, when this computer does not know it.
    certificate: Option<PathBuf>,
    /// Our own notes and copies.
    #[serde(default = "pass")]
    folder: PathBuf,
    scripts: Vec<OneScript>,
    /// So long a copy of the lines stays.
    #[serde(default = "one_hour")]
    keep_s: i64,
    /// So long the database may take for one answer.
    #[serde(default = "five_minutes")]
    limit_s: u64,
    #[serde(default = "sixty_four")]
    most_mb: usize,
    /// Only when it is not where it is on most computers, or needs settings of its own.
    curl: Option<OneProgram>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct OneScript {
    name: String,
    /// How often its own timer starts it.
    every_s: i64,
    /// So long after its last lines it is late. Nothing: two rounds and a little more.
    late_after_s: Option<i64>,
}
/// In seconds. Whoever means more has written something else.
const A_YEAR: i64 = 366 * 86_400;
fn pass() -> PathBuf {
    "pass".into()
}
fn one_hour() -> i64 {
    3600
}
fn five_minutes() -> u64 {
    300
}
fn sixty_four() -> usize {
    64
}

/// The same for the settings and for a kit.
pub(crate) fn rhythm(name: &str, every_s: i64, late_after_s: Option<i64>) -> Result<Rhythm, String> {
    if !is_script(name) {
        return Err("the name of a script can have letters, digits, points and lines, and it stands in an address".into());
    }
    if !(1..=A_YEAR).contains(&every_s) {
        return Err(format!("the script {name:?} needs the seconds between two of its starts, and at most a year"));
    }
    let rhythm = Rhythm::every(every_s * 1000);
    let Some(late) = late_after_s else { return Ok(rhythm) };
    let soonest = || (every_s * 1000 + rhythm.together()) / 1000;
    Some(late).filter(|late| (1..=3 * A_YEAR).contains(late)).and_then(|late| rhythm.late_after(late * 1000)).ok_or_else(|| {
        format!("the script {name:?} can only be late after more than {} seconds, and at most three years. Until then its next round may still be on its way", soonest())
    })
}

pub struct Passing {
    pub listen: String,
    pub database: String,
    pub kind: Arc<dyn Database>,
    certificate: Option<PathBuf>,
    pub folder: PathBuf,
    pub scripts: Vec<(String, Rhythm)>,
    pub keep: i64,
    limit: Duration,
    pub most_bytes: usize,
    curl: Program,
}
impl OnePass {
    pub fn ready(self, kit: &Kit, folder: &Path) -> Result<Passing, String> {
        let say = |why: &str| format!("in \"pass\": {why}");
        let mut scripts: Vec<(String, Rhythm)> = vec![];
        for OneScript { name, every_s, late_after_s } in self.scripts {
            let rhythm = rhythm(&name, every_s, late_after_s).map_err(|why| say(&why))?;
            if scripts.iter().any(|(other, _)| *other == name) {
                return Err(say(&format!("the script {name:?} is there twice")));
            }
            scripts.push((name, rhythm));
        }
        let curl = match self.curl {
            Some(program) => program.ready(folder)?,
            None => Program { command: vec!["/usr/bin/curl".into()], folder: "/".into(), settings: Default::default() },
        };
        let passing = Passing {
            listen: self.listen,
            database: self.database,
            kind: kit.database(self.kind.as_deref()).map_err(|why| say(&why))?.clone(),
            certificate: self.certificate.map(|path| folder.join(path)),
            folder: folder.join(self.folder),
            scripts,
            keep: self.keep_s.checked_mul(1000).filter(|keep| *keep > 0).ok_or_else(|| say("the copies have to stay some time"))?,
            limit: Duration::from_secs(self.limit_s),
            most_bytes: self.most_mb.checked_mul(1024 * 1024).filter(|most| *most > 0).ok_or_else(|| say("a request needs some room"))?,
            curl,
        };
        passing.onward().map_err(|why| say(&why))?;
        passing.kind.check(&passing.database).map_err(|why| say(&why))?;
        if passing.is_its_own_database() {
            return Err(say("the database has our own address. It needs the one that stood in the scripts until now"));
        }
        Ok(passing)
    }
}
impl Passing {
    pub fn onward(&self) -> Result<Onward, String> {
        Onward::new(&self.database, self.curl.clone(), self.limit, self.certificate.clone())
    }
    pub fn at_the_door(&self, script: &str, rhythm: Rhythm) -> AtTheDoor {
        AtTheDoor { folder: self.folder.clone(), script: script.into(), rhythm, time: Arc::new(RealTime::default()) }
    }
    pub fn rhythm(&self, script: &str) -> Option<Rhythm> {
        self.scripts.iter().find(|(name, _)| name == script).map(|(_, rhythm)| *rhythm)
    }
    /// What stands in the settings of this script from now on.
    pub fn address(&self, script: &str) -> String {
        format!("http://{}/from/{script}", self.listen)
    }
    /// Then each request would come back to us again and again.
    fn is_its_own_database(&self) -> bool {
        let host = self.database.split('/').nth(2).unwrap_or_default();
        let port = |address: &str| address.rsplit_once(':').map(|(_, port)| port.to_owned());
        is_this_computer(host.as_bytes()) && port(host).is_some_and(|port_of_it| port(&self.listen) == Some(port_of_it))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};

    fn with(change: impl FnOnce(&mut Value)) -> Result<Passing, String> {
        let mut pass = json!({"listen": "127.0.0.1:1", "database": "https://db.example:8086/influx", "scripts": [{"name": "disks", "every_s": 300}]});
        change(&mut pass);
        serde_json::from_value::<OnePass>(pass).map_err(|e| e.to_string())?.ready(&Kit::default(), Path::new("/f"))
    }

    #[test]
    fn the_address_for_a_script_and_the_one_of_the_database() {
        let Ok(pass) = with(|_| ()) else { panic!("refused") };
        assert_eq!((pass.address("disks"), pass.database.clone()), ("http://127.0.0.1:1/from/disks".into(), "https://db.example:8086/influx".into()));
        assert_eq!((pass.folder.as_path(), pass.rhythm("disks"), pass.rhythm("x")), (Path::new("/f/pass"), Some(Rhythm::every(300_000)), None));
        let Ok(pass) = with(|pass| (pass["kind"], pass["scripts"][0]["late_after_s"]) = (json!("influxdb"), json!(500))) else { panic!("refused") };
        assert_eq!(pass.rhythm("disks").map(Rhythm::oldest), Some(500_000));
    }

    #[test]
    fn whatever_cannot_work_is_refused_and_no_message_shows_the_login() {
        let why = |name: &str, value: Value| with(|pass| pass[name] = value).err().unwrap_or_default();
        for (name, value) in [
            ("database", json!("me:secret@db")), ("database", json!("https://me:secret@db.example:8086/influx")), ("database", json!("http://localhost:1/x")), ("database", json!("http://db:8086/api/v2/write")), ("database", json!("http://db:8086/write/")), ("limit_s", json!(0)), ("keep_s", json!(0)), ("most_mb", json!(0)),
            ("scripts", json!([{"name": "a/b", "every_s": 1}])), ("scripts", json!([{"name": "a", "every_s": 0}])), ("scripts", json!([{"name": "a", "every_s": 9_223_372_036_854_775_807_i64}])),
            ("scripts", json!([{"name": "a", "every_s": 1}, {"name": "a", "every_s": 1}])), ("curl", json!({"command": []})),
            ("kind", json!("paper")), ("scripts", json!([{"name": "a", "every_s": 300, "late_after_s": 360}])), ("scripts", json!([{"name": "a", "every_s": 300, "late_after_s": i64::MAX}])), ("scripts", json!([{"name": "a", "every_s": 300, "late_after_s": 3 * A_YEAR + 1}])), ("scripts", json!([{"name": "a", "every_s": 300, "late_after_s": i64::MIN / 1000 - 1}])),
        ] {
            let why = why(name, value);
            assert!(!why.is_empty() && !why.contains("secret"), "{name}: {why:?}");
        }
    }
}
