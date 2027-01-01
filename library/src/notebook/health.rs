//! Does it still look, and what is wrong right now? The notebook alone answers that, so there is an answer also while
//! the book is away.
use super::file::Seen;
use super::{NotebookFile, Notes};
use crate::explained::explained;
use crate::reasons::Kind;
use crate::tell::{About, Area, BELOW, Open, about};
use crate::time::{Clocks, Line, Wall};
use serde::Serialize;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::Path;

explained! {
    Health {
        looks: bool = "true: our program runs, and it gave a sign of life within its last three looks, or its next look is still to come";
        runs: bool = "true: our program is there at this moment. When it runs and does not look, it hangs";
        stopped_by_somebody: bool = "true: somebody ended it, so it is silent on purpose";
        last_sign_s_ago: Option<i64> = "how many seconds ago it gave its last sign of life. null: never so far, or the clock was set back and nobody can know";
        saved_until: Option<String> = "everything before this moment is saved. At the latest it is the end of the second that goes on right now. Only when the computer was started again with a clock that shows less than before, it keeps its old name, and that can seem to lie ahead";
        messages_waiting: usize = "how many messages did not go out so far";
        troubles: usize = "how many troubles there are now";
        the_first_of_them: Vec<InTrouble> = "the first 20 of them";
    }
}
explained! {
    InTrouble {
        about: Area = "what kind of trouble it is";
        #[serde(flatten)]
        who: About = "whom it is about, since when, and what was noticed";
    }
}
/// So many troubles are listed.
const LISTED: usize = 20;

/// What our last look found, for somebody who also knows what has come since then. Here a system that was missing before its whole
/// source was missing stays a trouble of its own.
#[derive(Clone, Debug, Default, Serialize)]
pub struct LastLook {
    /// In which second of the clock on the wall it began. Nothing: nobody has looked so far.
    pub at: Option<i64>,
    /// The troubles of each source: of the source itself, or of something in it. All of them, but not those that nobody has to do
    /// anything about. With each the second in which the look began that noticed it first. Only what has happened before can be its cause.
    pub troubles: BTreeMap<String, Vec<(Kind, i64)>>,
    pub the_first_of_them: Vec<InTrouble>,
}
impl LastLook {
    pub fn of(notebook: &Path) -> std::io::Result<Self> {
        let notes: Notes = NotebookFile::read(notebook)?.text.and_then(|text| serde_json::from_slice(&text).ok()).unwrap_or_default();
        Ok(notes.last_look())
    }
}
impl Health {
    /// Ask the notebook at this place. `clocks`: what the clocks of this computer show. They are read after the notebook. Otherwise a note
    /// that somebody wrote in between would come from later than now, as after another start of the computer.
    pub fn of(notebook: &Path, clocks: impl FnOnce() -> Clocks) -> std::io::Result<Self> {
        let Seen { text, is_held } = NotebookFile::read(notebook)?;
        // Without notes nobody ever looked.
        let notes: Notes = text.and_then(|text| serde_json::from_slice(&text).ok()).unwrap_or_default();
        Ok(notes.health(&clocks(), is_held))
    }
}
impl Notes {
    /// The notes cannot know whether the program that wrote them still `runs`.
    /// Without those that only hang under another one, and those that nobody has to do anything about.
    fn troubles(&self) -> impl Iterator<Item = &Open> {
        self.open.iter().filter(|open| !open.hidden && !open.trouble.kind.is_calm())
    }
    fn last_look(&self) -> LastLook {
        let all: Vec<&Open> = self.troubles().chain(self.missing_before()).collect();
        let mut troubles = BTreeMap::<_, Vec<_>>::new();
        for open in &all {
            troubles.entry(about(open).source).or_default().push((open.trouble.kind, open.wall));
        }
        LastLook { at: self.looked, troubles, the_first_of_them: listed(all.into_iter()) }
    }
    /// Those that hang under a source that is missing now, and were missing before it was. So it is not the source that they lack.
    fn missing_before(&self) -> impl Iterator<Item = &Open> {
        let since: HashMap<(Area, &str), i64> = self.troubles().filter(|open| !open.who.contains(BELOW)).map(|open| ((open.area, &*open.who), open.since)).collect();
        let was_before = move |open: &&Open| open.hidden && open.who.split_once(BELOW).is_some_and(|(source, _)| since.get(&(open.area, source)).is_some_and(|since| open.since < *since));
        let all: Vec<&Open> = self.open.iter().filter(was_before).collect();
        let names: HashSet<(Area, &str)> = all.iter().map(|open| (open.area, &*open.who)).collect();
        // A system and a number of it are one.
        all.into_iter().filter(move |open| !std::iter::successors(open.who.rsplit_once(BELOW), |(up, _)| up.rsplit_once(BELOW)).any(|(up, _)| names.contains(&(open.area, up))))
    }
    fn health(&self, now: &Clocks, runs: bool) -> Health {
        let Self { line, pace, goodbye, .. } = self;
        // Within the same start of the computer nobody can set this clock.
        let is_same_start = line.as_ref().is_some_and(|line| line.is_same_start(now));
        let ago = line.as_ref().map(|Line { clocks, .. }| if is_same_start { now.steady - clocks.steady } else { now.wall - clocks.wall }.div_euclid(1000));
        // With a new and shorter pace, the first look may still be further away than three of them.
        let is_early = line.as_ref().zip(self.end).is_some_and(|(line, end)| line.moment() + now.steady - line.clocks.steady < end * 1000);
        Health {
            looks: runs && !goodbye && is_same_start && (ago.is_some_and(|ago| ago <= pace * 3) || is_early),
            runs,
            stopped_by_somebody: *goodbye,
            last_sign_s_ago: ago.filter(|ago| *ago >= 0),
            // The last look speaks until the next one is due, and that can be hours.
            saved_until: line.as_ref().zip(self.saved).map(|(line, at)| Wall(at.min(line.has_come(now).0) - line.shift_now(now)).to_string()),
            messages_waiting: self.out.len(),
            troubles: self.troubles().count(),
            the_first_of_them: listed(self.troubles()),
        }
    }
}

fn listed<'a>(all: impl Iterator<Item = &'a Open>) -> Vec<InTrouble> {
    all.take(LISTED).map(|open| InTrouble { about: open.area, who: about(open) }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const HOUR: i64 = 3600;
    /// So many seconds later on both clocks.
    fn clocks(wall: i64, steady: i64, boot: &str) -> Clocks {
        Clocks { wall: wall * 1000, steady: steady * 1000, awake: 0, boot: boot.into() }
    }
    fn notes() -> Notes {
        // Somebody set the clock back by an hour, so the wall is that far behind our line.
        let line = Line { era: 0, shift: HOUR, clocks: clocks(50_000, 100, "a") };
        Notes { line: Some(line), pace: 10, saved: Some(50_000 + HOUR), looks: 7, ..Notes::default() }
    }

    #[test]
    fn it_looks_as_long_as_there_was_a_sign_of_life_within_three_looks() {
        let notes = notes();
        let at = |now: &Clocks| (notes.health(now, true).looks, notes.health(now, true).last_sign_s_ago);
        // Whoever sets the clock now changes nothing.
        assert_eq!([at(&clocks(50_030, 130, "a")), at(&clocks(10, 131, "a"))], [(true, Some(30)), (false, Some(31))]);
        // After a new start of the computer nothing of ours can be running. How long ago it was only the wall can tell.
        assert_eq!([at(&clocks(50_020, 5, "b")), at(&clocks(49_000, 5, "b"))], [(false, Some(20)), (false, None)]);
        let saved_until = |now: &Clocks| notes.health(now, true).saved_until.unwrap();
        assert_eq!(saved_until(&clocks(50_000, 100, "a")), Wall(50_000).to_string());
        // Ten seconds later somebody has set the clock back once more, by two hours. After a new start nobody can know that.
        assert_eq!([(42_810, 110, "a"), (42_810, 5, "b")].map(|(wall, steady, boot)| saved_until(&clocks(wall, steady, boot))), [42_800, 50_000].map(|at| Wall(at).to_string()));
        // Its last look speaks for hours, and 20 seconds of them have come.
        let told = Notes { saved: Some(50_000 + 7 * HOUR), ..notes.clone() };
        assert_eq!(told.health(&clocks(50_019, 119, "a"), true).saved_until, Some(Wall(50_020).to_string()));
        // Somebody gave it a shorter pace. The last look with the old one has told the time until later, so it still waits.
        let waits = Notes { end: Some(50_000 + HOUR + 500), ..notes.clone() };
        assert_eq!([600, 599, 499].map(|later| waits.health(&clocks(50_000 + later, 100 + later, "a"), true).looks), [false, false, true]);
        assert!(!waits.health(&clocks(50_020, 5, "b"), true).looks);
        // Finding: after a sudden end it still "looked" for the time of three looks. With one every eight hours that is a whole day.
        let gone = waits.health(&clocks(50_001, 101, "a"), false);
        assert_eq!((gone.looks, gone.runs, gone.stopped_by_somebody, gone.last_sign_s_ago), (false, false, false, Some(1)));
        let ended = Notes { goodbye: true, end: waits.end, ..notes };
        let ended = ended.health(&clocks(50_001, 101, "a"), true);
        assert_eq!((ended.looks, ended.stopped_by_somebody), (false, true));
        let never = Notes::default().health(&clocks(0, 0, "a"), true);
        assert_eq!((never.looks, never.last_sign_s_ago, never.saved_until), (false, None, None));
    }

    /// Finding: as soon as the whole source was missing, whoever was missing before it was forgotten, and its cause with it.
    #[test]
    fn whoever_was_missing_before_its_source_stays_a_trouble_of_its_own() {
        let open = |who: &[&str], since: i64, hidden: bool| Open {
            area: Area::Numbers, who: who.join(&BELOW.to_string()), trouble: Kind::Old.into(), since, wall: 50_000 + since, from: 0, told: false, hidden,
        };
        let all = vec![open(&["s", "before"], 10, true), open(&["s", "before", "v"], 5, true), open(&["s", "with", "w"], 19, true), open(&["s", "with"], 20, true), open(&["s", "later"], 21, true), open(&["s"], 20, false), open(&["t", "x"], 1, false), open(&["t", "x", "v"], 0, true)];
        let notes = Notes { open: all, looked: Some(50_030), ..notes() };
        let look = notes.last_look();
        assert_eq!(look.troubles, BTreeMap::from([("s".into(), vec![(Kind::Old, 50_020), (Kind::Old, 50_010), (Kind::Old, 50_019)]), ("t".into(), vec![(Kind::Old, 50_001)])]));
        assert_eq!(look.the_first_of_them.iter().map(|one| json!(one)["who"].as_str().unwrap().to_owned()).collect::<Vec<_>>(), ["s", "t / x", "s / before", "s / with / w"]);
        assert_eq!((look.at, notes.health(&clocks(50_000, 100, "a"), true).troubles), (Some(50_030), 2), "for `health` the source is enough");
    }

    #[test]
    fn it_names_the_troubles_of_now_and_not_what_they_hide() {
        let open = |area: Area, who: &[&str], hidden: bool| Open {
            area, who: who.join(&BELOW.to_string()), trouble: Kind::NotThere.into(), since: 0, wall: 50_000, from: 0, told: false, hidden,
        };
        let all = vec![open(Area::Numbers, &["s"], false), open(Area::Numbers, &["s", "a/b", "v"], true), open(Area::Numbers, &["t", "a/b", "v"], false), open(Area::Database, &[], false)];
        // What has not come so far is no trouble, and nobody has to hear of it.
        let calm = Open { trouble: Kind::NothingYet.into(), ..open(Area::Numbers, &["u"], false) };
        let notes = Notes { open: all.into_iter().chain([calm]).collect(), ..notes() };
        let by_source = notes.last_look().troubles;
        assert_eq!(["s", "t", "u"].map(|name| by_source.get(name)), [Some(&vec![(Kind::NotThere, 50_000)]), Some(&vec![(Kind::NotThere, 50_000)]), None]);
        let health = notes.health(&clocks(50_000, 100, "a"), true);
        let since = Wall(50_000).to_string();
        assert_eq!(health.troubles, 3);
        assert_eq!(json!(health.the_first_of_them), json!([
            {"about": "numbers", "who": "s", "source": "s", "since": since, "kind": "not_there"},
            {"about": "numbers", "who": "t / \"a/b\" / v", "source": "t", "system": "a/b", "number": "v", "since": since, "kind": "not_there"},
            {"about": "database", "since": since, "kind": "not_there"},
        ]));
    }
}
