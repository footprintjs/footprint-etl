//! When the door was open and when it was closed. Only the time in which it really was closed excuses a script, and only whoever wrote
//! that down can know it. So the door gives a sign of life every few seconds, and the next one to open reads the last of them.
use super::journal::private;
use crate::door::system;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{ErrorKind, Write};
use std::path::Path;

/// What the door writes about itself. All times are thousandths of a second since 1970.
#[derive(Clone, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub(super) struct Opening {
    /// Its last sign of life.
    alive: i64,
    /// From when until when it was closed, or the computer slept.
    closed: Vec<(i64, i64)>,
    /// Since when each script of the settings can come.
    expected: BTreeMap<String, i64>,
}
const FILE: &str = "open.json";
/// So often it gives a sign of life.
const SIGN: i64 = 5_000;
/// Without a sign for so long, it was not there. It tries far more often than that.
const ASLEEP: i64 = 15_000;
/// So many times are kept. When there are more, the shortest goes: it excuses the least.
const MOST: usize = 200;

impl Opening {
    pub fn read(folder: &Path) -> Option<Self> {
        serde_json::from_slice(&fs::read(folder.join(FILE)).ok()?).ok()
    }
    /// The door opens at this time. `before`: what the one before it has written.
    pub fn begins<'a>(before: Option<Self>, at: i64, scripts: impl Iterator<Item = &'a String>) -> Self {
        let mut new = before.unwrap_or_else(|| Self { alive: at, ..Self::default() });
        new.was_away(new.alive, at);
        new.alive = at;
        new.nothing_after(at);
        let known = std::mem::take(&mut new.expected);
        new.expected = scripts.map(|name| (name.clone(), known.get(name).copied().unwrap_or(at))).collect();
        new
    }
    /// It is open now. `false`: that is known already. `is_last`: it ends, so this one counts in any case.
    pub fn sign(&mut self, now: i64, is_last: bool) -> bool {
        let quiet = now - self.alive;
        if (0..SIGN).contains(&quiet) && !is_last {
            return false;
        }
        if quiet > ASLEEP {
            self.was_away(self.alive, now);
        }
        self.alive = now;
        if quiet < 0 {
            self.nothing_after(now);
        }
        true
    }
    /// What is written down for later than now comes from a clock that was ahead. It would excuse everybody until then.
    fn nothing_after(&mut self, now: i64) {
        self.closed.iter_mut().for_each(|(_, until)| *until = now.min(*until));
        self.closed.retain(|(from, until)| until > from);
        self.expected.values_mut().for_each(|since| *since = now.min(*since));
    }
    #[cfg(test)]
    pub fn last(&self) -> i64 {
        self.alive
    }
    fn was_away(&mut self, from: i64, until: i64) {
        // Whoever sets the clock back closes nothing.
        if until > from {
            self.closed.push((from, until));
        }
        if self.closed.len() > MOST
            && let Some(shortest) = (0..self.closed.len()).min_by_key(|n| self.closed[*n].1 - self.closed[*n].0)
        {
            self.closed.remove(shortest);
        }
    }
    /// Whoever reads it finds all of it.
    pub fn write(&self, folder: &Path) -> std::io::Result<()> {
        let half = folder.join("open.half");
        private().create(true).truncate(true).write(true).open(&half)?.write_all(&serde_json::to_vec(self)?)?;
        fs::rename(half, folder.join(FILE))
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Is {
    Open,
    Closed,
    /// Its folder belongs to somebody else, so nobody can see it: the error number of the system.
    Hidden(i64),
}
/// The door of this folder, for whoever only reads.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Opened {
    pub is: Is,
    about: Opening,
}
impl Opened {
    pub fn of(folder: &Path) -> Self {
        let is = match File::open(folder.join("lock")) {
            Ok(lock) if system::share(&lock) => Is::Closed,
            Ok(_) => Is::Open,
            Err(error) if error.kind() == ErrorKind::NotFound => Is::Closed,
            Err(error) => Is::Hidden(error.raw_os_error().unwrap_or(0).into()),
        };
        Self { is, about: Opening::read(folder).unwrap_or_default() }
    }
    /// For how much of this time nobody could come, because of us.
    pub fn was_closed(&self, from: i64, until: i64) -> i64 {
        // Right after the computer slept its lock says "open", and it has not said yet that it was away.
        let now = (self.is == Is::Closed || (self.is == Is::Open && self.is_silent(until))).then_some((self.about.alive, until));
        self.about.closed.iter().copied().chain(now).map(|(begin, end)| (end.min(until) - begin.max(from)).max(0)).sum::<i64>().min((until - from).max(0))
    }
    /// It has given no sign for too long.
    pub fn is_silent(&self, now: i64) -> bool {
        now - self.about.alive > ASLEEP
    }
    /// Since when this script can come. Nothing: the door has never opened with it.
    pub fn expected(&self, script: &str) -> Option<i64> {
        self.about.expected.get(script).copied()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scratch::Scratch;

    fn opens(before: Option<Opening>, at: i64, scripts: &[&str]) -> Opening {
        let names: Vec<String> = scripts.iter().map(|name| (*name).into()).collect();
        Opening::begins(before, at, names.iter())
    }

    #[test]
    fn each_time_in_which_it_was_closed_is_known() {
        let mut door = opens(None, 1_000_000, &["disks"]);
        assert!(door.closed.is_empty(), "before its first time it was not closed: nobody expected it");
        assert!(!door.sign(1_004_999, false) && door.sign(1_005_000, false) && door.sign(1_014_000, false) && door.sign(1_015_000, true));
        // It ends, and a new one opens a minute later, with another script.
        let mut door = opens(Some(door), 1_075_000, &["disks", "clients"]);
        assert_eq!((door.closed.clone(), door.expected["disks"], door.expected["clients"]), (vec![(1_015_000, 1_075_000)], 1_000_000, 1_075_000));
        // 15 seconds without a sign can still be a busy computer. More than that is a sleep.
        let mut busy = opens(None, 0, &[]);
        assert!(busy.sign(15_000, false) && busy.closed.is_empty() && busy.sign(30_001, false));
        assert_eq!(busy.closed, [(15_000, 30_001)]);
        // The computer slept for an hour. And then somebody set the clock back.
        assert!(door.sign(4_675_000, false) && door.sign(2_000_000, false) && door.sign(2_005_000, false));
        assert_eq!(door.closed[1..], [(1_075_000, 2_000_000)], "what lies ahead of the clock excuses nobody");
        // So it was only the clock, for a minute, and before that nothing was closed. A script that is new then is not expected later.
        let mut ahead = opens(None, 1_000_000, &[]);
        assert!(ahead.sign(900_000_000, false));
        ahead = opens(Some(ahead), 900_001_000, &["clients"]);
        assert!(ahead.sign(1_060_000, false) && ahead.closed == [(1_000_000, 1_060_000)] && ahead.expected["clients"] == 1_060_000);
        let back = Opening { alive: 9_000_000, closed: vec![(5, 10), (1_050_000, 9_000_000)], ..ahead };
        assert_eq!(opens(Some(back), 1_070_000, &[]).closed, [(5, 10), (1_050_000, 1_070_000)]);
        assert_eq!(opens(Some(door), 900_000, &["disks"]).expected["disks"], 900_000);
    }

    #[test]
    fn only_what_lies_in_this_time_counts() {
        let about = Opening { alive: 900, closed: vec![(100, 200), (500, 510)], expected: BTreeMap::new() };
        let of = |is| Opened { is, about: about.clone() };
        assert_eq!([(0, 1000), (150, 505), (200, 500), (600, 1000), (1000, 0)].map(|(from, until)| of(Is::Open).was_closed(from, until)), [110, 55, 0, 0, 0]);
        assert_eq!([(0, 1000), (600, 1000), (950, 1000), (600, 800)].map(|(from, until)| of(Is::Closed).was_closed(from, until)), [210, 100, 50, 0]);
        // Its last sign is from 900.
        assert_eq!([15_900, 15_901].map(|until| of(Is::Open).was_closed(0, until)), [110, 15_111], "its lock says open, but it has just slept");
        assert_eq!(of(Is::Hidden(13)).was_closed(600, 1000), 0);
    }

    #[test]
    fn of_too_many_the_shortest_goes() {
        let mut door = opens(None, 0, &[]);
        for n in 0..=MOST as i64 {
            door.was_away(n * 1000, n * 1000 + 100 + (n - 7).abs());
        }
        assert!(door.closed.len() == MOST && !door.closed.iter().any(|(from, _)| *from == 7000));
    }

    #[test]
    fn whoever_only_reads_sees_if_it_is_open() {
        use std::os::unix::fs::PermissionsExt;
        let folder = Scratch::new("opening");
        let is = || Opened::of(&folder.path("")).is;
        assert_eq!(is(), Is::Closed, "there has never been one");
        let lock = File::create(folder.path("lock")).unwrap();
        assert_eq!(is(), Is::Closed);
        assert!(system::lock(&lock));
        assert_eq!(is(), Is::Open);
        fs::set_permissions(folder.path("lock"), fs::Permissions::from_mode(0o000)).unwrap();
        assert_eq!(is(), Is::Hidden(13));
        opens(None, 5, &["disks"]).write(&folder.path("")).unwrap();
        assert_eq!((Opened::of(&folder.path("")).expected("disks"), Opened::of(&folder.path("")).expected("x")), (Some(5), None));
    }
}
