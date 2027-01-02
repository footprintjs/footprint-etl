//! What came through: one line for each time a script wanted to save something, and a copy of its lines for our own facts.
//!
//! All of this comes second. When the disk is full or the folder is gone, the database still gets everything, and only our own
//! notes have a hole. As soon as the folder can be used again, they go on.
use super::opening::Opening;
use super::rounds::{Rhythm, Rounds};
use super::took::Took;
use crate::database::{PACKED, is_word};
use crate::door::system;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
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
    /// Nothing: it was packed, so we cannot count them, or `is_unread`.
    pub lines: Option<usize>,
    pub bytes: usize,
    /// Our adapter for the database broke at it. So we do not know what it says, and that is our own doing.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub is_unread: bool,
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
    /// When the notes begin anew, they begin with the last round of each script. So it is known when it came last, however long ago.
    Last(Done),
    /// More came than we keep, so the copy from this time is gone before its time.
    Dropped { from: String, came: i64 },
}

/// The one who writes it.
pub struct Journal {
    folder: PathBuf,
    /// So long a copy stays, in thousandths of a second.
    keep: i64,
    /// So many copies of one script stay.
    pub(crate) most: usize,
    /// How often each script comes.
    scripts: Vec<(String, Rhythm)>,
    /// Only one of us at a time writes into the notes.
    ours: Mutex<Ours>,
}
#[derive(Default)]
struct Ours {
    /// As long as we have it, the folder is ours.
    lock: Option<File>,
    /// When we began, as long as it is not noted.
    start: Option<i64>,
    /// The same, and it stays.
    opened: Option<i64>,
    /// What everybody can read about the door, and whether it is written down as it is now.
    opening: Option<Opening>,
    is_said: bool,
    /// How these ended could not be written down. Without that they would wait for the database for ever. So they come later.
    owed: Vec<Entry>,
    /// Of whom a new copy has come since somebody tidied.
    new: BTreeSet<String>,
}
impl Drop for Journal {
    fn drop(&mut self) {
        if let Some(lock) = &self.ours().lock {
            system::unlock(lock);
        }
    }
}
/// Could the door add a note to these? It makes them when there are none.
pub(super) fn takes_a_note(folder: &Path) -> std::io::Result<()> {
    match OpenOptions::new().append(true).open(folder.join(NOTES)) {
        Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}
const NOTES: &str = "passes.jsonl";
const OLDER: &str = "passes.old.jsonl";
/// When the notes are as long as this, a new file begins. One older one stays.
const MOST_NOTES: u64 = 4 * 1024 * 1024;
/// So many of them can be owed. The first of them are the ones of which somebody knows that they have begun.
const MOST_OWED: usize = 10_000;
/// So many copies of one script stay, whatever their age is.
const MOST_COPIES: usize = 10_000;
/// And so many bytes of them.
const MOST_BYTES: u64 = 256 * 1024 * 1024;

impl Journal {
    /// Only one program at a time may write into this folder. That it cannot be used right now is no reason to stop.
    pub fn open(folder: &Path, keep: i64, scripts: &[(String, Rhythm)]) -> Result<Self, String> {
        let all = Self { folder: folder.into(), keep, most: MOST_COPIES, scripts: scripts.into(), ours: Mutex::default() };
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
        (ours.lock, ours.is_said) = (Some(lock), false);
        Ok(())
    }
    /// The door is open, and whoever looks can see that, also when somebody has removed our folder. And what we owe comes now.
    /// `is_last`: it closes.
    pub fn tend(&self, now: i64, is_last: bool) {
        let mut ours = self.ours();
        let _ = self.sign(&mut ours, now, is_last);
        if !ours.owed.is_empty() {
            let _ = self.write(&mut ours, None);
        }
    }
    fn sign(&self, ours: &mut Ours, now: i64, is_last: bool) -> std::io::Result<()> {
        self.hold(ours)?;
        if let (None, Some(at)) = (&ours.opening, ours.opened) {
            ours.opening = Some(Opening::begins(Opening::read(&self.folder), at, self.scripts.iter().map(|(name, _)| name)));
            ours.is_said = false;
        }
        let Some(opening) = &mut ours.opening else { return Ok(()) };
        if opening.sign(now, is_last) || !ours.is_said {
            ours.is_said = false;
            opening.write(&self.folder)?;
            ours.is_said = true;
        }
        Ok(())
    }
    /// For the checks: it was open until then, without a pause.
    #[cfg(test)]
    pub fn stays_open(&self, until: i64) {
        let last = self.ours().opening.as_ref().map_or(until, Opening::last);
        (last..until).step_by(10_000).chain([until]).for_each(|now| self.tend(now, now == until));
    }
    /// From now on. Whatever is noted as begun and not as done was cut off before this.
    pub fn begin(&self, at: i64) {
        let mut ours = self.ours();
        (ours.start, ours.opened, ours.opening) = (Some(at), Some(at), None);
        let _ = self.sign(&mut ours, at, false);
        let _ = self.write(&mut ours, None);
    }
    pub fn note(&self, entry: &Entry) -> std::io::Result<()> {
        let mut ours = self.ours();
        let end = self.write(&mut ours, Some(entry));
        if end.is_err() && !matches!(entry, Entry::Begun(_) | Entry::Start(_)) && ours.owed.len() < MOST_OWED {
            ours.owed.push(entry.clone());
        }
        end
    }

    /// With all that we owe. It is written as a whole, or not at all.
    fn write(&self, ours: &mut Ours, entry: Option<&Entry>) -> std::io::Result<()> {
        self.hold(ours)?;
        let path = self.folder.join(NOTES);
        let mut file = private().read(true).append(true).create(true).open(&path)?;
        let mut line = vec![];
        if file.metadata()?.size() >= MOST_NOTES {
            let last = self.last_rounds();
            fs::rename(&path, self.folder.join(OLDER))?;
            file = private().read(true).append(true).create(true).open(&path)?;
            for done in last {
                line.extend(serde_json::to_vec(&Entry::Last(done))?);
                line.push(b'\n');
            }
        }
        for entry in ours.start.map(Entry::Start).iter().chain(&ours.owed).chain(entry) {
            line.extend(serde_json::to_vec(entry)?);
            line.push(b'\n');
        }
        // Our program ended in the middle of a line? Then this one begins on a new line.
        let before = file.seek(SeekFrom::End(0))?;
        if before > 0 {
            let mut last = [0];
            file.seek(SeekFrom::End(-1))?;
            file.read_exact(&mut last)?;
            if last != *b"\n" {
                line.insert(0, b'\n');
            }
        }
        if let Err(error) = file.write_all(&line) {
            let _ = file.set_len(before);
            return Err(error);
        }
        (ours.start, ours.owed) = (None, vec![]);
        Ok(())
    }

    /// Out of all notes that there are.
    fn last_rounds(&self) -> Vec<Done> {
        let mut all: Vec<_> = self.scripts.iter().map(|(name, rhythm)| (name, Rounds::new(*rhythm, 1))).collect();
        for done in Notes::of(&self.folder).news() {
            if let Some((_, rounds)) = all.iter_mut().find(|(name, _)| Some(*name) == done.begun.from.as_ref()) {
                rounds.add(done);
            }
        }
        all.into_iter().flat_map(|(_, rounds)| rounds.all).flat_map(|round| round.passes).collect()
    }

    /// Whoever reads it finds all of it or nothing. `body`: with the word of the database for its times. Nothing: it was packed, and
    /// only that is kept.
    pub fn copy(&self, from: &str, id: &str, body: Option<(&[u8], &str)>) -> std::io::Result<()> {
        let times = body.map_or(PACKED, |(_, times)| times);
        if body.is_some() && !is_word(times) {
            return Err(ErrorKind::InvalidInput.into());
        }
        self.hold(&mut self.ours())?;
        let folder = copies_of(&self.folder, from);
        fs::create_dir_all(&folder)?;
        let half = folder.join("half").with_extension(id);
        let written = private().create(true).truncate(true).write(true).open(&half).and_then(|mut file| file.write_all(body.map_or(b"", |(body, _)| body)));
        let there = written.and_then(|()| fs::rename(&half, folder.join(format!("{id}.{times}{COPY}"))));
        if there.is_err() {
            // On a full disk the database may need this room.
            let _ = fs::remove_file(&half);
        }
        self.ours().new.insert(from.into());
        there
    }
    /// What is too old or too much goes. Only one may do it at a time. `all`: also of those of whom nothing new has come.
    pub fn tidy(&self, now: i64, all: bool) {
        let new = std::mem::take(&mut self.ours().new);
        let folders = fs::read_dir(self.folder.join("copies")).into_iter().flatten().flatten();
        for name in folders.filter_map(|folder| folder.file_name().into_string().ok()).filter(|name| all || new.contains(name)) {
            // Until a round is whole, the one before it still says something. Whoever is not in the settings any more needs nothing.
            let rhythm = self.scripts.iter().find(|(known, _)| *known == name).map(|(_, rhythm)| rhythm.oldest());
            if let Ok(Some(came)) = tidy(&copies_of(&self.folder, &name), now, self.keep.max(rhythm.unwrap_or(0)), rhythm.is_some(), self.most) {
                let _ = self.note(&Entry::Dropped { from: name, came });
            }
        }
    }
}
const COPY: &str = ".lines";
/// What a script sent, in a file of ours.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub struct Copy {
    pub came: i64,
    n: u64,
    pub path: PathBuf,
    /// How its times are meant, in a word of the database that it was for.
    pub times: String,
    /// Nobody can read it, so it is empty.
    pub is_packed: bool,
}
impl Copy {
    /// The same as in the notes.
    pub fn id(&self) -> String {
        format!("{}-{}", self.came, self.n)
    }
    /// `1798621200000-7.ns.lines`
    fn at(path: PathBuf) -> Option<Self> {
        let (id, times) = path.file_name()?.to_str()?.strip_suffix(COPY)?.split_once('.')?;
        let (came, n) = id.split_once('-')?;
        Some(Self { came: came.parse().ok()?, n: n.parse().ok()?, times: times.into(), is_packed: times == PACKED, path })
    }
}
/// A copy from so far ahead comes from a clock that was wrong.
pub(super) const AHEAD: i64 = 60_000;
/// Nobody else on this computer has to read them.
pub(super) fn private() -> OpenOptions {
    let mut how = OpenOptions::new();
    how.mode(0o600);
    how
}
pub fn copies_of(folder: &Path, from: &str) -> PathBuf {
    folder.join("copies").join(from)
}
/// All copies, the oldest first.
pub fn copies(folder: &Path) -> std::io::Result<Vec<Copy>> {
    let mut all = vec![];
    for file in fs::read_dir(folder)? {
        all.extend(Copy::at(file?.path()));
    }
    all.sort();
    Ok(all)
}
/// It is gone, and it does not matter who did it.
fn removed(path: &Path) -> std::io::Result<()> {
    fs::remove_file(path).or_else(|error| if error.kind() == ErrorKind::NotFound { Ok(()) } else { Err(error) })
}
/// `is_known`: then the newest one always stays. When a script stops, its last numbers say how old they are.
/// It says when the newest one came that had to go only because there are too many.
fn tidy(folder: &Path, now: i64, keep: i64, is_known: bool, most: usize) -> std::io::Result<Option<i64>> {
    for half in fs::read_dir(folder)?.flatten().map(|file| file.path()).filter(|path| path.file_stem().is_some_and(|name| name == "half")) {
        // Only what an earlier life of ours has left behind is this old.
        let is_old = half.metadata().is_ok_and(|m| now - m.mtime() * 1000 > 3_600_000);
        if is_old {
            removed(&half)?;
        }
    }
    // The clock was ahead once, and now it is right. What came then is older than what comes now, and it would hide it.
    let (ahead, all): (Vec<Copy>, Vec<Copy>) = copies(folder)?.into_iter().partition(|copy| copy.came - now > AHEAD);
    let (mut bytes, mut too_much) = (0, None);
    for (n, copy) in all.iter().rev().enumerate() {
        bytes += copy.path.metadata().map_or(0, |m| m.size());
        let (is_old, is_too_much) = (now - copy.came > keep, n >= most || bytes > MOST_BYTES);
        if (is_old || is_too_much) && (n > 0 || !is_known) {
            removed(&copy.path)?;
            too_much = too_much.max((!is_old).then_some(copy.came));
        }
    }
    ahead.iter().try_for_each(|copy| removed(&copy.path))?;
    Ok(too_much)
}

/// For everybody who only reads. Each time it gives what came since the last time.
#[derive(Default)]
pub struct Notes {
    folder: PathBuf,
    /// Which file it was, and up to where it is read.
    read: Option<(system::FileId, u64)>,
    begun: BTreeMap<String, Begun>,
    /// For each script when the newest of its copies came that had to go because there were too many.
    dropped: BTreeMap<String, i64>,
}
impl Notes {
    pub fn of(folder: &Path) -> Self {
        Self { folder: folder.into(), ..Self::default() }
    }
    /// What is done by now. Whatever was cut off is done, too.
    pub fn news(&mut self) -> Vec<Done> {
        // Whoever has read on all the time knows the last rounds.
        let is_new_to_us = self.read.is_none();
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
        let ids: BTreeSet<String> = entries.iter().filter_map(|entry| if let Entry::Done(done) = entry { Some(done.begun.id.clone()) } else { None }).collect();
        let is_older = |entry: &&Entry| matches!(entry, Entry::Last(last) if is_new_to_us && !ids.contains(&last.begun.id));
        // They are older than everything else that is still there.
        let mut done: Vec<Done> = entries.iter().filter(is_older).filter_map(|entry| if let Entry::Last(last) = entry { Some(last.clone()) } else { None }).collect();
        for entry in entries {
            match entry {
                Entry::Begun(begun) => drop(self.begun.insert(begun.id.clone(), begun)),
                Entry::Done(one) => {
                    self.begun.remove(&one.begun.id);
                    done.push(one);
                }
                Entry::Last(_) => (),
                Entry::Dropped { from, came } => drop(self.dropped.insert(from, came)),
                // Nobody knows when it ended.
                Entry::Start(_) => done.extend(std::mem::take(&mut self.begun).into_values().map(|begun| Done { ms: 0, begun, took: Took::CutOff, code: None, copy: false })),
            }
        }
        done
    }
    /// More of it came than we keep: when the newest came that is not there any more.
    pub fn dropped(&self, from: &str) -> Option<i64> {
        self.dropped.get(from).copied()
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
    use crate::pass::{Is, Opened};
    use crate::scratch::Scratch;

    fn begun(at: i64) -> Begun {
        Begun { id: format!("{at}-1"), from: Some("disks".into()), at, lines: Some(3), bytes: 30, is_unread: false }
    }
    fn done(at: i64) -> Done {
        Done { begun: begun(at), took: Took::Yes, code: Some(204), ms: 5, copy: true }
    }

    #[test]
    fn whoever_reads_gets_each_line_once() {
        let folder = Scratch::new("journal");
        let journal = Journal::open(&folder.path("p"), 1000, &[]).unwrap();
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
        let cut = Done { took: Took::CutOff, code: None, ms: 0, copy: false, ..done(20) };
        assert_eq!(notes.news(), [cut.clone()]);
        assert_eq!(notes.in_the_middle().count(), 0);
        assert_eq!(Notes::of(&folder.path("p")).news(), [done(10), cut]);
        assert!(Opened::of(&folder.path("p")).is == Is::Open && Journal::open(&folder.path("p"), 1000, &[]).is_err(), "two at the same time");
        drop(journal);
        assert_eq!(Opened::of(&folder.path("p")).is, Is::Closed);
    }

    /// Without their ends they would wait for ever, also after the folder is well again.
    #[test]
    fn how_it_ended_is_written_down_as_soon_as_that_is_possible() {
        let folder = Scratch::new("journal-owed");
        let (at, journal) = (folder.path(""), Journal::open(&folder.path(""), 1000, &[]).unwrap());
        let mut notes = Notes::of(&at);
        journal.note(&Entry::Begun(begun(10))).unwrap();
        // Nobody can write it: there is a folder in its place.
        fs::rename(at.join(NOTES), at.join("aside")).unwrap();
        fs::create_dir(at.join(NOTES)).unwrap();
        for entry in [Entry::Done(done(10)), Entry::Begun(begun(20)), Entry::Done(done(20))] {
            assert!(journal.note(&entry).is_err());
        }
        fs::remove_dir(at.join(NOTES)).unwrap();
        fs::rename(at.join("aside"), at.join(NOTES)).unwrap();
        journal.tend(30, false);
        assert_eq!((notes.news(), notes.in_the_middle().count()), (vec![done(10), done(20)], 0));
        journal.tend(40, false);
        journal.note(&Entry::Done(done(50))).unwrap();
        assert_eq!(notes.news(), [done(50)], "each of them once");
    }

    #[test]
    fn without_a_folder_it_waits_for_one() {
        let folder = Scratch::new("journal-later");
        let at = folder.path("p");
        fs::write(&at, "in the way").unwrap();
        let journal = Journal::open(&at, 1000, &[("disks".into(), Rhythm::every(1))]).unwrap();
        journal.begin(5);
        assert!(journal.note(&Entry::Begun(begun(6))).is_err() && journal.copy("disks", "6-1", Some((b"a b=1", "ns"))).is_err());
        fs::remove_file(&at).unwrap();
        journal.note(&Entry::Done(done(7))).unwrap();
        journal.copy("disks", "7-1", Some((b"a b=1", "ns"))).unwrap();
        let text = fs::read_to_string(at.join(NOTES)).unwrap();
        assert!(text.starts_with("{\"start\":5}\n") && text.matches("start").count() == 1, "{text}");
        assert_eq!(Notes::of(&at).news(), [done(7)]);
        journal.tend(8, false);
        assert_eq!(Opened::of(&at).expected("disks"), Some(5));
        // Somebody removes it again, and nobody comes meanwhile.
        fs::remove_dir_all(&at).unwrap();
        assert_eq!(Opened::of(&at), Opened::of(&folder.path("nowhere")));
        journal.tend(9, false);
        assert_eq!((Opened::of(&at).is, Opened::of(&at).expected("disks")), (Is::Open, Some(5)));
    }

    #[test]
    fn a_line_that_was_cut_off_spoils_no_other_one() {
        let folder = Scratch::new("journal-cut");
        let journal = Journal::open(&folder.path(""), 1000, &[]).unwrap();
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
        let journal = Journal::open(&folder.path(""), 1000, &[]).unwrap();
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

    /// A seldom script among busy ones: its last round is nowhere any more but at the beginning of the new notes.
    #[test]
    fn the_last_round_of_a_script_is_never_forgotten() {
        let folder = Scratch::new("journal-last");
        let scripts = [("seldom".to_owned(), Rhythm::every(86_400_000)), ("disks".to_owned(), Rhythm::every(5_000))];
        let journal = Journal::open(&folder.path(""), 1000, &scripts).unwrap();
        let of = |from: &str, at: i64| Done { begun: Begun { from: Some(from.into()), ..begun(at) }, ..done(at) };
        let note = |done: Done| journal.note(&Entry::Done(done)).unwrap();
        note(of("seldom", -90_000_000));
        let round = [of("seldom", 0), of("seldom", 40_000)];
        round.iter().cloned().for_each(note);
        let mut all_the_time = Notes::of(&folder.path(""));
        assert_eq!(all_the_time.news().len(), 3);
        for n in 0..4 {
            // So much that the notes begin anew each time.
            note(Done { begun: Begun { from: Some("x".repeat(MOST_NOTES as usize)), ..begun(n) }, ..done(n) });
            note(of("disks", 1_000_000 + n * 5000));
            // Whoever reads on hears nothing twice.
            assert_eq!(all_the_time.news().len(), 2);
            let seldom: Vec<_> = Notes::of(&folder.path("")).news().into_iter().filter(|done| done.begun.from.as_deref() == Some("seldom")).collect();
            assert_eq!(seldom[seldom.len() - 2..], round, "{n}");
        }
    }

    /// The clock jumped forward while it was on its way. It is old at once, and it is all that we have.
    #[test]
    fn the_newest_copy_stays_however_old_it_is() {
        let folder = Scratch::new("copies-newest");
        let journal = Journal::open(&folder.path(""), 1000, &[("disks".into(), Rhythm::every(1))]).unwrap();
        for at in [0, 10] {
            journal.copy("disks", &format!("{at}-1"), Some((b"a b=1", "ns"))).unwrap();
        }
        journal.tidy(7_200_000, false);
        assert_eq!(copies(&copies_of(&folder.path(""), "disks")).unwrap().iter().map(|copy| copy.came).collect::<Vec<_>>(), [10]);
    }

    /// A round every few hours, in several parts: the first part of the next one may not throw away the rest of this one.
    #[test]
    fn a_seldom_script_keeps_its_last_round() {
        let folder = Scratch::new("copies-seldom");
        let journal = Journal::open(&folder.path(""), 1000, &[("disks".into(), Rhythm::every(100_000))]).unwrap();
        for at in [0, 10, 20, 100_000] {
            journal.copy("disks", &format!("{at}-1"), Some((b"a b=1", "ns"))).unwrap();
            journal.tidy(at, false);
        }
        assert_eq!(copies(&copies_of(&folder.path(""), "disks")).unwrap().len(), 4);
        journal.copy("disks", "300000-1", None).unwrap();
        journal.tidy(300_000, false);
        let left = copies(&copies_of(&folder.path(""), "disks")).unwrap();
        assert_eq!(left.iter().map(|copy| (copy.came, copy.is_packed)).collect::<Vec<_>>(), [(100_000, false), (300_000, true)]);
    }

    /// Somebody else can have removed it just before.
    #[test]
    fn only_what_went_before_its_time_is_told_as_missing() {
        let folder = Scratch::new("copies-told");
        let all = folder.path("");
        let there = |at: i64| fs::write(all.join(format!("{at}-1.ns.lines")), "a b=1").unwrap();
        [0, 10, 5000].into_iter().for_each(there);
        assert_eq!(tidy(&all, 5000, 1000, true, 10).unwrap(), None);
        assert_eq!(copies(&all).unwrap().len(), 1);
        assert!(removed(&all.join("0-1.ns.lines")).is_ok() && removed(&all).is_err());
    }

    /// Some scripts send one request for each system. All of them are one round, and nobody in it may be missing.
    #[test]
    fn a_round_of_very_many_sendings_stays_whole() {
        let folder = Scratch::new("copies-many");
        let journal = Journal::open(&folder.path(""), 1000, &[("disks".into(), Rhythm::every(300_000))]).unwrap();
        for n in 0..1500 {
            journal.copy("disks", &format!("{}-{n}", 1000 + n), None).unwrap();
        }
        journal.tidy(3000, true);
        assert_eq!(copies(&copies_of(&folder.path(""), "disks")).unwrap().len(), 1500);
    }

    #[test]
    fn copies_go_when_they_are_old_but_the_last_one_stays() {
        let folder = Scratch::new("copies");
        let mut journal = Journal::open(&folder.path(""), 1000, &[("disks".into(), Rhythm::every(1))]).unwrap();
        journal.most = 100;
        let copy = |at: i64, now| {
            journal.copy("disks", &format!("{at}-{}", at % 3), Some((b"a b=1", "s"))).unwrap();
            journal.tidy(now, false);
        };
        let times = || copies(&copies_of(&folder.path(""), "disks")).unwrap().into_iter().map(|copy| copy.came).collect::<Vec<_>>();
        copy(1000, 1000);
        copy(1500, 1500);
        assert_eq!(times(), [1000, 1500]);
        copy(2100, 2100);
        assert_eq!(times(), [1500, 2100]);
        copy(99_000, 99_900);
        assert_eq!(times(), [99_000]);
        // The clock was ahead by a lot, and somebody has set it back. What came then would hide everything that comes from now on.
        copy(5000, 5000);
        assert_eq!(times(), [5000]);
        // A little does not matter: parts of one round can be a little ahead.
        copy(5900, 5001);
        copy(5001, 5001);
        assert_eq!(times(), [5000, 5001, 5900]);
        for n in 0..105 {
            copy(20_000 + n, 20_600);
        }
        assert_eq!(times().len(), 100);
        // The newest of those that had to go before their time. The very old ones are no loss.
        assert_eq!(Notes::of(&folder.path("")).dropped("disks"), None, "nobody has read them so far");
        let mut notes = Notes::of(&folder.path(""));
        notes.news();
        assert_eq!((notes.dropped("disks"), notes.dropped("others")), (Some(20_004), None));
        let file = copies(&copies_of(&folder.path(""), "disks")).unwrap().remove(0).path;
        assert_eq!(fs::metadata(file).unwrap().mode() & 0o777, 0o600);
    }

    /// Two of them can tidy and many can come at the same time, and a name can be taken out of the settings.
    #[test]
    fn whoever_tidies_disturbs_nobody_who_comes() {
        let folder = Scratch::new("copies-many");
        let journal = Journal::open(&folder.path(""), 1000, &[("disks".into(), Rhythm::every(1))]).unwrap();
        journal.copy("gone", "0-1", Some((b"a b=1", "ns"))).unwrap();
        std::thread::scope(|threads| {
            for k in 0..4 {
                let journal = &journal;
                threads.spawn(move || (0..100).for_each(|n| {
                    journal.copy("disks", &format!("{}-{k}", n * 100), Some((b"a b=1", "ns"))).expect("its copy was there");
                    journal.tidy(n * 100, true);
                }));
            }
        });
        journal.tidy(1_000_000, true);
        let count = |name: &str| copies(&copies_of(&folder.path(""), name)).unwrap().len();
        assert_eq!((count("disks"), count("gone")), (1, 0));
    }

    /// It is a part of the name of a file, and an adapter that says something else must not be able to leave our folder.
    #[test]
    fn a_word_for_the_times_is_only_a_word() {
        let folder = Scratch::new("copies-word");
        let journal = Journal::open(&folder.path(""), 1000, &[]).unwrap();
        let keeps = |times: &str| journal.copy("disks", "5-1", Some((b"a b=1", times))).is_ok();
        assert!(["", "packed", "a.b", "../x", "a b", "ü", &"s".repeat(33)].iter().all(|word| !keeps(word)));
        assert!(!copies_of(&folder.path(""), "disks").exists());
        assert!(keeps("minutes-2"));
    }

    /// The disk may be full, and then the database may need this room.
    #[test]
    fn a_copy_that_fails_leaves_nothing_behind() {
        let folder = Scratch::new("copies-half");
        let journal = Journal::open(&folder.path(""), 1000, &[]).unwrap();
        let of = copies_of(&folder.path(""), "disks");
        // Something is in its place, and nothing can take it.
        fs::create_dir_all(of.join("5-1.ns.lines").join("x")).unwrap();
        assert!(journal.copy("disks", "5-1", Some((b"a b=1", "ns"))).is_err());
        assert_eq!(fs::read_dir(of).unwrap().count(), 1);
    }
}
