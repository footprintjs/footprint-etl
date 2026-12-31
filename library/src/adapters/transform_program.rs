//! An app's own transform as a program in any language. It is started once for each answer.
//!
//! It gets one line of JSON for each line of the answer, and prints the lines that count from now on in the same form:
//! `{"thing": "one", "at_ms": 1798621200000, "values": {"free": 56.1, "total": 100}}`. See `transform::json`.
//!
//! What it prints counts only when it ends well. If it is not done in time, it is ended.
use super::program::{Cut, Program};
use crate::ask::Line;
use crate::transform::{Broke, Column, Transform, json};
use std::io::Write;
use std::process::Stdio;
use std::time::{Duration, Instant};

pub struct TransformProgram {
    pub program: Program,
    pub limit: Duration,
    /// It may not print more.
    pub most_bytes: usize,
}
impl Transform for TransformProgram {
    fn apply(&self, lines: Vec<Line>, columns: &[Column]) -> Result<Vec<Line>, Broke> {
        let end = Instant::now() + self.limit;
        let mut text = vec![];
        for line in &lines {
            serde_json::to_writer(&mut text, &json::give(line, columns)).map_err(|_| Broke::Failed { code: None })?;
            text.push(b'\n');
        }
        let mut running = self.program.start(Stdio::piped(), Stdio::piped()).map_err(|code| Broke::NotStarted { code })?;
        if let Some(mut to) = running.child.stdin.take() {
            // It may print while it still reads, so both go on at the same time. This thread ends with the program at the latest.
            let writer = std::thread::Builder::new().name("transform".into()).spawn(move || drop(to.write_all(&text)));
            writer.map_err(|error| Broke::NotStarted { code: error.raw_os_error().unwrap_or(0).into() })?;
        }
        let said = running.hear(end, self.most_bytes).map_err(|cut| match cut {
            Cut::TooLate => Broke::Limit,
            Cut::TooLong => Broke::TooLong { most: self.most_bytes as i64 },
        })?;
        let status = running.end(end).ok_or(Broke::Limit)?;
        drop(running);
        if !status.well() {
            return Err(Broke::Failed { code: status.code().map(Into::into) });
        }
        let mut all = vec![];
        for (line, n) in said.text.split(|byte| *byte == b'\n').zip(1..) {
            if line.trim_ascii().is_empty() {
                continue;
            }
            all.push(serde_json::from_slice(line).ok().and_then(|line| json::take(&line, columns)).ok_or(Broke::Unreadable { line: n })?);
        }
        // Half a line at the end: something that it left behind still wrote.
        if said.is_cut { Err(Broke::Unreadable { line: said.text.iter().filter(|byte| **byte == b'\n').count() as i64 + 1 }) } else { Ok(all) }
    }
    fn longest(&self) -> Duration {
        self.limit
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ask::{Field, Stamp};
    use crate::scratch::Scratch;

    const LIMIT: Duration = Duration::from_millis(5000);
    fn columns() -> Vec<Column> {
        ["a", "b"].map(|name| Column { name: name.into(), decimals: 1, made: false }).to_vec()
    }
    fn lines(count: usize) -> Vec<Line> {
        (0..count).map(|n| Line { thing: format!("n{n}").into(), series: None, time: Stamp::At(n as i64), why: None, values: vec![Field::Number(15), Field::NotThere] }).collect()
    }
    fn run(folder: &Scratch, text: &str, limit: Duration, count: usize) -> Result<Vec<Line>, Broke> {
        let program = Program { command: ["/bin/sh", "-c", text].map(Into::into).to_vec(), folder: folder.path(""), settings: Default::default() };
        TransformProgram { program, limit, most_bytes: 20_000_000 }.apply(lines(count), &columns())
    }

    #[test]
    fn any_language_can_change_the_lines() {
        let folder = Scratch::new("transform");
        assert_eq!(run(&folder, "/bin/cat", LIMIT, 3), Ok(lines(3)));
        // The value gets another name.
        let done = run(&folder, "/usr/bin/sed 's/\"a\":/\"b\":/'", LIMIT, 1).unwrap();
        assert_eq!(done[0].values, [Field::NotThere, Field::Number(15)]);
        let done = run(&folder, "echo '{\"thing\": \"x\", \"values\": {\"a\": true, \"b\": false}}'", LIMIT, 1).unwrap();
        assert_eq!(done[0].values, [Field::Number(10), Field::Number(0)]);
        assert_eq!(run(&folder, "/usr/bin/true", LIMIT, 3), Ok(vec![]));
        assert_eq!(run(&folder, "/bin/cat; echo; echo '  '", LIMIT, 1), Ok(lines(1)), "an empty line says nothing");
    }
    /// More than what fits between two programs. Whoever first writes all of it and only then listens would wait for ever.
    #[test]
    fn a_large_answer_goes_through_in_both_directions() {
        let folder = Scratch::new("transform-large");
        assert_eq!(run(&folder, "/bin/cat", LIMIT * 4, 50_000).map(|l| l.len()), Ok(50_000));
        // This one does not even listen.
        assert_eq!(run(&folder, "echo '{\"thing\": \"x\"}'", LIMIT, 50_000).map(|l| l.len()), Ok(1));
    }
    #[test]
    fn whatever_goes_wrong_has_its_own_word() {
        let folder = Scratch::new("transform-wrong");
        let broke = |text: &str| run(&folder, text, LIMIT, 1).unwrap_err();
        assert_eq!(broke("/bin/cat; exit 7"), Broke::Failed { code: Some(7) });
        assert_eq!(broke("kill -9 $$"), Broke::Failed { code: None });
        assert_eq!(broke("/bin/cat; echo password=123"), Broke::Unreadable { line: 2 });
        assert_eq!(broke("echo; echo '{\"thing\": \"x\", \"values\": {\"c\": 1}}'"), Broke::Unreadable { line: 2 });
        assert_eq!(broke("yes"), Broke::TooLong { most: 20_000_000 });
        let short = Duration::from_millis(300);
        let (begun, longer) = (Instant::now(), short * 6);
        assert_eq!(run(&folder, "exec /bin/sleep 30", longer, 1), Err(Broke::Limit));
        assert!((longer..longer * 2).contains(&begun.elapsed()), "a look counts on this time");
        assert_eq!(run(&folder, "exec >&-; exec /bin/sleep 30", short, 1), Err(Broke::Limit));
        // It has ended well, but something that it left behind was still in the middle of a line.
        assert_eq!(run(&folder, "/bin/cat; (printf '{\"thing\"'; exec /bin/sleep 30) &", short * 3, 1), Err(Broke::Unreadable { line: 2 }));
        let gone = Program { command: vec!["/there/is/nothing".into()], folder: folder.path(""), settings: Default::default() };
        assert_eq!(TransformProgram { program: gone, limit: LIMIT, most_bytes: 100 }.apply(lines(1), &columns()), Err(Broke::NotStarted { code: 2 }));
    }
}
