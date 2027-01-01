//! The flowchart of one pass. The order is the point: first the database, then the script, and only then our own notes.
//!
//! ```text
//! note that it begins ─▶ send it on ─▶ was there an answer? ─yes─▶ give it to the script ─▶ keep a copy ─▶ note how it ended
//!                                               └──────no──▶ hang up, as the database would ▶┘
//! ```
use super::http::{Reply, Request, header};
use super::journal::{Begun, Done, Entry, Journal};
use super::onward::{NoReply, Onward};
use super::took::Took;
use crate::steps::step;
use crate::time::Time;
use footprint_rs::{Flow, Key, Operator, Options, Predicate, Result, Retention, Rule, Scope};
use serde_json::json;
use std::io::ErrorKind;
use std::net::{Shutdown, TcpStream};
use std::sync::{Arc, Mutex, MutexGuard};

/// What the steps of one pass share. The record gets only words and counts, never a line or a login.
pub(super) struct Counter {
    pub journal: Arc<Journal>,
    pub onward: Arc<Onward>,
    pub time: Arc<dyn Time>,
    pub request: Request,
    /// The path without the name of the script.
    pub target: String,
    /// Nothing: it does not want to save anything, so there is nothing to note.
    pub begun: Option<Begun>,
    pub script: TcpStream,
    now: Mutex<Now>,
}
#[derive(Default)]
struct Now {
    came: Option<std::result::Result<Reply, NoReply>>,
    ms: i64,
    copy: bool,
}
impl Counter {
    pub fn new(ports: (Arc<Journal>, Arc<Onward>, Arc<dyn Time>), request: Request, target: String, begun: Option<Begun>, script: TcpStream) -> Self {
        let (journal, onward, time) = ports;
        Self { journal, onward, time, request, target, begun, script, now: Mutex::default() }
    }
    fn now(&self) -> MutexGuard<'_, Now> {
        self.now.lock().unwrap_or_else(|e| e.into_inner())
    }
}
fn counter(s: &mut Scope<'_>) -> Result<Arc<Counter>> {
    s.resource::<Arc<Counter>>().cloned()
}

/// The word for what came of it.
pub const TOOK: Key<String> = Key::new("took");
const ANSWER: Key<u16> = Key::new("answer");
const MS: Key<i64> = Key::new("ms");
const LINES: Key<usize> = Key::new("lines");
const COPY: Key<bool> = Key::new("copy");

pub fn pass() -> Flow {
    Flow::new()
        .then(step("note-that-it-begins", begins))
        .then(step("send-it-on", send))
        .decide_rules("was-there-an-answer", vec![Rule::new("answer-the-script", vec![Predicate::new(ANSWER.name(), Operator::Gt, json!(0))])], "hang-up", vec![step("answer-the-script", answer), step("hang-up", hang_up)])
        .then(step("keep-a-copy", copy))
        .then(step("note-how-it-ended", ended))
}
pub(super) fn options(counter: Arc<Counter>) -> Options {
    let mut options = Options::default().with_resource(counter);
    (options.capture.reads, options.capture.writes) = (Retention::Off, Retention::Off);
    options
}

fn begins(s: &mut Scope<'_>) -> Result<()> {
    let counter = counter(s)?;
    if let Some(begun) = &counter.begun {
        s.put(LINES, begun.lines.unwrap_or(0))?;
        // Without a note it goes on all the same.
        let _ = counter.journal.note(&Entry::Begun(begun.clone()));
    }
    Ok(())
}

fn send(s: &mut Scope<'_>) -> Result<()> {
    let counter = counter(s)?;
    let begun = counter.time.steady();
    let came = counter.onward.send(&counter.request, &counter.target, &|| is_there(&counter.script));
    let ms = counter.time.steady() - begun;
    s.put(MS, ms)?;
    s.put(ANSWER, came.as_ref().map_or(0, |reply| reply.code))?;
    s.put(TOOK, word(&came).0.word().to_owned())?;
    let mut now = counter.now();
    (now.came, now.ms) = (Some(came), ms);
    Ok(())
}
/// Does the script still wait for its answer? Nobody else uses the connection meanwhile.
fn is_there(script: &TcpStream) -> bool {
    let says = script.set_nonblocking(true).and_then(|()| script.peek(&mut [0]));
    let _ = script.set_nonblocking(false);
    match says {
        Ok(bytes) => bytes > 0,
        Err(error) => matches!(error.kind(), ErrorKind::WouldBlock | ErrorKind::Interrupted),
    }
}
fn word(came: &std::result::Result<Reply, NoReply>) -> (Took, Option<i64>) {
    match came {
        Ok(reply) => (Took::from_code(reply.code), Some(reply.code.into())),
        Err(NoReply { took, code }) => (*took, *code),
    }
}

fn answer(s: &mut Scope<'_>) -> Result<()> {
    let counter = counter(s)?;
    if let Some(Ok(reply)) = &counter.now().came {
        // The script may have gone meanwhile. It knows that best itself.
        let _ = reply.write(&counter.script, counter.request.method != "HEAD");
    }
    hang_up(s)
}
/// Without an answer there is nothing to make up. The script sees what it would see without us: a connection that ended.
fn hang_up(s: &mut Scope<'_>) -> Result<()> {
    let _ = counter(s)?.script.shutdown(Shutdown::Write);
    Ok(())
}

fn copy(s: &mut Scope<'_>) -> Result<()> {
    let counter = counter(s)?;
    let Some(Begun { id, from: Some(from), lines: Some(1..), .. }) = &counter.begun else { return Ok(()) };
    let kept = counter.journal.copy(from, id, &counter.request.body, counter.time.clocks().wall).is_ok();
    counter.now().copy = kept;
    s.put(COPY, kept)
}

fn ended(s: &mut Scope<'_>) -> Result<()> {
    let counter = counter(s)?;
    let Some(begun) = counter.begun.clone() else { return Ok(()) };
    let now = counter.now();
    let (took, code) = now.came.as_ref().map_or((Took::NotSent, None), word);
    let _ = counter.journal.note(&Entry::Done(Done { begun, took, code, ms: now.ms, copy: now.copy }));
    Ok(())
}

/// How many lines want to be saved. Nothing: nobody can see that from outside.
pub(super) fn lines(request: &Request) -> Option<usize> {
    let is_plain = header(&request.headers, "content-encoding").is_none_or(|how| how.eq_ignore_ascii_case(b"identity"));
    let is_line = |line: &&[u8]| !matches!(line.trim_ascii_start().first(), None | Some(b'#'));
    is_plain.then(|| request.body.split(|b| *b == b'\n').filter(is_line).count())
}
