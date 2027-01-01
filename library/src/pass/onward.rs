//! On to the database, and its answer back.
//!
//! The computer's own `curl` does it, so an address with `https` works like one without, and nothing new is needed. The login never
//! stands in its command line, where others on this computer could read it, and in no file. Curl gets it through a pipe.
//!
//! We can die at any moment, and curl goes on without us. So nothing that it has from us may look whole when it is not: the length of
//! the body is said before the body, and only the last one of its orders allows it to speak to anybody.
use super::http::{Reply, Request, header, is_of_the_connection};
use super::took::Took;
use crate::adapters::Program;
use crate::adapters::program::Cut;
use std::io::{Write, pipe};
use std::path::PathBuf;
use std::process::Stdio;
use std::sync::Mutex;
use std::time::{Duration, Instant};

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
/// Curl itself knows whether anything still moves, and leaves when it does not. This is only for a curl that does not do what it should.
const LONGEST: Duration = Duration::from_secs(if cfg!(test) { 15 } else { 24 * 60 * 60 });
/// On a Mac whatever is opened is open for everybody who is started at the same moment. Then nobody would see its end. So whoever opens
/// or starts something in this program holds this.
pub(super) static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());
/// An answer may not be longer.
const MOST_REPLY: usize = 256 * 1024 * 1024;

impl Onward {
    pub fn new(to: &str, curl: Program, limit: Duration, certificate: Option<PathBuf>) -> Result<Self, String> {
        let to = to.trim_end_matches('/');
        let host = to.strip_prefix("http://").or(to.strip_prefix("https://")).ok_or("the address of the database begins with http:// or https://")?;
        if host.is_empty() || host.starts_with('/') || !to.bytes().all(|b| b.is_ascii_graphic()) || to.contains(['?', '#']) {
            return Err("the address of the database is not understood".into());
        }
        // Curl would say it for everybody who comes without one.
        if host.split('/').next().is_some_and(|host| host.contains('@')) {
            return Err("the address of the database holds a login. Leave it out here. Each script says its own login, and we pass it on".into());
        }
        if limit.as_secs() == 0 {
            return Err("sending on to the database needs some seconds".into());
        }
        Ok(Self { to: to.into(), curl, limit, certificate })
    }

    /// Exactly this request, only with another address. `target`: the path and all after it. `meanwhile`: about
    /// once a second as long as it takes. A large request over a slow line can take long, and that is no reason to give up.
    pub fn send(&self, request: &Request, target: &str, meanwhile: &dyn Fn()) -> Result<Reply, NoReply> {
        let last = Instant::now() + LONGEST;
        let mut end = || {
            meanwhile();
            last
        };
        let ours = |_| NoReply { took: Took::NotSent, code: None };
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
            let said = running.hear_until(&mut end, MOST_REPLY).map_err(|cut| match cut {
                Cut::TooLate => NoReply { took: Took::NoAnswer, code: None },
                Cut::TooLong => NoReply { took: Took::Unreadable, code: None },
            });
            let ended = running.end(last);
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

    /// The same as on a command line, one line for each word.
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
        say("proto", b"-all");
        say("url", format!("{}{target}", self.to).as_bytes());
        // When less than one byte moves in a second, for so long. However long all of it takes.
        say("speed-time", self.limit.as_secs().to_string().as_bytes());
        say("speed-limit", b"1");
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
            say("header", format!("Content-Length: {}", request.body.len()).as_bytes());
            // The other pipe stands where its error output would be.
            say("data-binary", b"@/dev/fd/2");
        }
        // A proxy in between says "200", too, when the way is open. That is no answer of the database.
        all.extend(b"suppress-connect-headers\n");
        all.extend(b"http1.1\nsilent\ninclude\ngloboff\npath-as-is\n");
        if is_head {
            all.extend(b"head\n");
        }
        // How long the body of the answer was. Other lines can come after it.
        all.extend(b"write-out = \"\\n%{size_download}\"\n");
        // Until here it may speak to nobody.
        all.extend(b"proto = \"=http,https\"\n");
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
        // Something came back that is no answer.
        1 | 8 => Took::Unreadable,
        // It did not understand us, or could not even begin.
        2 | 3 | 4 | 26 | 27 | 43 | 48 => Took::NotSent,
        // Only where it is sure do we say that it was not sent.
        _ => Took::NoAnswer,
    }
}
/// What curl wrote: all heads, the body, whatever lines came after it, and how long the body was.
fn read(text: &[u8]) -> Option<Reply> {
    let at = text.iter().rposition(|b| *b == b'\n')?;
    let (mut rest, long) = (&text[..at], std::str::from_utf8(&text[at + 1..]).ok()?.parse::<usize>().ok()?);
    loop {
        let first = line(&mut rest)?.trim_ascii_end();
        let (code, words) = first.strip_prefix(b"HTTP/1.")?.split_at_checked(2)?.1.split_at_checked(3)?;
        let code: u16 = std::str::from_utf8(code).ok()?.parse().ok()?;
        let headers = headers(&mut rest)?;
        // "Go on" and the like are not the answer yet.
        if code >= 200 {
            return Some(Reply { code, words: words.strip_prefix(b" ").unwrap_or(words).to_vec(), headers, body: rest.get(..long)?.to_vec() });
        }
    }
}
fn line<'a>(rest: &mut &'a [u8]) -> Option<&'a [u8]> {
    let (line, after) = rest.split_at(rest.iter().position(|b| *b == b'\n')?);
    *rest = &after[1..];
    Some(line.strip_suffix(b"\r").unwrap_or(line))
}
/// The database may say what it likes. However odd it is, the script gets it as it is. A name that is no text stands with its value.
/// Only a line without any colon is too much for a newer curl, and then there is no answer. An older one (7.61) hands it over.
fn headers(rest: &mut &[u8]) -> Option<Vec<(String, Vec<u8>)>> {
    let mut all: Vec<(String, Vec<u8>)> = vec![];
    loop {
        let line = line(rest)?;
        match (line.first(), all.last_mut()) {
            (None, _) => return Some(all),
            // It belongs to the one before.
            (Some(b' ' | b'\t'), Some((_, value))) => value.extend([b"\r\n", line].concat()),
            _ => {
                let (name, value) = line.split_at(line.iter().position(|b| *b == b':').unwrap_or(0));
                all.push(match std::str::from_utf8(name) {
                    Ok(name) if !name.is_empty() => (name.to_owned(), value[1..].trim_ascii().to_vec()),
                    _ => (String::new(), line.to_vec()),
                });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::stage::{Base, curl};
    use super::*;

    #[test]
    fn a_header_in_two_lines_is_one_and_an_odd_one_stays_as_it_is() {
        let text = b"A: 1\r\n  2\r\n\xff: 3\r\nno colon\r\nB:4\r\n\r\nrest";
        let mut rest = &text[..];
        assert_eq!(headers(&mut rest).unwrap(), [("A".into(), b"1\r\n  2".to_vec()), (String::new(), b"\xff: 3".to_vec()), (String::new(), b"no colon".to_vec()), ("B".into(), b"4".to_vec())]);
        assert_eq!(rest, b"rest");
    }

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
        let Ok(reply) = onward(&format!("http://{}/", base.at), 10).send(&request("POST", &headers, &body), target, &|| ()) else { panic!("no answer") };
        assert_eq!((reply.code, reply.words.as_slice(), reply.body.as_slice()), (400, b"Too Odd".as_slice(), b"\0\xff\r\n".as_slice()));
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
        let send = |method: &str, body: &[u8]| onward.send(&request(method, &[], body), "/ping", &|| ()).map(|r| (r.code, r.body)).unwrap();
        assert_eq!(send("GET", b""), (200, b"abc".to_vec()));
        assert_eq!(send("HEAD", b""), (200, vec![]));
        assert_eq!(send("OPTIONS", b""), (200, b"abc".to_vec()));
        assert_eq!(send("DELETE", b""), (200, b"abc".to_vec()));
        // A file would be read, if curl saw more in it than bytes.
        assert_eq!(send("PUT", b"@/etc/hosts"), (200, b"abc".to_vec()));
        assert_eq!(base.came().iter().map(|r| (r.method.as_str(), r.body.len())).collect::<Vec<_>>(), [("GET", 0), ("HEAD", 0), ("OPTIONS", 0), ("DELETE", 0), ("PUT", 11)]);
        assert!(base.came()[0].headers.iter().all(|(name, _)| name == "Host"), "curl added something");
    }

    /// We die in the middle, and curl goes on with what it has until then.
    #[test]
    fn half_of_what_we_say_is_never_taken_for_all_of_it() {
        // It reads for as long as somebody speaks, and keeps every byte.
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let (at, (says, came)) = (listener.local_addr().unwrap(), std::sync::mpsc::channel());
        std::thread::spawn(move || {
            for mut stream in listener.incoming().map_while(Result::ok) {
                let _ = stream.set_read_timeout(Some(Duration::from_millis(300)));
                let mut text = vec![];
                let _ = std::io::Read::read_to_end(&mut stream, &mut text);
                let _ = says.send(text);
            }
        });
        let onward = onward(&format!("http://{at}"), 5);
        let asked = request("POST", &[("Authorization", "Token t")], b"d,n=a v=12345\nd,n=b v=67890\n");
        let orders = onward.orders(&asked, "/api/v2/write?org=o&bucket=long");
        let dies_after = |orders: &[u8], body: &[u8]| {
            let (from, mut into) = pipe().unwrap();
            let mut curl = onward.curl.clone();
            curl.command.extend(["-q", "-K", "-"].map(Into::into));
            let mut running = curl.start_with(Stdio::piped(), Stdio::piped(), from.into()).unwrap();
            let mut asks = running.child.stdin.take().unwrap();
            asks.write_all(orders).unwrap();
            drop(asks);
            let _ = into.write_all(body);
            drop(into);
            let _ = running.hear(Instant::now() + Duration::from_secs(5), 10_000);
            running.end(Instant::now() + Duration::from_secs(5));
        };
        // Without all of its orders it says nothing at all. Only with its last one may it speak, and by then it has everything else.
        let last = orders.windows(9).rposition(|word| word == b"proto = \"").unwrap() + 8;
        for some in (0..last).step_by(7).chain([last]) {
            dies_after(&orders[..some], b"");
        }
        assert!(came.try_recv().is_err(), "it spoke to the database without all of its orders");
        // And when the body is cut off, the database sees that a part of it is missing.
        dies_after(&orders, &asked.body[..17]);
        let text = String::from_utf8(came.recv_timeout(Duration::from_secs(5)).unwrap()).unwrap();
        let (head, body) = text.split_once("\r\n\r\n").unwrap();
        assert!(head.contains("Content-Length: 28") && body == "d,n=a v=12345\nd,n", "{text}");
    }

    #[test]
    fn an_answer_goes_back_however_odd_it_is() {
        let odd = [
            // Lines after the body belong to nobody.
            (b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n3\r\n{1}\r\n0\r\nX-T: t\r\n\r\n".as_slice(), b"HTTP/1.1 200 OK\r\nContent-Length: 3\r\n".as_slice(), b"\r\n\r\n{1}".as_slice()),
            (b"HTTP/1.1 400 Ung\xfcltig\r\nX: a\x01b\r\nContent-Length: 1\r\n\r\n\n", b"HTTP/1.1 400 Ung\xfcltig\r\nX: a\x01b\r\n", b"\r\n\r\n\n"),
            (b"HTTP/1.1 200\r\nX: a\r\n  b\r\n\r\nall\n9", b"HTTP/1.1 200 \r\nX: a\r\n  b\r\n", b"\r\n\r\nall\n9"),
            (b"HTTP/1.1 200 OK\r\n\xfc: a\r\n: b\r\nContent-Length: 1\r\n\r\nc", b"HTTP/1.1 200 OK\r\n\xfc: a\r\n: b\r\n", b"\r\n\r\nc"),
        ];
        for (text, head, body) in odd {
            let base = Base::new(|_| text.to_vec());
            let Ok(reply) = onward(&format!("http://{}", base.at), 5).send(&request("POST", &[], b"a"), "/", &|| ()) else { panic!("no answer") };
            let mut said = vec![];
            reply.write(&mut said, true).unwrap();
            assert!(said.starts_with(head) && said.ends_with(body), "{}", String::from_utf8_lossy(&said));
        }
        // It spoke, so it may have taken it. Curl decides whether the second one is an answer. If it is, the script gets it as it is.
        for (text, old_curls_take_it) in [("hello you", false), ("HTTP/1.1 200 OK\r\nno header at all\r\n\r\n", true)] {
            let strange = Base::new(|_| text.into());
            match onward(&format!("http://{}", strange.at), 5).send(&request("POST", &[], b"a"), "/", &|| ()) {
                Err(none) => assert_eq!(none.took, Took::Unreadable),
                Ok(reply) => {
                    let mut said = vec![];
                    reply.write(&mut said, true).unwrap();
                    assert!(old_curls_take_it && said.starts_with(b"HTTP/1.1 200 OK\r\nno header at all\r\n"), "{}", String::from_utf8_lossy(&said));
                }
            }
        }
    }

    /// With `https` a proxy only opens the way, and says "200" for that. Whatever it says, only the database can say "taken".
    #[test]
    fn what_a_proxy_says_is_no_answer_of_the_database() {
        let through = |says: &'static [u8]| {
            let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
            let at = listener.local_addr().unwrap();
            // It plays both: first the proxy, and then, on the same line, the database.
            std::thread::spawn(move || {
                let (mut line, _) = listener.accept().unwrap();
                for answer in [says, b"HTTP/1.1 401 Unauthorized\r\nContent-Length: 2\r\n\r\nno"] {
                    let (mut text, mut some) = (Vec::<u8>::new(), [0; 1000]);
                    while !text.windows(4).any(|end| end == b"\r\n\r\n") {
                        match std::io::Read::read(&mut line, &mut some) {
                            Ok(n) if n > 0 => text.extend(&some[..n]),
                            _ => return,
                        }
                    }
                    line.write_all(answer).unwrap();
                }
            });
            let words = ["/usr/bin/curl", "--proxytunnel", "--proxy", &format!("http://{at}")].map(Into::into);
            let to = Onward::new("http://db.example:8086", Program { command: words.into(), ..curl() }, Duration::from_secs(5), None).unwrap();
            to.send(&request("POST", &[], b"a b=1"), "/write", &|| ()).map(|reply| (reply.code, reply.body)).map_err(|no| no.took)
        };
        assert_eq!(through(b"HTTP/1.1 200 Connection established\r\n\r\n"), Ok((401, b"no".to_vec())));
        assert_eq!(through(b"HTTP/1.1 407 Who are you\r\nContent-Length: 0\r\n\r\n"), Err(Took::NoAnswer));
    }

    /// Nobody gives up as long as something moves. Only when nothing does, the limit counts.
    #[test]
    fn a_slow_line_may_take_longer_than_the_limit() {
        let slow = Base::slow(800_000);
        let body = b"a b=1\n".repeat(400_000);
        let begun = Instant::now();
        assert!(onward(&format!("http://{}", slow.at), 1).send(&request("POST", &[], &body), "/", &|| ()).is_ok());
        assert!(begun.elapsed() > Duration::from_secs(2) && slow.came()[0].body == body, "{:?}", begun.elapsed());
    }

    /// Curl itself has to end in time. But when it hangs, too, nobody waits for it for ever.
    #[test]
    fn nobody_waits_for_a_curl_that_hangs() {
        let hangs = Program { command: ["/bin/sh", "-c", "exec sleep 600"].map(Into::into).into(), ..curl() };
        let to = Onward::new("http://127.0.0.1:1", hangs, Duration::from_secs(1), None).unwrap();
        let begun = Instant::now();
        assert_eq!(to.send(&request("POST", &[], b"a b=1"), "/write", &|| ()).err().unwrap().took, Took::NoAnswer);
        assert!(begun.elapsed() < LONGEST + Duration::from_secs(5), "{:?}", begun.elapsed());
    }

    #[test]
    fn whatever_goes_wrong_has_its_own_word() {
        let no_reply = |to: &str, limit| onward(to, limit).send(&request("POST", &[], b"a"), "/", &|| ()).err().unwrap();
        let nobody = { let free = std::net::TcpListener::bind("127.0.0.1:0").unwrap(); free.local_addr().unwrap() };
        assert_eq!(no_reply(&format!("http://{nobody}"), 5), NoReply { took: Took::NoConnection, code: Some(7) });
        let silent = Base::new(|_| { std::thread::sleep(Duration::from_secs(20)); vec![] });
        assert_eq!(no_reply(&format!("http://{}", silent.at), 1), NoReply { took: Took::NoAnswer, code: Some(28) });
        let rude = Base::new(|_| vec![]);
        assert_eq!(no_reply(&format!("http://{}", rude.at), 5), NoReply { took: Took::NoAnswer, code: Some(52) });
        // It speaks no secret language.
        assert_eq!(no_reply(&format!("https://{}", rude.at), 5).took, Took::NoConnection);
        let mut gone = onward("http://127.0.0.1:1", 5);
        gone.curl.command = vec!["/there/is/nothing".into()];
        assert_eq!(gone.send(&request("GET", &[], b""), "/", &|| ()).err(), Some(NoReply { took: Took::NotSent, code: Some(2) }));
    }

    #[test]
    fn an_address_that_cannot_work_is_refused_at_the_start() {
        let wrong = |to: &str| Onward::new(to, curl(), Duration::from_secs(1), None).is_err();
        assert!(["", "db:8086", "ftp://db", "http://", "https:///x", "http://a b", "http://me:secret@db", "http://a\n", "http://a?x", "http://a#x", "file:///etc/hosts"].into_iter().all(wrong));
        assert!(!wrong("https://db.example:8086/influx/"));
        assert!(Onward::new("http://a", curl(), Duration::ZERO, None).is_err());
    }
}
