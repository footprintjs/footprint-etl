//! The lines that a script sent through our door, as an answer. Nobody asks the script: it comes when its own timer says so.
//!
//! So the answer at each look is the newest line of everybody, with its own time. When the script stops coming, the lines get old, and
//! then the reason is that, with the age as evidence. The answer depends only on the copies that are there, so a new start of our
//! program changes nothing.
use super::influx::Format;
use crate::ask::{Answer, Failure, Line, Source, Stamp};
use crate::pass::{Rhythm, copies};
use std::collections::{BTreeMap, BTreeSet};
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

pub struct Arrived {
    folder: PathBuf,
    format: Format,
    rhythm: Rhythm,
    known: Mutex<Known>,
}
#[derive(Default)]
struct Known {
    read: BTreeSet<PathBuf>,
    /// For each thing its newest lines.
    things: BTreeMap<Arc<str>, Vec<One>>,
    /// In which copies were lines that nobody can use, and how many.
    unusable: BTreeMap<PathBuf, (i64, usize)>,
}
struct One {
    line: Line,
    came: i64,
    copy: PathBuf,
}

impl Arrived {
    /// `folder`: the copies of this one script.
    pub fn new(folder: PathBuf, format: Format, rhythm: Rhythm) -> Self {
        Self { folder, format, rhythm, known: Mutex::default() }
    }
}
impl Source for Arrived {
    fn ask(&self, _: Duration) -> Result<Answer, Failure> {
        let code = |error: std::io::Error| Failure::NotStarted { code: error.raw_os_error().unwrap_or(0).into() };
        let copies = match copies(&self.folder) {
            // It never came so far.
            Err(error) if error.kind() == ErrorKind::NotFound => vec![],
            all => all.map_err(code)?,
        };
        let mut known = self.known.lock().unwrap_or_else(|e| e.into_inner());
        for (came, path) in &copies {
            if known.read.contains(path) {
                continue;
            }
            match std::fs::read(path) {
                Ok(text) => known.take(self.format.read(&text), (*came, path), self.rhythm),
                // It was so old that it has just been removed.
                Err(error) if error.kind() == ErrorKind::NotFound => (),
                Err(error) => return Err(code(error)),
            }
        }
        known.forget(copies.iter().map(|(_, path)| path.clone()).collect());
        let last = copies.iter().map(|(came, _)| *came).max().unwrap_or(0);
        let unusable = known.unusable.values().filter(|(came, _)| last - came <= self.rhythm.together()).map(|(_, count)| count).sum();
        let lines = known.things.values().flatten().map(|one| one.line.clone());
        Ok(Answer { lines: lines.chain((0..unusable).map(|_| self.format.unusable())).collect() })
    }
}
impl Known {
    fn take(&mut self, answer: Result<Answer, Failure>, (came, copy): (i64, &Path), rhythm: Rhythm) {
        // Without any text in it nobody knows how many lines it should have been.
        let lines = answer.map_or_else(|_| vec![None], |answer| answer.lines.into_iter().map(Some).collect());
        let mut unusable = 0;
        for line in lines {
            let Some(mut line) = line.filter(|line| !line.thing.is_empty()) else {
                unusable += 1;
                continue;
            };
            if line.time == Stamp::None {
                line.time = Stamp::At(came);
            }
            let all = self.things.entry(line.thing.clone()).or_default();
            // Whatever it said at an earlier round does not count any more, also when it called itself something else then.
            all.retain(|one| came - one.came <= rhythm.together());
            match all.iter_mut().find(|one| one.line.series == line.series) {
                Some(one) if time(&one.line) > time(&line) => (),
                Some(one) => *one = One { line, came, copy: copy.into() },
                None => all.push(One { line, came, copy: copy.into() }),
            }
        }
        if unusable > 0 {
            self.unusable.insert(copy.into(), (came, unusable));
        }
    }
    /// Only what is still there counts.
    fn forget(&mut self, there: BTreeSet<PathBuf>) {
        for all in self.things.values_mut() {
            all.retain(|one| there.contains(&one.copy));
        }
        self.things.retain(|_, all| !all.is_empty());
        self.unusable.retain(|copy, _| there.contains(copy));
        self.read = there;
    }
}
fn time(line: &Line) -> i64 {
    if let Stamp::At(time) = line.time { time } else { i64::MIN }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ask::Field;
    use crate::pass::{Journal, copies_of};
    use crate::scratch::Scratch;

    struct Stage {
        folder: Scratch,
        journal: Journal,
        source: Arrived,
    }
    const KEEP: i64 = 3_600_000;
    fn source(folder: &Scratch) -> Arrived {
        let format = Format { line: "load".into(), thing_from: vec!["node".into()], fields: vec![("cpu".into(), 0)], says: None };
        Arrived::new(copies_of(&folder.path("p"), "disks"), format, Rhythm(300_000))
    }
    fn stage() -> Stage {
        let folder = Scratch::new("arrived");
        Stage { journal: Journal::open(&folder.path("p"), KEEP).unwrap(), source: source(&folder), folder }
    }
    impl Stage {
        fn sends(&self, at: i64, text: &str) {
            self.journal.copy("disks", &format!("{at}-0"), text.as_bytes(), at).unwrap();
        }
        /// Each line: who, what else it says about itself, its number and its time. A new start says the same.
        fn says(&self) -> Vec<String> {
            let of = |source: &Arrived| -> Vec<String> {
                source.ask(Duration::ZERO).unwrap().lines.iter().map(|l| format!("{} {} {} {}", l.thing, l.series.as_deref().unwrap_or("-"), if let Field::Number(n) = l.values[0] { n } else { -1 }, time(l))).collect()
            };
            let now = of(&self.source);
            assert_eq!(now, of(&source(&self.folder)), "a new start says something else");
            now
        }
    }
    const T: i64 = 1_798_621_200_000;

    #[test]
    fn the_newest_line_of_everybody_counts_until_it_comes_again() {
        let stage = stage();
        assert_eq!(stage.says(), [""; 0]);
        stage.sends(T, &format!("load,node=a cpu=1 {T}\nload,node=b cpu=2 {T}\nother,node=a cpu=7 {T}"));
        assert_eq!(stage.says(), [format!("a - 1 {T}"), format!("b - 2 {T}")]);
        // The same one again changes nothing. `b` does not come any more, and its time says how old it is.
        let later = T + 300_000;
        stage.sends(later, &format!("load,node=a cpu=3 {later}"));
        assert_eq!(stage.says(), [format!("a - 3 {later}"), format!("b - 2 {T}")]);
        // A line without a time is from when it came.
        stage.sends(later + 300_000, "load,node=a cpu=4");
        assert_eq!(stage.says()[0], format!("a - 4 {}", later + 300_000));
        stage.sends(T + KEEP + 1, "other,node=a cpu=7");
        assert_eq!(stage.says(), [format!("a - 4 {}", later + 300_000)]);
    }

    /// One round can come in several parts, and a part that the database did not take is sent again in halves.
    #[test]
    fn the_parts_of_one_round_belong_together() {
        let stage = stage();
        stage.sends(T, "load,node=a,disk=x cpu=1 1798621200\nload,node=b cpu=2 1798621200");
        stage.sends(T + 1000, "load,node=a,disk=y cpu=5 1798621200");
        stage.sends(T + 2000, "load,node=b cpu=2 1798621200");
        assert_eq!(stage.says(), [format!("a disk=x 1 {T}"), format!("a disk=y 5 {T}"), format!("b - 2 {T}")]);
        // At the next round it has another label. Together with the old one it would look like two numbers for one thing.
        stage.sends(T + 300_000, "load,node=a,disk=z cpu=9 1798621500");
        assert_eq!(stage.says()[0], format!("a disk=z 9 {}", T + 300_000));
        assert_eq!(stage.says().len(), 2);
    }

    #[test]
    fn an_older_line_that_comes_later_does_not_count() {
        let stage = stage();
        stage.sends(T, &format!("load,node=a cpu=2 {}\nload,node=a cpu=1 {}", T - 1000, T - 2000));
        stage.sends(T + 1000, &format!("load,node=a cpu=0 {}", T - 3000));
        assert_eq!(stage.says(), [format!("a - 2 {}", T - 1000)]);
    }

    #[test]
    fn lines_that_nobody_can_use_are_counted_in_their_own_round() {
        let stage = stage();
        stage.sends(T, "load,node= cpu=1\nload,node=a cpu=1\n\u{1}\0");
        stage.journal.copy("disks", &format!("{}-0", T + 1000), b"\xff\xfe", T + 1000).unwrap();
        let empty = |all: Vec<String>| all.iter().filter(|line| line.starts_with(' ')).count();
        assert_eq!(empty(stage.says()), 3);
        stage.sends(T + 300_000, "load,node=a cpu=1");
        assert_eq!(empty(stage.says()), 0);
    }
}
