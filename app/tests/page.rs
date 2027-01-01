//! What the page says is written in the language of the browser, so its checks are, too. They need `node`, and nothing else of it.
use std::io::ErrorKind;
use std::process::Command;

#[test]
fn the_page_blames_the_right_one() {
    match Command::new("node").arg("tests/page.mjs").output() {
        Ok(end) => assert!(end.status.success(), "{}{}", String::from_utf8_lossy(&end.stdout), String::from_utf8_lossy(&end.stderr)),
        // Whoever only builds the program does not need it. Where the changes are checked it has to be there.
        Err(error) if error.kind() == ErrorKind::NotFound && std::env::var_os("CI").is_none() => eprintln!("the page was not checked: there is no \"node\" here"),
        Err(error) => panic!("node: {error}"),
    }
}
