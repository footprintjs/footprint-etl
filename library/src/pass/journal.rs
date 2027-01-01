//! What came through: one line for each time a script wanted to save something, and a copy of its lines for our own facts.
//!
//! All of this comes second. When the disk is full or the folder is gone, the database still gets everything, and only our own
//! notes have a hole. As soon as the folder can be used again, they go on.
use super::took::Took;
use crate::door::system;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs::{self, File, OpenOptions};
use std::io::{ErrorKind, Read, Seek, SeekFrom, Write};
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};

/// What is known before it is sent on.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct Begun {
    /// Each has its own. It begins with the time at which it came, in thousandths of a second since 1970.
    pub id: String,
    /// The script, by the name in its address. Nothing: a name that is not in the settings.
    pub from: Option<String>,
    pub at: i64,
    /// Nothing: it was packed, so we cannot count them.
    pub lines: Option<usize>,
    pub bytes: usize,
}
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct Done {
    #[serde(flatten)]
    pub begun: Begun,
    pub took: Took,
    /// The number of the database's answer, or the one of curl when there was none.
    pub code: Option<i64>,
    /// How long the database needed, in thousandths of a second.
    pub ms: i64,
    /// Is there a copy of the lines for our own facts?
    pub copy: bool,
}
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Entry {
    /// The program started. Whatever had begun before this and is not done will never be.
    Start(i64),
    Begun(Begun),
    Done(Done),
}

/// The one who writes it.
pub struct Journal {
    folder: PathBuf,
    /// So long a copy stays, in thousandths of a second.
    keep: i64,
    /// Only one of us at a time writes into the notes.
    ours: Mutex<Ours>,
}
#[derive(Default)]
struct Ours {
    /// As long as we have it, the folder is ours.
    lock: Option<File>,
    /// When we began, as long as it is not noted.
    start: Option<i64>,
}
impl Drop for Journal {
    fn drop(&mut self) {
        if let Some(lock) = &self.ours().lock {
            system::unlock(lock);
        }
    }
}
const NOTES: &str = "passes.jsonl";
const OLDER: &str = "passes.old.jsonl";
/// When the notes are as long as this, a new file begins. One older one stays.
const MOST_NOTES: u64 = 4 * 1024 * 1024;
/// So many copies of one script stay, whatever their age is.
const MOST_COPIES: usize = 500;
/// And so many bytes of them.
const MOST_BYTES: u64 = 256 * 1024 * 1024;

impl Journal {
    /// Only one program at a time may write into this folder. That it cannot be used right now is no reason to stop.
    pub fn open(folder: &Path, keep: i64) -> Result<Self, String> {
        let all = Self { folder: folder.into(), keep, ours: Mutex::default() };
        // Somebody who only wants to know whether we are there has it for a moment.
        let end = Instant::now() + Duration::from_secs(1);
        loop {
            let held = all.hold(&mut all.ours());
            match held {
                Err(error) if error.kind() == ErrorKind::WouldBlock && Instant::now() < end => std::thread::sleep(Duration::from_millis(10)),
                Err(error) if error.kind() == ErrorKind::WouldBlock => return Err(format!("another program passes on already, and uses the folder {}", folder.display())),
                _ => return Ok(all),
            }
        }
    }
    fn ours(&self) -> MutexGuard<'_, Ours> {
        self.ours.lock().unwrap_or_else(|e| e.into_inner())
    }
    /// Somebody can have removed the folder, or moved it. Then a new one is ours.
    fn hold(&self, ours: &mut Ours) -> std::io::Result<()> {
        let path = self.folder.join("lock");
        if ours.lock.as_ref().is_some_and(|lock| system::is_at(lock, &path)) {
            return Ok(());
        }
        fs::create_dir_all(self.folder.join("copies"))?;
        let lock = private().create(true).truncate(false).write(true).open(path)?;
        if !system::lock(&lock) {
            return Err(ErrorKind::WouldBlock.into());
        }
        ours.lock = Some(lock);
        Ok(())
    }
    /// From now on. Whatever is noted as begun and not as done was cut off before this.
    pub fn begin(&self, at: i64) {
        let mut ours = self.ours();
        ours.start = Some(at);
        let _ = self.write(&mut ours, None);
    }
    pub fn note(&self, entry: &Entry) -> std::io::Result<()> {
        self.write(&mut self.ours(), Some(entry))
    }

    fn write(&self, ours: &mut Ours, entry: Option<&Entry>) -> std::io::Result<()> {
        self.hold(ours)?;
        let path = self.folder.join(NOTES);
        let mut file = private().read(true).append(true).create(true).open(&path)?;
        if file.metadata()?.size() >= MOST_NOTES {
            fs::rename(&path, self.folder.join(OLDER))?;
            file = private().read(true).append(true).create(true).open(&path)?;
        }
        let mut line = vec![];
        for entry in ours.start.map(Entry::Start).iter().chain(entry) {
            line.extend(serde_json::to_vec(entry)?);
            line.push(b'\n');
        }
        // The disk was full in the middle of a line? Then this one begins on a new line.
        if file.seek(SeekFrom::End(0))? > 0 {
            let mut last = [0];
            file.seek(SeekFrom::End(-1))?;
            file.read_exact(&mut last)?;
            if last != *b"\n" {
                line.insert(0, b'\n');
            }
        }
        file.write_all(&line)?;
        ours.start = None;
        Ok(())
    }

    /// Whoever reads it finds all of it or nothing.
    pub fn copy(&self, from: &str, id: &str, body: &[u8], now: i64) -> std::io::Result<()> {
        self.hold(&mut self.ours())?;
        let folder = copies_of(&self.folder, from);
        fs::create_dir_all(&folder)?;
        let half = folder.join("half");
        let half = half.with_extension(id);
        private().create(true).truncate(true).write(true).open(&half)?.write_all(body)?;
        fs::rename(&half, folder.join(format!("{id}{COPY}")))?;
        tidy(&folder, now, self.keep)
    }
}
/// Does the door of this folder stand open right now?
pub fn is_open(folder: &Path) -> bool {
    File::open(folder.join("lock")).is_ok_and(|lock| !system::share(&lock))
}
const COPY: &str = ".lines";
/// Nobody else on this computer has to read them.
fn private() -> OpenOptions {
    let mut how = OpenOptions::new();
    how.mode(0o600);
    how
}
pub fn copies_of(folder: &Path, from: &str) -> PathBuf {
    folder.join("copies").join(from)
}
/// All copies, the oldest first: when it came, and where it is.
pub fn copies(folder: &Path) -> std::io::Result<Vec<(i64, PathBuf)>> {
    let mut all = vec![];
    for file in fs::read_dir(folder)? {
        let path = file?.path();
        let name = path.file_name().and_then(|n| n.to_str()).and_then(|n| n.strip_suffix(COPY));
        if let Some((at, n)) = name.and_then(|n| n.split_once('-')).and_then(|(at, n)| Some((at.parse().ok()?, n.parse::<u64>().ok()?))) {
            all.push((at, n, path));
        }
    }
    all.sort();
    Ok(all.into_iter().map(|(at, _, path)| (at, path)).collect())
}
/// The newest one always stays: when a script stops, its last numbers say how old they are.
fn tidy(folder: &Path, now: i64, keep: i64) -> std::io::Result<()> {
    for half in fs::read_dir(folder)?.flatten().map(|file| file.path()).filter(|path| path.file_stem().is_some_and(|name| name == "half")) {
        // Only what an earlier life of ours has left behind is this old.
        let is_old = half.metadata().is_ok_and(|m| now - m.mtime() * 1000 > 3_600_000);
        if is_old {
            fs::remove_file(half)?;
        }
    }
    let all = copies(folder)?;
    let mut bytes = 0;
    for (n, (at, path)) in all.iter().rev().enumerate() {
        bytes += path.metadata().map_or(0, |m| m.size());
        // A time far ahead comes from a clock that was wrong.
        let is_out = (now - at).abs() > keep || n >= MOST_COPIES || bytes > MOST_BYTES;
        if is_out && n > 0 {
            fs::remove_file(path)?;
        }
    }
    Ok(())
}

/// For everybody who only reads. Each time it gives what came since the last time.
#[derive(Default)]
pub struct Notes {
    folder: PathBuf,
    /// Which file it was, and up to where it is read.
    read: Option<(system::FileId, u64)>,
    begun: BTreeMap<String, Begun>,
}
impl Notes {
    pub fn of(folder: &Path) -> Self {
        Self { folder: folder.into(), ..Self::default() }
    }
    /// What is done by now. Whatever was cut off is done, too.
    pub fn news(&mut self) -> Vec<Done> {
        let mut entries = vec![];
        let (new, old) = (self.folder.join(NOTES), self.folder.join(OLDER));
        match self.read {
            Some((file, from)) if system::file_at(&new) == Some(file) => self.take(&new, from, &mut entries),
            // A new file has begun meanwhile. The rest of the one before is in the older one now.
            Some((file, from)) if system::file_at(&old) == Some(file) => {
                self.take(&old, from, &mut entries);
                self.take(&new, 0, &mut entries);
            }
            _ => {
                self.take(&old, 0, &mut entries);
                self.take(&new, 0, &mut entries);
            }
        }
        let mut done = vec![];
        for entry in entries {
            match entry {
                Entry::Begun(begun) => drop(self.begun.insert(begun.id.clone(), begun)),
                Entry::Done(one) => {
                    self.begun.remove(&one.begun.id);
                    done.push(one);
                }
                Entry::Start(at) => done.extend(std::mem::take(&mut self.begun).into_values().map(|begun| Done { ms: (at - begun.at).max(0), begun, took: Took::CutOff, code: None, copy: false })),
            }
        }
        done
    }
    /// What goes on right now, as far as it is noted.
    pub fn in_the_middle(&self) -> impl Iterator<Item = &Begun> {
        self.begun.values()
    }
    /// Only whole lines. The rest comes the next time.
    fn take(&mut self, path: &Path, from: u64, into: &mut Vec<Entry>) {
        let read = || -> std::io::Result<(system::FileId, Vec<u8>)> {
            let mut file = File::open(path)?;
            let about = file.metadata()?;
            file.seek(SeekFrom::Start(from))?;
            let mut text = vec![];
            file.read_to_end(&mut text)?;
            Ok((system::FileId::of(&about), text))
        };
        let Ok((file, mut text)) = read() else { return };
        text.truncate(text.iter().rposition(|b| *b == b'\n').map_or(0, |at| at + 1));
        self.read = Some((file, from + text.len() as u64));
        // A line that was cut off by a full disk is none.
        into.extend(text.split(|b| *b == b'\n').filter_map(|line| serde_json::from_slice::<Entry>(line).ok()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scratch::Scratch;

    fn begun(at: i64) -> Begun {
        Begun { id: format!("{at}-1"), from: Some("disks".into()), at, lines: Some(3), bytes: 30 }
    }
    fn done(at: i64) -> Done {
        Done { begun: begun(at), took: Took::Yes, code: Some(204), ms: 5, copy: true }
    }

    #[test]
    fn whoever_reads_gets_each_line_once() {
        let folder = Scratch::new("journal");
        let journal = Journal::open(&folder.path("p"), 1000).unwrap();
        let note = |entry| journal.note(&entry).unwrap();
        let mut notes = Notes::of(&folder.path("p"));
        assert_eq!(notes.news(), []);
        note(Entry::Start(1));
        note(Entry::Begun(begun(10)));
        assert_eq!(notes.news(), []);
        assert_eq!(notes.in_the_middle().collect::<Vec<_>>(), [&begun(10)]);
        note(Entry::Done(done(10)));
        note(Entry::Begun(begun(20)));
        assert_eq!(notes.news(), [done(10)]);
        assert_eq!(notes.news(), []);
        // The program died, and another one began.
        note(Entry::Start(50));
        let cut = Done { took: Took::CutOff, code: None, ms: 30, copy: false, ..done(20) };
        assert_eq!(notes.news(), [cut.clone()]);
        assert_eq!(notes.in_the_middle().count(), 0);
        assert_eq!(Notes::of(&folder.path("p")).news(), [done(10), cut]);
        assert!(is_open(&folder.path("p")) && Journal::open(&folder.path("p"), 1000).is_err(), "two at the same time");
        drop(journal);
        assert!(!is_open(&folder.path("p")));
    }

    #[test]
    fn without_a_folder_it_waits_for_one() {
        let folder = Scratch::new("journal-later");
        let at = folder.path("p");
        fs::write(&at, "in the way").unwrap();
        let journal = Journal::open(&at, 1000).unwrap();
        journal.begin(5);
        assert!(journal.note(&Entry::Done(done(6))).is_err() && journal.copy("disks", "6-1", b"a b=1", 6).is_err());
        fs::remove_file(&at).unwrap();
        journal.note(&Entry::Done(done(7))).unwrap();
        journal.copy("disks", "7-1", b"a b=1", 7).unwrap();
        let text = fs::read_to_string(at.join(NOTES)).unwrap();
        assert!(text.starts_with("{\"start\":5}\n") && text.matches("start").count() == 1, "{text}");
        assert!(is_open(&at) && Notes::of(&at).news() == [done(7)]);
    }

    #[test]
    fn a_line_that_was_cut_off_spoils_no_other_one() {
        let folder = Scratch::new("journal-cut");
        let journal = Journal::open(&folder.path(""), 1000).unwrap();
        let mut notes = Notes::of(&folder.path(""));
        journal.note(&Entry::Done(done(1))).unwrap();
        OpenOptions::new().append(true).open(folder.path(NOTES)).unwrap().write_all(b"{\"done\":{\"id\"").unwrap();
        assert_eq!(notes.news(), [done(1)]);
        journal.note(&Entry::Done(done(2))).unwrap();
        assert_eq!(notes.news(), [done(2)]);
        // Somebody looks while a line is being written.
        let line = serde_json::to_string(&Entry::Done(done(3))).unwrap() + "\n";
        let (one, two) = line.split_at(20);
        let write = |text: &str| OpenOptions::new().append(true).open(folder.path(NOTES)).unwrap().write_all(text.as_bytes()).unwrap();
        write(one);
        assert_eq!(notes.news(), []);
        write(two);
        assert_eq!(notes.news(), [done(3)]);
    }

    #[test]
    fn the_notes_never_grow_without_an_end_and_nobody_misses_a_line() {
        let folder = Scratch::new("journal-long");
        let journal = Journal::open(&folder.path(""), 1000).unwrap();
        let mut notes = Notes::of(&folder.path(""));
        let long = Done { begun: Begun { from: Some("x".repeat(100_000)), ..begun(0) }, ..done(0) };
        let mut came = 0;
        for n in 0..130i64 {
            journal.note(&Entry::Done(Done { ms: n, ..long.clone() })).unwrap();
            if n % 7 == 0 {
                came += notes.news().iter().enumerate().filter(|(i, one)| one.ms == came + *i as i64).count() as i64;
            }
        }
        assert_eq!(came + notes.news().len() as i64, 130);
        let size = [NOTES, OLDER].map(|name| fs::metadata(folder.path(name)).unwrap().len());
        assert!(size.iter().all(|s| *s <= MOST_NOTES + 200_000), "{size:?}");
    }

    #[test]
    fn copies_go_when_they_are_old_but_the_last_one_stays() {
        let folder = Scratch::new("copies");
        let journal = Journal::open(&folder.path(""), 1000).unwrap();
        let copy = |at: i64, now| journal.copy("disks", &format!("{at}-{}", at % 3), b"a b=1", now).unwrap();
        let times = || copies(&copies_of(&folder.path(""), "disks")).unwrap().into_iter().map(|(at, _)| at).collect::<Vec<_>>();
        copy(1000, 1000);
        copy(1500, 1500);
        assert_eq!(times(), [1000, 1500]);
        copy(2100, 2100);
        assert_eq!(times(), [1500, 2100]);
        copy(9000, 90_000);
        assert_eq!(times(), [9000]);
        // The clock was set back. What lies ahead would stay for ever.
        copy(5000, 5000);
        assert_eq!(times(), [5000, 9000]);
        copy(5001, 5001);
        assert_eq!(times(), [5000, 5001, 9000]);
        for n in 0..MOST_COPIES as i64 + 5 {
            copy(20_000 + n, 20_600);
        }
        assert_eq!(times().len(), MOST_COPIES);
        let file = copies(&copies_of(&folder.path(""), "disks")).unwrap().remove(0).1;
        assert_eq!(fs::metadata(file).unwrap().mode() & 0o777, 0o600);
    }
}
