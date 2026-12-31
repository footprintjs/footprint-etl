//! Messages through a program of the app, a mail program for example. It gets the message as one
//! line of JSON. When it ends well, the message is out.
//!
//! It can never hold up the looks: they wait only a short time for it. If it needs longer, it goes on by
//! itself, and the next look asks how it ended.
//!
//! No message is lost, but one can come twice: of a program that was cut off nobody knows how far it got. The second one has the
//! same `id`, so whoever gets it can leave it out.
use super::program::{Program, Running};
use crate::tell::{Message, Tell};
use std::io::Write;
use std::process::Stdio;
use std::sync::Mutex;
use std::time::{Duration, Instant};

pub struct TellProgram {
    pub program: Program,
    /// So long a look waits for it.
    pub wait: Duration,
    /// After this time it is ended, and that message is tried again. Whoever needed longer gets twice as long from then on, up to
    /// an hour. Otherwise a slow one would be cut off each time, and send the same message again and again.
    pub limit: Duration,
    /// After it failed, it is left alone this long, and each time twice as long, up to `longest`.
    pub rest: Duration,
    pub longest: Duration,
    state: Mutex<State>,
}
#[derive(Default)]
struct State {
    /// The message that is on its way.
    on_its_way: Option<(String, Running, Instant)>,
    failed: u32,
    not_before: Option<Instant>,
    /// So often it needed longer than it had. That stays, also after a message went out.
    cut: u32,
}
const HOUR: Duration = Duration::from_secs(3600);
impl TellProgram {
    pub fn new(program: Program, wait: Duration, limit: Duration) -> Self {
        let seconds = Duration::from_secs;
        Self { program, wait, limit, rest: seconds(10), longest: seconds(300), state: Mutex::default() }
    }
    fn begin(&self, message: &Message) -> Option<Running> {
        let mut running = self.program.start(Stdio::null(), Stdio::piped()).ok()?;
        let mut line = serde_json::to_vec(message).ok()?;
        line.push(b'\n');
        let mut to = running.child.stdin.take()?;
        // A program that does not listen would hold up whoever writes. This thread ends with the program at the latest.
        std::thread::Builder::new().name("tell".into()).spawn(move || drop(to.write_all(&line))).ok()?;
        Some(running)
    }
}
impl Tell for TellProgram {
    fn tell(&self, message: &Message) -> bool {
        let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        let now = Instant::now();
        // Another message is on its way? That one was dropped meanwhile.
        state.on_its_way.take_if(|(id, ..)| *id != message.id);
        if state.on_its_way.is_none() {
            if state.not_before.is_some_and(|not_before| now < not_before) {
                return false;
            }
            state.on_its_way = self.begin(message).map(|running| (message.id.clone(), running, now));
        }
        let mut cut = state.cut;
        if let Some((_, running, begun)) = &mut state.on_its_way {
            match running.end(now + self.wait) {
                Some(ended) if ended.well() => {
                    *state = State { cut, ..State::default() };
                    return true;
                }
                Some(_) => (),
                None if begun.elapsed() < twice(self.limit, cut, HOUR) => return false,
                None => cut += 1,
            }
        }
        let rest = twice(self.rest, state.failed, self.longest);
        *state = State { on_its_way: None, failed: state.failed + 1, not_before: Some(Instant::now() + rest), cut };
        false
    }
}

/// Twice as long for each time, and not longer than `most`.
fn twice(time: Duration, times: u32, most: Duration) -> Duration {
    time.saturating_mul(1 << times.min(16)).min(most.max(time))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scratch::Scratch;

    fn message(n: i64) -> Message {
        Message { id: format!("numbers_begins:{n}"), at: String::new(), text: "x".repeat(200_000), who: vec![], more: 0 }
    }
    fn teller(folder: &Scratch, text: &str) -> TellProgram {
        let program = Program { command: ["/bin/sh", "-c", text].map(Into::into).to_vec(), folder: folder.path(""), settings: Default::default() };
        TellProgram { rest: Duration::from_millis(100), ..TellProgram::new(program, Duration::from_millis(100), LIMIT) }
    }
    const LIMIT: Duration = Duration::from_millis(600);
    fn pause(ms: u64) {
        std::thread::sleep(Duration::from_millis(ms));
    }

    #[test]
    fn a_slow_program_goes_on_by_itself_and_the_message_goes_out_once() {
        let folder = Scratch::new("tell");
        // It ends when nobody holds it any more, however busy the computer is.
        let slow = TellProgram { limit: HOUR, ..teller(&folder, "/usr/bin/wc -c >> got; while [ -e hold ]; do /bin/sleep 0.02; done") };
        std::fs::write(folder.path("hold"), "").unwrap();
        assert!(!slow.tell(&message(1)));
        std::fs::remove_file(folder.path("hold")).unwrap();
        while !slow.tell(&message(1)) {}
        let got = std::fs::read_to_string(folder.path("got")).unwrap();
        assert_eq!(got.lines().count(), 1);
        assert!(got.trim().parse::<usize>().unwrap() > 200_000);
    }

    /// Finding: whoever needed longer than the limit was cut off each time. The same message went out again and again, and no other.
    #[test]
    fn whoever_needs_longer_than_the_limit_gets_more_time_and_is_not_cut_off_again() {
        let folder = Scratch::new("tell-slow");
        // It sends the message at once, and ends when nobody holds it any more.
        let slow = teller(&folder, "read id; echo \"$id\" | /usr/bin/cut -c1-23 >> got; while [ -e hold ]; do /bin/sleep 0.02; done");
        let got = || std::fs::read_to_string(folder.path("got")).unwrap_or_default().lines().map(str::to_owned).collect::<Vec<_>>();
        std::fs::write(folder.path("hold"), "").unwrap();
        while got().len() < 2 {
            assert!(!slow.tell(&message(1)));
        }
        std::fs::remove_file(folder.path("hold")).unwrap();
        while !slow.tell(&message(1)) {}
        assert_eq!(got(), [r#"{"id":"numbers_begins:1"#; 2], "nobody knows how far the first one got, so it came twice, with the same name");
        // The next message takes longer than the limit, too, and it comes once.
        std::fs::write(folder.path("hold"), "").unwrap();
        let begun = Instant::now();
        while begun.elapsed() < LIMIT * 3 / 2 {
            assert!(!slow.tell(&message(2)));
        }
        std::fs::remove_file(folder.path("hold")).unwrap();
        while !slow.tell(&message(2)) {}
        assert_eq!(got()[2..], [r#"{"id":"numbers_begins:2"#.to_owned()]);
        assert_eq!([0, 1, 5, 6, 99].map(|n| twice(Duration::from_secs(60), n, HOUR).as_secs()), [60, 120, 1920, 3600, 3600]);
    }

    /// The notebook had no more place for the first one, or it got lost. So the next message comes while the program still has that one.
    #[test]
    fn a_program_that_ends_well_has_sent_only_the_message_that_it_got() {
        let folder = Scratch::new("tell-other");
        let slow = teller(&folder, "read id; echo \"$id\" | /usr/bin/cut -c1-23 >> got; /bin/sleep 0.2; touch \"done\"");
        assert!(!slow.tell(&message(1)));
        while !folder.path("done").exists() {
            pause(10);
        }
        assert!(!slow.tell(&message(2)), "the first one has gone out, and nobody has the second one so far");
        while !slow.tell(&message(2)) {}
        let got = std::fs::read_to_string(folder.path("got")).unwrap();
        assert!(got.ends_with("{\"id\":\"numbers_begins:2\n"), "{got}");
    }

    #[test]
    fn a_program_that_fails_is_tried_again_less_and_less_often() {
        let folder = Scratch::new("tell-fails");
        let broken = teller(&folder, "echo x >> tried; exit 1");
        let begun = Instant::now();
        while begun.elapsed() < Duration::from_millis(900) {
            assert!(!broken.tell(&message(1)));
            pause(20);
        }
        // After 0, 100, 300 and 700 thousandths of a second, or a little later on a busy computer.
        let tried = std::fs::read_to_string(folder.path("tried")).unwrap().lines().count();
        assert!((2..=4).contains(&tried), "{tried}");
    }

    #[test]
    fn a_program_that_hangs_and_does_not_listen_holds_up_nobody() {
        let folder = Scratch::new("tell-hangs");
        let hanging = TellProgram { limit: HOUR, ..teller(&folder, "/bin/sleep 20") };
        let begun = Instant::now();
        assert!(!hanging.tell(&message(1)));
        assert!(begun.elapsed() < Duration::from_secs(10), "the look waited for it");
        // After its limit it is ended, and that counts as failed.
        let hanging = teller(&folder, "/bin/sleep 20");
        while hanging.state.lock().unwrap().failed == 0 {
            assert!(!hanging.tell(&message(1)));
        }
    }
}
