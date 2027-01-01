//! For tests: a folder of its own that is gone afterwards, and dice that fall the same way each time.
use crate::time::{Clocks, Time};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicI64, AtomicU32, Ordering};

pub struct Scratch(PathBuf);
impl Scratch {
    pub fn new(name: &str) -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let folder = std::env::temp_dir().join(format!("footprint-etl-{name}-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed)));
        std::fs::create_dir_all(&folder).unwrap();
        Self(folder)
    }
    pub fn path(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }
}
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// A clock that shows what the check wants.
pub struct StandsStill(AtomicI64);
impl StandsStill {
    pub fn at(wall: i64) -> Arc<Self> {
        Arc::new(Self(wall.into()))
    }
    pub fn set(&self, wall: i64) {
        self.0.store(wall, Ordering::Relaxed);
    }
}
impl Time for StandsStill {
    fn clocks(&self) -> Clocks {
        let now = self.0.load(Ordering::Relaxed);
        Clocks { wall: now, steady: now, awake: now, boot: "b".into() }
    }
    fn steady(&self) -> i64 {
        self.0.load(Ordering::Relaxed)
    }
    fn sleep(&self, _: i64) {}
}

pub struct Dice(u64);
impl Dice {
    pub fn new(seed: u64) -> Self {
        Self(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1)
    }
    pub fn roll(&mut self, n: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) % n
    }
    pub fn pick<T: Copy>(&mut self, list: &[T]) -> T {
        list[self.roll(list.len() as u64) as usize]
    }
}
