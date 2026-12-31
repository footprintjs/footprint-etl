//! A step of our flowcharts. When it breaks, the error says which step it was, also when it
//! crashed instead of giving an error back. Nothing of what a crash says is kept, because that
//! can hold text from outside.
use footprint_rs::{Error, Result, Scope, Stage};
use std::panic::{AssertUnwindSafe, catch_unwind};

pub fn step(name: impl Into<String>, body: impl Fn(&mut Scope<'_>) -> Result<()> + Send + Sync + 'static) -> Stage {
    Stage::new(name, move |s| catch_unwind(AssertUnwindSafe(|| body(s))).unwrap_or_else(|_| Err(Error("it crashed".into()))))
}
/// A branch where nothing is left to do.
pub fn nothing(name: &'static str) -> Stage {
    Stage::new(name, |_| Ok(()))
}

/// For the first line of a program: from now on only the place of a crash is told, and not what it says. That can hold text from
/// outside, too. `tell` must neither crash nor wait: with a second crash in there everything ends, also when the first one is caught.
pub fn crash_quietly(tell: impl Fn(&str) + Send + Sync + 'static) {
    std::panic::set_hook(Box::new(move |crash| {
        let place = crash.location().map_or(String::new(), |place| format!(" at {}:{}", place.file(), place.line()));
        tell(&format!("it crashed{place}"));
    }));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "it crashes for the check below"]
    fn it_crashes() {
        crash_quietly(|place| eprintln!("{place}"));
        assert!(catch_unwind(|| panic!("password=123")).is_err());
    }
    #[test]
    fn only_the_place_of_a_crash_is_told() {
        let mut one = std::process::Command::new(std::env::current_exe().unwrap());
        let done = one.args(["--ignored", "--exact", "--nocapture", "steps::tests::it_crashes"]).output().unwrap();
        let said = [done.stdout, done.stderr].map(|text| String::from_utf8(text).unwrap()).concat();
        assert!(said.contains("it crashed at library/src/steps.rs:"), "{said}");
        assert!(!said.contains("password"), "{said}");
    }
}
