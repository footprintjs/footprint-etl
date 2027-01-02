//! What makes one app different from another. An app for one place is a small program that calls [`start`](crate::start) with its own.
use footprint_etl::adapters::Influx;
use footprint_etl::database::Database;
use footprint_etl::pass::is_script;
use serde_json::{Map, Value};
use std::sync::Arc;

pub struct Kit {
    /// Its command, and the name on its page. It can have letters, digits, points and lines.
    pub name: &'static str,
    /// The databases that it knows. The settings choose one by its word, and without that it is the first. What a program of somebody
    /// prints is read in the language of the first one, too.
    pub databases: Vec<Arc<dyn Database>>,
    /// The scripts that it knows, so `setup` needs only their names, or nothing for all of them.
    pub scripts: Vec<Known>,
    /// What `setup` writes into new settings in the place of the usual: `{"pace_s": 30}`, or only the port in `{"pass": {"listen": …}}`.
    /// The address of the database and the scripts are always the ones that somebody typed.
    pub settings: Map<String, Value>,
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Known {
    pub name: &'static str,
    /// The seconds between two of its starts.
    pub every_s: i64,
    /// Nothing: two rounds and a little more.
    pub late_after_s: Option<i64>,
    /// Where its address stands, for whoever changes it. It can be empty.
    pub hint: &'static str,
}
impl Default for Kit {
    fn default() -> Self {
        Self { name: "footprint-etl", databases: vec![Arc::new(Influx)], scripts: vec![], settings: Map::new() }
    }
}
impl Kit {
    /// A slip in a kit is a slip in a program, so it shows at every start.
    pub(crate) fn check(&self) -> Result<(), String> {
        if !is_script(self.name) {
            return Err("the name of this app can have only letters, digits, points and lines".into());
        }
        if self.databases.is_empty() {
            return Err("this app knows no database".into());
        }
        for (n, known) in self.scripts.iter().enumerate() {
            crate::settings::pass::rhythm(known.name, known.every_s, known.late_after_s).map_err(|why| format!("in the kit of this app: {why}"))?;
            if self.scripts[..n].iter().any(|other| other.name == known.name) {
                return Err(format!("in the kit of this app: the script {:?} is there twice", known.name));
            }
        }
        Ok(())
    }
    pub(crate) fn known(&self, name: &str) -> Option<&Known> {
        self.scripts.iter().find(|known| known.name == name)
    }
    /// `word`: from the settings.
    pub(crate) fn database(&self, word: Option<&str>) -> Result<&Arc<dyn Database>, String> {
        let words = || self.databases.iter().map(|known| known.word()).collect::<Vec<_>>().join(", ");
        self.databases.iter().find(|known| word.is_none_or(|word| known.word() == word)).ok_or_else(|| format!("this kind of database is not known. Known: {}", words()))
    }
    pub(crate) fn titles(&self) -> String {
        self.databases.iter().map(|known| known.title()).collect::<Vec<_>>().join(", ")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_slip_in_a_kit_shows_at_once() {
        let disks = Known { name: "disks", every_s: 300, late_after_s: None, hint: "" };
        let with = |scripts: &[Known]| Kit { scripts: scripts.to_vec(), ..Kit::default() }.check();
        assert_eq!(with(&[disks, Known { name: "tapes", late_after_s: Some(361), ..disks }]), Ok(()));
        for slip in [Known { name: "a/b", ..disks }, Known { every_s: 0, ..disks }, Known { late_after_s: Some(360), ..disks }] {
            assert!(with(&[slip]).is_err(), "{slip:?}");
        }
        assert!(with(&[disks, disks]).is_err_and(|why| why.contains("twice")));
        assert!(Kit { name: "a b", ..Kit::default() }.check().is_err() && Kit { databases: vec![], ..Kit::default() }.check().is_err());
    }
}
