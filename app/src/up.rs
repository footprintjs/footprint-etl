//! Everything at once: the door, the looks and the screen. Each is a program of its own, so when one of them breaks, the others go
//! on, and it is started again.
use crate::Kit;
use crate::screen::begin_the_loop;
use crate::settings;
use std::io::Read;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

/// The word after the settings that says: somebody holds us, and we end with him.
pub const HELD: &str = "held";
/// When it breaks at once again and again, it gets more and more time in between, and at most this much.
const MOST_PAUSE: Duration = Duration::from_secs(10);
/// So long they get to end well. The door needs the most.
const PATIENCE: Duration = Duration::from_secs(25);

struct One {
    name: &'static str,
    child: Option<Child>,
    begun: Instant,
    pause: Duration,
    next: Instant,
}

pub fn up(kit: &Kit, settings: &Path) -> Result<(), String> {
    let wanted = settings::wanted(kit, settings)?;
    let own = std::env::current_exe().map_err(|e| format!("our own program is not found: {}", e.kind()))?;
    let stop = footprint_etl::door::system::listen_for_the_end();
    let lines = begin_the_loop();
    if let Err(why) = settings::read(kit, settings) {
        lines.say(format_args!("{why}\nUntil this is repaired there are no facts and no page. The door does not need it."));
    }
    // The door first. All the rest can wait.
    let names = [("pass", wanted.pass.is_some()), ("run", true), ("show", wanted.show)];
    let now = Instant::now();
    let mut all: Vec<One> = names.into_iter().filter(|(_, is_wanted)| *is_wanted).map(|(name, _)| One { name, child: None, begun: now, pause: Duration::ZERO, next: now }).collect();
    while !stop.load(Ordering::Relaxed) {
        for one in &mut all {
            one.look(&own, settings, &|line| lines.say(line));
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    // To let go of them is the wish to end.
    all.iter_mut().filter_map(|one| one.child.as_mut()).for_each(|child| drop(child.stdin.take()));
    let end = Instant::now() + PATIENCE;
    for child in all.iter_mut().filter_map(|one| one.child.as_mut()) {
        while matches!(child.try_wait(), Ok(None)) && Instant::now() < end {
            std::thread::sleep(Duration::from_millis(20));
        }
        let _ = child.kill();
        let _ = child.wait();
    }
    lines.say("All of it has ended.");
    lines.end();
    Ok(())
}
impl One {
    fn look(&mut self, own: &Path, settings: &Path, say: &dyn Fn(String)) {
        if let Some(child) = &mut self.child {
            let Ok(Some(end)) = child.try_wait() else { return };
            self.child = None;
            if self.begun.elapsed() > Duration::from_secs(60) {
                self.pause = Duration::ZERO;
            }
            self.next = Instant::now() + self.pause;
            say(format!("{:?} has ended ({end}). It begins again.", self.name));
            self.pause = (self.pause * 2).clamp(Duration::from_secs(1), MOST_PAUSE);
        }
        if Instant::now() < self.next {
            return;
        }
        let mut program = Command::new(own);
        program.arg(self.name).arg(settings).arg(HELD).stdin(Stdio::piped());
        self.begun = Instant::now();
        match program.spawn() {
            Ok(child) => self.child = Some(child),
            Err(error) => {
                self.next = self.begun + MOST_PAUSE;
                say(format!("{:?} cannot begin: {}", self.name, error.kind()));
            }
        }
    }
}

/// For the one who is held: when nobody holds it any more, it is as if somebody had asked it to end. However the other one ended.
pub fn end_when_let_go(stop: &'static AtomicBool) {
    let wait = move || {
        let mut nothing = [0; 64];
        while !matches!(std::io::stdin().read(&mut nothing), Ok(0) | Err(_)) {}
        stop.store(true, Ordering::Relaxed);
    };
    // Without it we only end when somebody asks for it.
    let _ = std::thread::Builder::new().name("held".into()).spawn(wait);
}
