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
mod onward;
mod rounds;
#[cfg(test)]
pub(crate) mod stage;
#[cfg(test)]
mod tests;
mod took;
pub use chart::pass;
pub use http::{Bad, Reply, Request, header, read};
pub use journal::{Begun, Done, Entry, Journal, Notes, copies, copies_of, is_open};
pub use onward::{NoReply, Onward};
pub use rounds::{Rhythm, Round, Rounds};
pub use took::Took;

use crate::time::Time;
use chart::{Counter, lines, options};
use footprint_rs::{Flow, Run};
use std::borrow::Cow;
use std::io::{BufReader, ErrorKind};
use std::net::{IpAddr, SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

pub struct Door {
    /// The names of the scripts. A name that is not here is passed on like any other, but nobody makes facts of it.
    pub scripts: Vec<String>,
    /// One request may not be longer.
    pub most_bytes: usize,
    pub journal: Arc<Journal>,
    pub onward: Arc<Onward>,
    pub time: Arc<dyn Time>,
    /// Gets the whole record of a pass that the database did not take.
    pub record: Option<Arc<dyn Fn(&Run) + Send + Sync>>,
}
/// So many at the same time. Whoever comes then waits at the door.
const MOST_AT_ONCE: usize = 64;
/// So long a script may be silent in the middle of its request.
const SILENCE: Duration = Duration::from_secs(60);

/// Only for programs on this computer: the logins that pass here are not hidden.
pub fn listen(at: &str) -> Result<TcpListener, String> {
    let at: SocketAddr = at.parse().map_err(|_| format!("{at:?} is no address like 127.0.0.1:8087"))?;
    if !at.ip().is_loopback() {
        return Err(format!("{} can be reached from other computers. Only 127.0.0.1 and the like are allowed", IpAddr::from(at.ip())));
    }
    TcpListener::bind(at).map_err(|error| match error.kind() {
        ErrorKind::AddrInUse => format!("another program listens at {at} already"),
        kind => format!("nobody can listen at {at}: {kind}"),
    })
}

impl Door {
    /// Until somebody wants us to end. Whoever is in the middle then gets `patience` to finish.
    pub fn run(self: &Arc<Self>, listener: &TcpListener, stop: &dyn Fn() -> bool, patience: Duration) -> Result<(), String> {
        listener.set_nonblocking(true).map_err(|e| e.kind().to_string())?;
        let _ = self.journal.note(&Entry::Start(self.time.clocks().wall));
        let (chart, busy) = (Arc::new(pass()), Arc::new(AtomicUsize::new(0)));
        while !stop() {
            if busy.load(Ordering::Acquire) >= MOST_AT_ONCE {
                std::thread::sleep(Duration::from_millis(5));
                continue;
            }
            let script = match listener.accept() {
                Ok((script, _)) => script,
                Err(_) => {
                    crate::door::system::has_something(listener, Duration::from_millis(200));
                    continue;
                }
            };
            busy.fetch_add(1, Ordering::AcqRel);
            let (door, chart, one) = (self.clone(), chart.clone(), Leaves(busy.clone()));
            // Without a thread the script sees that the connection ends, as with a database that has too much to do.
            let _ = std::thread::Builder::new().name("pass".into()).spawn(move || {
                let _one = one;
                door.one(&chart, script);
            });
        }
        let end = Instant::now() + patience;
        while busy.load(Ordering::Acquire) > 0 && Instant::now() < end {
            std::thread::sleep(Duration::from_millis(10));
        }
        Ok(())
    }

    fn one(&self, chart: &Flow, script: TcpStream) {
        let is_ready = script.set_nonblocking(false).and_then(|()| script.set_read_timeout(Some(SILENCE))).and_then(|()| script.set_write_timeout(Some(SILENCE)));
        if is_ready.is_err() {
            return;
        }
        let _ = script.set_nodelay(true);
        let request = match read(&mut BufReader::new(&script), self.most_bytes, &script) {
            Ok(request) => request,
            Err(bad) => {
                if let Some(code) = bad.code() {
                    let _ = Reply::plain(code, "footprint-etl did not pass this on\n").write(&script, true);
                }
                return;
            }
        };
        let (from, target) = whose(&request.target);
        let from = from.filter(|name| self.scripts.iter().any(|known| known == name)).map(Into::into);
        let target = target.into_owned();
        let path = target.split('?').next().unwrap_or_default();
        let saves = request.method == "POST" && (path.ends_with("/api/v2/write") || path.ends_with("/write"));
        let begun = saves.then(|| {
            static NEXT: AtomicU64 = AtomicU64::new(0);
            let at = self.time.clocks().wall;
            Begun { id: format!("{at}-{}", NEXT.fetch_add(1, Ordering::Relaxed)), from, at, lines: lines(&request), bytes: request.body.len() }
        });
        let counter = Arc::new(Counter::new((self.journal.clone(), self.onward.clone(), self.time.clone()), request, target, begun, script));
        let run = chart.run_with(options(counter));
        if let (Ok(run), Some(record)) = (run, &self.record)
            && run.state.get(chart::TOOK.name()).is_some_and(|took| took != Took::Yes.word())
        {
            record(&run);
        }
    }
}
/// One less is busy, also when it crashed.
struct Leaves(Arc<AtomicUsize>);
impl Drop for Leaves {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::AcqRel);
    }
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
