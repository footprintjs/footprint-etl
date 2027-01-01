//! On to the database, and its answer back.
//!
//! The computer's own `curl` does it, so an address with `https` works like one without, and nothing new is needed. The login never
//! stands in its command line, where others on this computer could read it, and in no file. Curl gets it through a pipe.
use super::http::{Reply, Request, header, headers, is_of_the_connection};
use super::took::Took;
use crate::adapters::Program;
use crate::adapters::program::Cut;
use std::io::{Write, pipe};
use std::path::PathBuf;
use std::process::Stdio;
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// It has no `Debug` on purpose: the address can hold a login.
#[derive(Clone)]
pub struct Onward {
    /// Where the database is: `https://db.example:8086`.
    to: String,
    curl: Program,
    limit: Duration,
    /// Whom to believe that the database is the right one, when the computer does not know it.
    certificate: Option<PathBuf>,
}
/// There was no answer, and this is why. With the number that curl gave for it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct NoReply {
    pub took: Took,
    pub code: Option<i64>,
}
/// So long it may take until there is a connection.
const CONNECT_S: u64 = 20;
/// An answer may not be longer.
const MOST_REPLY: usize = 256 * 1024 * 1024;

impl Onward {
    pub fn new(to: &str, curl: Program, limit: Duration, certificate: Option<PathBuf>) -> Result<Self, String> {
        let to = to.trim_end_matches('/');
        let host = to.strip_prefix("http://").or(to.strip_prefix("https://")).ok_or("the address of the database begins with http:// or https://")?;
        if host.is_empty() || host.starts_with('/') || !to.bytes().all(|b| b.is_ascii_graphic()) || to.contains(['?', '#']) {
            return Err("the address of the database is not understood".into());
        }
        if limit.as_secs() == 0 {
            return Err("sending on to the database needs some seconds".into());
        }
        Ok(Self { to: to.into(), curl, limit, certificate })
    }

    /// Exactly this request, only with another address. `target`: the path and all after it.
    pub fn send(&self, request: &Request, target: &str) -> Result<Reply, NoReply> {
        let end = Instant::now() + self.limit + Duration::from_secs(2);
        let ours = |_| NoReply { took: Took::NotSent, code: None };
        // On a Mac a pipe is open for everybody who is started at the same moment. Then nobody would see its end.
        static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());
        let alone = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
        let (body, mut into) = pipe().map_err(ours)?;
        let mut curl = self.curl.clone();
        // -q: nobody's own settings. -K -: what to do comes through the first pipe.
        curl.command.extend(["-q", "-K", "-"].map(Into::into));
        let started = curl.start_with(Stdio::piped(), Stdio::piped(), body.into());
        drop(alone);
        let mut running = started.map_err(|code| NoReply { took: Took::NotSent, code: Some(code) })?;
        let mut asks = running.child.stdin.take();
        std::thread::scope(|threads| {
            // When curl ends before it has read everything, the writing ends, too.
            threads.spawn(move || {
                if let Some(asks) = &mut asks {
                    let _ = asks.write_all(&self.orders(request, target));
                }
                drop(asks);
                let _ = into.write_all(&request.body);
            });
            let said = running.hear(end, MOST_REPLY).map_err(|cut| match cut {
                Cut::TooLate => NoReply { took: Took::NoAnswer, code: None },
                Cut::TooLong => NoReply { took: Took::Unreadable, code: None },
            });
            let ended = running.end(end);
            // It ends here in any case, and with it the writing.
            drop(running);
            let (said, ended) = (said?, ended.ok_or(NoReply { took: Took::NoAnswer, code: None })?);
            if !ended.well() {
                let code = ended.code();
                return Err(NoReply { took: code.map_or(Took::NoAnswer, without_an_answer), code: code.map(Into::into) });
            }
            read(&said.text).ok_or(NoReply { took: Took::Unreadable, code: None })
        })
    }

    /// The same as on a command line, one line for each word. The body is the last one.
    fn orders(&self, request: &Request, target: &str) -> Vec<u8> {
        let mut all: Vec<u8> = vec![];
        let mut say = |name: &str, value: &[u8]| {
            all.extend([name.as_bytes(), b" = \""].concat());
            for byte in value {
                match byte {
                    b'"' | b'\\' => all.extend([b'\\', *byte]),
                    b'\t' => all.extend(b"\\t"),
                    _ => all.push(*byte),
                }
            }
            all.extend(b"\"\n");
        };
        say("url", format!("{}{target}", self.to).as_bytes());
        say("proto", b"=http,https");
        say("max-time", self.limit.as_secs().to_string().as_bytes());
        say("connect-timeout", CONNECT_S.to_string().as_bytes());
        if let Some(path) = &self.certificate {
            say("cacert", std::os::unix::ffi::OsStrExt::as_bytes(path.as_os_str()));
        }
        for (name, value) in &request.headers {
            if is_of_the_connection(name) || ["host", "expect"].iter().any(|own| name.eq_ignore_ascii_case(own)) {
                continue;
            }
            // Curl writes a header without a value like this.
            let line = if value.is_empty() { [name.as_bytes(), b";"].concat() } else { [name.as_bytes(), b": ", value].concat() };
            say("header", &line);
        }
        // What curl would add on its own.
        for name in ["User-Agent", "Accept", "Content-Type", "Expect"] {
            if name == "Expect" || header(&request.headers, name).is_none() {
                say("header", format!("{name}:").as_bytes());
            }
        }
        let is_head = request.method == "HEAD";
        if !is_head {
            say("request", request.method.as_bytes());
        }
        let has_length = header(&request.headers, "content-length").or(header(&request.headers, "transfer-encoding")).is_some();
        if has_length && !is_head {
            // The other pipe stands where its error output would be.
            say("data-binary", b"@/dev/fd/2");
        }
        all.extend(b"http1.1\nsilent\ninclude\ngloboff\npath-as-is\n");
        if is_head {
            all.extend(b"head\n");
        }
        all
    }
}

/// What the numbers of curl mean.
fn without_an_answer(code: i32) -> Took {
    match code {
        // No such name, no connection, or a secret connection that one of the two did not want.
        5 | 6 | 7 | 35 | 51 | 53 | 54 | 58 | 59 | 60 | 66 | 77 | 80 | 83 | 90 | 91 => Took::NoConnection,
        // Time was up, or the connection ended in the middle. It may have taken all of it.
        28 | 18 | 52 | 55 | 56 => Took::NoAnswer,
        _ => Took::NotSent,
    }
}
fn read(text: &[u8]) -> Option<Reply> {
    let mut rest = text;
    loop {
        let end = rest.iter().position(|b| *b == b'\n')?;
        let first = std::str::from_utf8(rest[..end].trim_ascii_end()).ok()?;
        rest = &rest[end + 1..];
        let (version, after) = first.split_once(' ')?;
        let (code, words) = after.split_once(' ').unwrap_or((after, ""));
        let code: u16 = code.parse().ok().filter(|_| version.starts_with("HTTP/1."))?;
        let headers = headers(&mut rest, &mut (1024 * 1024)).ok()?;
        // "Go on" and the like are not the answer yet.
        if code >= 200 {
            return Some(Reply { code, words: words.into(), headers, body: rest.to_vec() });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::stage::{Base, curl};
    use super::*;

    fn request(method: &str, headers: &[(&str, &str)], body: &[u8]) -> Request {
        let mut headers: Vec<_> = headers.iter().map(|(n, v)| ((*n).to_owned(), v.as_bytes().to_vec())).collect();
        if !body.is_empty() {
            headers.push(("Content-Length".into(), body.len().to_string().into()));
        }
        Request { method: method.into(), target: String::new(), headers, body: body.to_vec() }
    }
    fn onward(to: &str, limit: u64) -> Onward {
        Onward::new(to, curl(), Duration::from_secs(limit), None).unwrap()
    }

    #[test]
    fn the_database_gets_it_exactly_as_it_came() {
        let base = Base::new(|_| b"HTTP/1.1 400 Too Odd\r\nX-Say: a\"b\\c\r\nContent-Length: 4\r\n\r\n\0\xff\r\n".to_vec());
        // All bytes that there are, and more than fits into a pipe.
        let body: Vec<u8> = (0..1_000_000u32).map(|n| (n % 251 + n / 251) as u8).collect();
        let headers = [("Host", "us"), ("Authorization", "Token a\"b\\c\\n #=="), ("X-Empty", ""), ("X-Tab", "a\tb"), ("User-Agent", "me/1"), ("Connection", "keep-alive"), ("X-Two", "1"), ("X-Two", "2")];
        let target = "/api/v2/write?org=a%20b&bucket=x[1-3]{a,b}&p=../../c&q=\"\\";
        let Ok(reply) = onward(&format!("http://{}/", base.at), 10).send(&request("POST", &headers, &body), target) else { panic!("no answer") };
        assert_eq!((reply.code, reply.words.as_str(), reply.body.as_slice()), (400, "Too Odd", b"\0\xff\r\n".as_slice()));
        assert_eq!(header(&reply.headers, "x-say"), Some(b"a\"b\\c".as_slice()));
        let [came] = &base.came()[..] else { panic!("more than one came") };
        assert_eq!((came.method.as_str(), came.target.as_str()), ("POST", target));
        assert!(came.body == body);
        let mut names: Vec<_> = came.headers.iter().map(|(n, v)| format!("{n}: {}", String::from_utf8_lossy(v))).collect();
        names.sort();
        assert_eq!(names, ["Authorization: Token a\"b\\c\\n #==", "Content-Length: 1000000", &format!("Host: {}", base.at), "User-Agent: me/1", "X-Empty: ", "X-Tab: a\tb", "X-Two: 1", "X-Two: 2"]);
    }

    #[test]
    fn a_question_and_a_look_at_the_head_go_through_too() {
        let base = Base::new(|r| if r.method == "HEAD" { b"HTTP/1.1 200 OK\r\nContent-Length: 9\r\n\r\n".to_vec() } else { b"HTTP/1.1 100 Continue\r\n\r\nHTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n3\r\nabc\r\n0\r\n\r\n".to_vec() });
        let onward = onward(&format!("http://{}", base.at), 10);
        let send = |method: &str, body: &[u8]| onward.send(&request(method, &[], body), "/ping").map(|r| (r.code, r.body)).unwrap();
        assert_eq!(send("GET", b""), (200, b"abc".to_vec()));
        assert_eq!(send("HEAD", b""), (200, vec![]));
        assert_eq!(send("DELETE", b""), (200, b"abc".to_vec()));
        // A file would be read, if curl saw more in it than bytes.
        assert_eq!(send("PUT", b"@/etc/hosts"), (200, b"abc".to_vec()));
        assert_eq!(base.came().iter().map(|r| (r.method.as_str(), r.body.len())).collect::<Vec<_>>(), [("GET", 0), ("HEAD", 0), ("DELETE", 0), ("PUT", 11)]);
        assert!(base.came()[0].headers.iter().all(|(name, _)| name == "Host"), "curl added something");
    }

    #[test]
    fn whatever_goes_wrong_has_its_own_word() {
        let no_reply = |to: &str, limit| onward(to, limit).send(&request("POST", &[], b"a"), "/").err().unwrap();
        let nobody = { let free = std::net::TcpListener::bind("127.0.0.1:0").unwrap(); free.local_addr().unwrap() };
        assert_eq!(no_reply(&format!("http://{nobody}"), 5), NoReply { took: Took::NoConnection, code: Some(7) });
        let silent = Base::new(|_| { std::thread::sleep(Duration::from_secs(4)); vec![] });
        assert_eq!(no_reply(&format!("http://{}", silent.at), 1), NoReply { took: Took::NoAnswer, code: Some(28) });
        let rude = Base::new(|_| vec![]);
        assert_eq!(no_reply(&format!("http://{}", rude.at), 5), NoReply { took: Took::NoAnswer, code: Some(52) });
        // It speaks no secret language.
        assert_eq!(no_reply(&format!("https://{}", rude.at), 5).took, Took::NoConnection);
        let mut gone = onward("http://127.0.0.1:1", 5);
        gone.curl.command = vec!["/there/is/nothing".into()];
        assert_eq!(gone.send(&request("GET", &[], b""), "/").err(), Some(NoReply { took: Took::NotSent, code: Some(2) }));
    }

    #[test]
    fn an_address_that_cannot_work_is_refused_at_the_start() {
        let wrong = |to: &str| Onward::new(to, curl(), Duration::from_secs(1), None).is_err();
        assert!(["", "db:8086", "ftp://db", "http://", "https:///x", "http://a b", "http://a\n", "http://a?x", "http://a#x", "file:///etc/hosts"].into_iter().all(wrong));
        assert!(!wrong("https://db.example:8086/influx/"));
        assert!(Onward::new("http://a", curl(), Duration::ZERO, None).is_err());
    }
}
