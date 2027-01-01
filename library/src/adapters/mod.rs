//! Ready ways to the outside: a script that prints lines, a database file for rows, a file or a
//! program for messages. An app may use its own ways instead. The look only knows the ports.
mod arrived;
mod delivered;
mod influx;
mod notices;
pub(crate) mod program;
mod propose;
mod rows;
mod script;
mod tell_program;
mod transform_program;
pub use arrived::Arrived;
pub use delivered::Delivered;
pub use influx::{Format, Says};
pub use propose::{Proposal, propose};
pub use notices::Notices;
pub use program::Program;
pub use rows::{RowsFile, RowsReader, Then};
pub use script::Script;
pub use tell_program::TellProgram;
pub use transform_program::TransformProgram;
