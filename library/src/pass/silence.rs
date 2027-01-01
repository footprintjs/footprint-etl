//! What is known about one script when it does not come. Before anybody blames it, our own door and our own folder are asked.
use super::journal::{Copy, copies, copies_of, open_since};
use super::rounds::Rhythm;
use crate::ask::Failure;
use crate::time::Time;
use std::fs;
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};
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
        if open_since(&self.folder).is_some() { Failure::NothingYet } else { Failure::DoorClosed }
    }
    /// It came last at this time. Nothing: it is not late, or it is its own doing.
    pub fn is_our_doing(&self, last: i64) -> Option<Failure> {
        let now = self.now();
        if now - last <= self.rhythm.oldest() {
            return None;
        }
        // After the door has opened again, the script needs its time until it comes.
        if open_since(&self.folder).is_none_or(|since| since > last && now - since <= self.rhythm.oldest()) {
            return Some(Failure::DoorClosed);
        }
        can_keep(&self.folder).err().map(|code| Failure::NotNoted { code })
    }
}
/// Could the door keep a copy here? Nobody knows that without trying it.
fn can_keep(folder: &Path) -> Result<(), i64> {
    let path = folder.join("copies").join(".try");
    let end = fs::File::create(&path).and_then(|mut file| file.write_all(&[0; 4096]));
    let _ = fs::remove_file(path);
    end.map_err(|error| error.raw_os_error().unwrap_or(0).into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pass::Journal;
    use crate::scratch::{Scratch, StandsStill};
    use std::os::unix::fs::PermissionsExt;

    #[test]
    fn our_own_door_and_folder_are_asked_before_a_script_is_blamed() {
        let folder = Scratch::new("silence");
        let of = |now: i64| AtTheDoor { folder: folder.path("p"), script: "disks".into(), rhythm: Rhythm(10_000), time: StandsStill::at(now) };
        let journal = Journal::open(&folder.path("p"), 1000, &[]).unwrap();
        journal.begin(0);
        // It came at 1000, and it is late after 30 seconds.
        assert_eq!(of(31_000).never_came(), Failure::NothingYet);
        assert_eq!(of(31_000).is_our_doing(1000), None);
        assert_eq!(of(31_001).is_our_doing(1000), None, "the door is open, so it is its own doing");
        let copies = folder.path("p/copies");
        fs::set_permissions(&copies, fs::Permissions::from_mode(0o500)).unwrap();
        let refused = of(31_001).is_our_doing(1000);
        fs::set_permissions(&copies, fs::Permissions::from_mode(0o700)).unwrap();
        assert_eq!(refused, Some(Failure::NotNoted { code: 13 }));
        assert_eq!(fs::read_dir(&copies).unwrap().count(), 0);
        drop(journal);
        assert_eq!(of(31_000).never_came(), Failure::DoorClosed);
        assert_eq!([31_000, 31_001].map(|now| of(now).is_our_doing(1000)), [None, Some(Failure::DoorClosed)]);
        // It opened again at 50 seconds. Until 80 the script may still be on its way.
        let journal = Journal::open(&folder.path("p"), 1000, &[]).unwrap();
        journal.begin(50_000);
        assert_eq!([80_000, 80_001].map(|now| of(now).is_our_doing(1000)), [Some(Failure::DoorClosed), None]);
    }
}
