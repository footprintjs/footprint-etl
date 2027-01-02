//! The app around the library: a command line, settings in one file, the door, the looks and the live screen.
//!
//! An app for one place is a small program of its own with its own [`Kit`]:
//!
//! ```no_run
//! use footprint_etl_app::{Kit, Known, start};
//!
//! fn main() -> std::process::ExitCode {
//!     let disks = Known { name: "disks", every_s: 300, late_after_s: Some(500), hint: "DATABASE_URL in disks.env" };
//!     start(Kit { name: "my-etl", scripts: vec![disks], ..Kit::default() })
//! }
//! ```
mod check;
mod commands;
mod kit;
mod learn;
mod passing;
mod screen;
mod service;
pub mod settings;
mod setup;
mod show;
mod up;
pub use kit::{Kit, Known};

use std::process::ExitCode;

/// All that `main` has to do. It reads the command line.
pub fn start(kit: Kit) -> ExitCode {
    footprint_etl::crash_quietly(screen::crashed);
    // Whoever started us may ignore the end of children. Then nobody would learn how a script ended.
    footprint_etl::door::system::hear_the_children();
    let words: Vec<String> = std::env::args().skip(1).collect();
    let words: Vec<&str> = words.iter().map(String::as_str).collect();
    match kit.check().and_then(|()| commands::command(&kit, &words)) {
        Ok(code) => code,
        Err(why) => {
            screen::trouble(why);
            ExitCode::from(2)
        }
    }
}
