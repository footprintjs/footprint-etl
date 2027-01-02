//! Somebody's collecting script, unchanged. It is run once for each look, and what it prints is read.
//!
//! A script that fails, takes too long or prints without an end gives no answer for anyone. What it
//! printed before that is not used, because nobody knows whether it was all. When it ends well, that is its word that
//! it was all.
use super::program::{Cut, Program};
use crate::ask::{Answer, Failure, Source};
use crate::database::Format;
use std::collections::BTreeMap;
use std::process::Stdio;
use std::time::{Duration, Instant};

pub struct Script {
    pub program: Program,
    pub format: Format,
    /// What the script means by the number that it ends with.
    pub exit_codes: BTreeMap<i32, Failure>,
    /// It may not print more.
    pub most_bytes: usize,
}

impl Source for Script {
    fn ask(&self, limit: Duration) -> Result<Answer, Failure> {
        let end = Instant::now() + limit;
        let mut running = self.program.start(Stdio::piped(), Stdio::null()).map_err(|code| Failure::NotStarted { code })?;
        let said = running.hear(end, self.most_bytes).map_err(|cut| match cut {
            Cut::TooLate => Failure::Limit,
            Cut::TooLong => Failure::TooLong { most: self.most_bytes as i64 },
        })?;
        let status = running.end(end).ok_or(Failure::Limit)?;
        drop(running);
        if status.well() {
            let mut answer = self.format.read(&said.text, None)?;
            // Somebody was named in it, and nobody knows who. So it is counted like any other line that cannot be used.
            answer.lines.extend(said.is_cut.then(|| self.format.unusable()));
            return Ok(answer);
        }
        let code = status.code();
        let known = code.and_then(|code| self.exit_codes.get(&code)).copied();
        // Its own words say more than a number.
        Err(self.format.said(&said.text).or(known).unwrap_or(Failure::Failed { code: code.map(Into::into) }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ask::Field;
    use crate::reasons::Kind;
    use crate::scratch::Scratch;

    fn script(folder: &Scratch, text: &str) -> Script {
        let says = crate::database::Says { field: "error".into(), words: [("auth".to_owned(), Kind::SaidRefused)].into(), after: None };
        Script {
            program: Program {
                command: ["/bin/sh", "-c", text].map(Into::into).to_vec(),
                folder: folder.path(""),
                settings: [("WHO".to_owned(), "n1".to_owned())].into(),
            },
            format: Format { database: std::sync::Arc::new(crate::adapters::Influx), line: "load".into(), thing_from: vec!["node".into()], fields: vec![("cpu".into(), 0)], says: Some(says) },
            exit_codes: [(3, Failure::SaidNoConnection)].into(),
            most_bytes: 100_000,
        }
    }
    const LIMIT: Duration = Duration::from_millis(3000);

    #[test]
    fn it_runs_with_its_own_settings_and_nothing_of_ours() {
        let folder = Scratch::new("script");
        let lines = |text: &str| script(&folder, text).ask(LIMIT).map(|a| a.lines.iter().map(|l| (l.thing.to_string(), l.values[0])).collect::<Vec<_>>());
        assert_eq!(lines("echo load,node=$WHO cpu=5"), Ok(vec![("n1".into(), Field::Number(5))]));
        assert_eq!(lines("echo load,node=n${HOME}x cpu=5"), Ok(vec![("nx".into(), Field::Number(5))]), "it did not get our settings");
        assert_eq!(lines("echo password >&2; echo load,node=n cpu=5"), Ok(vec![("n".into(), Field::Number(5))]));
    }

    #[test]
    fn whatever_goes_wrong_has_its_own_word() {
        let folder = Scratch::new("script-wrong");
        let ask = |text: &str, ms: u64| script(&folder, text).ask(Duration::from_millis(ms)).unwrap_err();
        assert_eq!(ask("echo load,node=n cpu=1; exit 7", 3000), Failure::Failed { code: Some(7) });
        assert_eq!(ask("exit 3", 3000), Failure::SaidNoConnection);
        assert_eq!(ask("echo 'load error=\"auth\"'; exit 3", 3000), Failure::SaidRefused);
        assert_eq!(ask("kill -9 $$", 3000), Failure::Failed { code: None });
        assert_eq!(ask("yes", 3000), Failure::TooLong { most: 100_000 });
        assert_eq!(ask("printf '\\377\\376'", 3000), Failure::NoText);
        assert_eq!(ask("sleep 5", 100), Failure::Limit);
        // It says that it is done, but it is not.
        assert_eq!(ask("exec >&-; sleep 5", 100), Failure::Limit);
        let mut gone = script(&folder, "");
        gone.program.command = vec!["/there/is/nothing".into()];
        assert_eq!(gone.ask(LIMIT), Err(Failure::NotStarted { code: 2 }));
    }

    /// Finding: the number was there and the script had ended well, but a helper that it had left behind held the output open. So the
    /// answer was thrown away, and "it did not answer in time" was the reason.
    #[test]
    fn when_the_script_has_ended_well_its_answer_counts_whoever_still_holds_the_output() {
        let folder = Scratch::new("script-helper");
        let names = |text: &str, ms: u64| script(&folder, text).ask(Duration::from_millis(ms)).map(|a| a.lines.iter().map(|l| l.thing.to_string()).collect::<Vec<_>>());
        assert_eq!(names("sleep 30 & echo load,node=n cpu=1", 1000), Ok(vec!["n".into()]));
        // A helper may still say something, as long as there is time. Then nobody waits longer than for that.
        let begun = Instant::now();
        assert_eq!(names("echo load,node=n cpu=1; (sleep 0.1; echo load,node=m cpu=2) &", 30_000), Ok(vec!["n".into(), "m".into()]));
        assert!(begun.elapsed() < Duration::from_secs(15));
        // The 4 may be the beginning of 42, so it does not count. But the line does, or "m" would be missing without any trace of it.
        assert_eq!(names("echo load,node=n cpu=1; (printf 'load,node=m cpu=4'; sleep 30) &", 1000), Ok(vec!["n".into(), String::new()]));
        // When nobody holds the output any more, the last line is whole also without its end.
        assert_eq!(names("echo load,node=n cpu=1; printf 'load,node=m cpu=4'", 3000), Ok(vec!["n".into(), "m".into()]));
        // The script itself has not ended, or not well.
        assert_eq!(names("echo load,node=n cpu=1; sleep 30", 200), Err(Failure::Limit));
        assert_eq!(names("sleep 30 & echo load,node=n cpu=1; exit 7", 1000), Err(Failure::Failed { code: Some(7) }));
    }

    #[test]
    fn nothing_that_it_started_is_left_and_nothing_hangs() {
        let folder = Scratch::new("script-left");
        // This helper keeps the output open, and as soon as it may, it writes a file.
        let helper = "(while [ ! -e go ]; do sleep 0.02; done; echo x > late)";
        assert!(script(&folder, &format!("{helper} & echo load,node=n cpu=1")).ask(Duration::from_millis(1000)).is_ok());
        // This one has closed the output, so nobody waits for it.
        let begun = Instant::now();
        assert!(script(&folder, &format!("{helper} >&- & echo load,node=n cpu=1")).ask(Duration::from_secs(30)).is_ok());
        assert!(begun.elapsed() < Duration::from_secs(15));
        std::fs::write(folder.path("go"), "").unwrap();
        std::thread::sleep(Duration::from_millis(500));
        assert!(!folder.path("late").exists());
    }
}
