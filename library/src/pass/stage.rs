//! For the checks: an invented database that remembers what came, and a script that saves something.
use super::{Door, Journal, Notes, Onward, Request, Rhythm, listen, read};
use crate::adapters::Program;
use crate::scratch::Scratch;
use crate::time::RealTime;
use std::io::{BufReader, Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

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
        Self::with(None, answer)
    }
    /// It reads only so many bytes in a second, and takes everything.
    pub fn slow(rate: u32) -> Self {
        Self::with(Some(rate), |_| b"HTTP/1.1 204 No Content\r\n\r\n".to_vec())
    }
    fn with(rate: Option<u32>, answer: impl Fn(&Request) -> Vec<u8> + Send + Sync + 'static) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let (at, came, answer) = (listener.local_addr().unwrap(), Arc::<Mutex<Vec<Request>>>::default(), Arc::new(answer));
        let theirs = came.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming().map_while(Result::ok) {
                let (came, answer) = (theirs.clone(), answer.clone());
                std::thread::spawn(move || {
                    let Ok(request) = read(&mut BufReader::with_capacity(64 * 1024, Slowly { stream: &stream, rate }), 1 << 30, &stream) else { return };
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

struct Slowly<'a> {
    stream: &'a TcpStream,
    rate: Option<u32>,
}
impl Read for Slowly<'_> {
    fn read(&mut self, into: &mut [u8]) -> std::io::Result<usize> {
        let came = self.stream.read(into)?;
        if let Some(rate) = self.rate {
            std::thread::sleep(Duration::from_secs(1) * came as u32 / rate);
        }
        Ok(came)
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
            name: "our-door",
            scripts: vec!["disks".into()],
            most_bytes: 10_000_000,
            database: Arc::new(crate::adapters::Influx),
            journal: Arc::new(Journal::open(&folder.path("p"), 3_600_000, &[("disks".into(), Rhythm::every(300_000))]).unwrap()),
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
    /// A script saves something, and the door has noted it. The note comes after the answer, so the next one may not come before.
    pub fn saves(&self, text: &[u8]) -> Vec<u8> {
        let count = || self.notes().news().len();
        let (before, end) = (count(), Instant::now() + Duration::from_secs(20));
        let heard = say(self.at, text);
        while count() == before {
            assert!(Instant::now() < end, "nobody noted it");
            std::thread::sleep(Duration::from_millis(5));
        }
        heard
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
