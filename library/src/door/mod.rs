//! The door to the computer: its database, its clocks, its files and its signals. All `unsafe`
//! of this library is in this folder, and nothing in here knows what a look or a reason is.
pub mod sqlite;
pub mod system;
