//! InfluxDB 1, 2 and 3, behind the port for databases. Everything that only InfluxDB does stands in this folder.
mod line;
mod unit;

use crate::ask::Failure;
use crate::database::{Database, Row};
use unit::Unit;

#[derive(Clone, Copy, Debug, Default)]
pub struct Influx;

/// The ways to save of InfluxDB 1, 2 and 3.
const WAYS: [&str; 3] = ["/write", "/api/v2/write", "/api/v3/write_lp"];
/// Nobody said how the times are meant, so their length has to say it.
const UNKNOWN: &str = "unknown";

impl Database for Influx {
    fn word(&self) -> &'static str {
        "influxdb"
    }
    fn title(&self) -> &'static str {
        "InfluxDB"
    }
    fn saves(&self, method: &str, target: &str) -> Option<&'static str> {
        let path = target.split('?').next().unwrap_or_default();
        (method == "POST" && WAYS.iter().any(|way| path.ends_with(way))).then(|| Unit::of(target).map_or(UNKNOWN, Unit::word))
    }
    fn count(&self, body: &[u8]) -> usize {
        body.split(|b| *b == b'\n').filter(|line| !matches!(line.trim_ascii_start().first(), None | Some(b'#'))).count()
    }
    fn read<'a>(&self, text: &'a [u8], times: Option<&str>, each: &mut dyn FnMut(Option<Row<'a>>)) -> Result<(), Failure> {
        line::read(text, times.and_then(Unit::from_word), each)
    }
    fn check(&self, address: &str) -> Result<(), String> {
        if ["/write", "/query"].iter().any(|end| address.trim_end_matches('/').ends_with(end)) {
            return Err("the address of the database ends before \"/write\" or \"/api/v2/write\". The script adds that itself".into());
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;
