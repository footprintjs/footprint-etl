//! A recorder. While a call goes on, it only listens and counts. Nobody walks through the record
//! afterwards. When it hears nothing, the reason is still right, and the facts say that it heard nothing.
use crate::reasons::{Fact, Facts};
use footprint_rs::{Event, EventKind, Observer};
use std::collections::HashMap;
use std::sync::Mutex;

/// What it heard about one source in this look.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Heard {
    pub tries: i64,
    pub failed: i64,
    pub waited_ms: i64,
}
#[derive(Default)]
pub struct Recorder(Mutex<(String, HashMap<Box<str>, Heard>)>);
impl Recorder {
    /// The facts for the evidence.
    pub fn facts(&self, source: &str) -> Facts {
        match self.0.lock().unwrap_or_else(|e| e.into_inner()).1.get(source) {
            Some(heard) => Facts::default().with(Fact::Tries, heard.tries).with(Fact::Failed, heard.failed).with(Fact::WaitedMs, heard.waited_ms),
            None => Facts::default().with(Fact::RecorderMissed, 1),
        }
    }
}
/// The name of the measurement that a call adds: which source, and how long it took.
pub const WAITED: &str = "waited_ms";
impl Observer for Recorder {
    fn observe(&self, event: &Event) {
        let is_call = event.kind == EventKind::Attempt && event.data["kind"] == "call";
        if !is_call && event.kind != EventKind::Metric {
            return;
        }
        let mut all = self.0.lock().unwrap_or_else(|e| e.into_inner());
        if all.0 != event.run_id {
            // A new look. Nothing of the one before is left.
            all.1.clear();
            all.0.clone_from(&event.run_id);
        }
        if is_call {
            let Some(source) = event.data["target"].as_str() else { return };
            let heard = all.1.entry(source.into()).or_default();
            heard.tries += 1;
            heard.failed += i64::from(event.data["outcome"] != "ok");
        } else if let Some((source, ms)) = event.data[WAITED].as_object().and_then(|m| m.iter().next()) {
            all.1.entry(source.as_str().into()).or_default().waited_ms = ms.as_i64().unwrap_or(0);
        }
    }
}
