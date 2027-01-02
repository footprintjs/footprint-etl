//! The screen. The loop can do without it: when its window is closed or stands still, the looks go on. For a question the
//! answer is all that counts, so whoever does not get it has to hear that.
use std::fmt::Display;
use std::io::{ErrorKind, Write, stderr, stdout};
use std::sync::OnceLock;
use std::sync::mpsc::{Sender, SyncSender, channel, sync_channel};
use std::time::Duration;

/// Why a command did not work.
pub fn trouble(line: impl Display) {
    let _ = writeln!(stderr(), "{line}");
}
/// The answer of a command, or a part of it.
pub fn answer(text: impl Display) -> Result<(), String> {
    write(stdout(), text)
}
/// Text from outside. Signs that would steer the screen, turn the direction of writing, or that nobody can see are shown, and it does not
/// follow them.
pub fn visible(text: &str) -> String {
    let is_unseen = |sign| matches!(sign, '\u{ad}' | '\u{61c}' | '\u{180e}' | '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{feff}' | '\u{fff9}'..='\u{fffb}');
    text.chars().map(|sign| if sign.is_control() || is_unseen(sign) { sign.escape_default().to_string() } else { sign.to_string() }).collect()
}
fn write(mut to: impl Write, text: impl Display) -> Result<(), String> {
    match writeln!(to, "{text}").and_then(|()| to.flush()) {
        // Whoever reads it has had enough, as `head -1` does.
        Err(error) if error.kind() != ErrorKind::BrokenPipe => Err(format!("the answer cannot be written: {}", error.kind())),
        _ => Ok(()),
    }
}

/// As long as the loop runs. Whatever crashes in it is told here, too.
static LOOP: OnceLock<Lines> = OnceLock::new();
/// From now on nobody waits for the screen any more.
pub fn begin_the_loop() -> &'static Lines {
    LOOP.get_or_init(|| Lines::to(stdout()))
}
/// The place of a crash.
pub fn crashed(place: &str) {
    match LOOP.get() {
        Some(lines) => lines.say(place),
        None => trouble(place),
    }
}

/// The lines of the loop. A thread of their own writes them, so a screen that stands still (Ctrl-S) holds up nobody. A line for
/// which there is no room is dropped.
pub struct Lines(SyncSender<Next>);
enum Next {
    Line(String),
    /// All lines before this one are written.
    Reached(Sender<()>),
}
impl Lines {
    fn to(mut screen: impl Write + Send + 'static) -> Self {
        let (to, lines) = sync_channel(100);
        // Without the thread the lines go nowhere, and the looks go on all the same.
        let _ = std::thread::Builder::new().name("screen".into()).spawn(move || {
            for next in lines {
                let _ = match next {
                    Next::Line(line) => writeln!(screen, "{line}").is_ok(),
                    Next::Reached(tell) => tell.send(()).is_ok(),
                };
            }
        });
        Self(to)
    }
    pub fn say(&self, line: impl Display) {
        let _ = self.0.try_send(Next::Line(line.to_string()));
    }
    /// The last lines get a moment, and not more.
    pub fn end(&self) {
        let (tell, reached) = channel();
        if self.0.try_send(Next::Reached(tell)).is_ok() {
            let _ = reached.recv_timeout(Duration::from_secs(1));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};
    use std::time::Instant;

    /// It takes nothing, for this reason.
    struct Broken(ErrorKind);
    impl Write for Broken {
        fn write(&mut self, _: &[u8]) -> std::io::Result<usize> {
            Err(self.0.into())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    /// It keeps what it gets, as long as nobody holds it.
    #[derive(Clone, Default)]
    struct Screen(Arc<Mutex<Vec<u8>>>);
    impl Write for Screen {
        fn write(&mut self, text: &[u8]) -> std::io::Result<usize> {
            self.0.lock().unwrap().write(text)
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn an_answer_that_cannot_be_written_is_no_answer_but_a_reader_may_have_had_enough() {
        assert_eq!(write(Broken(ErrorKind::BrokenPipe), 1), Ok(()));
        assert_eq!(write(Broken(ErrorKind::StorageFull), 1), Err("the answer cannot be written: no storage space".into()));
        let mut text = vec![];
        assert_eq!((write(&mut text, 12), text), (Ok(()), b"12\n".to_vec()));
    }

    #[test]
    fn a_screen_that_stands_still_holds_up_nobody_and_the_last_lines_come_when_it_goes_on() {
        let screen = Screen::default();
        let lines = Lines::to(screen.clone());
        lines.say(1);
        lines.end();
        assert_eq!(*screen.0.lock().unwrap(), b"1\n");
        let held = screen.0.lock().unwrap();
        let begun = Instant::now();
        (0..1000).for_each(|n| lines.say(n));
        lines.end();
        assert!(begun.elapsed() < Duration::from_secs(5));
        drop(held);
        // The first 100 found room, and one more if the thread had taken a line already. The others were dropped.
        let begun = Instant::now();
        let has_line_99 = || String::from_utf8_lossy(&screen.0.lock().unwrap()).contains("\n98\n99\n");
        while !has_line_99() {
            assert!(begun.elapsed() < Duration::from_secs(30));
        }
    }

    #[test]
    #[ignore = "it crashes for the check below"]
    fn it_crashes() {
        footprint_etl::crash_quietly(crashed);
        assert!(std::panic::catch_unwind(|| panic!("password=123")).is_err());
    }
    #[test]
    fn a_crash_that_was_caught_ends_nothing_also_when_nobody_can_see_the_screen() {
        let (nobody, screen) = std::io::pipe().unwrap();
        drop(nobody);
        let mut one = std::process::Command::new(std::env::current_exe().unwrap());
        one.args(["--ignored", "--exact", "--nocapture", "screen::tests::it_crashes"]);
        assert!(one.stderr(screen).output().unwrap().status.success());
    }
}
