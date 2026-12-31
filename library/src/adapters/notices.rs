//! Messages as lines of a file, one after the other, each a small JSON text.
use crate::tell::{Message, Tell};
use std::fs::OpenOptions;
use std::io::{Read, Result, Seek, SeekFrom, Write};
use std::path::PathBuf;

pub struct Notices(pub PathBuf);
impl Notices {
    fn add(&self, message: &Message) -> Result<()> {
        let mut file = OpenOptions::new().read(true).append(true).create(true).open(&self.0)?;
        let mut line = serde_json::to_vec(message)?;
        line.push(b'\n');
        // The disk was full in the middle of a line? Then this one begins on a new line.
        if file.seek(SeekFrom::End(0))? > 0 {
            let mut last = [0];
            file.seek(SeekFrom::End(-1))?;
            file.read_exact(&mut last)?;
            if last != *b"\n" {
                line.insert(0, b'\n');
            }
        }
        file.write_all(&line)
    }
}
impl Tell for Notices {
    fn tell(&self, message: &Message) -> bool {
        self.add(message).is_ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scratch::Scratch;

    #[test]
    fn a_line_that_was_cut_off_does_not_spoil_the_next_one() {
        let folder = Scratch::new("notices");
        let notices = Notices(folder.path("notices.jsonl"));
        let message = |n: i64| Message { id: format!("numbers_begins:{n}"), at: String::new(), text: "a\nb".into(), who: vec![], more: 0 };
        assert!(notices.tell(&message(1)));
        OpenOptions::new().append(true).open(&notices.0).unwrap().write_all(b"{\"id\": \"cut").unwrap();
        assert!(notices.tell(&message(2)));
        let lines: Vec<_> = std::fs::read_to_string(&notices.0).unwrap().lines().map(|l| serde_json::from_str::<Message>(l).ok()).collect();
        assert_eq!(lines, [Some(message(1)), None, Some(message(2))]);
        assert!(!Notices(folder.path("no/such/folder")).tell(&message(3)));
    }
}
