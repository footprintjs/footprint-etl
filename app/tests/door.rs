//! The real program between an invented script and an invented database, with everything that a person does from the first command on.
use serde_json::{Value, json};
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU16, AtomicU32, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::thread::sleep;
use std::time::{Duration, Instant};

struct Folder(PathBuf);
impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
/// It ends with its check, also when the check fails.
struct Running(Child);
impl Drop for Running {
    fn drop(&mut self) {
        // As the computer would do it. Its parts end with it, so nobody writes into our folder any more while it is being removed.
        let _ = Command::new("/bin/kill").args(["-TERM", &self.0.id().to_string()]).status();
        let end = Instant::now() + Duration::from_secs(30);
        while matches!(self.0.try_wait(), Ok(None)) && Instant::now() < end {
            sleep(Duration::from_millis(10));
        }
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
impl Running {
    /// It dies in the middle of everything.
    fn crash(mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
impl Folder {
    fn new() -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let path = std::env::temp_dir().join(format!("footprint-etl-door-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed)));
        std::fs::create_dir_all(&path).unwrap();
        Self(path)
    }
    fn program(&self, words: &[&str]) -> Command {
        let mut program = Command::new(env!("CARGO_BIN_EXE_footprint-etl"));
        program.current_dir(&self.0).args(words);
        program
    }
    /// Whether it went well, and all that it said.
    fn says(&self, words: &[&str]) -> (bool, String) {
        let done = self.program(words).output().unwrap();
        (done.status.success(), [done.stdout, done.stderr].map(|text| String::from_utf8(text).unwrap()).concat())
    }
    fn settings(&self, change: impl FnOnce(&mut Value)) {
        let path = self.0.join("etl/settings.json");
        let mut settings = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        change(&mut settings);
        std::fs::write(path, settings.to_string()).unwrap();
    }
    fn up(&self) -> Running {
        Running(self.program(&["up", "etl/settings.json"]).stdout(Stdio::null()).stderr(Stdio::null()).spawn().unwrap())
    }
}
fn until(what: &str, mut is_so: impl FnMut() -> bool) {
    let end = Instant::now() + Duration::from_secs(40);
    while !is_so() {
        assert!(Instant::now() < end, "never: {what}");
        sleep(Duration::from_millis(20));
    }
}
/// A port for the program, which takes it a moment later, and again after each new start.
/// Normally a computer gives ports from 32768 on to whoever asks for any. One from there can be gone by then, so ours come from below.
/// Whoever holds the first port of a block has the whole block, also beside other runs of these checks.
fn free() -> SocketAddr {
    const BLOCK: u16 = 100;
    static OURS: OnceLock<TcpListener> = OnceLock::new();
    static NEXT: AtomicU16 = AtomicU16::new(1);
    let held = OURS.get_or_init(|| (20_000..32_000).step_by(BLOCK.into()).find_map(|port| TcpListener::bind(("127.0.0.1", port)).ok()).expect("a block of ports"));
    let mut at = held.local_addr().unwrap();
    let first = at.port();
    loop {
        let next = NEXT.fetch_add(1, Ordering::Relaxed);
        assert!(next < BLOCK, "these checks need a larger block");
        at.set_port(first + next);
        // Somebody else may have used one of them for long. We only knock: a port that we open, if only for a moment, can go along
        // to a program that another check starts right then, and that one keeps it.
        if TcpStream::connect(at).is_err() {
            return at;
        }
    }
}
/// Nothing: nobody answered.
fn say(at: SocketAddr, text: &str) -> Option<String> {
    let mut stream = TcpStream::connect(at).ok()?;
    stream.set_read_timeout(Some(Duration::from_secs(20))).ok()?;
    stream.write_all(text.as_bytes()).ok()?;
    let mut heard = String::new();
    stream.read_to_string(&mut heard).ok()?;
    (!heard.is_empty()).then_some(heard)
}
fn save(at: SocketAddr, lines: &str) -> Option<String> {
    say(at, &format!("POST /from/disks/api/v2/write?org=o HTTP/1.1\r\nHost: 127.0.0.1\r\nAuthorization: Token geheim-4711\r\nContent-Length: {}\r\n\r\n{lines}", lines.len()))
}
fn get(at: SocketAddr, path: &str) -> Option<String> {
    say(at, &format!("GET {path} HTTP/1.1\r\nHost: {at}\r\n\r\n")).and_then(|text| text.split_once("\r\n\r\n").map(|(_, body)| body.to_owned()))
}
fn data(at: SocketAddr, path: &str) -> Value {
    get(at, path).and_then(|text| serde_json::from_str(&text).ok()).unwrap_or_default()
}
fn database() -> (SocketAddr, Arc<Mutex<Vec<String>>>) {
    let (at, came, _) = database_that_can_hang();
    (at, came)
}
/// It takes everything, and remembers the lines of each request. When it hangs, it says nothing any more.
fn database_that_can_hang() -> (SocketAddr, Arc<Mutex<Vec<String>>>, Arc<AtomicBool>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let (at, came) = (listener.local_addr().unwrap(), Arc::<Mutex<Vec<String>>>::default());
    let (theirs, hangs) = (came.clone(), Arc::new(AtomicBool::new(false)));
    let still = hangs.clone();
    std::thread::spawn(move || {
        for mut stream in listener.incoming().map_while(Result::ok) {
            let (mut text, mut piece) = (vec![], [0; 4096]);
            // Each request of these checks is small, and says how long it is.
            loop {
                let heard = String::from_utf8_lossy(&text).into_owned();
                let length = |head: &str| head.lines().find_map(|line| line.strip_prefix("Content-Length: ")?.parse::<usize>().ok()).unwrap_or(0);
                if let Some((_, body)) = heard.split_once("\r\n\r\n").filter(|(head, body)| body.len() >= length(head)) {
                    theirs.lock().unwrap().push(body.into());
                    if still.load(Ordering::Relaxed) {
                        // It answers when it does not hang any more.
                        let still = still.clone();
                        std::thread::spawn(move || {
                            while still.load(Ordering::Relaxed) {
                                sleep(Duration::from_millis(20));
                            }
                            let _ = stream.write_all(b"HTTP/1.1 204 No Content\r\n\r\n");
                        });
                        break;
                    }
                    let _ = stream.write_all(b"HTTP/1.1 204 No Content\r\n\r\n");
                    break;
                }
                match stream.read(&mut piece) {
                    Ok(n) if n > 0 => text.extend(&piece[..n]),
                    _ => break,
                }
            }
        }
    });
    (at, came, hangs)
}
/// A folder that was set up with the commands, and with ports that nobody else has.
fn ready(base: SocketAddr) -> (Folder, SocketAddr, SocketAddr) {
    let (folder, door, screen) = (Folder::new(), free(), free());
    let (well, said) = folder.says(&["setup", "etl", &format!("http://{base}"), "disks=5"]);
    assert!(well, "{said}");
    folder.settings(|s| {
        (s["pass"]["listen"], s["show"], s["pace_s"]) = (json!(door.to_string()), json!(screen.to_string()), json!(1));
        s["busy_ms"] = json!(100);
    });
    (folder, door, screen)
}

#[test]
fn from_the_first_command_to_our_own_facts() {
    let (base, came) = database();
    let (folder, door, screen) = ready(base);
    let running = folder.up();
    until("the door is open", || TcpStream::connect(door).is_ok());
    until("the screen is there", || data(screen, "/now")["door"]["open"] == true);
    assert_eq!(data(screen, "/now")["scripts"][0]["state"], "waiting");
    let lines = "disk,name=one free=1.5,kind=\"ssd\"\ndisk,name=two free=2";
    assert!(save(door, lines).unwrap().starts_with("HTTP/1.1 204 "));
    assert_eq!(*came.lock().unwrap(), [lines]);
    until("the screen knows it", || data(screen, "/now")["scripts"][0]["state"] == "fine");
    until("there is a copy", || folder.says(&["learn", "etl/settings.json"]).1.contains("\"disk\" has 2 things, named by name, with free"));
    assert!(folder.says(&["learn", "etl/settings.json"]).1.contains("nothing new"));
    drop(running);
    until("the door ends with the one who held it", || TcpStream::connect(door).is_err() && TcpStream::connect(screen).is_err());
    let _running = folder.up();
    until("the door is open again", || TcpStream::connect(door).is_ok());
    save(door, lines).unwrap();
    let number = || {
        let source = data(screen, "/source?0");
        (source["last"]["things"][0]["name"] == "one").then(|| source["last"]["things"][0]["values"][0]["value"].clone())
    };
    until("our facts have the number", || number() == Some(json!(1.5)));
    assert!(data(screen, "/now")["sources"][1]["name"] == "database takes disks");
    // Nothing that we write down knows the login.
    for file in ["pass/passes.jsonl", "facts.db", "facts.db.notes", "settings.json"] {
        let text = std::fs::read(folder.0.join("etl").join(file)).unwrap();
        assert!(!String::from_utf8_lossy(&text).contains("geheim-4711"), "{file}");
    }
}

/// Another name, another database that is different in everything, and a script that the app knows already. Only the small program in
/// `examples/own_app` is its own.
#[test]
fn an_app_of_its_own_has_another_database() {
    let (base, came) = database();
    let (folder, door, screen) = (Folder::new(), free(), free());
    let own = std::path::Path::new(env!("CARGO_BIN_EXE_footprint-etl")).with_file_name("examples").join("own_app");
    assert!(own.exists(), "it is built with all checks: cargo test --workspace");
    let program = |words: &[&str]| {
        let mut program = Command::new(&own);
        program.current_dir(&folder.0).args(words);
        program
    };
    let says = |words: &[&str]| {
        let done = program(words).output().unwrap();
        [done.stdout, done.stderr].map(|text| String::from_utf8(text).unwrap()).concat()
    };
    let help = says(&[]);
    assert!(help.contains("own-app setup") && help.contains("without =SECONDS: disks") && help.contains("Shelf") && !help.contains("footprint-etl") && !help.contains("InfluxDB"), "{help}");
    assert!(says(&["setup", "etl", &format!("http://{base}/shelf")]).contains("ends before \"/shelf\""));
    let said = says(&["setup", "etl", &format!("http://{base}")]);
    assert!(said.contains("disks: http://127.0.0.1:8087/from/disks\n    SHELF in disks.env\n") && said.contains("own-app up etl/settings.json"), "{said}");
    folder.settings(|s| {
        assert_eq!((&s["pace_s"], &s["pass"]["scripts"]), (&json!(1), &json!([{"name": "disks", "every_s": 300, "late_after_s": 500}])));
        (s["pass"]["listen"], s["show"]) = (json!(door.to_string()), json!(screen.to_string()));
    });
    let up = || Running(program(&["up", "etl/settings.json"]).stdout(Stdio::null()).stderr(Stdio::null()).spawn().unwrap());
    let shelf = |body: &str| say(door, &format!("PUT /from/disks/shelf HTTP/1.1\r\nHost: {door}\r\nContent-Length: {}\r\n\r\n{body}", body.len()));
    let lines = r#"[{"is": "disk", "who": {"name": "one"}, "has": {"free": 1.5, "kind": "ssd"}}, {"is": "disk", "who": {"name": "two"}, "has": {"free": 2}}]"#;
    let first = up();
    until("the door is open", || TcpStream::connect(door).is_ok());
    assert!(shelf(lines).unwrap().starts_with("HTTP/1.1 204 "));
    assert_eq!(*came.lock().unwrap(), [lines]);
    until("there is a copy", || says(&["learn", "etl/settings.json"]).contains("\"disk\" has 2 things, named by name, with free"));
    drop(first);
    until("the door is closed", || TcpStream::connect(door).is_err() && TcpStream::connect(screen).is_err());
    let _up = up();
    until("the door is open again", || TcpStream::connect(door).is_ok());
    shelf(lines).unwrap();
    until("our facts have the number", || {
        let source = data(screen, "/source?0");
        source["last"]["things"][0]["name"] == "one" && source["last"]["things"][0]["values"][0]["value"] == 1.5
    });
    // Both times were so close together that they are one round.
    let now = data(screen, "/now");
    assert_eq!((&now["app"], &now["door"]["title"], &now["scripts"][0]["rounds"][0]["lines"]), (&json!("own-app"), &json!("Shelf"), &json!(4)));
    assert!(get(screen, "/").unwrap().contains("<title>own-app</title>"));
}

/// Without the door the scripts cannot save anything. So it comes back by itself, and nothing else can take it along.
#[test]
fn whatever_dies_comes_back_and_the_door_does_not_need_the_others() {
    let (base, came) = database();
    let (folder, door, screen) = ready(base);
    let mut up = folder.up();
    until("all of it is there", || TcpStream::connect(door).is_ok() && data(screen, "/now")["collector"]["looks"] == true);
    let children = || {
        let list = Command::new("/bin/ps").args(["-A", "-o", "pid=,ppid=,command="]).output().unwrap();
        let text = String::from_utf8_lossy(&list.stdout).into_owned();
        let mine = |line: &str| {
            let mut words = line.split_whitespace();
            let (own, above) = (words.next()?.to_owned(), words.next()?.to_owned());
            (above == up.0.id().to_string()).then(|| (words.nth(1).unwrap_or_default().to_owned(), own))
        };
        text.lines().filter_map(mine).collect::<std::collections::BTreeMap<_, _>>()
    };
    let first = children();
    assert_eq!(first.keys().collect::<Vec<_>>(), ["pass", "run", "show"]);
    let kill = |names: &[&str]| names.iter().for_each(|name| assert!(Command::new("/bin/kill").args(["-9", &first[*name]]).status().unwrap().success()));
    kill(&["run", "show"]);
    assert!(save(door, "disk,name=one free=1").is_some());
    until("both are back", || data(screen, "/now")["collector"]["looks"] == true);
    kill(&["pass"]);
    until("the door is back", || save(door, "disk,name=one free=2").is_some_and(|heard| heard.starts_with("HTTP/1.1 204")));
    assert!(came.lock().unwrap().len() >= 2);
    let second = children();
    assert!(["pass", "run", "show"].iter().all(|name| second.contains_key(*name) && second[*name] != first[*name]));
    assert!(Command::new("/bin/kill").args(["-TERM", &up.0.id().to_string()]).status().unwrap().success());
    assert!(up.0.wait().unwrap().success());
    assert!(TcpStream::connect(door).is_err() && TcpStream::connect(screen).is_err());
    assert_eq!(folder.says(&["health", "etl/settings.json"]).1.matches("\"stopped_by_somebody\": true").count(), 1);
}

#[test]
fn the_screen_is_only_to_look_at_and_only_for_this_computer() {
    let (base, _) = database();
    let (folder, _, screen) = ready(base);
    let _running = Running(folder.program(&["show", "etl/settings.json"]).stdout(Stdio::null()).spawn().unwrap());
    until("the screen is there", || get(screen, "/").is_some_and(|page| page.contains("</html>")));
    // The door and the looks do not run, and it says so.
    let now = data(screen, "/now");
    assert_eq!((&now["door"]["open"], &now["collector"]["runs"]), (&json!(false), &json!(false)));
    let code = |text: String| say(screen, &text).unwrap()[9..12].to_owned();
    assert_eq!(code(format!("POST /now HTTP/1.1\r\nHost: {screen}\r\n\r\n")), "405");
    assert_eq!(code("GET /now HTTP/1.1\r\nHost: evil.example\r\n\r\n".into()), "403");
    assert_eq!(code(format!("GET /../settings.json HTTP/1.1\r\nHost: {screen}\r\n\r\n")), "404");
    assert_eq!(code(format!("GET /source?99 HTTP/1.1\r\nHost: {screen}\r\n\r\n")), "404");
    // What is no trouble is in no list of troubles.
    assert_eq!(data(screen, "/legend")["calm"], json!(["nothing_yet", "packed", "never_had"]));
    // Whoever connects and says nothing keeps nobody else waiting.
    let _silent: Vec<_> = (0..10).map(|_| TcpStream::connect(screen).unwrap()).collect();
    assert!(get(screen, "/now").is_some());
}

/// Somebody started it once with other rights. Everything still goes through, and it says what it lacks.
#[test]
fn a_folder_that_is_not_ours_is_told_at_once() {
    use std::os::unix::fs::PermissionsExt;
    let (base, _) = database();
    let (folder, door, screen) = ready(base);
    let (words, ours) = (folder.0.join("words.txt"), folder.0.join("etl/pass"));
    let begin = || Running(folder.program(&["pass", "etl/settings.json"]).stdout(std::fs::File::create(&words).unwrap()).spawn().unwrap());
    let says = || std::fs::read_to_string(&words).unwrap();
    let first = begin();
    until("the door is open", || says().contains("The door is open") && ours.join("lock").exists());
    assert!(save(door, "a b=1").is_some() && !says().contains("cannot write"));
    drop(first);
    let mode = |mode| std::fs::set_permissions(&ours, std::fs::Permissions::from_mode(mode)).unwrap();
    mode(0o000);
    let (_second, _screen) = (begin(), Running(folder.program(&["show", "etl/settings.json"]).stdout(Stdio::null()).spawn().unwrap()));
    until("it says what it lacks", || says().contains("But we cannot write into"));
    until("everything goes through", || save(door, "a b=2").is_some_and(|heard| heard.contains("204")));
    until("the screen is there", || get(screen, "/now").is_some());
    let now = data(screen, "/now");
    mode(0o700);
    assert_eq!((&now["door"]["hidden"], &now["scripts"][0]["state"]), (&json!(true), &json!("hidden")));
}

/// Whatever else is wrong, the scripts come through to their database.
#[test]
fn a_slip_in_the_rest_of_the_settings_does_not_close_the_door() {
    let (base, came) = database();
    let (folder, door, _) = ready(base);
    folder.settings(|s| {
        s["more_sources"] = json!("sources.json");
        s["pace_s"] = json!("a slip");
    });
    std::fs::write(folder.0.join("sources.json"), "[{]").unwrap();
    // Nobody can make a folder for the notes where a file is.
    std::fs::write(folder.0.join("pass"), "in the way").unwrap();
    let _up = folder.up();
    until("a line comes through", || save(door, "disk,host=n1 free=1").is_some_and(|said| said.starts_with("HTTP/1.1 204")));
    assert!(!came.lock().unwrap().is_empty());
}

#[test]
fn setting_up_changes_nothing_that_is_there_and_shows_no_login() {
    let folder = Folder::new();
    let setup = |words: &[&str]| folder.says(&[&["setup", "etl"], words].concat());
    for wrong in [&["http://db", "disks"][..], &["http://db"], &["db:8086", "disks=5"], &["http://db", "a/b=5"], &["http://db", "a=0"], &["https://me:geheim@db.example:8086", "disks=5"], &["http://127.0.0.1:8087", "disks=5"], &["disks=5", "http://me:geheim@db:8086"]] {
        let (well, said) = setup(wrong);
        assert!(!well && !said.contains("geheim"), "{wrong:?}: {said}");
        assert!(!folder.0.join("etl/settings.json").exists(), "{wrong:?}");
    }
    let (well, said) = setup(&["https://db.example:8086", "disks=300", "clients=60"]);
    assert!(well, "{said}");
    assert!(said.contains("disks: http://127.0.0.1:8087/from/disks\n") && said.contains("old address there again: https://db.example:8086"), "{said}");
    let path = folder.0.join("etl/settings.json");
    assert_eq!(std::fs::metadata(&path).unwrap().permissions().mode() & 0o777, 0o600);
    let before = std::fs::read(&path).unwrap();
    let (well, said) = setup(&["http://other", "disks=5"]);
    assert!(!well && said.contains("For one more script, write it into \"scripts\" there"), "{said}");
    assert_eq!(std::fs::read(&path).unwrap(), before);
    // Nor does a slip in the address at which we listen. A service would write it into its log at every start.
    folder.settings(|settings| settings["pass"]["listen"] = json!("me:geheim@127.0.0.1:8087"));
    let (well, said) = folder.says(&["pass", "etl/settings.json"]);
    assert!(!well && !said.contains("geheim"), "{said}");
    std::fs::write(&path, &before).unwrap();
    let (well, text) = folder.says(&["service", "etl/settings.json"]);
    assert!(well && text.contains("etl/settings.json"));
    assert!(folder.says(&["learn", "etl/settings.json"]).1.contains("there is no copy of its lines so far"));
}

#[test]
fn what_setup_says_can_be_typed_as_it_stands() {
    let folder = Folder::new();
    for name in ["etl", "my facts", "it's $HOME"] {
        let (well, said) = folder.says(&["setup", name, "http://db.example:8086", "disks=300"]);
        let typed = said.lines().find_map(|line| line.strip_prefix("Start it:   footprint-etl up ")).unwrap_or_else(|| panic!("{well} {said}"));
        let read = Command::new("sh").args(["-c", &format!("printf %s {typed}")]).output().unwrap();
        assert_eq!(String::from_utf8(read.stdout).unwrap(), format!("{name}/settings.json"));
        assert!(name != "etl" || typed == "etl/settings.json");
    }
}

#[test]
fn one_more_script_can_come_later() {
    let (base, _) = database();
    let (folder, door, _) = ready(base);
    folder.settings(|settings| settings["pass"]["scripts"].as_array_mut().unwrap().push(json!({"name": "clients", "every_s": 5})));
    let _up = folder.up();
    let send = |script: &str| say(door, &format!("POST /from/{script}/api/v2/write HTTP/1.1\r\nHost: {door}\r\nContent-Length: 20\r\n\r\nload,host=n1 value=1")).is_some_and(|said| said.starts_with("HTTP/1.1 204"));
    until("a line of the new one comes through", || send("clients"));
    until("its copy is there", || folder.says(&["learn", "etl/settings.json"]).1.contains("clients: \"load\" has 1 things") || folder.0.join("etl/sources.json").exists());
    assert!(std::fs::read_to_string(folder.0.join("etl/sources.json")).unwrap().contains("\"clients\""));
}

#[test]
fn a_source_that_arrives_needs_its_script() {
    let (base, _) = database();
    let (folder, ..) = ready(base);
    let source = json!({"name": "s", "arrives": "disks", "line": "l", "thing_from": ["n"], "things": {"listed": ["a"]}, "values": [{"name": "v", "what": "a number"}]});
    let why = |change: &dyn Fn(&mut Value)| {
        folder.settings(|s| {
            let mut source = source.clone();
            change(&mut source);
            s["sources"] = json!([source]);
        });
        folder.says(&["health", "etl/settings.json"]).1
    };
    assert!(why(&|s| s["arrives"] = json!("nobody")).contains("no script \"nobody\""));
    assert!(why(&|s| s["program"] = json!({"command": ["x"]})).contains("either a program or"));
    assert!(why(&|s| s["exit_codes"] = json!({"3": "said_refused"})).contains("no exit codes"));
    assert!(why(&|s| { s.as_object_mut().unwrap().remove("arrives"); s["program"] = json!({"command": ["x"]}); }).contains("limit_ms"));
    assert!(why(&|_| ()).contains("\"looks\": false"));
}

/// So many looks one after the other, as the page shows them. `each`: while we wait.
fn looks(screen: SocketAddr, count: usize, each: impl Fn()) {
    let mut seen = std::collections::HashSet::new();
    until("some more looks", || {
        each();
        seen.insert(data(screen, "/source?0")["last"]["at"].to_string());
        seen.len() > count
    });
}
/// A file with copies, as if a script had sent these lines so many seconds ago.
fn came_before(folder: &Folder, rounds: &[(i64, String)]) {
    let copies = folder.0.join("etl/pass/copies/disks");
    std::fs::create_dir_all(&copies).unwrap();
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as i64;
    for (n, (ago, lines)) in rounds.iter().enumerate() {
        std::fs::write(copies.join(format!("{}-{n}.ns.lines", now - ago * 1000)), lines).unwrap();
    }
}
fn learned(folder: &Folder) -> Value {
    serde_json::from_slice(&std::fs::read(folder.0.join("etl/sources.json")).unwrap()).unwrap()
}

/// Finding: one of two disks never had a temperature. It was learned all the same, and somebody heard that it was missing.
#[test]
fn nobody_hears_that_a_number_is_missing_that_was_never_there() {
    let (base, _) = database();
    let (folder, door, screen) = ready(base);
    // Two looks and a second are enough for a message here, so a wrong one would be there soon.
    folder.settings(|settings| {
        settings["tell"]["misses"] = json!(2);
        settings["tell"]["seconds"] = json!(1);
    });
    let lines = "disk,name=one free=1.5,heat=30\ndisk,name=two free=2";
    came_before(&folder, &[(5, lines.into())]);
    let (well, said) = folder.says(&["learn", "etl/settings.json"]);
    assert!(well && said.contains("disks: \"disk\" has 2 things, named by name, with free, heat\n"), "{said}");
    let _up = folder.up();
    until("the door is open", || TcpStream::connect(door).is_ok());
    let things = || data(screen, "/source?0")["last"]["things"].clone();
    until("both are there", || save(door, lines).is_some() && things().as_array().is_some_and(|things| things.len() == 2));
    looks(screen, 6, || drop(save(door, lines)));
    assert_eq!(data(screen, "/now")["troubles"], 0, "{}", things());
    let messages = || std::fs::read_to_string(folder.0.join("etl/messages.jsonl")).unwrap_or_default();
    assert_eq!(messages(), "");
    // Why it has none is written down all the same.
    assert!(things().to_string().contains("never_had"), "{}", things());
    // The other one did have it. So now it is missing, and only there.
    until("somebody hears of it", || save(door, "disk,name=one free=1.5\ndisk,name=two free=2").is_some() && !messages().is_empty());
    assert!(messages().contains("disk / one / heat") && !messages().contains("two"), "{}", messages());
}

/// Finding: two systems that came one after the other were one thing for `learn`. One of them died, and nobody heard of it.
#[test]
fn whoever_takes_turns_is_missed_like_everybody_else() {
    let (base, _) = database();
    let (folder, door, screen) = ready(base);
    folder.settings(|settings| {
        settings["tell"]["misses"] = json!(2);
        settings["tell"]["seconds"] = json!(1);
    });
    let lines = |rack: &str| format!("shelf,rack={rack},shelf=s0 free=1\nshelf,rack={rack},shelf=s1 free=2");
    came_before(&folder, &(0..6).map(|n| (30 - n * 5, lines(["a", "b"][n as usize % 2]))).collect::<Vec<_>>());
    let said = folder.says(&["learn", "etl/settings.json"]).1;
    assert!(said.contains("\"shelf\" has 4 things, named by rack and shelf, with free\n"), "{said}");
    let _up = folder.up();
    until("the door is open", || TcpStream::connect(door).is_ok());
    let messages = || std::fs::read_to_string(folder.0.join("etl/messages.jsonl")).unwrap_or_default();
    until("both are there", || save(door, &lines("b")).is_some() && save(door, &lines("a")).is_some() && data(screen, "/source?0")["last"]["things"].as_array().is_some_and(|things| things.len() == 4));
    assert_eq!(messages(), "");
    until("somebody hears of it", || save(door, &lines("a")).is_some() && !messages().is_empty());
    assert!(messages().contains("shelf / \\\"b / s0\\\"") && !messages().contains("a / s0"), "{}", messages());
}

/// Finding: somebody had added a second system and then asked what there is, before the first one came again. The two were one.
#[test]
fn whoever_has_just_been_added_is_somebody_else() {
    let (base, _) = database();
    let (folder, _, _) = ready(base);
    let lines = |array: &str| format!("pool,array={array},pool=p0 free=1\npool,array={array},pool=p1 free=2");
    came_before(&folder, &[(16, lines("a1")), (11, lines("a1")), (6, lines("a1")), (1, lines("a2"))]);
    let said = folder.says(&["learn", "etl/settings.json"]).1;
    assert!(said.contains("\"pool\" has 4 things, named by array and pool, with free\n"), "{said}");
    assert!(said.contains("\"pool\": lines that differ only in array never came together.") && said.contains("write \"thing_from\": [\"pool\"]. That makes 2 things, and now there are 4"), "{said}");
}

/// Findings: our door took nothing of a request that was too large. Then the number in it "was never there", and nobody heard of it. And so
/// it was again when somebody looked between that request and the one before it, and one round later.
#[test]
fn what_our_door_did_not_take_was_not_never_there() {
    let (base, _) = database();
    let (folder, door, screen) = ready(base);
    folder.settings(|settings| {
        settings["pass"]["most_mb"] = json!(1);
        settings["tell"]["misses"] = json!(2);
        settings["tell"]["seconds"] = json!(1);
    });
    came_before(&folder, &[(20, "disk,name=one free=1,heat=30\ndisk,name=two free=2".into())]);
    assert!(folder.says(&["learn", "etl/settings.json"]).0);
    // It would be a whole round that has shown already who has no heat.
    std::fs::remove_dir_all(folder.0.join("etl/pass/copies")).unwrap();
    let _up = folder.up();
    until("the door is open", || TcpStream::connect(door).is_ok());
    let large = format!("{}disk,name=two heat=31", "#\n".repeat(700_000));
    let round = || {
        save(door, "disk,name=one free=1,heat=30\ndisk,name=two free=2").unwrap();
        looks(screen, 1, || ());
        save(door, &large).is_some()
    };
    let messages = || std::fs::read_to_string(folder.0.join("etl/messages.jsonl")).unwrap_or_default();
    until("somebody hears of it", || round() && !messages().is_empty());
    assert!(save(door, &large).unwrap().contains(" 413 "));
    assert!(messages().contains("disk / two / heat (more came at once than we keep of it"), "{} {}", messages(), data(screen, "/source?0")["last"]["things"]);
    // The next round is whole, and none of the disks is in it. That shows nothing about them.
    sleep(Duration::from_millis(5100));
    save(door, "load,name=x v=1").unwrap();
    sleep(Duration::from_millis(2600));
    looks(screen, 2, || ());
    let heat = data(screen, "/source?0")["last"]["things"].to_string();
    assert!(heat.contains("not_kept") && !heat.contains("never_had") && messages().lines().count() == 1, "{} {heat}", messages());
}

/// Finding: lines that come less often than the others were missed each time in between.
#[test]
fn lines_that_come_seldom_are_not_missed_in_between() {
    let (base, _) = database();
    let (folder, _, screen) = ready(base);
    // The script comes each five seconds, and `quota` only each forty. It came last twenty seconds ago.
    let lines = |ago: i64| format!("disk,name=one free=1{}", if ago % 40 == 20 { "\nquota,name=one used=1" } else { "" });
    came_before(&folder, &(0..=12).rev().map(|n| (n * 5, lines(n * 5))).collect::<Vec<_>>());
    let said = folder.says(&["learn", "etl/settings.json"]).1;
    assert!(said.contains("disks: \"quota\": its numbers get older than those of a script with this timer"), "{said}");
    let found = learned(&folder);
    assert_eq!((&found[1]["things"], &found[1]["oldest_s"], &found[0]["oldest_s"]), (&json!({"learned": {}}), &json!(50), &Value::Null));
    let _up = folder.up();
    until("the page is there", || data(screen, "/source?1")["last"]["things"].as_array().is_some_and(|things| things.len() == 1));
    looks(screen, 3, || ());
    let quota = data(screen, "/source?1")["last"].clone();
    assert!(!quota.to_string().contains("\"old\""), "{quota}");
}

/// Whoever reads the copies sees more than one round of them: some jobs have ended, and others have begun.
#[test]
fn what_ends_by_itself_is_not_expected() {
    let (base, _) = database();
    let (folder, _, _) = ready(base);
    // A disk that did not come in the last two rounds is not late yet.
    let rounds = [(&[1, 2][..], 2), (&[2], 2), (&[2], 2), (&[2], 1), (&[2, 3], 1)];
    let lines = |jobs: &[i32], disks: i32| jobs.iter().map(|job| format!("job,id=n{job} cpu=1")).chain((0..disks).map(|n| format!("disk,name=d{n} free=1"))).collect::<Vec<_>>().join("\n");
    came_before(&folder, &rounds.iter().enumerate().map(|(n, (jobs, disks))| (20 - n as i64 * 5, lines(jobs, *disks))).collect::<Vec<_>>());
    let said = folder.says(&["learn", "etl/settings.json"]).1;
    assert!(said.contains("\"job\": 2 of its 3 things came or went in the time of which there are copies (n1, n3). So nobody is expected"), "{said}");
    assert!(said.contains("Where it says \"learned\", whoever comes is expected from then on") && !said.contains("stopped coming"), "{said}");
    let kinds: Vec<_> = learned(&folder).as_array().unwrap().iter().map(|one| (one["line"].as_str().unwrap().to_owned(), one["things"].clone())).collect();
    assert_eq!(kinds, [("disk".to_owned(), json!({"learned": {}})), ("job".to_owned(), json!({"come_and_go": {}}))]);
    assert!(folder.says(&["learn", "etl/settings.json"]).1.starts_with("There is nothing new."));
    // Only the jobs are new now. It says nothing about the disks, which somebody has looked over already.
    let disks: Vec<Value> = learned(&folder).as_array().unwrap().iter().filter(|one| one["line"] == "disk").cloned().collect();
    std::fs::write(folder.0.join("etl/sources.json"), json!(disks).to_string()).unwrap();
    let said = folder.says(&["learn", "etl/settings.json"]).1;
    assert!(said.contains("\"job\": 2 of its 3 things") && !said.contains("Where it says"), "{said}");
    // What somebody has made of it stays. But it is said when the lines show something else.
    let jobs = |script: &str| json!([{"name": "jobs", "arrives": script, "line": "job", "thing_from": ["id"], "things": {"learned": {}}, "values": [{"name": "cpu", "what": "x"}]}]);
    std::fs::write(folder.0.join("etl/sources.json"), jobs("disks").to_string()).unwrap();
    let said = folder.says(&["learn", "etl/settings.json"]).1;
    assert!(said.contains("\"jobs\": 2 of its 3 things came or went") && said.contains("new \"name\""), "{said}");
    // The same lines of another script are not these.
    folder.settings(|settings| settings["pass"]["scripts"].as_array_mut().unwrap().push(json!({"name": "others", "every_s": 5})));
    std::fs::write(folder.0.join("etl/sources.json"), jobs("others").to_string()).unwrap();
    assert!(folder.says(&["learn", "etl/settings.json"]).1.contains("disks: \"job\" has 3 things"));
}

/// Many scripts send one request for each number. All that comes in one round belongs together.
#[test]
fn a_round_can_be_many_requests() {
    let (base, _) = database();
    let (folder, _, _) = ready(base);
    let rounds: Vec<_> = [10, 5, 0].into_iter().flat_map(|ago| ["free", "heat", "size"].map(|number| (ago, format!("disk,name=a {number}=1")))).collect();
    came_before(&folder, &rounds);
    let said = folder.says(&["learn", "etl/settings.json"]).1;
    assert!(said.contains("\"disk\" has 1 things, named by name, with free, heat, size\n"), "{said}");
    assert_eq!(learned(&folder)[0]["things"], json!({"learned": {}}));
}

/// Somebody has said that these lines are about the computers, and not about each of their jobs. The jobs end, and the computers do not.
#[test]
fn whom_the_lines_are_about_stays_as_somebody_has_said_it() {
    let (base, _) = database();
    let (folder, _, _) = ready(base);
    came_before(&folder, &(0..8).map(|n| (35 - n * 5, format!("job,id=n{n},on=big cpu=1"))).collect::<Vec<_>>());
    let source = |by: &str| json!([{"name": "jobs", "arrives": "disks", "line": "job", "thing_from": [by], "things": {"learned": {}}, "values": [{"name": "cpu", "what": "x"}]}]);
    std::fs::write(folder.0.join("etl/sources.json"), source("id").to_string()).unwrap();
    assert!(folder.says(&["learn", "etl/settings.json"]).1.contains("came or went"));
    std::fs::write(folder.0.join("etl/sources.json"), source("on").to_string()).unwrap();
    assert!(folder.says(&["learn", "etl/settings.json"]).1.starts_with("There is nothing new."));
}

/// One line that cannot be learned is no reason to learn nothing. And what somebody has written is never lost.
#[test]
fn learning_goes_on_beside_what_it_cannot_use() {
    let (base, _) = database();
    let (folder, _, _) = ready(base);
    let long = "l".repeat(195);
    let lines = |n: i64| format!("all v=1\n{long},name=a free=1{}\ndisk,name=one free=1{}", if n == 1 { ",heat=1" } else { "" }, if n == 2 { "" } else { ",heat=1" });
    came_before(&folder, &(0..4).map(|n| (20 - n * 5, lines(n))).collect::<Vec<_>>());
    let sources = folder.0.join("etl/sources.json");
    std::fs::write(&sources, "[{\"name\": ").unwrap();
    let (well, said) = folder.says(&["learn", "etl/settings.json"]);
    assert!(!well && said.contains("sources.json") && said.contains("not understood"), "{said}");
    assert_eq!(std::fs::read_to_string(&sources).unwrap(), "[{\"name\": ");
    std::fs::remove_file(&sources).unwrap();
    // It is there, and nobody can read it. That is not the same as nothing.
    std::fs::create_dir(&sources).unwrap();
    let (well, said) = folder.says(&["learn", "etl/settings.json"]);
    assert!(!well && said.contains("sources.json") && sources.is_dir(), "{said}");
    std::fs::remove_dir(&sources).unwrap();
    // And one of the copies. It is no round in which nothing came.
    let copy = folder.0.join("etl/pass/copies/disks/1800000000000-9.ns.lines");
    std::fs::create_dir(&copy).unwrap();
    let (well, said) = folder.says(&["learn", "etl/settings.json"]);
    assert!(!well && said.contains("1800000000000-9.ns.lines") && !sources.exists(), "{said}");
    std::fs::remove_dir(&copy).unwrap();
    // And all of them: in the place of their folder there is a file.
    let (copies, aside) = (folder.0.join("etl/pass/copies/disks"), folder.0.join("aside"));
    std::fs::rename(&copies, &aside).unwrap();
    std::fs::write(&copies, "").unwrap();
    let (well, said) = folder.says(&["learn", "etl/settings.json"]);
    assert!(!well && said.contains("copies/disks") && !said.contains("there is no copy"), "{said}");
    std::fs::remove_file(&copies).unwrap();
    std::fs::rename(&aside, &copies).unwrap();
    let (well, said) = folder.says(&["learn", "etl/settings.json"]);
    assert!(well && said.contains("\"all\" has no labels that say whom it is about, so it is left out"), "{said}");
    let names: Vec<_> = learned(&folder).as_array().unwrap().iter().map(|one| one["name"].as_str().unwrap().to_owned()).collect();
    assert_eq!(names, ["disk".to_owned(), long.clone(), format!("{} now and then", &long[..187])]);
    // Somebody has made two sources of one line, and each of them is looked at.
    let source = |name: &str, value: &str| json!({"name": name, "arrives": "disks", "line": "disk", "thing_from": ["name"], "things": {"learned": {}}, "values": [{"name": value, "what": "x"}]});
    std::fs::write(&sources, json!([source("room", "free"), source("warm", "heat")]).to_string()).unwrap();
    let said = folder.says(&["learn", "etl/settings.json"]).1;
    assert!(said.contains("\"warm\": whoever has had a number is missed") && said.contains("heat of one 3 of 4 times") && !said.contains("\"room\""), "{said}");
}

/// The lines come from outside, and what stands in them must not steer the screen of whoever reads about them.
#[test]
fn strange_names_are_left_out_and_shown_without_their_signs() {
    let (base, _) = database();
    let (folder, _, _) = ready(base);
    came_before(&folder, &[(5, "disk,name=a free=1,a\u{1b}[2Jb=1\nfl\u{1b}[2J,name=a v=1\ndisk,name=b\u{1b}[2J free=1\ncage,name=c\u{1b}[2J v=1\nroom,na\u{1b}[2Jme=a v=1,\u{202e}w=\"x\",\u{9b}2J=\"x\"".into())]);
    let (well, said) = folder.says(&["learn", "etl/settings.json"]);
    assert!(well && !said.contains(['\u{1b}', '\u{202e}', '\u{9b}']), "{said:?}");
    assert!(said.contains("cannot be the name of a number") && said.contains("has no name that can be used") && said.contains("\"disk\" has 1 things, named by name, with free\n"), "{said}");
    assert!(said.contains("left out: \\u{9b}2J, \\u{202e}w") && said.contains("1 of its things has a name that cannot be used (b\\u{1b}[2J)"), "{said}");
    assert!(said.contains("\"cage\" has no thing with a name that can be used, so it is left out"), "{said}");
    // A label can have any name.
    assert!(said.contains("\"room\" has 1 things, named by na\\u{1b}[2Jme"), "{said}");
    assert_eq!(learned(&folder).as_array().unwrap().len(), 2);
}

/// A file that does not work would keep the looks and the page from starting.
#[test]
fn learning_never_leaves_something_that_does_not_work() {
    let (base, _) = database();
    let (folder, door, _) = ready(base);
    let _pass = Running(folder.program(&["pass", "etl/settings.json"]).stdout(Stdio::null()).spawn().unwrap());
    until("the door is open", || TcpStream::connect(door).is_ok());
    let learn = || folder.says(&["learn", "etl/settings.json"]);
    assert!(learn().1.contains("disks: there is no copy of its lines so far"));
    say(door, "POST /from/disks/api/v2/write HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Encoding: gzip\r\nContent-Length: 3\r\n\r\nxyz").unwrap();
    until("it says why it learns nothing", || learn().1.contains("its lines are packed"));
    let many: Vec<String> = (0..2001).map(|n| format!("job,id=n{n} cpu=1,wait=2")).collect();
    save(door, &many.join("\n")).unwrap();
    let sources = folder.0.join("etl/sources.json");
    // These come and go, and without this file there is no place for their rows.
    folder.settings(|s| drop(s.as_object_mut().unwrap().remove("rows")));
    until("it is refused", || learn().1.contains("nothing was changed, because the sources would not work"));
    assert_eq!(std::fs::read_dir(folder.0.join("etl")).unwrap().filter(|file| file.as_ref().unwrap().file_name().to_string_lossy().starts_with("sources")).count(), 0);
    folder.settings(|s| s["rows"] = json!("rows.db"));
    assert!(learn().1.contains("\"job\" has 2001 things"));
    let found: Value = serde_json::from_slice(&std::fs::read(&sources).unwrap()).unwrap();
    assert_eq!(found[0]["things"], json!({"come_and_go": {"most": 100, "by": [["cpu"], ["wait"]]}}));
    assert!(folder.says(&["health", "etl/settings.json"]).1.contains("\"runs\": false"));
    // The same lines with one more number later. What somebody has looked over stays as it is.
    save(door, "job,id=n1 cpu=1,wait=2,disk=3").unwrap();
    until("it tells of the new number", || learn().1.contains("\"job\" also has disk"));
    assert_eq!(serde_json::from_slice::<Value>(&std::fs::read(&sources).unwrap()).unwrap(), found);
}

/// The script is not guilty when the database hangs, and the database is not guilty when our door is closed.
#[test]
fn the_screen_and_the_facts_blame_the_right_one() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = listener.local_addr().unwrap();
    // It takes everything and never says a word.
    std::thread::spawn(move || listener.incoming().map_while(Result::ok).collect::<Vec<_>>());
    let (folder, door, screen) = ready(base);
    let begin = |name: &str| Running(folder.program(&[name, "etl/settings.json"]).stdout(Stdio::null()).stderr(Stdio::null()).spawn().unwrap());
    let (pass, _run, _show) = (begin("pass"), begin("run"), begin("show"));
    until("the door is open", || TcpStream::connect(door).is_ok());
    let now = || data(screen, "/now");
    let copies = folder.0.join("etl/pass/copies");
    let mode = |mode| std::fs::set_permissions(&copies, std::fs::Permissions::from_mode(mode)).unwrap();
    let why = || now()["sources"][0]["came"]["seen"]["kind"].clone();
    until("nothing has come", || why() == "nothing_yet" && now()["troubles"] == 0 && now()["scripts"][0]["state"] == "waiting");
    let mut script = TcpStream::connect(door).unwrap();
    script.write_all(b"POST /from/disks/api/v2/write HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Length: 5\r\n\r\na b=1").unwrap();
    until("the database lets it wait", || now()["scripts"][0]["state"] == "hangs" && why() == "no_answer_yet" && now()["troubles"] == 1);
    mode(0o500);
    until("while we cannot write nobody knows if it still waits", || now()["scripts"][0]["waits"] == 0);
    mode(0o700);
    until("it waits", || now()["scripts"][0]["state"] == "hangs");
    pass.crash();
    until("the door is closed", || now()["scripts"][0]["state"] == "closed" && now()["door"]["open"] == false);
    let _pass = begin("pass");
    until("the door says that it was cut off", || now()["scripts"][0]["rounds"][0]["ours"] == true);
    until("and the facts say it, too", || why() == "door_ended");
}

/// What is wrong with the first source.
fn kinds(now: &Value) -> Vec<String> {
    now["sources"][0]["troubles"].as_array().into_iter().flatten().map(|t| t["kind"].as_str().unwrap().to_owned()).collect()
}
/// Finding: after a single pause the page said for hours that all was well, whatever was missing.
#[test]
fn a_pause_that_is_over_hides_nothing_after_our_next_look() {
    let (base, _) = database();
    let (folder, door, screen) = ready(base);
    folder.settings(|s| s["pass"]["scripts"][0]["every_s"] = json!(1));
    let running = folder.up();
    until("the door is open", || TcpStream::connect(door).is_ok());
    let all = "load,node=a cpu=1\nload,node=b cpu=2\nload,node=c cpu=3";
    save(door, all).unwrap();
    until("there is a copy", || folder.says(&["learn", "etl/settings.json"]).1.contains("\"load\" has 3 things"));
    drop(running);
    let _running = folder.up();
    let now = || data(screen, "/now");
    let comes = |lines: &str| until("it is saved", || save(door, lines).is_some_and(|heard| heard.contains(" 204 ")));
    until("everybody is there", || { comes(all); now()["sources"][0]["came"]["value"] == 3 && now()["sources"][0]["troubles"] == json!([]) });
    until("it pauses, and our look sees that", || kinds(&now()) == ["old"]);
    let is_back = || now()["scripts"][0]["is_back"] == true;
    // From now on it comes again, and one of the three does not.
    until("only one is missing", || { comes("load,node=a cpu=1\nload,node=b cpu=2"); now()["sources"][0]["came"]["value"] == 2 && kinds(&now()) == ["old"] });
    let since = Instant::now();
    until("we have looked since then", || { comes("load,node=a cpu=1\nload,node=b cpu=2"); !is_back() });
    assert!(since.elapsed() < Duration::from_secs(5), "{:?}", since.elapsed());
    // The door notes an answer after it has given it. On a busy computer that can take a moment.
    until("only that one is wrong", || now()["scripts"][0]["state"] == "fine" && now()["troubles"] == 1);
}

/// Finding: what was missing for itself was blamed on a database that hung later, or excused as soon as the script had come again.
#[test]
fn a_silence_is_not_the_cause_of_what_was_missing_before() {
    let (base, _, hangs) = database_that_can_hang();
    let (folder, door, screen) = ready(base);
    folder.settings(|s| s["pass"]["scripts"][0]["every_s"] = json!(1));
    let running = folder.up();
    until("the door is open", || TcpStream::connect(door).is_ok());
    save(door, "load,node=a cpu=1\nload,node=b cpu=2\nload,node=c cpu=3").unwrap();
    until("there is a copy", || folder.says(&["learn", "etl/settings.json"]).1.contains("\"load\" has 3 things"));
    drop(running);
    let _running = folder.up();
    let now = || data(screen, "/now");
    let (all, two) = ("load,node=a cpu=1\nload,node=b cpu=2\nload,node=c cpu=3", "load,node=a cpu=1\nload,node=b cpu=2");
    // Whoever is there at a look is expected from then on.
    until("everybody is there", || save(door, all).is_some() && now()["sources"][0]["came"]["value"] == 3);
    until("one is missing", || save(door, two).is_some() && now()["sources"][0]["came"]["value"] == 2 && kinds(&now()) == ["old"]);
    let since = |now: &Value| now["sources"][0]["troubles"][0]["since"].as_i64().unwrap();
    let first = since(&now());
    for _ in 0..6 {
        save(door, two).unwrap();
        sleep(Duration::from_millis(500));
    }
    // And now the database hangs.
    hangs.store(true, Ordering::Relaxed);
    let mut script = TcpStream::connect(door).unwrap();
    script.write_all(format!("POST /from/disks/api/v2/write HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Length: {}\r\n\r\n{two}", two.len()).as_bytes()).unwrap();
    until("the database lets it wait", || now()["scripts"][0]["state"] == "hangs");
    let seen = now();
    assert_eq!(since(&seen), first, "{seen}");
    assert!(first * 1000 < seen["scripts"][0]["was_due"].as_i64().unwrap(), "{seen}");
    // The facts are saved a moment before the notebook. So this waits for the notebook.
    until("the others are missing, too", || now()["sources"][0]["troubles"].as_array().unwrap().len() > 1);
    // It has its own trouble still, with its own time.
    let seen = now();
    let all = seen["sources"][0]["troubles"].as_array().unwrap();
    assert!(all.len() == 2 && all[0]["since"] == json!(first) && all[1]["since"].as_i64() > Some(first), "{seen}");
    assert!(seen["the_first_of_them"].as_array().unwrap().iter().any(|t| t["who"] == "load / c"), "{seen}");
}

/// Finding: when the database had answered after a long time and the script did not come again, each system was missing "for a reason of its own".
#[test]
fn whoever_gets_old_while_the_database_hangs_has_no_reason_of_its_own() {
    let (base, _, hangs) = database_that_can_hang();
    let (folder, door, screen) = ready(base);
    folder.settings(|s| s["pass"]["scripts"][0]["every_s"] = json!(1));
    let running = folder.up();
    until("the door is open", || TcpStream::connect(door).is_ok());
    let all = "load,node=a cpu=1\nload,node=b cpu=2\nload,node=c cpu=3";
    save(door, all).unwrap();
    until("there is a copy", || folder.says(&["learn", "etl/settings.json"]).1.contains("\"load\" has 3 things"));
    drop(running);
    let _running = folder.up();
    let now = || data(screen, "/now");
    until("everybody is there", || save(door, all).is_some() && now()["sources"][0]["came"]["value"] == 3);
    hangs.store(true, Ordering::Relaxed);
    let mut script = TcpStream::connect(door).unwrap();
    script.write_all(format!("POST /from/disks/api/v2/write HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Length: {}\r\n\r\n{all}", all.len()).as_bytes()).unwrap();
    until("everything is too old", || now()["scripts"][0]["state"] == "hangs" && !kinds(&now()).is_empty());
    sleep(Duration::from_secs(2));
    hangs.store(false, Ordering::Relaxed);
    until("it has answered", || now()["scripts"][0]["state"] == "fine");
    assert_eq!(now()["scripts"][0]["is_held"], true);
    until("the script does not come again", || now()["scripts"][0]["state"] == "late");
    let seen = now();
    let (due, troubles) = (seen["scripts"][0]["was_due"].as_i64().unwrap(), seen["sources"][0]["troubles"].as_array().unwrap());
    assert!(!troubles.is_empty() && troubles.iter().all(|one| one["since"].as_i64().unwrap() * 1000 >= due), "{due}: {}", seen["sources"][0]);
}

/// The door's process stands still. Nobody else can see that, and nothing looks well because of it.
#[test]
fn a_door_that_hangs_is_not_open() {
    let (base, _) = database();
    let (folder, door, screen) = ready(base);
    let begin = |name: &str| Running(folder.program(&[name, "etl/settings.json"]).stdout(Stdio::null()).stderr(Stdio::null()).spawn().unwrap());
    let (pass, _show) = (begin("pass"), begin("show"));
    until("the door is open", || TcpStream::connect(door).is_ok());
    let signal = |name: &str| assert!(Command::new("kill").args([name, &pass.0.id().to_string()]).status().unwrap().success());
    let no_sign = || data(screen, "/now")["door"]["no_sign"] == true;
    until("the screen is there", || data(screen, "/now")["door"]["open"] == true);
    assert!(!no_sign());
    signal("-STOP");
    until("the screen sees that it hangs", no_sign);
    assert_eq!(data(screen, "/now")["door"]["cannot_write"], false);
    signal("-CONT");
    until("it goes on", || !no_sign());
}
