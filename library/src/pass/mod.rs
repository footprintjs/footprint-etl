//! Between somebody's collecting scripts and their database.
//!
//! A script goes on as it always did, with its own timer. Only the address of its database is ours now, with the name of the script
//! in it: `http://127.0.0.1:8087/from/disks`. Whatever it sends goes on to the database exactly as it came, and it gets the database's
//! own answer. So nobody who reads that database can see a difference. We keep a copy of the lines, and make our own facts of it.
//!
//! This is a small program of its own. Whatever breaks elsewhere, this goes on.
mod chart;
mod http;
mod journal;
mod noted;
mod onward;
mod opening;
mod places;
mod rounds;
mod silence;
#[cfg(test)]
pub(crate) mod stage;
#[cfg(test)]
mod tests;
mod took;
pub use chart::pass;
pub use http::{Bad, Length, Reply, Request, header, is_from_a_page, is_this_computer, read};
pub use journal::{Begun, Done, Entry, Copy, Journal, Notes, copies, copies_of};
pub use noted::Noted;
pub use onward::{NoReply, Onward};
pub use opening::{Is, Opened};
pub use rounds::{Its, Rhythm, Round, Rounds, in_rounds};
pub use silence::AtTheDoor;
pub use took::Took;

use crate::database::Database;
use crate::time::Time;
use chart::{Counter, is_packed, options};
use places::{Place, Places};
use footprint_rs::{Flow, Run};
use std::borrow::Cow;
use std::cell::Cell;
use std::io::{BufReader, ErrorKind, Read};
use std::net::{IpAddr, Shutdown, SocketAddr, TcpListener, TcpStream};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::sync::mpsc::{RecvTimeoutError, Sender, channel};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

pub struct Door {
    /// Who answers when we cannot pass something on.
    pub name: &'static str,
    /// The names of the scripts. A name that is not here is passed on like any other, but nobody makes facts of it.
    pub scripts: Vec<String>,
    /// One request may not be longer.
    pub most_bytes: usize,
    /// What kind of database it is. It only says what is a saving and how many lines are in it: whatever it says, all goes on as it came.
    pub database: Arc<dyn Database>,
    pub journal: Arc<Journal>,
    pub onward: Arc<Onward>,
    pub time: Arc<dyn Time>,
    /// Gets the whole record of a pass that the database did not take.
    pub record: Option<Arc<dyn Fn(&Run) + Send + Sync>>,
}
/// So long a script may be silent in the middle of its request.
const SILENCE: Duration = Duration::from_secs(60);
/// So soon it has to say what it wants. A place is not for somebody who only holds the door.
const HEAD: Duration = Duration::from_secs(if cfg!(test) { 1 } else { 10 });

/// Only for programs on this computer: the logins that pass here are not hidden.
pub fn listen(at: &str) -> Result<TcpListener, String> {
    let at: SocketAddr = at.parse().map_err(|_| if at.contains('@') { "the address to listen at holds a login. It is only a number of this computer and a port, like 127.0.0.1:8087".into() } else { format!("{at:?} is no address like 127.0.0.1:8087") })?;
    if !at.ip().is_loopback() {
        return Err(format!("{} can be reached from other computers. Only 127.0.0.1 and the like are allowed", IpAddr::from(at.ip())));
    }
    TcpListener::bind(at).map_err(|error| match error.kind() {
        ErrorKind::AddrInUse => format!("another program listens at {at} already. Our settings can name another port"),
        kind => format!("nobody can listen at {at}: {kind}"),
    })
}

impl Door {
    /// Until somebody wants us to end. Whoever is in the middle then gets `patience` to finish.
    pub fn run(self: &Arc<Self>, listener: &TcpListener, stop: &dyn Fn() -> bool, patience: Duration) -> Result<(), String> {
        listener.set_nonblocking(true).map_err(|e| e.kind().to_string())?;
        self.journal.begin(self.time.clocks().wall);
        let (_tidies, chart, places) = (Tidies::of(self), Arc::new(pass()), Arc::<Places>::default());
        while !stop() {
            if !places.is_there_one() {
                std::thread::sleep(Duration::from_millis(5));
                continue;
            }
            let accepted = {
                let _alone = onward::ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
                listener.accept()
            };
            let script = match accepted {
                Ok((script, _)) => script,
                Err(_) => {
                    crate::door::system::has_something(listener, Duration::from_millis(200));
                    continue;
                }
            };
            let (door, chart, place) = (self.clone(), chart.clone(), places.take());
            // Without a thread the script sees that the connection ends, as with a database that has too much to do.
            let _ = std::thread::Builder::new().name("pass".into()).spawn(move || {
                door.one(&chart, script, place);
            });
        }
        let end = Instant::now() + patience;
        while !places.is_nobody_there() && Instant::now() < end {
            std::thread::sleep(Duration::from_millis(10));
        }
        Ok(())
    }

    fn one(&self, chart: &Flow, script: TcpStream, place: Place) {
        if script.set_nonblocking(false).and_then(|()| script.set_write_timeout(Some(SILENCE))).is_err() {
            return;
        }
        let _ = script.set_nodelay(true);
        let says = Says { script: &script, end: Cell::new(Some(Instant::now() + HEAD)) };
        let mut reader = BufReader::new(&says);
        let (mut request, length) = match http::head(&mut reader) {
            Ok(head) => head,
            Err(bad) => return refuse(&script, bad.code(), &self.not_passed_on()),
        };
        says.end.set(None);
        if is_from_a_page(&request.headers) {
            return refuse(&script, Some(403), &format!("{} is only for programs on this computer. Call it 127.0.0.1 or localhost\n", self.name));
        }
        let (from, target) = whose(&request.target);
        let from = from.filter(|name| self.scripts.iter().any(|known| known == name)).map(Into::into);
        let target = target.into_owned();
        let saves = quietly(|| self.database.saves(&request.method, &target));
        // When it breaks at this, nobody knows whether the script wants to save something. We say that it came, and that we did not read it.
        let times = saves.unwrap_or(Some(""));
        let begun = |lines, bytes, is_unread| {
            static NEXT: AtomicU64 = AtomicU64::new(0);
            let at = self.time.clocks().wall;
            times.map(|_| Begun { id: format!("{at}-{}", NEXT.fetch_add(1, Ordering::Relaxed)), from, at, lines, bytes, is_unread })
        };
        request.body = match http::body(&mut reader, &request, length, self.most_bytes, &script) {
            Ok(body) => body,
            Err(bad) => {
                // Here it is we who are in the way, so it has to be seen.
                if let (Bad::TooLong, Some(begun)) = (bad, begun(None, if let Length::Is(bytes) = length { bytes } else { self.most_bytes }, false)) {
                    let _ = self.journal.note(&Entry::Done(Done { begun, took: Took::NotSent, code: bad.code().map(Into::into), ms: 0, copy: false }));
                }
                return refuse(&script, bad.code(), &self.not_passed_on());
            }
        };
        let can_be_read = saves.flatten().is_some() && !is_packed(&request);
        let lines = can_be_read.then(|| quietly(|| self.database.count(&request.body))).flatten();
        let begun = begun(lines, request.body.len(), saves.is_none() || can_be_read && lines.is_none()).zip(times);
        let counter = Arc::new(Counter::new((self.journal.clone(), self.onward.clone(), self.time.clone()), request, target, begun, script, place));
        let run = chart.run_with(options(counter));
        if let (Ok(run), Some(record)) = (run, &self.record)
            && run.state.get(chart::TOOK.name()).is_some_and(|took| took != Took::Yes.word())
        {
            record(&run);
        }
    }
}
impl Door {
    fn not_passed_on(&self) -> String {
        format!("{} did not pass this on\n", self.name)
    }
}
/// An adapter that breaks costs us a fact. What the script wants to save still goes on.
fn quietly<T>(ask: impl FnOnce() -> T) -> Option<T> {
    catch_unwind(AssertUnwindSafe(ask)).ok()
}
/// Our folder is kept in order beside all of this, so that nobody at the door has to wait for a slow disk. It ends with this.
struct Tidies {
    ends: Option<Sender<()>>,
    work: Option<JoinHandle<()>>,
}
impl Tidies {
    fn of(door: &Door) -> Self {
        let (ends, ended) = channel();
        let (journal, time) = (door.journal.clone(), door.time.clone());
        let work = move || {
            for n in 0u32.. {
                let is_last = ended.recv_timeout(Duration::from_millis(200)) != Err(RecvTimeoutError::Timeout);
                journal.tend(time.clocks().wall, is_last);
                if is_last {
                    return;
                }
                // Once a second where something new has come, and once a minute everywhere.
                if n % 5 == 0 {
                    journal.tidy(time.clocks().wall, n % 300 == 0);
                }
            }
        };
        Self { ends: Some(ends), work: std::thread::Builder::new().name("tidies".into()).spawn(work).ok() }
    }
}
impl Drop for Tidies {
    fn drop(&mut self) {
        drop(self.ends.take());
        if let Some(work) = self.work.take() {
            let _ = work.join();
        }
    }
}

/// What a script says, for as long as we have patience. `end`: by then the head has to be there, however slowly it comes.
struct Says<'a> {
    script: &'a TcpStream,
    end: Cell<Option<Instant>>,
}
impl Read for &Says<'_> {
    fn read(&mut self, into: &mut [u8]) -> std::io::Result<usize> {
        let rest = self.end.get().map_or(SILENCE, |end| end.saturating_duration_since(Instant::now()));
        if rest.is_zero() {
            return Err(ErrorKind::TimedOut.into());
        }
        self.script.set_read_timeout(Some(rest))?;
        let mut script = self.script;
        script.read(into)
    }
}
/// An answer of our own. Nothing: there is nobody any more.
fn refuse(script: &TcpStream, code: Option<u16>, why: &str) {
    let Some(code) = code else { return };
    if Reply::plain(code, why).write(script, true).is_err() || script.shutdown(Shutdown::Write).is_err() {
        return;
    }
    // Many say all that they have before they listen. When nobody hears them out, they only see a broken connection.
    let says = Says { script, end: Cell::new(Some(Instant::now() + HEAD)) };
    let _ = std::io::copy(&mut &says, &mut std::io::sink());
}

/// `/from/disks/api/v2/write?org=x` is from `disks`, and the database gets `/api/v2/write?org=x`.
fn whose(target: &str) -> (Option<&str>, Cow<'_, str>) {
    let Some(rest) = target.strip_prefix("/from/") else { return (None, target.into()) };
    let end = rest.find(['/', '?']).unwrap_or(rest.len());
    let (name, after) = rest.split_at(end);
    (Some(name), if after.starts_with('/') { after.into() } else { format!("/{after}").into() })
}
/// A name that can stand in an address and be a folder.
pub fn is_script(name: &str) -> bool {
    (1..=64).contains(&name.len()) && !name.starts_with('.') && name.bytes().all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
}
