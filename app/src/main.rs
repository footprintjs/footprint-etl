//! The general app. An app for one place looks the same, with its own kit.
use footprint_etl_app::{Kit, start};
use std::process::ExitCode;

fn main() -> ExitCode {
    start(Kit::default())
}
