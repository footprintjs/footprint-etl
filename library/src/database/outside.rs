//! Nothing of one database stands anywhere but in its adapter.
use std::fs;
use std::path::{Path, PathBuf};

/// Names and habits of databases that we know.
const THEIRS: [&str; 6] = ["influx", "write_lp", "/api/v", "precision=", "\"/write", "\"/query"];

fn files(folder: &Path, all: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            files(&path, all);
        } else if path.extension().is_some_and(|ending| ending == "rs") {
            all.push(path);
        }
    }
}
/// What a file does, without its remarks and without its checks: these use a real adapter.
fn does(text: &str) -> String {
    let code = text.split("#[cfg(test)]\nmod tests {").next().unwrap();
    code.lines().filter(|line| !line.trim_start().starts_with("//")).collect::<Vec<_>>().join("\n").to_lowercase()
}

#[test]
fn no_word_of_a_database_stands_outside_its_adapter() {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut all = vec![];
    files(&src, &mut all);
    assert!(all.len() > 50, "the files are not found");
    for path in all {
        let name = path.strip_prefix(&src).unwrap().to_string_lossy().into_owned();
        // The list of adapters has to name it once, and files that are only checks may use it.
        let may = name.starts_with("adapters/influx/") || ["adapters/mod.rs", "database/outside.rs"].contains(&name.as_str()) || name.ends_with("tests.rs") || name.ends_with("stage.rs");
        let text = does(&fs::read_to_string(&path).unwrap());
        for word in THEIRS {
            assert!(may || !text.contains(word), "{name} knows {word:?}");
        }
    }
}
