//! Two kinds of time, kept apart by the compiler.
//!
//! The clock on the wall can be wrong, and then somebody sets it. So it must not decide what came
//! first or how long something took. For that there is a line of our own ([`At`]). It never goes
//! back. The clock on the wall ([`Wall`]) only says which hour that was.
mod eras;
mod line;
mod read;
pub use eras::{Eras, Period};
pub use line::{Line, Set};
pub use read::read;

use crate::door::system;
use serde::{Deserialize, Serialize};

/// A moment on our own line, in seconds.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Default, Serialize, Deserialize)]
pub struct At(pub i64);
/// What the clock on the wall shows, in seconds since 1970.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Default, Serialize, Deserialize)]
pub struct Wall(pub i64);
impl std::fmt::Display for Wall {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&system::local(self.0))
    }
}

/// One look at all clocks at once, in thousandths of a second.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct Clocks {
    /// Since 1970. Anybody can set it.
    pub wall: i64,
    /// Since some moment before. Nobody can set it, and it also counts while the computer sleeps.
    pub steady: i64,
    /// The same without the sleep.
    pub awake: i64,
    /// The name of this start of the computer. `steady` goes on as long as this stays the same.
    pub boot: String,
}

impl Clocks {
    /// The clock on the wall has not shown this second yet, nor any later one.
    pub fn next_second(&self) -> Wall {
        Wall(self.wall.div_euclid(1000) + 1)
    }
}

/// Where the loop gets its time from. The checks have an invented one.
pub trait Time: Send + Sync {
    fn clocks(&self) -> Clocks;
    /// For measuring how long a call took.
    fn steady(&self) -> i64;
    /// It may come back earlier, so whoever waits looks at the clocks again.
    fn sleep(&self, milliseconds: i64);
    /// Wait all of it.
    fn wait(&self, milliseconds: i64) {
        let end = self.steady().saturating_add(milliseconds);
        loop {
            let rest = end - self.steady();
            if rest <= 0 {
                return;
            }
            self.sleep(rest);
        }
    }
}

pub struct RealTime {
    boot: String,
}
impl Default for RealTime {
    fn default() -> Self {
        Self { boot: system::boot() }
    }
}
impl Time for RealTime {
    fn clocks(&self) -> Clocks {
        let wall = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64);
        Clocks { wall, steady: system::steady(), awake: system::awake(), boot: self.boot.clone() }
    }
    fn steady(&self) -> i64 {
        system::steady()
    }
    fn sleep(&self, milliseconds: i64) {
        // Not longer than a minute at once: this waiting does not count while the computer sleeps.
        // And not longer than a quarter of a second, so that a wish to end is heard soon.
        std::thread::sleep(std::time::Duration::from_millis(milliseconds.clamp(0, 250) as u64));
    }
}
