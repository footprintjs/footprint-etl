//! For the checks: an invented database that remembers what came, and a script that saves something.
use super::{Door, Journal, Notes, Onward, Request, Rhythm, listen, read};
use crate::adapters::Program;
use crate::scratch::Scratch;
use crate::time::RealTime;
use std::io::{BufReader, Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

pub fn curl() -> Program {
    Program { command: vec!["/usr/bin/curl".into()], folder: "/".into(), settings: Default::default() }
}

/// It answers each request with the bytes that `answer` gives for it.
pub struct Base {
    pub at: SocketAddr,
    came: Arc<Mutex<Vec<Request>>>,
}
impl Base {
    pub fn new(answer: impl Fn(&Request) -> Vec<u8> + Send + Sync + 'static) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let (at, came, answer) = (listener.local_addr().unwrap(), Arc::<Mutex<Vec<Request>>>::default(), Arc::new(answer));
        let theirs = came.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming().map_while(Result::ok) {
                let (came, answer) = (theirs.clone(), answer.clone());
                std::thread::spawn(move || {
                    let Ok(request) = read(&mut BufReader::new(&stream), 1 << 30, &stream) else { return };
                    came.lock().unwrap().push(request.clone());
                    let _ = (&stream).write_all(&answer(&request));
                });
            }
        });
        Self { at, came }
    }
    pub fn came(&self) -> Vec<Request> {
        self.came.lock().unwrap().clone()
    }
}

/// The door, open until it is dropped.
pub struct Open {
    pub at: SocketAddr,
    pub folder: Scratch,
    pub stop: Arc<AtomicBool>,
    life: Option<std::thread::JoinHandle<Result<(), String>>>,
}
impl Open {
    pub fn to(base: &str, change: impl FnOnce(&mut Door)) -> Self {
        let folder = Scratch::new("pass");
        let listener = listen("127.0.0.1:0").unwrap();
        let at = listener.local_addr().unwrap();
        let mut door = Door {
            scripts: vec!["disks".into()],
            most_bytes: 10_000_000,
            journal: Arc::new(Journal::open(&folder.path("p"), 3_600_000, &[("disks".into(), Rhythm(300_000))]).unwrap()),
            onward: Arc::new(Onward::new(base, curl(), Duration::from_secs(5), None).unwrap()),
            time: Arc::new(RealTime::default()),
            record: None,
        };
        change(&mut door);
        let (door, stop) = (Arc::new(door), Arc::<AtomicBool>::default());
        let theirs = stop.clone();
        let life = std::thread::spawn(move || door.run(&listener, &|| theirs.load(Ordering::Relaxed), Duration::from_secs(5)));
        Self { at, folder, stop, life: Some(life) }
    }
    pub fn notes(&self) -> Notes {
        Notes::of(&self.folder.path("p"))
    }
    pub fn end(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(life) = self.life.take() {
            life.join().unwrap().unwrap();
        }
    }
}
impl Drop for Open {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        // As long as it lives, it makes its folder anew.
        if let Some(life) = self.life.take() {
            let _ = life.join();
        }
    }
}

/// Send these bytes and hear everything until the connection ends.
pub fn say(at: SocketAddr, text: &[u8]) -> Vec<u8> {
    let mut stream = TcpStream::connect(at).unwrap();
    let _ = stream.write_all(text);
    let mut heard = vec![];
    let _ = stream.read_to_end(&mut heard);
    heard
}
/// What a script says when it wants to save these lines.
pub fn save(path: &str, lines: &str) -> Vec<u8> {
    format!("POST {path} HTTP/1.1\r\nHost: 127.0.0.1\r\nAuthorization: Token secret-4711\r\nContent-Length: {}\r\n\r\n{lines}", lines.len()).into()
}
