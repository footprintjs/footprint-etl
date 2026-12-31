//! The real program with real scripts, a real clock and real signals. A few seconds each. A check waits until something has
//! happened, and never for a fixed time: a busy computer needs longer.
use footprint_etl::book::Reader;
use footprint_etl::door::sqlite::{Db, How};
use footprint_etl::time::{RealTime, Time};
use serde_json::{Value, json};
use std::io::Write;
use std::os::unix::process::CommandExt;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};
use std::thread::sleep;
use std::time::{Duration, Instant};

const SECRET: &str = "a-secret-word-4711";
/// So long may a script take, in thousandths of a second.
const LIMIT: i64 = 300;

unsafe extern "C" {
    fn signal(number: i32, handler: usize) -> usize;
}
/// Before a program starts: the wishes to end reach it (0), or whoever starts it has switched them off (1). The checks themselves
/// may run with some of them switched off, and a program gets that from whoever starts it.
fn wishes(program: &mut Command, numbers: &'static [i32], how: usize) {
    let set = move || {
        // SAFETY: a plain system call that is allowed between the two steps of a start.
        numbers.iter().for_each(|number| unsafe { signal(*number, how); });
        Ok(())
    };
    // SAFETY: it only calls `signal`.
    unsafe { program.pre_exec(set) };
}

/// A folder of its own for each check. It goes away at the end.
struct Folder(PathBuf);
impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
/// The running program. It ends with its check, also when the check fails.
struct Running(Child);
impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
struct Done {
    code: Option<i32>,
    out: String,
    err: String,
}
impl Done {
    fn json(&self) -> Value {
        serde_json::from_str(&self.out).unwrap_or_else(|e| panic!("{e}: {} {}", self.out, self.err))
    }
}
impl Folder {
    fn empty() -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let path = std::env::temp_dir().join(format!("footprint-etl-program-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed)));
        std::fs::create_dir_all(&path).unwrap();
        Self(path)
    }
    /// Two sources: "servers" with a list, and "clients" that come and go.
    fn new() -> Self {
        let folder = Self::empty();
        folder.write("load.sh", "echo \"the login is $TOKEN\" >&2\n[ -e slow ] && sleep 5\n[ -e auth ] && { echo \"load error=\\\"$TOKEN\\\"\"; exit 3; }\necho \"load,node=n1 cpu=$(cat cpu),free=7i\"\n[ -e gone ] || echo 'load,node=n2 cpu=12.25,free=9i'\n");
        folder.write("clients.sh", "echo 'use,client=c1 in=10'\necho 'use,client=c2 in=20'\n");
        folder.write("cpu", "41.5");
        let settings = json!({
            "pace_s": 1, "book": "facts.db", "rows": "rows.db", "record": "trouble.json", "busy_ms": 100,
            "tell": {"misses": 2, "seconds": 2, "file": "notices.jsonl"},
            "sources": [
                {"name": "servers", "program": {"command": ["/bin/sh", "load.sh"], "settings": {"PATH": "/bin:/usr/bin", "TOKEN": SECRET}},
                 "limit_ms": LIMIT, "exit_codes": {"3": "said_refused"},
                 "line": "load", "thing_from": ["node"], "things": {"listed": ["n1", "n2"]},
                 "values": [{"name": "cpu", "what": "how busy the processor is", "unit": "percent", "decimals": 1}, {"name": "free", "what": "free places", "unit": "places"}]},
                {"name": "clients", "program": {"command": ["/bin/sh", "clients.sh"]}, "limit_ms": LIMIT,
                 "line": "use", "thing_from": ["client"], "things": {"come_and_go": {"most": 1, "by": [["in"]], "add_up": ["in"]}},
                 "values": [{"name": "in", "what": "bytes in", "unit": "bytes"}]},
            ],
        });
        folder.write("settings.json", &settings.to_string());
        folder
    }
    fn write(&self, name: &str, text: &str) {
        std::fs::write(self.0.join(name), text).unwrap();
    }
    fn remove(&self, name: &str) {
        std::fs::remove_file(self.0.join(name)).unwrap();
    }
    /// Its settings, changed a little.
    fn change(&self, how: impl FnOnce(&mut Value)) {
        let mut settings = serde_json::from_slice(&std::fs::read(self.0.join("settings.json")).unwrap()).unwrap();
        how(&mut settings);
        self.write("settings.json", &settings.to_string());
    }
    /// The first moment of its book, on its own line and as people write it.
    fn first(&self) -> (i64, String) {
        let reader = Reader::open(&self.0.join("facts.db"), Duration::from_secs(1)).unwrap();
        let view = reader.view(&RealTime::default().clocks()).unwrap().unwrap();
        (view.alive.first.0, view.eras.wall(view.alive.first).to_string())
    }
    fn program(&self, command: &str, words: &[&str]) -> Command {
        let mut program = Command::new(env!("CARGO_BIN_EXE_footprint-etl"));
        program.arg(command).arg(self.0.join("settings.json")).args(words).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
        wishes(&mut program, &[1, 2, 15], 0);
        program
    }
    fn ask(&self, command: &str, words: &[&str]) -> Done {
        let done = self.program(command, words).output().unwrap();
        Done { code: done.status.code(), out: String::from_utf8(done.stdout).unwrap(), err: String::from_utf8(done.stderr).unwrap() }
    }
    /// Start it, and wait until something is saved.
    fn run(&self) -> Running {
        self.run_with(&mut self.program("run", &[]))
    }
    fn run_with(&self, program: &mut Command) -> Running {
        let running = Running(program.spawn().unwrap());
        until("its first look is saved", || matches!(self.health(), (Some(0), said) if said["saved_until"].is_string() && said["troubles"] == json!(0)));
        running
    }
    /// How the command ends, and what it says.
    fn health(&self) -> (Option<i32>, Value) {
        let done = self.ask("health", &[]);
        (done.code, done.json())
    }
    /// It looks, and it knows what is missing.
    fn until_it_says(&self, kind: &str) {
        until(kind, || matches!(self.health(), (Some(0), said) if said["the_first_of_them"][0]["kind"] == json!(kind)));
    }
    fn notices(&self) -> Vec<String> {
        let text = std::fs::read_to_string(self.0.join("notices.jsonl")).unwrap_or_default();
        let id = |line: &str| serde_json::from_str::<Value>(line).unwrap()["id"].as_str().unwrap().split(':').next().unwrap().to_owned();
        text.split_inclusive('\n').filter(|line| line.ends_with('\n')).map(id).collect()
    }
    fn until_it_told(&self, kind: &str) {
        until(kind, || self.notices().iter().any(|told| told == kind));
    }
    /// All files, as they are on the disk.
    fn files(&self) -> Vec<(String, Vec<u8>)> {
        std::fs::read_dir(&self.0).unwrap().map(|f| f.unwrap().path()).map(|p| (p.file_name().unwrap().to_string_lossy().into_owned(), std::fs::read(p).unwrap())).collect()
    }
}
fn wish(running: &Running, name: &str) {
    assert!(Command::new("/bin/kill").args([name, &running.0.id().to_string()]).status().unwrap().success());
}
/// End it as a person does, with Ctrl-C.
fn end(running: Running) -> Done {
    wish(&running, "-INT");
    ended(running)
}
/// Wait for its end, and read what it said.
fn ended(mut running: Running) -> Done {
    let child = &mut running.0;
    let mut code = None;
    until("it ends", || {
        code = child.try_wait().unwrap();
        code.is_some()
    });
    // Without a pipe of ours there is nothing to read.
    let read = |from: Option<Box<dyn std::io::Read>>| {
        let mut text = String::new();
        from.map(|mut from| from.read_to_string(&mut text).unwrap());
        text
    };
    Done { code: code.unwrap().code(), out: read(child.stdout.take().map(|o| Box::new(o) as _)), err: read(child.stderr.take().map(|e| Box::new(e) as _)) }
}
fn until(what: &str, mut is_so: impl FnMut() -> bool) {
    let begun = Instant::now();
    while !is_so() {
        assert!(begun.elapsed() < Duration::from_secs(30), "it never came: {what}");
        sleep(Duration::from_millis(50));
    }
}
/// The reasons on a card, without what a busy computer does to a script and to us: a script that really had all its time, and a look in
/// which the sudden end came.
fn reasons(card: &Value, limit: i64) -> Vec<&str> {
    let gaps = card["gaps"].as_array().unwrap();
    let why = |n: usize| gaps.get(n).map_or("", |gap| gap["why"].as_str().unwrap());
    let is_ours = |n: &usize| !(why(*n) == "no_answer" && gaps[*n]["first_look"]["waited_ms"].as_i64() >= Some(limit)) && !(why(*n) == "cut_off" && why(n + 1) == "no_sign_of_life");
    (0..gaps.len()).filter(is_ours).map(why).collect()
}
fn holds(bytes: &[u8], word: &str) -> bool {
    bytes.windows(word.len()).any(|w| w == word.as_bytes())
}
/// The time of the book, wide enough for all of it.
fn period() -> [String; 2] {
    let now = std::time::SystemTime::UNIX_EPOCH.elapsed().unwrap().as_secs() as i64;
    [now - 60, now + 60].map(|at| footprint_etl::time::Wall(at).to_string())
}

#[test]
fn a_whole_life_with_a_refusal_an_accident_and_a_goodbye() {
    let folder = Folder::new();
    // It never begins a new book by itself, and a book that is there stays.
    let before = folder.ask("run", &[]);
    assert_eq!((before.code, before.err.starts_with("there is no book at ")), (Some(2), true), "{}", before.err);
    assert_eq!((folder.ask("new", &[]).code, folder.ask("new", &[]).code), (Some(0), Some(2)));
    // The script shows its login on its error output. Nobody hears that from us.
    let check = folder.ask("check", &[]);
    assert_eq!((check.code, check.out.as_str(), check.err.as_str()), (Some(0), "servers: 2 of 2 came\nclients: 2 came\n", ""));
    assert_eq!(folder.ask("health", &[]).code, Some(1), "it never looked");
    let [from, to] = period();
    let empty = folder.ask("card", &[&from, &to, "servers"]);
    assert_eq!((empty.code, empty.out.as_str(), empty.err.as_str()), (Some(2), "", "the book is still empty\n"));

    let one = folder.run();
    folder.write("auth", "");
    folder.until_it_says("said_refused");
    folder.until_it_told("numbers_begins");
    folder.remove("auth");
    folder.until_it_told("numbers_over");
    // An accident: it is killed, and nobody can say goodbye.
    drop(one);
    let (code, said) = folder.health();
    assert_eq!((code, &said["looks"], &said["runs"], &said["stopped_by_somebody"]), (Some(1), &json!(false), &json!(false), &json!(false)));
    // It has to be silent for a while before anybody gets a message about that.
    until("it is silent for longer than two looks", || folder.health().1["last_sign_s_ago"].as_i64() > Some(3));
    let two = folder.run();
    folder.until_it_told("program_was_silent");
    let done = end(two);
    assert_eq!((done.code, done.out.ends_with("Goodbye.\n"), done.err.as_str()), (Some(0), true, ""), "{}", done.out);
    assert!(matches!(folder.health(), (Some(1), said) if said["stopped_by_somebody"] == json!(true)));

    let [from, to] = period();
    let card = folder.ask("card", &[&from, &to, "servers", "n1", "cpu"]).json();
    assert_eq!((&card["adds_up"], &card["mean"]), (&json!(true), &json!(41.5)));
    assert_eq!(reasons(&card, LIMIT), ["refused", "no_sign_of_life"], "{card:#}");
    // A client without any row has its totals all the same.
    let client = folder.ask("card", &[&from, &to, "clients", "c1", "in"]).json();
    assert_eq!((&client["adds_up"], &client["mean"], &client["only_whole_hours"]), (&json!(true), &json!(10), &json!(true)), "{client:#}");
    assert!(client["minutes_active_without_a_row"].is_string());

    assert_eq!(folder.notices(), ["numbers_begins", "numbers_over", "program_was_silent"]);
    for (name, bytes) in folder.files() {
        assert!(name == "settings.json" || !holds(&bytes, SECRET), "the secret word is in {name}");
    }
}

/// Finding: somebody deleted the notebook of a running program. `health` said that nobody looks, and a second program could begin next to
/// it. Then each of the two lost every other look, and the team got a message every few seconds.
#[test]
fn a_second_program_never_looks_next_to_the_first_one() {
    let folder = Folder::new();
    // The next look is far away. So the loop has to notice it while it waits.
    folder.change(|settings| settings["pace_s"] = json!(3600));
    folder.ask("new", &[]);
    let one = folder.run();
    // This look speaks until the next full hour. But of that nobody can know what has not come yet.
    let [from, to] = period();
    let not_yet = folder.ask("card", &[&from, &to, "servers"]).json()["minutes_nobody_can_know"]["not_yet"].clone();
    assert_ne!(not_yet, json!("0:00"));
    let soon = footprint_etl::time::Wall(std::time::SystemTime::UNIX_EPOCH.elapsed().unwrap().as_secs() as i64 + 30).to_string();
    let done = folder.ask("forget", &[&soon]);
    assert_eq!((done.code, done.out.as_str(), done.err.ends_with(&format!(". It knows nothing from {soon} on\n"))), (Some(2), "", true), "{}", done.err);
    let second = || folder.ask("run", &[]);
    let refused = format!("another program is writing into {}\n", folder.0.join("facts.db").display());
    assert_eq!((second().code, second().err), (Some(2), refused.clone()));
    folder.remove("facts.db.notes");
    until("the notebook is back", || folder.health().0 == Some(0));
    assert_eq!((second().code, second().err), (Some(2), refused.clone()));
    // The first one is held up. Somebody deletes the notebook again, and starts another program: that one has the book from now on.
    wish(&one, "-STOP");
    folder.remove("facts.db.notes");
    let two = folder.run();
    wish(&one, "-CONT");
    let done = ended(one);
    assert_eq!((done.code, done.out.as_str(), done.err), (Some(2), "It looks every 3600 seconds.\n", refused));
    assert_eq!(folder.health().0, Some(0));
    assert_eq!(end(two).code, Some(0));
    let [from, to] = period();
    let card = folder.ask("card", &[&from, &to, "servers", "n1", "cpu"]).json();
    assert_eq!((&card["adds_up"], reasons(&card, LIMIT), folder.notices()), (&json!(true), vec![], vec![]), "{card:#}");
}

/// Finding: with its window closed the loop ended at the first line that it wanted to write, and that was the one about a trouble.
#[test]
fn a_closed_screen_ends_neither_the_loop_nor_its_messages() {
    let folder = Folder::new();
    folder.ask("new", &[]);
    let screen = || {
        let (nobody, screen) = std::io::pipe().unwrap();
        drop(nobody);
        screen
    };
    let one = folder.run_with(folder.program("run", &[]).stdout(screen()).stderr(screen()));
    std::fs::rename(folder.0.join("facts.db"), folder.0.join("away.db")).unwrap();
    folder.until_it_told("database_begins");
    std::fs::rename(folder.0.join("away.db"), folder.0.join("facts.db")).unwrap();
    folder.until_it_told("database_over");
    assert_eq!(end(one).code, Some(0));
    // The same for a question whose reader has had enough. Only the end of the command says something then.
    let code = |command: &str, words: &[&str]| folder.program(command, words).stdout(screen()).stderr(screen()).status().unwrap().code();
    assert_eq!(code("health", &[]), Some(1), "it does not look any more");
    assert_eq!(code("card", &["now", "then", "servers"]), Some(2), "nobody understands this time");
}

/// As after Ctrl-S: whoever wants to write one more line waits for ever.
#[test]
fn a_screen_that_stands_still_holds_up_nobody() {
    let folder = Folder::new();
    folder.ask("new", &[]);
    let (reader, screen) = std::io::pipe().unwrap();
    let mut full = screen.try_clone().unwrap();
    // It fills the pipe and then waits in there until the check is over.
    std::thread::spawn(move || while full.write(&[b' '; 1000]).is_ok() {});
    until("nothing more goes into it", || {
        let before = written(&reader);
        sleep(Duration::from_millis(100));
        before > 0 && written(&reader) == before
    });
    let one = folder.run_with(folder.program("run", &[]).stdout(screen));
    folder.write("auth", "");
    folder.until_it_says("said_refused");
    assert_eq!(end(one).code, Some(0));
}
/// So many bytes wait in this pipe.
fn written(pipe: &std::io::PipeReader) -> i32 {
    use std::os::fd::AsRawFd;
    unsafe extern "C" {
        fn ioctl(file: i32, what: std::ffi::c_ulong, ...) -> i32;
    }
    let mut n = 0i32;
    // SAFETY: a plain question (FIONREAD) about an open pipe, and the answer is ours.
    unsafe { ioctl(pipe.as_raw_fd(), if cfg!(target_os = "macos") { 0x4004_667f } else { 0x541b }, &mut n) };
    n
}

/// Some programs that start others ignore the end of their children, and whoever they start begins with that.
#[test]
fn whoever_starts_it_may_ignore_the_end_of_children() {
    let folder = Folder::new();
    let mut program = folder.program("check", &[]);
    wishes(&mut program, if cfg!(target_os = "macos") { &[20] } else { &[17] }, 1);
    let done = program.output().unwrap();
    assert_eq!((done.status.code(), String::from_utf8(done.stdout).unwrap().as_str()), (Some(0), "servers: 2 of 2 came\nclients: 2 came\n"));
}

/// `nohup` switches off the wish of a closed terminal. Then it stays off, and the other ones still count.
#[test]
fn started_for_a_life_without_its_terminal_it_goes_on_when_that_is_closed() {
    let folder = Folder::new();
    folder.ask("new", &[]);
    let mut program = folder.program("run", &[]);
    wishes(&mut program, &[1], 1);
    let mut one = folder.run_with(&mut program);
    let saved = || folder.health().1["saved_until"].as_str().map(str::to_owned);
    wish(&one, "-HUP");
    // The look that is just running would be saved in any case.
    for _ in 0..3 {
        let before = saved();
        until("it looks again", || saved() > before);
    }
    assert!(one.0.try_wait().unwrap().is_none());
    wish(&one, "-TERM");
    until("it ends", || one.0.try_wait().unwrap().is_some());
    assert!(matches!(folder.health(), (Some(1), said) if said["stopped_by_somebody"] == json!(true)));
}

#[test]
fn a_question_with_a_name_that_nobody_has_is_refused() {
    let folder = Folder::new();
    folder.ask("new", &[]);
    end(folder.run());
    let [from, to] = period();
    let refused = |words: &[&str]| {
        let done = folder.ask("card", words);
        assert_eq!(done.code, Some(2), "{}", done.out);
        done.err
    };
    // Finding: a misspelled system looked like one that nobody ever asked.
    assert_eq!(refused(&[&from, &to, "servers", "N-1", "cpu"]), "nobody in the source \"servers\" was ever called \"N-1\". Is it one of these? [\"n1\"]\n");
    assert_eq!(refused(&[&from, &to, "servers", "n9"]), "nobody in the source \"servers\" was ever called \"n9\"\n");
    assert_eq!(refused(&[&from, &to, "server"]), "neither the settings nor the book have a source \"server\"\n");
    assert_eq!(refused(&[&from, &to, "servers", "n1", "cpus"]), "the source \"servers\" has no number \"cpus\"\n");
    // A time that ends before it begins, or right there.
    for [from, to] in [[&to, &from], [&from, &from]] {
        assert_eq!(refused(&[from, to, "servers"]), "the end is not after the beginning\n");
    }
    // Where things come and go, "it was not there" is the right answer. But not for a name that is only written in another way.
    assert_eq!(folder.ask("card", &[&from, &to, "clients", "c9"]).json()["minutes_with_a_number"], json!("0:00"));
    assert_eq!(refused(&[&from, &to, "clients", "C-1"]), "nobody in the source \"clients\" was ever called \"C-1\". Is it one of these? [\"c1\"]\n");
}

/// Finding: with a year too much everything was gone, and the answer was "0 rows are gone".
#[test]
fn with_a_time_that_has_not_come_yet_nothing_is_deleted() {
    let folder = Folder::new();
    folder.ask("new", &[]);
    assert_eq!(folder.ask("forget", &["2030-01-01T00:00"]).err, "the book is still empty\n");
    end(folder.run());
    let too_far = folder.ask("forget", &["2130-01-01T00:00"]);
    assert_eq!((too_far.code, too_far.out.as_str()), (Some(2), ""));
    assert!(too_far.err.starts_with("nothing is deleted: the book ends at ") && too_far.err.contains(". It knows nothing from 2130-01-01T00:00:00"), "{}", too_far.err);
    let [from, to] = period();
    let minutes = || folder.ask("card", &[&from, &to, "servers"]).json()["minutes_with_a_number"].clone();
    let before = minutes();
    // A time is written as the clock of the computer shows it, also where that is half an hour away from all others.
    let there = folder.program("forget", &["2130-01-01T00:00"]).env("TZ", "Asia/Kolkata").output().unwrap();
    assert!(String::from_utf8_lossy(&there.stderr).ends_with(". It knows nothing from 2130-01-01T00:00:00+05:30 on\n"), "{}", String::from_utf8_lossy(&there.stderr));
    let nothing = folder.ask("forget", &["2020-01-01T00:00"]);
    assert!(nothing.out.starts_with("0 rows are gone. Everything is kept from 20") && nothing.out.ends_with(" on.\n"), "{}{}", nothing.out, nothing.err);
    assert_eq!(minutes(), before);
    assert_ne!(before, json!("0:00"));
}

/// Both files forget the same time, and all that is newer stays.
#[test]
fn what_is_older_than_that_goes_from_both_files() {
    let folder = Folder::new();
    folder.ask("new", &[]);
    end(folder.run());
    let (first, was) = folder.first();
    // As if there had been one more look, five hours earlier.
    let write = |file: &str, commands: &[&str]| {
        let db = Db::open(&folder.0.join(file), How::Write, Duration::from_secs(1)).unwrap();
        for command in commands {
            db.run(command, &[(first - 18_000).into(), first.into()]).unwrap();
        }
    };
    write("facts.db", &[
        "INSERT INTO said SELECT series, ?1, number, why, place, seen, above, good, total, over, same, nth FROM said WHERE at = ?2",
        "INSERT INTO clock SELECT ?1, era, shift FROM clock WHERE at = ?2",
        "UPDATE alive SET first = ?1, kept_from = ?1 WHERE first = ?2",
    ]);
    write("rows.db", &[
        "INSERT INTO looks SELECT source, ?1, ?1 + 1, wall - 18000, came, left_out, not_used, names FROM looks WHERE at = ?2",
        "INSERT INTO came SELECT source, ?1, name, numbers FROM came WHERE at = ?2",
    ]);
    let (_, old) = folder.first();
    let then = |at: &str| {
        let then = &folder.ask("then", &[at, "clients", "c2", "in"]).json()[0];
        [then["value"].clone(), then["why"].clone()]
    };
    assert_eq!([then(&old), then(&was)], [[json!(20), Value::Null], [json!(20), Value::Null]]);
    let limit = footprint_etl::time::Wall(footprint_etl::time::read(&was).unwrap().0 - 7200).to_string();
    let done = folder.ask("forget", &[&limit]);
    // Only whole hours go. So it is the hour in which this time lies.
    assert!(done.out.ends_with(&format!(" rows are gone. Everything is kept from {}:00:00{} on.\n", &limit[..13], &limit[19..])), "{} {}", done.out, done.err);
    assert_eq!([then(&old), then(&was)], [[Value::Null, json!("no_longer_kept")], [json!(20), Value::Null]]);
    let rows = |file: &str, table: &str| {
        let db = Db::open(&folder.0.join(file), How::Read, Duration::from_secs(1)).unwrap();
        db.one(&format!("SELECT count(*) FROM {table} WHERE at < ?"), &[(first - 10_800).into()], |row| row.number(0)).unwrap()
    };
    assert_eq!([rows("rows.db", "looks"), rows("rows.db", "came")], [Some(0), Some(0)]);
}

/// Finding: once a source or a number was taken out of the settings, nobody could ask for what was saved of it.
#[test]
fn what_somebody_took_out_of_the_settings_can_still_be_asked_for() {
    let folder = Folder::new();
    folder.ask("new", &[]);
    end(folder.run());
    folder.change(|settings| {
        settings["sources"].as_array_mut().unwrap().pop();
        settings["sources"][0]["values"].as_array_mut().unwrap().pop();
    });
    let ([from, to], (_, at)) = (period(), folder.first());
    let mean = |source: &str, system: &str, number: &str| folder.ask("card", &[&from, &to, source, system, number]).json()["mean"].clone();
    assert_eq!([mean("servers", "n1", "free"), mean("clients", "c1", "in")], [json!(7), json!(10)]);
    assert_eq!(folder.ask("then", &[&at, "servers", "n1", "free"]).json()[0]["value"], json!(7));
    let partner = |source: &str, number: &str, name: &str| {
        let system = &folder.ask("connect", &[&at, source, number, "name", name]).json()["systems"][0];
        [system["system"].clone(), system["then"][0]["value"].clone()]
    };
    assert_eq!([partner("servers", "free", "N-1"), partner("clients", "in", "C_2")], [[json!("n1"), json!(7)], [json!("c2"), json!(20)]]);
}

/// The number has one decimal, and so has its change.
#[test]
fn a_change_is_meant_as_the_number_is_written() {
    let folder = Folder::new();
    folder.ask("new", &[]);
    let one = folder.run();
    folder.write("cpu", "41.9");
    let [from, to] = period();
    until("the new number is saved", || folder.ask("card", &[&from, &to, "servers", "n1", "cpu"]).json()["highest"] == json!(41.9));
    end(one);
    let (_, at) = folder.first();
    let connect = |change: &str| folder.ask("connect", &[&at, "servers", "cpu", "time", "60", change]).json()["answer"].clone();
    assert_eq!([connect("0.4"), connect("0.5")], [json!("near_in_time"), json!("too_far_in_time")]);
}

/// The first try before the loop begins.
#[test]
fn check_tells_what_is_missing_and_how_old_it_is_and_ends_with_1() {
    let folder = Folder::new();
    folder.write("gone", "");
    let done = folder.ask("check", &[]);
    assert!(done.code == Some(1) && done.out.starts_with("servers: 1 of 2 came\n  n2: no number: no line was about it (") && done.out.ends_with("\nclients: 2 came\n"), "{}", done.out);
    // Finding: a line that nobody could use was passed over in silence, and so was a client without a number.
    folder.write("clients.sh", "echo 'use,client=c1 in=10'\necho 'use,client=c2 out=20'\necho 'use,client= in=30'\n");
    let done = folder.ask("check", &[]);
    assert!(done.out.contains("\nclients: 2 came, lines not used: 1\n  c2, in: no number: a line was about it, but without this number ("), "{}", done.out);
    // Finding: when a source said nothing, the answer did not say which one it was.
    folder.write("load.sh", "");
    let done = folder.ask("check", &[]);
    assert!(done.code == Some(1) && done.out.starts_with("servers: no number: "), "{}", done.out);
    // A wrong field, and many systems. Nobody reads through a long list.
    folder.write("load.sh", "for n in $(seq 30); do echo \"load,node=m$n free=7i\"; done\n");
    folder.change(|settings| settings["sources"][0]["things"] = json!({"learned": {}}));
    let done = folder.ask("check", &[]);
    assert!(done.out.starts_with("servers: 30 came\n") && done.out.contains("\n  and 10 more\nclients: "), "{}", done.out);
    folder.change(|settings| settings["sources"][0]["things"] = json!({"listed": ["n1", "n2"]}));
    // How old a number may be stands in the settings.
    folder.change(|settings| settings["sources"][0]["oldest_s"] = json!(30));
    folder.write("load.sh", "now=$(date +%s)\necho \"load,node=n1 cpu=1,free=7i $((now - 60))000000000\"\necho \"load,node=n2 cpu=1,free=7i $((now - 2))000000000\"\n");
    let done = folder.ask("check", &[]);
    assert!(done.code == Some(1) && done.out.starts_with("servers: 1 of 2 came, lines not used: 1\n  n1: no number: ") && done.out.contains("\"limit_s\":30"), "{}", done.out);
}

/// In the night in which summer ends the clock shows an hour twice, and when it begins, one never.
#[test]
fn a_time_that_the_clock_showed_twice_needs_its_zone() {
    let folder = Folder::new();
    folder.ask("new", &[]);
    let said = |from: &str| {
        let done = folder.program("card", &[from, "2130-01-01T00:00", "servers"]).env("TZ", "Europe/Berlin").output().unwrap();
        String::from_utf8(done.stderr).unwrap()
    };
    assert_eq!(said("2026-10-25T02:30"), "on this day the clock showed \"2026-10-25T02:30\" twice. So it needs its zone, as in \"2026-10-25T02:30+01:00\"\n");
    assert_eq!(said("2026-03-29T02:30"), "on this day the clock never showed \"2026-03-29T02:30\"\n");
    assert_eq!([said("2026-10-25T02:30+01:00"), said("2026-10-25T03:30")], ["the book is still empty\n", "the book is still empty\n"]);
}

/// Finding: whoever needed more than ten seconds for a message was cut off, whatever the app knew about it.
#[test]
fn the_program_for_the_messages_gets_the_time_of_the_settings() {
    let folder = Folder::new();
    folder.change(|settings| settings["tell"] = json!({"misses": 1, "seconds": 0, "limit_s": 1, "program": {"command": ["/bin/sh", "tell.sh"]}}));
    folder.write("tell.sh", "[ -e told ] || echo $$ > told; exec /bin/sleep 60\n");
    // Finding: a look waits for this program, too. So 0.2 seconds more have to fit into the time of a look.
    let done = folder.ask("new", &[]);
    assert_eq!((done.code, done.err.as_str()), (Some(2), "one look may take 1.2 seconds, and that is too long for a look every 1 seconds\n"));
    folder.change(|settings| settings["pace_s"] = json!(2));
    assert_eq!(folder.ask("new", &[]).code, Some(0));
    let one = folder.run();
    folder.write("auth", "");
    let its_number = || std::fs::read_to_string(folder.0.join("told")).unwrap_or_default().trim().to_owned();
    until("the message is on its way", || !its_number().is_empty());
    until("its second is over", || !Command::new("/bin/kill").args(["-0", &its_number()]).stderr(Stdio::null()).status().unwrap().success());
    assert_eq!(end(one).code, Some(0));
}

#[test]
fn settings_that_are_not_understood_never_show_their_text() {
    let folder = Folder::new();
    let text = std::fs::read_to_string(folder.0.join("settings.json")).unwrap();
    let secret = format!("\"pace_s\":\"{SECRET}\"");
    for wrong in [text.replace("\"TOKEN\":", "\"TOKEN\" "), text.replace("\"limit_ms\"", "\"limits\""), text.replace("\"pace_s\":1", "\"pace_s\":0"), text.replace("\"pace_s\":1", &secret)] {
        assert_ne!(wrong, text);
        folder.write("settings.json", &wrong);
        let done = folder.ask("run", &[]);
        assert_eq!((done.code, done.out.as_str(), done.err.contains(SECRET)), (Some(2), "", false), "{}", done.err);
    }
}

/// Rows without a place would only be missed at the first look.
#[test]
fn without_a_place_for_the_rows_nothing_begins() {
    let folder = Folder::new();
    let text = std::fs::read_to_string(folder.0.join("settings.json")).unwrap();
    folder.write("settings.json", &text.replace("\"rows\":\"rows.db\",", ""));
    let done = folder.ask("new", &[]);
    assert_eq!((done.code, done.err.as_str()), (Some(2), "where things come and go, it needs a file for their rows\n"));
    assert!(!folder.0.join("facts.db").exists());
}

/// The example for whoever is new here, as the README tells it.
#[test]
fn the_example_does_what_the_readme_says() {
    let folder = Folder::empty();
    for file in std::fs::read_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/example")).unwrap().map(|f| f.unwrap()) {
        std::fs::copy(file.path(), folder.0.join(file.file_name())).unwrap();
    }
    assert_eq!(folder.ask("new", &[]).code, Some(0));
    let check = folder.ask("check", &[]);
    assert_eq!((check.code, check.out.as_str()), (Some(0), "disks: 2 of 2 came\nclients: 2 came\n"), "{}", check.err);
    let one = folder.run();
    // It sleeps for five seconds and is ended after 0.4. The clients next to it are not held up.
    folder.write("slow", "");
    folder.until_it_says("limit");
    folder.write("refused", "");
    folder.remove("slow");
    folder.until_it_says("said_refused");
    end(one);
    let [from, to] = period();
    let card = folder.ask("card", &[&from, &to, "disks", "two", "free"]).json();
    assert_eq!((&card["mean"], &card["adds_up"]), (&json!(812), &json!(true)), "{card:#}");
    let mut why = reasons(&card, i64::MAX);
    why.dedup();
    assert_eq!(why, ["no_answer", "refused"], "{card:#}");
    // Nobody told us that one. It is made out of the two others.
    assert_eq!(folder.ask("card", &[&from, &to, "disks", "two", "used"]).json()["mean"], json!(188));
    let clients = folder.ask("card", &[&from, &to, "clients"]).json();
    assert_eq!((&clients["mean"], reasons(&clients, 400)), (&json!(2), vec![]), "{clients:#}");
    // "anna" is too small for a row, and still she has her sum.
    let anna = folder.ask("card", &[&from, &to, "clients", "anna", "read"]).json();
    assert_eq!((&anna["mean"], &anna["adds_up"]), (&json!(10), &json!(true)), "{anna:#}");
    assert_eq!(anna["minutes_with_a_number"], anna["minutes_active_without_a_row"]);
}

/// The transforms of the settings: a number out of two others, and then a program of the app.
fn changes(folder: &Folder, text: &str) {
    folder.write("change.sh", text);
    folder.change(|settings| {
        settings["pace_s"] = json!(2);
        let servers = &mut settings["sources"][0];
        servers["values"] = json!([
            {"name": "busy", "made": true, "what": "how busy it is", "unit": "", "decimals": 3},
            {"name": "free", "what": "free places", "unit": "places"},
        ]);
        servers["reads"] = json!([{"name": "percent", "field": "cpu", "decimals": 1}]);
        servers["transforms"] = json!([
            {"compute": {"busy": {"percent": 0.01}}},
            {"program": {"command": ["/bin/sh", "change.sh"], "settings": {"TOKEN": SECRET}, "limit_ms": LIMIT}},
        ]);
    });
}

#[test]
fn what_the_settings_say_about_transforms_is_done() {
    let folder = Folder::new();
    changes(&folder, "exec /usr/bin/sed 's/\"free\":7/\"free\":70/'\n");
    let check = folder.ask("check", &[]);
    assert_eq!((check.code, check.out.as_str(), check.err.as_str()), (Some(0), "servers: 2 of 2 came\nclients: 2 came\n", ""));
    assert_eq!(folder.ask("new", &[]).code, Some(0));
    let running = folder.run();
    let [from, to] = period();
    let mean = |thing: &str, value: &str| folder.ask("card", &[&from, &to, "servers", thing, value]).json()["mean"].clone();
    assert_eq!([mean("n1", "busy"), mean("n1", "free"), mean("n2", "busy"), mean("n2", "free")], [json!(0.415), json!(70), json!(0.123), json!(9)]);
    // It breaks, and says something that nobody may ever see.
    folder.write("change.sh", "echo $TOKEN\nexit 7\n");
    folder.until_it_says("transform_failed");
    let check = folder.ask("check", &[]);
    assert_eq!((check.code, check.out.as_str()), (Some(1), "servers: no number: our transform broke ({\"code\":7,\"transform\":2})\nclients: 2 came\n"));
    // The clients have none, so they do not even notice.
    let card = folder.ask("card", &[&from, &to, "servers"]).json();
    assert_eq!(reasons(&card, 0), ["our_transform"], "{card}");
    assert_eq!(folder.ask("card", &[&from, &to, "clients"]).json()["gaps"], json!([]));
    folder.write("change.sh", "echo $TOKEN\n");
    folder.until_it_says("transform_unreadable");
    folder.write("change.sh", "exec /bin/sleep 30\n");
    folder.until_it_says("transform_limit");
    assert_eq!(end(running).code, Some(0));
    for file in std::fs::read_dir(&folder.0).unwrap() {
        let file = file.unwrap();
        assert!(file.file_name() == "settings.json" || !holds(&std::fs::read(file.path()).unwrap(), SECRET), "{file:?}");
    }
}

#[test]
fn transforms_that_cannot_work_are_refused_before_anything_begins() {
    fn said(change: impl FnOnce(&mut Value)) -> String {
        let folder = Folder::new();
        changes(&folder, "exec /bin/cat\n");
        folder.change(|settings| change(&mut settings["sources"][0]));
        let done = folder.ask("new", &[]);
        assert_eq!(done.code, Some(if done.err.is_empty() { 0 } else { 2 }), "{}", done.err);
        done.err.trim_end().strip_prefix("in the source \"servers\": ").unwrap_or(&done.err).to_owned()
    }
    let error = |change: fn(&mut Value)| said(change);
    let factor = |factor: Value| said(|s| s["transforms"][0] = json!({"compute": {"busy": {"percent": factor}}}));
    assert_eq!(error(|_| ()), "");
    assert_eq!(error(|s| s["transforms"][0] = json!({"compute": {"busy": {"cpu": 1}}})), "\"cpu\" is neither one of its values nor of what it reads");
    assert_eq!(error(|s| s["transforms"][0] = json!({"compute": {"percents": {"percent": 1}}})), "\"percents\" is neither one of its values nor of what it reads");
    assert_eq!(error(|s| s["transforms"] = json!([{"compute": {"free": {"percent": 1}}}])), "\"busy\" is made by a transform, and there is none that makes it");
    assert_eq!(error(|s| s["transforms"][0] = json!({"compute": {"busy": {"percent": 1.23456789e-25}}})), "the factor for \"percent\" is no number, or has too many digits");
    assert_eq!(factor(json!("1.00000000000000011")), "");
    assert_eq!(factor(json!(0.123456789012345)), "");
    assert_eq!(factor(json!("ten")), "the factor for \"percent\" is no number, or has too many digits");
    // It is another number already when it arrives.
    assert_eq!(factor(json!(1.00000000000000022)), "the factor for \"percent\" is too long for a number, so write it as a text: \"0.123\"");
    assert_eq!(error(|s| s["transforms"][1]["program"]["limit_ms"] = json!(0)), "the program of a transform needs some time");
    assert_eq!(error(|s| s["transforms"] = json!([])), "it reads more than it saves, but there is no transform for it");
    assert_eq!(error(|s| (s["transforms"], s["reads"]) = (json!([]), json!([]))), "a value is made, but there is no transform");
    assert_eq!(error(|s| s["values"][0]["field"] = json!("cpu")), "a value that a transform makes has no field in the source");
    assert_eq!(error(|s| s["reads"][0]["decimals"] = json!(10)), "what it reads can have nine decimals at most");
    assert_eq!(error(|s| (s["reads"][0]["name"], s["transforms"][0]) = (json!("free"), json!({"compute": {"busy": {"free": 1}}}))), "the value \"free\" is there twice");
    assert!(error(|s| s["transforms"][1]["program"]["limit_ms"] = json!(5000)).starts_with("one look may take "));
}

#[test]
fn a_program_that_gives_new_names_says_so_in_the_settings() {
    let folder = Folder::new();
    changes(&folder, "echo '{\"thing\": \"all\", \"values\": {\"busy\": 0.5, \"free\": 16}}'\n");
    folder.change(|settings| {
        settings["sources"][0]["things"] = json!({"listed": ["all", "both"]});
        settings["sources"][0]["transforms"][1]["program"]["new_names"] = json!(true);
    });
    let out = folder.ask("check", &[]).out;
    assert!(out.starts_with("servers: 1 of 2 came") && out.contains("\n  both: no number: our transform gave no number for it that counts ("), "{out}");
    folder.change(|settings| settings["sources"][0]["transforms"][1]["program"]["new_names"] = json!(false));
    let out = folder.ask("check", &[]).out;
    assert!(out.starts_with("servers: 0 of 2 came") && out.contains("\n  all: no number: our transform made up this name, and the settings do not say that it may ("), "{out}");
}
