//! What the notes of the door say about one script, next to its copies. A copy only says what came. The notes say what came and has no
//! copy, until when a sending went on, and whether the script waits right now. So nobody else is blamed for what we lack ourselves.
use super::journal::{AHEAD, Copy, Done, Notes};
use super::opening::{Is, Opened};
use super::silence::AtTheDoor;
use super::took::Took;
use crate::ask::Failure;
use crate::reasons::Kind;
use std::collections::BTreeMap;

pub struct Noted {
    notes: Notes,
    /// They are read, and nobody has looked for their copies so far.
    done: Vec<Done>,
    /// When the sending of a copy was done, by the name of the copy.
    ended: BTreeMap<String, i64>,
    /// What came last of all that we lack.
    missed: Option<(i64, Failure)>,
    /// Has it ever come? And had it any lines at that time?
    came: Option<bool>,
    /// The clock, when somebody looked last.
    now: i64,
}
impl Noted {
    pub fn of(from: &AtTheDoor) -> Self {
        Self { notes: Notes::of(&from.folder), done: vec![], ended: BTreeMap::new(), missed: None, came: None, now: i64::MIN }
    }
    /// All copies. A note comes after its copy, so the notes are read first.
    pub fn copies(&mut self, from: &AtTheDoor) -> std::io::Result<Vec<Copy>> {
        let now = from.now();
        if now < self.now.saturating_sub(AHEAD) {
            // Somebody has set the clock back. What was the newest until now may be from a time that has not come, and it hides the others.
            *self = Self::of(from);
        }
        self.now = now;
        self.done.extend(self.notes.news().into_iter().filter(|done| done.begun.from.as_ref() == Some(&from.script)));
        let copies = from.copies()?;
        let new = std::mem::take(&mut self.done);
        for done in &new {
            self.came = Some(self.came == Some(true) || done.begun.lines != Some(0));
            if done.copy {
                self.ended.insert(done.begun.id.clone(), done.begun.at + done.ms);
            }
        }
        // Without any lines there was nothing to keep. And when our program ended in the middle, there can be a copy that nobody has noted.
        let is_lost = |done: &&Done| !done.copy && done.begun.lines != Some(0) && !copies.iter().any(|copy| copy.id() == done.begun.id);
        let lost = new.iter().filter(is_lost).map(|done| {
            // It was so large that we took nothing of it at all.
            let why = if done.took == Took::NotSent { Failure::NotKept } else { Failure::NotNoted { code: None } };
            (done.begun.at, why)
        });
        let too_much = self.notes.dropped(&from.script).map(|came| (came, Failure::NotKept));
        // From so far ahead it is from a clock that was wrong.
        self.missed = lost.chain(too_much).chain(self.missed).filter(|(came, _)| *came <= now + AHEAD).max_by_key(|(came, _)| *came);
        if self.ended.len() > 2 * copies.len() {
            let there: std::collections::BTreeSet<String> = copies.iter().map(Copy::id).collect();
            self.ended.retain(|id, _| there.contains(id));
        }
        Ok(copies)
    }
    /// Until when this sending went on. A round is over when its last one is done, and not when it came.
    pub fn until(&self, copy: &Copy, now: i64) -> i64 {
        let id = copy.id();
        let goes_on = || if self.notes.in_the_middle().any(|begun| begun.id == id) { now } else { copy.came };
        self.ended.get(&id).copied().unwrap_or_else(goes_on).max(copy.came)
    }
    /// There is no copy at all. Nothing: it came, and there was not one line in it.
    pub fn nothing(&self, from: &AtTheDoor) -> Option<Failure> {
        match self.came {
            Some(false) => None,
            // Somebody has removed them.
            Some(true) => Some(Failure::NotNoted { code: None }),
            None => Some(from.never_came()),
        }
    }
    /// What came at this time or later, and we lack it. It counts for as long as a number of then would count.
    pub fn missed(&self, from: &AtTheDoor, at: i64) -> Option<Failure> {
        self.missed.filter(|(came, _)| *came >= at && from.now() - came <= from.rhythm.oldest()).map(|(_, why)| why)
    }
    /// Why we lack something of it, and when the newest of that came.
    pub fn lacks(&self) -> Option<(i64, Kind)> {
        self.missed.map(|(came, why)| (came, why.kind()))
    }
    /// It waits for the database, so nothing new can come from it.
    pub fn waits_long(&self, from: &AtTheDoor) -> bool {
        // When the door is closed, nobody waits there any more. It only could not write that down.
        let is_long = self.notes.in_the_middle().any(|begun| begun.from.as_ref() == Some(&from.script) && from.now() - begun.at > from.rhythm.together());
        is_long && Opened::of(&from.folder).is == Is::Open && from.cannot_keep().is_none()
    }
}
