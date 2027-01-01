//! How many can go through at the same time.
//!
//! A place at the door is for a request that somebody waits for. Whoever has given us everything may leave, and the database still has to
//! get all of it. So that goes on beside the door, and the place is free for the next one.
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

/// So many at the same time. Whoever comes then waits at the door.
pub const MOST_AT_ONCE: usize = 64;
/// And so many whose script has left. When there are more, they keep their place at the door.
const MOST_BESIDE: usize = 64;

#[derive(Default)]
pub struct Places {
    at_the_door: AtomicUsize,
    beside: AtomicUsize,
}
impl Places {
    pub fn is_there_one(&self) -> bool {
        self.at_the_door.load(Ordering::Acquire) < MOST_AT_ONCE
    }
    pub fn is_nobody_there(&self) -> bool {
        self.at_the_door.load(Ordering::Acquire) + self.beside.load(Ordering::Acquire) == 0
    }
    pub fn take(self: &Arc<Self>) -> Place {
        self.at_the_door.fetch_add(1, Ordering::AcqRel);
        Place { of: self.clone(), is_beside: AtomicBool::new(false) }
    }
}
/// It is free again when this is dropped, also after a crash.
pub struct Place {
    of: Arc<Places>,
    is_beside: AtomicBool,
}
impl Place {
    /// Its script has left. Only the one who has the place says so.
    pub fn step_aside(&self) {
        let one_more = |beside| (beside < MOST_BESIDE).then_some(beside + 1);
        if !self.is_beside.load(Ordering::Acquire) && self.of.beside.fetch_update(Ordering::AcqRel, Ordering::Acquire, one_more).is_ok() {
            self.is_beside.store(true, Ordering::Release);
            self.of.at_the_door.fetch_sub(1, Ordering::AcqRel);
        }
    }
}
impl Drop for Place {
    fn drop(&mut self) {
        let mine = if *self.is_beside.get_mut() { &self.of.beside } else { &self.of.at_the_door };
        mine.fetch_sub(1, Ordering::AcqRel);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn whoever_steps_aside_makes_room_as_long_as_there_is_room_beside() {
        let places = Arc::new(Places::default());
        let take_all = || (0..MOST_AT_ONCE).map(|_| places.take()).collect::<Vec<_>>();
        let first = take_all();
        assert!(!places.is_there_one());
        // Twice says no more than once.
        first.iter().chain(&first).for_each(Place::step_aside);
        assert!(places.is_there_one());
        let mut second = take_all();
        second[0].step_aside();
        assert!(!places.is_there_one(), "there is no room beside any more");
        drop(first);
        second[0].step_aside();
        assert!(places.is_there_one() && !places.is_nobody_there());
        let beside = second.swap_remove(0);
        drop(second);
        assert!(!places.is_nobody_there(), "one is still on its way");
        drop(beside);
        assert!(places.is_nobody_there());
    }
}
