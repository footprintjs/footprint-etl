//! A small file of a fixed size with two pages. They are written in turns, so when a write is cut
//! off, the page before is still whole. Its place is taken once, at the beginning, so it can also
//! be written when the disk is full.
use crate::checksum::checksum;
use crate::door::system;
use std::fs::{File, OpenOptions};
use std::io::{Error, ErrorKind, Result, Write};
use std::os::unix::fs::{FileExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// One page. Enough for about 25,000 open troubles at once.
pub const PAGE: usize = 4 * 1024 * 1024;
/// The number of the page, its length, and a checksum of both and of the text.
const HEAD: usize = 24;
/// Whoever only asks for the health has it for less than that.
const A_GLANCE: Duration = Duration::from_millis(100);

pub struct NotebookFile {
    path: PathBuf,
    file: File,
    /// The number of the newest whole page.
    newest: u64,
}

/// What somebody finds who only has a look at it.
pub struct Seen {
    /// Nothing: nobody has written yet.
    pub text: Option<Vec<u8>>,
    /// A program has it right now. The lock ends with the program, however it ends.
    pub is_held: bool,
}

impl NotebookFile {
    /// Open it, or make a new one, and take it for this program alone. The text is the newest one that
    /// was written completely. An error of the kind `WouldBlock`: another program still has it after this time.
    /// Without any waiting, a quick start after a sudden end could be refused.
    pub fn open(path: &Path, busy: Duration) -> Result<(Self, Option<Vec<u8>>)> {
        let (begun, busy) = (Instant::now(), busy.max(A_GLANCE));
        loop {
            // Only its owner can read it.
            let file = OpenOptions::new().read(true).write(true).create(true).truncate(false).mode(0o600).open(path)?;
            if !system::lock(&file) {
                if begun.elapsed() >= busy {
                    return Err(Error::new(ErrorKind::WouldBlock, "another program uses these notes"));
                }
                std::thread::sleep(Duration::from_millis(5));
                continue;
            }
            // Somebody may have put another file in its place just now. Then this one is not ours.
            if system::is_at(&file, path) {
                let mut book = Self { path: path.into(), file, newest: 0 };
                let text = book.newest()?;
                book.take_the_place()?;
                return Ok((book, text));
            }
        }
    }

    /// Only have a look at it, also while another program writes.
    pub fn read(path: &Path) -> Result<Seen> {
        match File::open(path) {
            Ok(file) => {
                // This comes first. Whoever ends writes a goodbye and only then lets go.
                let is_held = !system::share(&file);
                system::unlock(&file);
                Ok(Seen { text: Self { path: path.into(), file, newest: 0 }.newest()?, is_held })
            }
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(Seen { text: None, is_held: false }),
            Err(error) => Err(error),
        }
    }
    /// The same file, and it takes nothing.
    #[cfg(test)]
    pub fn held(path: &Path, held: bool) -> Self {
        let mut book = Self { path: path.into(), file: OpenOptions::new().read(true).write(!held).open(path).unwrap(), newest: 0 };
        book.newest().unwrap();
        book
    }
    fn newest(&mut self) -> Result<Option<Vec<u8>>> {
        let mut found = None;
        for place in 0..2 {
            if let Some((number, text)) = self.page(place)
                && number > self.newest
            {
                (self.newest, found) = (number, Some(text));
            }
        }
        Ok(found)
    }
    /// One of the two pages, if it is whole.
    fn page(&self, place: u64) -> Option<(u64, Vec<u8>)> {
        let mut head = [0; HEAD];
        self.file.read_exact_at(&mut head, place * PAGE as u64).ok()?;
        let [number, length, check] = [0, 8, 16].map(|at| u64::from_le_bytes(head[at..at + 8].try_into().expect("eight of them")));
        let mut text = vec![0; usize::try_from(length).ok().filter(|n| *n <= PAGE - HEAD)?];
        self.file.read_exact_at(&mut text, place * PAGE as u64 + HEAD as u64).ok()?;
        (number > 0 && check == checksum([&head[..16], &text])).then_some((number, text))
    }

    /// Write real zeros, so the disk has given the place away.
    fn take_the_place(&mut self) -> Result<()> {
        let (whole, mut at) = (2 * PAGE as u64, self.file.metadata()?.len());
        let zeros = vec![0; 64 * 1024];
        while at < whole {
            let part = zeros.len().min((whole - at) as usize);
            self.file.write_all_at(&zeros[..part], at)?;
            at += part as u64;
        }
        self.file.flush()
    }

    /// `false`: somebody deleted it, or put another one there.
    pub fn is_there(&self) -> bool {
        system::is_at(&self.file, &self.path)
    }
    /// The text for this page must fit: at most [`Self::MOST`] bytes. When its file is not there any more, it goes into the one that
    /// is there now, or into a new one. An error of the kind `WouldBlock`: another program was faster, and has it now.
    pub fn write(&mut self, text: &[u8]) -> Result<()> {
        if text.len() > Self::MOST {
            return Err(Error::new(ErrorKind::FileTooLarge, "these notes are too long"));
        }
        if !self.is_there() {
            let (mut now, _) = Self::open(&self.path, Duration::ZERO)?;
            // Ours is newer than whatever stands in it.
            now.newest = now.newest.max(self.newest);
            *self = now;
        }
        let number = self.newest + 1;
        let mut page = Vec::with_capacity(HEAD + text.len());
        page.extend(number.to_le_bytes());
        page.extend((text.len() as u64).to_le_bytes());
        page.extend(checksum([&page[..], text]).to_le_bytes());
        page.extend(text);
        self.file.write_all_at(&page, number % 2 * PAGE as u64)?;
        self.newest = number;
        Ok(())
    }
    pub const MOST: usize = PAGE - HEAD;
}

impl Drop for NotebookFile {
    fn drop(&mut self) {
        system::unlock(&self.file);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scratch::Scratch;

    #[test]
    fn the_newest_whole_page_counts() {
        let folder = Scratch::new("notebook");
        let path = folder.path("notes");
        let (mut book, text) = NotebookFile::open(&path, Duration::ZERO).unwrap();
        assert_eq!(text, None);
        for n in 1..=5 {
            book.write(format!("page {n}").as_bytes()).unwrap();
        }
        assert_eq!(NotebookFile::open(&path, Duration::ZERO).err().unwrap().kind(), ErrorKind::WouldBlock, "only one program");
        // The next write is cut off in the middle: the number is new, the text is still the old one.
        book.file.write_all_at(&6u64.to_le_bytes(), 0).unwrap();
        drop(book);
        let (mut book, text) = NotebookFile::open(&path, Duration::ZERO).unwrap();
        assert_eq!(text.unwrap(), b"page 5");
        book.write(b"page 6").unwrap();
        drop(book);
        assert_eq!(NotebookFile::open(&path, Duration::ZERO).unwrap().1.unwrap(), b"page 6");
    }

    /// Finding: somebody deleted it while the loop was running. The loop wrote into the deleted file, so `health` said that nobody looks,
    /// and a second program could start.
    #[test]
    fn whoever_deletes_it_gets_it_back_with_the_next_word() {
        let folder = Scratch::new("deleted");
        let (path, old) = (folder.path("notes"), folder.path("old"));
        let read = || NotebookFile::read(&path).unwrap().text.map(|text| String::from_utf8(text).unwrap());
        let (mut book, _) = NotebookFile::open(&path, Duration::ZERO).unwrap();
        book.write(b"one").unwrap();
        book.write(b"two").unwrap();
        std::fs::copy(&path, &old).unwrap();
        std::fs::remove_file(&path).unwrap();
        assert_eq!((book.is_there(), read()), (false, None));
        book.write(b"three").unwrap();
        assert_eq!((book.is_there(), read().as_deref()), (true, Some("three")));
        assert_eq!(NotebookFile::open(&path, Duration::ZERO).err().unwrap().kind(), ErrorKind::WouldBlock, "it is ours again");
        // An old copy comes back. It was written more often than the new one, and still ours is right.
        std::fs::rename(&old, &path).unwrap();
        assert_eq!(read().as_deref(), Some("two"));
        book.write(b"four").unwrap();
        assert_eq!(read().as_deref(), Some("four"));
        // Another program is faster. Then it is not ours any more, and what stands in it stays.
        std::fs::remove_file(&path).unwrap();
        let (mut theirs, _) = NotebookFile::open(&path, Duration::ZERO).unwrap();
        theirs.write(b"theirs").unwrap();
        assert_eq!(book.write(b"five").err().unwrap().kind(), ErrorKind::WouldBlock);
        assert_eq!((book.is_there(), read().as_deref()), (false, Some("theirs")));
    }

    /// Finding: after a sudden end only the time told that a program was gone.
    #[test]
    fn whoever_only_looks_sees_who_has_it_and_is_in_nobodys_way() {
        let folder = Scratch::new("glance");
        let path = folder.path("notes");
        let is_held = || NotebookFile::read(&path).unwrap().is_held;
        assert!(!is_held(), "there is nothing yet");
        let (book, _) = NotebookFile::open(&path, Duration::ZERO).unwrap();
        assert!(is_held() && is_held());
        drop(book);
        assert!(!is_held());
        // Somebody else asks at the same moment. Nobody takes him for our program, and a start gives him the time to be done.
        let other = File::open(&path).unwrap();
        assert!(system::share(&other) && !is_held());
        let begun = Instant::now();
        assert!(NotebookFile::open(&path, Duration::ZERO).is_err() && begun.elapsed() >= A_GLANCE);
        system::unlock(&other);
        assert!(NotebookFile::open(&path, Duration::ZERO).is_ok());
    }

    #[test]
    fn it_never_grows() {
        let folder = Scratch::new("size");
        let (mut book, _) = NotebookFile::open(&folder.path("notes"), Duration::ZERO).unwrap();
        let size = || std::fs::metadata(folder.path("notes")).unwrap().len();
        assert_eq!(size(), 2 * PAGE as u64);
        book.write(&vec![b'x'; NotebookFile::MOST]).unwrap();
        book.write(&vec![b'x'; NotebookFile::MOST]).unwrap();
        assert!(book.write(&vec![b'x'; NotebookFile::MOST + 1]).is_err());
        assert_eq!(size(), 2 * PAGE as u64);
    }

    /// Finding: right after the end of the program the next start was refused now and then.
    #[test]
    fn whoever_ends_leaves_no_lock_behind() {
        let folder = Scratch::new("unlock");
        let path = folder.path("notes");
        let (book, _) = NotebookFile::open(&path, Duration::ZERO).unwrap();
        // This is what a script has while it is being started.
        let copy = book.file.try_clone().unwrap();
        drop(book);
        let (two, _) = NotebookFile::open(&path, Duration::ZERO).unwrap();
        // The program was killed, so nobody gave the lock back. It ends with the last copy.
        let copy_of_two = two.file.try_clone().unwrap();
        std::mem::forget(two);
        assert!(NotebookFile::open(&path, Duration::ZERO).is_err());
        drop(copy);
        // The first file of `two` stays open for good here, so only giving the lock back helps.
        let later = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(50));
            system::unlock(&copy_of_two);
        });
        assert!(NotebookFile::open(&path, Duration::from_secs(20)).is_ok());
        later.join().unwrap();
    }
}
