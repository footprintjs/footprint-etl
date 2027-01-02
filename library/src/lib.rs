//! Facts that are made while we collect.
pub mod adapters;
pub mod ask;
pub mod book;
pub mod card;
mod checksum;
pub mod connect;
pub mod database;
pub mod door;
mod explained;
pub mod facts;
mod legend;
pub mod look;
pub mod names;
pub mod notebook;
pub mod pass;
pub mod reasons;
#[cfg(test)]
mod scratch;
pub mod shape;
mod steps;
pub mod tell;
pub mod time;
pub mod transform;

pub use legend::legend;
pub use steps::crash_quietly;
