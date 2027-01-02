//! Scripts, our door and an invented database, all over real connections.
use super::stage::{Base, Open, save, say};
use super::places::MOST_AT_ONCE;
use super::*;
use crate::scratch::Dice;
use std::io::Write;
use std::sync::Mutex;

const OK: &[u8] = b"HTTP/1.1 204 No Content\r\nX-Influxdb-Version: 2\r\n\r\n";
const WRITE: &str = "/from/disks/api/v2/write?org=o&bucket=b&precision=ns";

fn until(what: &str, mut is_so: impl FnMut() -> bool) {
    let end = Instant::now() + Duration::from_secs(20);
    while !is_so() {
        assert!(Instant::now() < end, "never: {what}");
        std::thread::sleep(Duration::from_millis(5));
    }
}
/// As many as are done, each with what came of it.
fn done(open: &Open, count: usize) -> Vec<Done> {
    let (mut notes, mut all) = (open.notes(), vec![]);
    until("all are noted", || {
        all.extend(notes.news());
        all.len() >= count
    });
    all
}

/// The promise of this whole part: with us in between the database gets the same bytes, and the script hears the same answer.
#[test]
fn nobody_can_tell_whether_we_are_in_between() {
    // It repeats what came, so the answer depends on every byte of it.
    let base = Base::new(|request| {
        let code = [200, 204, 400, 401, 404, 422, 429, 500, 503][request.body.len() % 9];
        let text = [request.target.as_bytes(), b"|", &request.body].concat();
        let body = if code == 204 { vec![] } else { [format!("Content-Length: {}\r\n\r\n", text.len()).as_bytes(), &text].concat() };
        [format!("HTTP/1.1 {code} Word {code}\r\nRetry-After: 7\r\n").as_bytes(), if code == 204 { b"\r\n" } else { b"" }, &body].concat()
    });
    let open = Open::to(&format!("http://{}", base.at), |_| ());
    let mut dice = Dice::new(7);
    for _ in 0..60 {
        let size = dice.pick(&[0, 1, 10, 500, 70_000, 300_000]) + dice.roll(9) as usize;
        let body: Vec<u8> = (0..size).map(|_| dice.pick(b"ab=, \n\\\"\0\xff\r0123")).collect();
        let path = dice.pick(&["/api/v2/write?org=o&bucket=b%20c&precision=ns", "/write?db=x", "/api/v2/query?org=B\u{fc}ro", "/health", "/"]);
        let in_pieces = dice.roll(3) == 0;
        let request = |before: &str| {
            let mut text = format!("POST {before}{path} HTTP/1.1\r\nHost: {}\r\nAuthorization: Token a\"b\\\r\nContent-Type: text/plain; charset=utf-8\r\nUser-Agent: python/3\r\nAccept-Encoding: gzip, deflate\r\nAccept: */*\r\n", base.at).into_bytes();
            if in_pieces {
                text.extend(b"Transfer-Encoding: chunked\r\n\r\n");
                for piece in body.chunks(7000) {
                    text.extend([format!("{:x}\r\n", piece.len()).as_bytes(), piece, b"\r\n"].concat());
                }
                text.extend(b"0\r\n\r\n");
            } else {
                text.extend([format!("Content-Length: {}\r\n\r\n", body.len()).as_bytes(), &body].concat());
            }
            text
        };
        let before = base.came().len();
        // The end of the connection is its own business. All else is the same.
        let plain = |text: Vec<u8>| String::from_utf8_lossy(&text).replacen("Connection: close\r\n", "", 1);
        let (alone, with_us) = (plain(say(base.at, &request(""))), plain(say(open.at, &request("/from/disks"))));
        assert!(alone == with_us, "{path} {size}:\n{}\n{}", &alone.chars().take(300).collect::<String>(), &with_us.chars().take(300).collect::<String>());
        let [one, two] = &base.came()[before..] else { panic!("not two") };
        let sorted = |request: &Request| {
            let mut all: Vec<_> = request.headers.iter().filter(|(name, _)| !matches!(name.as_str(), "Content-Length" | "Transfer-Encoding")).cloned().collect();
            all.sort();
            all
        };
        assert!(one.body == two.body && (&one.method, &one.target) == (&two.method, &two.target));
        assert!(sorted(one) == sorted(two));
    }
}

#[test]
fn what_came_through_is_noted_with_what_came_of_it() {
    let base = Base::new(|request| match request.body.first() {
        Some(b'r') => b"HTTP/1.1 401 Unauthorized\r\nContent-Length: 2\r\n\r\nno".to_vec(),
        Some(b's') => vec![],
        _ => OK.to_vec(),
    });
    let open = Open::to(&format!("http://{}", base.at), |_| ());
    open.saves(&save(WRITE, "a b=1\n# a remark\n\n  c d=2"));
    open.saves(&save(WRITE, "r b=1"));
    // No answer: the connection just ends, as it would without us.
    assert_eq!(open.saves(&save(WRITE, "s b=1")), b"");
    open.saves(&save("/from/stranger/api/v2/write", "a b=1"));
    open.saves(&save("/api/v2/write", "a b=1"));
    say(open.at, b"GET /from/disks/health HTTP/1.1\r\n\r\n");
    let packed = String::from_utf8(save(WRITE, "xyz")).unwrap().replace("Host: 127.0.0.1", "Content-Encoding: gzip");
    open.saves(packed.as_bytes());
    open.saves(&save(WRITE, &"a b=1\n".repeat(2_000_000)));
    let all = done(&open, 7);
    let short: Vec<_> = all.iter().map(|d| (d.begun.from.as_deref(), d.begun.lines, d.begun.bytes, d.took.word(), d.code, d.copy)).collect();
    assert_eq!(short, [
        (Some("disks"), Some(2), 25, "yes", Some(204), true),
        (Some("disks"), Some(1), 5, "not_allowed", Some(401), true),
        (Some("disks"), Some(1), 5, "no_answer", Some(52), true),
        (None, Some(1), 5, "yes", Some(204), false),
        (None, Some(1), 5, "yes", Some(204), false),
        (Some("disks"), None, 3, "yes", Some(204), false),
        (Some("disks"), None, 12_000_000, "not_sent", Some(413), false),
    ]);
    let copies = copies(&copies_of(&open.folder.path("p"), "disks")).unwrap();
    let texts: Vec<_> = copies.iter().filter(|copy| !copy.is_packed).map(|copy| std::fs::read_to_string(&copy.path).unwrap()).collect();
    assert_eq!(texts, ["a b=1\n# a remark\n\n  c d=2", "r b=1", "s b=1"]);
    assert_eq!((copies[0].came, copies[0].times.as_str()), (all[0].begun.at, "ns"));
    assert_eq!(copies.iter().filter(|copy| copy.is_packed).count(), 1);
    // The login of the database is nowhere.
    let notes = std::fs::read_to_string(open.folder.path("p/passes.jsonl")).unwrap();
    assert!(!notes.contains("4711") && !notes.contains("Token"));
}

/// Many say all that they have before they listen.
#[test]
fn whoever_says_too_much_hears_that_it_was_too_much() {
    let base = Base::new(|_| OK.to_vec());
    let open = Open::to(&format!("http://{}", base.at), |door| door.most_bytes = 1000);
    for _ in 0..5 {
        let mut stream = std::net::TcpStream::connect(open.at).unwrap();
        stream.write_all(&save(WRITE, &"a b=1\n".repeat(3_000_000))).expect("nobody heard it out");
        let mut heard = String::new();
        std::io::Read::read_to_string(&mut stream, &mut heard).unwrap();
        assert!(heard.starts_with("HTTP/1.1 413 "), "{heard}");
    }
    assert!(base.came().is_empty());
}

/// Those who gave up do not keep the door from those who come now.
#[test]
fn whoever_has_left_keeps_no_place() {
    let base = Base::new(|request| {
        if request.body == b"stuck" {
            std::thread::sleep(Duration::from_secs(8));
        }
        OK.to_vec()
    });
    let open = Open::to(&format!("http://{}", base.at), |_| ());
    for _ in 0..MOST_AT_ONCE {
        std::net::TcpStream::connect(open.at).unwrap().write_all(&save(WRITE, "stuck")).unwrap();
    }
    until("all of them are there", || base.came().len() == MOST_AT_ONCE);
    let begun = Instant::now();
    assert!(say(open.at, &save(WRITE, "a b=1")).starts_with(b"HTTP/1.1 204"));
    assert!(begun.elapsed() < Duration::from_secs(4), "{:?}", begun.elapsed());
    // And the database still got all of it from everybody.
    assert!(done(&open, MOST_AT_ONCE + 1).iter().all(|done| done.took == Took::Yes));
}

/// It has given us everything, and it does not wait. So the rest is our affair, however slow the line is.
#[test]
fn whoever_gives_us_much_and_leaves_has_saved_all_of_it() {
    let base = Base::slow(1_500_000);
    let open = Open::to(&format!("http://{}", base.at), |_| ());
    let lines = "a b=1\n".repeat(1_500_000);
    std::net::TcpStream::connect(open.at).unwrap().write_all(&save(WRITE, &lines)).unwrap();
    let all = done(&open, 1);
    assert_eq!((all[0].took, all[0].copy, base.came()[0].body.len()), (Took::Yes, true, lines.len()));
    assert!(all[0].ms > 3000, "it was not slow: {}", all[0].ms);
}

/// Some say that they are done with speaking, and listen. That looks the same as somebody who has left.
#[test]
fn whoever_only_listens_gets_an_answer_however_late() {
    let base = Base::new(|_| {
        std::thread::sleep(Duration::from_secs(3));
        OK.to_vec()
    });
    let open = Open::to(&format!("http://{}", base.at), |_| ());
    let mut stream = std::net::TcpStream::connect(open.at).unwrap();
    stream.write_all(&save(WRITE, "a b=1")).unwrap();
    stream.shutdown(Shutdown::Write).unwrap();
    let mut heard = vec![];
    stream.read_to_end(&mut heard).unwrap();
    assert!(heard.starts_with(b"HTTP/1.1 204"));
}

/// The database comes first. Without a place for our notes it still gets everything.
#[test]
fn when_our_own_notes_cannot_be_written_the_script_does_not_feel_it() {
    let base = Base::new(|_| OK.to_vec());
    let open = Open::to(&format!("http://{}", base.at), |_| ());
    // The door makes its folder anew all the time, so it can take more than one try.
    until("something is in the way", || {
        let _ = std::fs::remove_dir_all(open.folder.path("p"));
        std::fs::write(open.folder.path("p"), "no folder any more").is_ok()
    });
    assert!(say(open.at, &save(WRITE, "a b=1")).starts_with(b"HTTP/1.1 204 No Content\r\n"));
    assert_eq!(base.came().len(), 1);
    // As soon as there is room again, the notes go on. That includes when we began.
    std::fs::remove_file(open.folder.path("p")).unwrap();
    // The one before may still be at its notes. So it is looked for by its lines.
    say(open.at, &save(WRITE, "c d=2\ne f=3"));
    let mut all = open.notes();
    until("it has a copy and a note", || all.news().iter().any(|done| done.begun.lines == Some(2) && done.copy));
    assert_eq!(super::Opened::of(&open.folder.path("p")).is, super::Is::Open);
}

/// InfluxDB 1, 2 and 3 have a way of their own each. Somebody who only reads leaves no note.
#[test]
fn each_way_to_save_is_noted_and_each_unit_is_understood() {
    let base = Base::new(|_| OK.to_vec());
    let open = Open::to(&format!("http://{}", base.at), |_| ());
    for way in ["/write?db=x", "/api/v2/write?org=o", "/api/v3/write_lp?db=x&precision=second"] {
        open.saves(&save(&format!("/from/disks{way}"), "a b=1 1798621200"));
    }
    say(open.at, &save("/from/disks/api/v3/query_sql", "select 1"));
    assert!(done(&open, 3).iter().all(|done| done.copy));
    let times: Vec<_> = copies(&copies_of(&open.folder.path("p"), "disks")).unwrap().iter().map(|copy| copy.times.clone()).collect();
    assert_eq!(times, ["ns", "ns", "s"]);
}

/// It breaks at the first thing that it is asked, or only at the second.
#[derive(Debug)]
struct Breaks(bool);
impl Database for Breaks {
    fn word(&self) -> &'static str {
        "breaks"
    }
    fn title(&self) -> &'static str {
        "Breaks"
    }
    fn saves(&self, _: &str, _: &str) -> Option<&'static str> {
        assert!(!self.0, "it breaks at once");
        Some("now")
    }
    fn count(&self, _: &[u8]) -> usize {
        panic!("it breaks later")
    }
    fn read<'a>(&self, _: &'a [u8], _: Option<&str>, _: &mut dyn FnMut(Option<crate::database::Row<'a>>)) -> Result<(), crate::ask::Failure> {
        Ok(())
    }
    fn check(&self, _: &str) -> Result<(), String> {
        Ok(())
    }
}
#[test]
fn an_adapter_that_breaks_holds_up_nothing() {
    let base = Base::new(|_| OK.to_vec());
    for at_once in [true, false] {
        let open = Open::to(&format!("http://{}", base.at), |door| door.database = Arc::new(Breaks(at_once)));
        assert!(say(open.at, &save(WRITE, "load,node=n1 cpu=1")).starts_with(b"HTTP/1.1 204 "));
        // We say that it came and that we could not read it. Without that our facts would say that it was packed, or that it never came.
        let noted = done(&open, 1).remove(0);
        assert_eq!((noted.begun.from.as_deref(), noted.begun.lines, noted.begun.is_unread, noted.took, noted.copy), (Some("disks"), None, true, Took::Yes, false));
        let copies = copies(&copies_of(&open.folder.path("p"), "disks"));
        assert!(copies.is_err() || copies.unwrap().is_empty());
    }
    assert!(base.came().len() == 2 && base.came().iter().all(|request| request.body == b"load,node=n1 cpu=1"));
}

/// Our copy may cost nobody any time. So the database is asked first, and only when it lets us wait the copy comes before its answer.
#[test]
fn a_database_that_answers_comes_before_our_copy() {
    let copies_then = Arc::new(Mutex::new((std::path::PathBuf::new(), vec![])));
    let theirs = copies_then.clone();
    let base = Base::new(move |_| {
        std::thread::sleep(Duration::from_millis(300));
        let mut all = theirs.lock().unwrap();
        let there = copies(&all.0).map_or(0, |all| all.len());
        all.1.push(there);
        OK.to_vec()
    });
    let open = Open::to(&format!("http://{}", base.at), |_| ());
    copies_then.lock().unwrap().0 = copies_of(&open.folder.path("p"), "disks");
    open.saves(&save(WRITE, "a b=1"));
    assert!(copies_then.lock().unwrap().1 == [0] && done(&open, 1)[0].copy);
}

/// Somebody has removed our folder. Whoever looks there then would think that the door is closed.
#[test]
fn a_folder_that_somebody_removed_comes_again_by_itself() {
    let base = Base::new(|_| OK.to_vec());
    let open = Open::to(&format!("http://{}", base.at), |_| ());
    let folder = open.folder.path("p");
    until("it is open", || super::Opened::of(&folder).is == super::Is::Open);
    until("it is gone", || std::fs::remove_dir_all(&folder).is_ok());
    until("it is open again", || super::Opened::of(&folder).is == super::Is::Open && super::Opened::of(&folder).expected("disks").is_some());
}

/// Nobody has to come for that.
#[test]
fn what_is_too_old_goes_by_itself() {
    let base = Base::new(|_| OK.to_vec());
    let mut journal = None;
    let open = Open::to(&format!("http://{}", base.at), |door| {
        for id in ["5-1", "6-1"] {
            door.journal.copy("disks", id, None).unwrap();
        }
        journal = Some(door.journal.clone());
    });
    let folder = copies_of(&open.folder.path("p"), "disks");
    until("only the newest is there", || copies(&folder).unwrap().len() == 1);
}

#[test]
fn whatever_is_no_clear_request_goes_nowhere() {
    let base = Base::new(|_| OK.to_vec());
    let open = Open::to(&format!("http://{}", base.at), |door| door.most_bytes = 10);
    let code = |text: &[u8]| say(open.at, text).get(9..12).map(|code| String::from_utf8_lossy(code).into_owned());
    assert_eq!(code(b"POST / HTTP/1.1\r\nContent-Length: 1\r\nTransfer-Encoding: chunked\r\n\r\n"), Some("400".into()));
    assert_eq!(code(&save(WRITE, "12345678901")), Some("413".into()));
    assert_eq!(code(b"\x16\x03\x01\0\n"), Some("400".into()));
    // A page from elsewhere, in the browser of somebody here. Neither the database nor our own facts get anything of it.
    for page in ["Origin: http://evil.example", "Host: evil.example"] {
        let text = String::from_utf8(save(WRITE, "a b=1")).unwrap().replace("Host: 127.0.0.1", page);
        assert_eq!(code(text.as_bytes()), Some("403".into()));
    }
    assert!(base.came().is_empty() && !open.folder.path("p/copies/disks").exists());
    assert_eq!(code(&save(WRITE, "1234567890")), Some("204".into()));
}

#[test]
fn a_slow_database_holds_up_only_the_script_that_waits_for_it() {
    let base = Base::new(|request| {
        if request.body == b"slow" {
            std::thread::sleep(Duration::from_secs(3));
        }
        OK.to_vec()
    });
    let mut open = Open::to(&format!("http://{}", base.at), |_| ());
    let at = open.at;
    let slow = std::thread::spawn(move || say(at, &save(WRITE, "slow")));
    until("the slow one is there", || !base.came().is_empty());
    // It is noted before anybody answers, so a sudden end cannot hide it.
    let mut notes = open.notes();
    assert!(notes.news().is_empty() && notes.in_the_middle().count() == 1);
    let begun = Instant::now();
    say(open.at, &save(WRITE, "a b=1"));
    assert!(begun.elapsed() < Duration::from_secs(2));
    // And whoever is in the middle when we are asked to end may finish.
    open.end();
    assert_eq!(notes.news().len(), 2);
    assert!(slow.join().unwrap().starts_with(b"HTTP/1.1 204"));
}

/// The facts about the systems do not get old because the database hangs.
#[test]
fn while_the_database_lets_us_wait_the_copy_is_there_already() {
    let base = Base::new(|_| {
        std::thread::sleep(Duration::from_secs(4));
        OK.to_vec()
    });
    let open = Open::to(&format!("http://{}", base.at), |_| ());
    let (at, folder) = (open.at, copies_of(&open.folder.path("p"), "disks"));
    let script = std::thread::spawn(move || say(at, &save(WRITE, "a b=1")));
    until("there is a copy", || copies(&folder).is_ok_and(|all| all.len() == 1));
    let mut notes = open.notes();
    assert!(notes.news().is_empty() && notes.in_the_middle().count() == 1 && !script.is_finished());
    assert!(script.join().unwrap().starts_with(b"HTTP/1.1 204"));
    assert!(done(&open, 1)[0].copy);
    assert_eq!(copies(&folder).unwrap().len(), 1);
}

/// Whoever connects has to say what he wants. Otherwise the connection ends.
#[test]
fn nobody_holds_the_door_without_a_word() {
    let base = Base::new(|_| OK.to_vec());
    let open = Open::to(&format!("http://{}", base.at), |_| ());
    let begun = Instant::now();
    assert_eq!(say(open.at, b""), b"");
    // One letter after the other is no way to keep it either.
    let mut slow = std::net::TcpStream::connect(open.at).unwrap();
    while slow.write_all(b"P").is_ok() && begun.elapsed() < Duration::from_secs(20) {
        std::thread::sleep(Duration::from_millis(50));
    }
    assert!(begun.elapsed() < Duration::from_secs(10), "{:?}", begun.elapsed());
}

#[test]
fn more_than_fit_at_once_wait_and_all_of_them_arrive() {
    let base = Base::new(|_| OK.to_vec());
    let open = Open::to(&format!("http://{}", base.at), |_| ());
    // These say nothing at all, and never go. Nobody keeps a place for them.
    let silent: Vec<_> = (0..MOST_AT_ONCE).map(|_| std::net::TcpStream::connect(open.at).unwrap()).collect();
    let at = open.at;
    let scripts: Vec<_> = (0..40).map(|n| std::thread::spawn(move || say(at, &save(WRITE, &format!("a b={n}"))).starts_with(b"HTTP/1.1 204"))).collect();
    assert!(scripts.into_iter().all(|script| script.join().unwrap()));
    drop(silent);
    let mut came: Vec<_> = base.came().into_iter().map(|r| r.body).collect();
    came.sort();
    came.dedup();
    assert_eq!(came.len(), 40);
    assert_eq!(done(&open, 40).iter().filter(|d| d.copy).count(), 40);
}

/// A record shows the steps of what went wrong, and never a login or a line.
#[test]
fn only_what_the_database_did_not_take_leaves_a_record() {
    let base = Base::new(|request| if request.body == b"bad" { b"HTTP/1.1 400 Bad\r\nContent-Length: 0\r\n\r\n".to_vec() } else { OK.to_vec() });
    let records = Arc::new(Mutex::new(vec![]));
    let theirs = records.clone();
    let open = Open::to(&format!("http://{}", base.at), |door| door.record = Some(Arc::new(move |run| theirs.lock().unwrap().push(serde_json::to_string(run).unwrap()))));
    say(open.at, &save(WRITE, "a b=1"));
    say(open.at, &save(WRITE, "bad"));
    until("there is a record", || !records.lock().unwrap().is_empty());
    done(&open, 2);
    let records = records.lock().unwrap();
    let [one] = &records[..] else { panic!("{} records", records.len()) };
    assert!(one.contains("not_understood") && one.contains("send-it-on"), "{one}");
    assert!(!one.contains("4711") && !one.contains("bad"), "{one}");
}

#[test]
fn nobody_outside_of_this_computer_can_use_the_door() {
    assert!(listen("0.0.0.0:0").unwrap_err().contains("other computers"));
    assert!(listen("192.168.1.5:80").unwrap_err().contains("other computers"));
    assert!(listen("localhost:1").unwrap_err().contains("no address"));
    assert!(!listen("me:secret@127.0.0.1:1").unwrap_err().contains("secret"));
    let first = listen("127.0.0.1:0").unwrap();
    assert!(listen(&first.local_addr().unwrap().to_string()).unwrap_err().contains("already"));
}

#[test]
fn the_name_of_the_script_is_taken_out_of_the_address() {
    assert_eq!(whose("/from/disks/api/v2/write?a=/from/x"), (Some("disks"), "/api/v2/write?a=/from/x".into()));
    assert_eq!(whose("/from/disks"), (Some("disks"), "/".into()));
    assert_eq!(whose("/from/disks?x"), (Some("disks"), "/?x".into()));
    assert_eq!(whose("/api/v2/write"), (None, "/api/v2/write".into()));
    assert!(["a", "disks-2.x_Y"].into_iter().all(is_script));
    assert!(!["", ".", "..", ".a", "a/b", "a b", "\u{e4}", &"a".repeat(65)].into_iter().any(is_script));
}

#[test]
fn a_script_that_leaves_in_the_middle_breaks_nothing() {
    let base = Base::new(|_| OK.to_vec());
    let open = Open::to(&format!("http://{}", base.at), |_| ());
    for cut in [3, 40, 120] {
        let mut stream = std::net::TcpStream::connect(open.at).unwrap();
        stream.write_all(&save(WRITE, &"a b=1\n".repeat(100))[..cut]).unwrap();
    }
    assert!(say(open.at, &save(WRITE, "a b=1")).starts_with(b"HTTP/1.1 204"));
    assert_eq!(base.came().len(), 1);
}
