//! A program of the app: how it is started, and that nothing of it is left afterwards.
//!
//! For that this program of ours has to hear how each of them ended. So nobody in it may ignore the end of its children (SIGCHLD).
//! With that nothing is started, and the reason is `not_started` with the code 10. `door::system::hear_the_children` puts it right.
//! And nobody else may wait for just any child, because that takes the end of ours away.
use crate::door::system::{self, OneChild};
use std::collections::BTreeMap;
use std::io::Read;
use std::os::unix::process::CommandExt;
use std::path::PathBuf;
use std::process::{Child, ChildStdout, Command, ExitStatus, Stdio};
use std::time::{Duration, Instant};

/// It has no `Debug` on purpose: its settings can hold a password.
#[derive(Clone, PartialEq, Eq, Default)]
pub struct Program {
    /// The program and its words.
    pub command: Vec<String>,
    pub folder: PathBuf,
    /// All the settings that it gets. Our own are not passed on.
    pub settings: BTreeMap<String, String>,
}
impl Program {
    /// Start it in a group of its own. What it says to the error output goes nowhere, because it can hold
    /// anything. The error is the number that the system gave.
    pub(super) fn start(&self, says: Stdio, hears: Stdio) -> Result<Running, i64> {
        self.start_with(says, hears, Stdio::null())
    }
    /// `second`: what it finds at its error output. That can also be something for it to read.
    pub(crate) fn start_with(&self, says: Stdio, hears: Stdio, second: Stdio) -> Result<Running, i64> {
        if !system::hears_its_children() {
            // The number of the system for "no such child". That is what it would say as soon as we ask how it ended.
            return Err(10);
        }
        let (program, words) = self.command.split_first().ok_or(2)?;
        let mut command = Command::new(program);
        command.args(words).current_dir(&self.folder).env_clear().envs(&self.settings).process_group(0);
        command.stdin(hears).stdout(says).stderr(second);
        command.spawn().map(|child| Running { child, ended: None }).map_err(|error| error.raw_os_error().unwrap_or(0).into())
    }
}

/// When this goes, everything that the program started goes with it, unless that moved into a session of its own.
pub(crate) struct Running {
    pub child: Child,
    ended: Option<Ended>,
}
/// How it ended. Without a status nobody knows: somebody else in our program waited for it.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Ended(Option<ExitStatus>);
impl Ended {
    pub fn well(self) -> bool {
        self.0.is_some_and(|status| status.success())
    }
    pub fn code(self) -> Option<i32> {
        self.0.and_then(|status| status.code())
    }
}
impl Drop for Running {
    fn drop(&mut self) {
        self.close();
    }
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Cut {
    TooLate,
    TooLong,
}
/// What a program said.
#[derive(PartialEq, Eq, Default, Debug)]
pub(crate) struct Heard {
    pub text: Vec<u8>,
    /// The last line was not whole, so it is not here. Whoever wrote it may have been in the middle of a number.
    pub is_cut: bool,
}
impl Running {
    /// All that it says. That is over when nobody holds its output open any more.
    ///
    /// Something that it started may do so for ever, although the program itself has ended long ago. Then all whole lines that came
    /// until `end` are what it said. There is no thread that waits for it, so none can be left behind.
    pub fn hear(&mut self, end: Instant, most: usize) -> Result<Heard, Cut> {
        self.hear_until(&mut || end, most)
    }
    /// The same, when the end can come nearer meanwhile. It is asked for at least once a second.
    pub fn hear_until(&mut self, end: &mut dyn FnMut() -> Instant, most: usize) -> Result<Heard, Cut> {
        let Some(mut out): Option<ChildStdout> = self.child.stdout.take() else { return Ok(Heard::default()) };
        let (mut text, mut part) = (vec![], vec![0; 64 * 1024]);
        loop {
            let rest = end().saturating_duration_since(Instant::now());
            if rest.is_zero() {
                if system::child(self.child.id()) == OneChild::Runs {
                    return Err(Cut::TooLate);
                }
                let whole = text.iter().rposition(|byte| *byte == b'\n').map_or(0, |at| at + 1);
                let is_cut = whole < text.len();
                text.truncate(whole);
                return Ok(Heard { text, is_cut });
            }
            if !system::has_something(&out, rest.min(Duration::from_secs(1))) {
                continue;
            }
            match out.read(&mut part) {
                Ok(0) => return Ok(Heard { text, is_cut: false }),
                Ok(n) => text.extend(&part[..n]),
                Err(error) if error.kind() == std::io::ErrorKind::Interrupted => (),
                Err(_) => return Ok(Heard { text, is_cut: false }),
            }
            if text.len() > most {
                return Err(Cut::TooLong);
            }
        }
    }
    /// How it ended. Nothing: it still runs. With the program ends everything that it started.
    pub fn end(&mut self, end: Instant) -> Option<Ended> {
        while self.ended.is_none() && system::child(self.child.id()) == OneChild::Runs {
            if Instant::now() >= end {
                return None;
            }
            std::thread::sleep(Duration::from_millis(2));
        }
        Some(self.close())
    }
    /// End whatever is left of it. First the group, then the waiting: afterwards its number can belong to somebody else.
    fn close(&mut self) -> Ended {
        if let Some(ended) = self.ended {
            return ended;
        }
        if system::child(self.child.id()) != OneChild::NotOurs {
            system::end_group(self.child.id());
        }
        let ended = Ended(self.child.wait().ok());
        self.ended = Some(ended);
        ended
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scratch::Scratch;

    fn start(folder: &Scratch, text: &str) -> Result<Running, i64> {
        let command = ["/bin/sh", "-c", text].map(Into::into).to_vec();
        Program { command, folder: folder.path(""), settings: BTreeMap::default() }.start(Stdio::null(), Stdio::null())
    }
    fn soon() -> Instant {
        Instant::now() + Duration::from_secs(5)
    }

    #[test]
    fn how_it_ended_is_known_and_asking_twice_changes_nothing() {
        let folder = Scratch::new("program");
        let mut running = start(&folder, "exit 7").unwrap();
        let mut ended = || running.end(soon()).map(|ended| (ended.well(), ended.code()));
        assert_eq!([ended(), ended()], [Some((false, Some(7))); 2]);
        assert!(start(&folder, "true").unwrap().end(soon()).unwrap().well());
        assert!(start(&folder, "sleep 5").unwrap().end(Instant::now()).is_none());
    }

    /// Some apps wait for any child that ends. Then nobody else learns how ours ended, and its number can belong to a stranger.
    #[test]
    fn when_somebody_else_waited_for_it_nobody_says_that_it_ended_well() {
        let folder = Scratch::new("program-taken");
        // What it started goes on in the same group. We cannot know that any more, so nobody ends it.
        let mut running = start(&folder, "(sleep 0.3; echo x > late) & exit 0").unwrap();
        while system::child(running.child.id()) == OneChild::Runs {
            std::thread::sleep(Duration::from_millis(2));
        }
        system::wait_for(running.child.id());
        assert_eq!(system::child(running.child.id()), OneChild::NotOurs);
        assert_eq!(running.end(soon()).map(|ended| (ended.well(), ended.code())), Some((false, None)));
        drop(running);
        let end = soon();
        while !folder.path("late").exists() {
            assert!(Instant::now() < end, "it was ended, although its number may belong to somebody else");
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    /// It changes the whole program that runs the checks. So this one gets a program of its own.
    #[test]
    fn when_nobody_would_hear_how_it_ended_nothing_is_started() {
        let name = "adapters::program::tests::in_a_program_that_ignores_its_children";
        let done = Command::new(std::env::current_exe().unwrap()).args(["--exact", name, "--ignored"]).output().unwrap();
        let said = String::from_utf8_lossy(&done.stdout);
        assert!(done.status.success() && said.contains("1 passed"), "{said}");
    }
    #[test]
    #[ignore = "only in a program of its own"]
    fn in_a_program_that_ignores_its_children() {
        let folder = Scratch::new("program-ignores");
        assert!(system::hears_its_children());
        system::ignore_the_children();
        assert!(!system::hears_its_children());
        assert_eq!(start(&folder, "echo x > here").err(), Some(10));
        assert!(!folder.path("here").exists());
        system::hear_the_children();
        assert!(start(&folder, "echo x > here").unwrap().end(soon()).unwrap().well());
    }
}
