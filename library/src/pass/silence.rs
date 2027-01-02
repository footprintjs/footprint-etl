//! What is known about one script when it does not come. Before anybody blames it, our own door and our own folder are asked.
use super::journal::{Copy, copies, copies_of, takes_a_note};
use super::opening::{Is, Opened};
use super::rounds::Rhythm;
use crate::ask::Failure;
use crate::time::Time;
use std::fs;
use std::io::{ErrorKind, Write};
use std::path::PathBuf;
use std::sync::Arc;

/// One script at the door, for whoever only reads.
#[derive(Clone)]
pub struct AtTheDoor {
    /// Where the door writes its notes.
    pub folder: PathBuf,
    pub script: String,
    pub rhythm: Rhythm,
    pub time: Arc<dyn Time>,
}
impl AtTheDoor {
    /// What the clock on the wall shows, in thousandths of a second.
    pub fn now(&self) -> i64 {
        self.time.clocks().wall
    }
    /// The oldest first. It may never have come so far.
    pub fn copies(&self) -> std::io::Result<Vec<Copy>> {
        match copies(&copies_of(&self.folder, &self.script)) {
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(vec![]),
            all => all,
        }
    }
    /// It has never come, as far as we know.
    pub fn never_came(&self) -> Failure {
        let door = Opened::of(&self.folder);
        // It has the same time as somebody who came when the door opened with its name for the first time.
        match door.expected(&self.script).filter(|since| self.is_late(*since)) {
            Some(since) => self.ours(&door, since).unwrap_or(Failure::NeverCame),
            None if door.is == Is::Closed => Failure::DoorClosed,
            None => Failure::NothingYet,
        }
    }
    /// So long after this it should have come again.
    pub fn is_late(&self, last: i64) -> bool {
        self.now() - last > self.rhythm.oldest()
    }
    /// It came last at this time. Nothing: it is not late, or it is its own doing.
    pub fn is_our_doing(&self, last: i64) -> Option<Failure> {
        self.is_late(last).then(|| self.ours(&Opened::of(&self.folder), last))?
    }
    fn ours(&self, door: &Opened, last: i64) -> Option<Failure> {
        if let Is::Hidden(code) = door.is {
            return Some(Failure::NotNoted { code: Some(code) });
        }
        // Without a place to write its signs of life cannot be seen either.
        if door.is == Is::Open
            && door.is_silent(self.now())
            && let Some(cannot) = self.cannot_keep()
        {
            return Some(cannot);
        }
        // Only the time in which the door was closed excuses anybody. Who was late before that stays late.
        let now = self.now();
        if now - last - door.was_closed(last, now) <= self.rhythm.oldest() {
            return Some(Failure::DoorClosed);
        }
        self.cannot_keep()
    }
    /// Could the door write something down here: its copies, its own signs of life, and its notes? Nobody knows that without trying it.
    pub fn cannot_keep(&self) -> Option<Failure> {
        let tries = |folder: PathBuf| {
            let path = folder.join(".try");
            let end = fs::File::create(&path).and_then(|mut file| file.write_all(&[0; 4096]));
            let _ = fs::remove_file(path);
            end
        };
        let end = tries(self.folder.join("copies")).and_then(|()| tries(self.folder.clone())).and_then(|()| takes_a_note(&self.folder));
        end.err().map(|error| Failure::NotNoted { code: Some(error.raw_os_error().unwrap_or(0).into()) })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pass::Journal;
    use crate::scratch::{Scratch, StandsStill};
    use std::os::unix::fs::PermissionsExt;

    struct Stage(Scratch);
    impl Stage {
        /// The door is open from then until then, with this script.
        fn opens(&self, from: i64, until: i64) -> Journal {
            let journal = Journal::open(&self.0.path("p"), 1000, &[("disks".into(), Rhythm::every(10_000))]).unwrap();
            journal.begin(from);
            (from..until).step_by(4_000).chain([until]).for_each(|now| journal.tend(now, now == until));
            journal
        }
        fn at(&self, now: i64) -> AtTheDoor {
            AtTheDoor { folder: self.0.path("p"), script: "disks".into(), rhythm: Rhythm::every(10_000), time: StandsStill::at(now) }
        }
    }

    #[test]
    fn our_own_door_and_folder_are_asked_before_a_script_is_blamed() {
        let stage = Stage(Scratch::new("silence"));
        assert_eq!(stage.at(0).never_came(), Failure::DoorClosed);
        let journal = stage.opens(0, 31_001);
        // It came at 1000, and it is late after 30 seconds.
        assert_eq!([31_000, 31_001].map(|now| stage.at(now).is_our_doing(1000)), [None, None], "the door is open, so it is its own doing");
        let copies = stage.0.path("p/copies");
        fs::set_permissions(&copies, fs::Permissions::from_mode(0o500)).unwrap();
        let refused = stage.at(31_001).is_our_doing(1000);
        fs::set_permissions(&copies, fs::Permissions::from_mode(0o700)).unwrap();
        assert_eq!(refused, Some(Failure::NotNoted { code: Some(13) }));
        assert_eq!(fs::read_dir(&copies).unwrap().count(), 0);
        let lock = stage.0.path("p/lock");
        fs::set_permissions(&lock, fs::Permissions::from_mode(0o000)).unwrap();
        assert_eq!([stage.at(31_001).is_our_doing(1000), Some(stage.at(31_001).never_came())], [refused; 2], "nobody can see whether it is open");
        fs::set_permissions(lock, fs::Permissions::from_mode(0o600)).unwrap();
        drop(journal);
    }

    /// Our look can come sooner than the first sign of life after that.
    #[test]
    fn right_after_the_computer_slept_nobody_is_blamed() {
        let stage = Stage(Scratch::new("silence-slept"));
        let _journal = stage.opens(0, 40_000);
        assert_eq!([39_000, 9_000].map(|last| stage.at(90_000).is_our_doing(last)), [Some(Failure::DoorClosed), None], "who was late before stays late");
        // Or is there only no place for its signs?
        let copies = stage.0.path("p/copies");
        fs::set_permissions(&copies, fs::Permissions::from_mode(0o500)).unwrap();
        let says = stage.at(90_000).is_our_doing(39_000);
        fs::set_permissions(&copies, fs::Permissions::from_mode(0o700)).unwrap();
        assert_eq!(says, Some(Failure::NotNoted { code: Some(13) }));
    }

    /// A full disk makes a file and takes nothing for it. So it really has to write something.
    #[test]
    fn whoever_tries_writes_as_much_as_a_note_needs() {
        let stage = Stage(Scratch::new("silence-try"));
        let _journal = stage.opens(0, 10);
        let (way, path) = (stage.0.path("way"), stage.0.path("p/copies/.try"));
        assert!(std::process::Command::new("mkfifo").arg(&way).status().unwrap().success());
        std::os::unix::fs::symlink(&way, path).unwrap();
        let came = std::thread::spawn(move || fs::read(way).unwrap().len());
        assert_eq!((stage.at(10).cannot_keep(), came.join().unwrap()), (None, 4096));
    }

    /// The copies work, and the door cannot write its signs of life. Then it is not the sleep of a computer.
    #[test]
    fn a_door_that_cannot_sign_was_not_closed() {
        let stage = Stage(Scratch::new("silence-sign"));
        let _journal = stage.opens(0, 10);
        let mode = |mode| fs::set_permissions(stage.0.path("p"), fs::Permissions::from_mode(mode)).unwrap();
        mode(0o500);
        let says = (stage.at(10).cannot_keep(), stage.at(60_000).is_our_doing(10));
        mode(0o700);
        let refused = Some(Failure::NotNoted { code: Some(13) });
        assert_eq!(says, (refused.clone(), refused));
    }

    #[test]
    fn notes_that_nobody_can_write_are_our_own_doing() {
        let stage = Stage(Scratch::new("silence-notes"));
        let _journal = stage.opens(0, 10);
        let notes = stage.0.path("p/passes.jsonl");
        let mode = |mode| fs::set_permissions(&notes, fs::Permissions::from_mode(mode)).unwrap();
        mode(0o400);
        let says = stage.at(10).cannot_keep();
        mode(0o600);
        assert_eq!((says, stage.at(10).cannot_keep()), (Some(Failure::NotNoted { code: Some(13) }), None));
        fs::remove_file(&notes).unwrap();
        assert_eq!(stage.at(10).cannot_keep(), None, "nobody has needed them so far");
        assert!(!notes.exists(), "whoever only asks makes none");
    }

    /// This file takes nothing, like a disk that is full. Only Linux has it.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_full_disk_is_noticed() {
        let stage = Stage(Scratch::new("silence-full"));
        let _journal = stage.opens(0, 31_001);
        std::os::unix::fs::symlink("/dev/full", stage.0.path("p/copies/.try")).unwrap();
        assert_eq!(stage.at(31_001).is_our_doing(1000), Some(Failure::NotNoted { code: Some(28) }));
    }

    #[test]
    fn a_closed_door_excuses_only_for_as_long_as_it_was_closed() {
        let stage = Stage(Scratch::new("silence-closed"));
        drop(stage.opens(0, 20_000));
        // It came at 15 seconds, and 5 seconds later the door closed. So it is not late before 25 more seconds with an open door.
        assert_eq!([45_000, 45_001, 900_000].map(|now| stage.at(now).is_our_doing(15_000)), [None, Some(Failure::DoorClosed), Some(Failure::DoorClosed)]);
        let journal = stage.opens(1_000_000, 1_060_000);
        assert_eq!([1_025_000, 1_025_001].map(|now| stage.at(now).is_our_doing(15_000)), [Some(Failure::DoorClosed), None]);
        // Somebody starts us again and again. That is no excuse for anybody who was late before.
        drop(journal);
        let journal = stage.opens(1_060_400, 1_061_000);
        assert_eq!(stage.at(1_061_000).is_our_doing(1_010_000), None);
        drop(journal);
        assert_eq!(stage.at(1_070_000).is_our_doing(1_010_000), None);
    }

    /// Its address can be wrong. Nobody would ever hear of it.
    #[test]
    fn whoever_never_comes_is_late_after_his_time() {
        let stage = Stage(Scratch::new("silence-never"));
        let journal = stage.opens(5_000, 35_001);
        assert_eq!([35_000, 35_001].map(|now| stage.at(now).never_came()), [Failure::NothingYet, Failure::NeverCame]);
        drop(journal);
        assert_eq!(stage.at(35_002).never_came(), Failure::NeverCame);
        let other = AtTheDoor { script: "other".into(), ..stage.at(900_000) };
        assert_eq!(other.never_came(), Failure::DoorClosed);
    }
}
