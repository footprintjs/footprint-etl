//! The little bit of HTTP that we speak with a script: one request, one answer, and the connection ends.
//!
//! What came is kept byte by byte. Whatever could be read in two ways is refused, because then we and the database could read it
//! differently.
use std::io::{BufRead, Read, Result as Done, Write};

/// All lines before the body together may not be longer.
const MOST_HEAD: usize = 64 * 1024;

/// It has no `Debug` on purpose: its headers hold the login of the database.
#[derive(Clone, PartialEq, Eq, Default)]
pub struct Request {
    pub method: String,
    /// The path and all that comes after it, as they were sent.
    pub target: String,
    /// Names and values in their order, as they were sent.
    pub headers: Vec<(String, Vec<u8>)>,
    pub body: Vec<u8>,
}
#[derive(Clone, PartialEq, Eq, Default)]
pub struct Reply {
    pub code: u16,
    /// The words after the number. Only people read them.
    pub words: String,
    pub headers: Vec<(String, Vec<u8>)>,
    pub body: Vec<u8>,
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Bad {
    /// Nobody is there any more, or nothing came in time.
    Gone,
    NotUnderstood,
    TooLong,
}
impl Bad {
    pub fn code(self) -> Option<u16> {
        match self {
            Self::Gone => None,
            Self::NotUnderstood => Some(400),
            Self::TooLong => Some(413),
        }
    }
}
impl From<std::io::Error> for Bad {
    fn from(_: std::io::Error) -> Self {
        Self::Gone
    }
}
/// The value of the first header with this name.
pub fn header<'a>(headers: &'a [(String, Vec<u8>)], name: &str) -> Option<&'a [u8]> {
    headers.iter().find(|(n, _)| n.eq_ignore_ascii_case(name)).map(|(_, value)| value.as_slice())
}
/// They are about one connection, and not about what is in it. So each of the two connections has its own.
pub fn is_of_the_connection(name: &str) -> bool {
    const OWN: [&str; 10] = ["connection", "keep-alive", "proxy-connection", "proxy-authenticate", "proxy-authorization", "te", "trailer", "transfer-encoding", "upgrade", "content-length"];
    OWN.iter().any(|own| name.eq_ignore_ascii_case(own))
}
/// A name that the standard allows. Nothing in it can mean anything else to a program that reads it.
fn is_name(name: &str) -> bool {
    !name.is_empty() && name.bytes().all(|b| b.is_ascii_alphanumeric() || b"!#$%&'*+-.^_`|~".contains(&b))
}

/// One line without its end. `left`: how many bytes all lines together may still have.
fn line(from: &mut impl BufRead, left: &mut usize) -> Result<Vec<u8>, Bad> {
    let mut text = vec![];
    from.take(*left as u64 + 1).read_until(b'\n', &mut text)?;
    if text.len() > *left {
        return Err(Bad::TooLong);
    }
    *left -= text.len();
    if text.pop() != Some(b'\n') {
        return Err(Bad::Gone);
    }
    if text.last() == Some(&b'\r') {
        text.pop();
    }
    Ok(text)
}
/// The lines up to the empty one.
pub fn headers(from: &mut impl BufRead, left: &mut usize) -> Result<Vec<(String, Vec<u8>)>, Bad> {
    let mut all = vec![];
    loop {
        let text = line(from, left)?;
        if text.is_empty() {
            return Ok(all);
        }
        let at = text.iter().position(|b| *b == b':').ok_or(Bad::NotUnderstood)?;
        let name = std::str::from_utf8(&text[..at]).ok().filter(|name| is_name(name)).ok_or(Bad::NotUnderstood)?;
        let value = text[at + 1..].trim_ascii();
        if value.iter().any(|b| *b != b'\t' && b.is_ascii_control()) {
            return Err(Bad::NotUnderstood);
        }
        all.push((name.to_owned(), value.to_vec()));
    }
}
fn whole(text: &[u8], base: u32) -> Option<usize> {
    let text = std::str::from_utf8(text).ok()?;
    let is_plain = !text.is_empty() && text.bytes().all(|b| (b as char).is_digit(base));
    is_plain.then(|| usize::from_str_radix(text, base).unwrap_or(usize::MAX))
}

/// The next request. `hello` goes out when the other side asks whether it may send its body.
pub fn read(from: &mut impl BufRead, most: usize, mut hello: impl Write) -> Result<Request, Bad> {
    let mut left = MOST_HEAD;
    let first = line(from, &mut left)?;
    let first = std::str::from_utf8(&first).map_err(|_| Bad::NotUnderstood)?;
    let [method, target, version] = first.split(' ').collect::<Vec<_>>()[..] else { return Err(Bad::NotUnderstood) };
    let is_target = target.starts_with('/') && target.bytes().all(|b| b.is_ascii_graphic());
    if !is_name(method) || !is_target || !matches!(version, "HTTP/1.1" | "HTTP/1.0") {
        return Err(Bad::NotUnderstood);
    }
    let headers = headers(from, &mut left)?;
    let all = |name: &str| headers.iter().filter(|(n, _)| n.eq_ignore_ascii_case(name)).map(|(_, v)| v.as_slice()).collect::<Vec<_>>();
    let (lengths, pieces) = (all("content-length"), all("transfer-encoding"));
    let waits = header(&headers, "expect").is_some_and(|v| v.eq_ignore_ascii_case(b"100-continue"));
    let mut go_on = || if waits { hello.write_all(b"HTTP/1.1 100 Continue\r\n\r\n").and_then(|()| hello.flush()) } else { Ok(()) };
    let body = match (lengths[..].split_first(), &pieces[..]) {
        (None, []) => vec![],
        (Some((length, others)), []) if others.iter().all(|other| other == length) => {
            let length = whole(length, 10).ok_or(Bad::NotUnderstood)?;
            if length > most {
                return Err(Bad::TooLong);
            }
            go_on()?;
            let mut body = Vec::with_capacity(length);
            from.take(length as u64).read_to_end(&mut body)?;
            if body.len() < length {
                return Err(Bad::Gone);
            }
            body
        }
        (None, [one]) if one.eq_ignore_ascii_case(b"chunked") => {
            go_on()?;
            in_pieces(from, most)?
        }
        // Two lengths, or a length and pieces: nobody knows where it ends.
        _ => return Err(Bad::NotUnderstood),
    };
    Ok(Request { method: method.into(), target: target.into(), headers, body })
}
fn in_pieces(from: &mut impl BufRead, most: usize) -> Result<Vec<u8>, Bad> {
    let mut body = vec![];
    loop {
        let size = line(from, &mut MOST_HEAD.clone())?;
        let size = size.split(|b| *b == b';').next().unwrap_or_default().trim_ascii();
        let size = whole(size, 16).ok_or(Bad::NotUnderstood)?;
        if size == 0 {
            headers(from, &mut MOST_HEAD.clone())?;
            return Ok(body);
        }
        if size > most - body.len() {
            return Err(Bad::TooLong);
        }
        let before = body.len();
        from.take(size as u64).read_to_end(&mut body)?;
        if body.len() - before < size {
            return Err(Bad::Gone);
        }
        if !line(from, &mut MOST_HEAD.clone())?.is_empty() {
            return Err(Bad::NotUnderstood);
        }
    }
}

impl Reply {
    pub fn plain(code: u16, text: &str) -> Self {
        Self { code, words: words_for(code).into(), headers: vec![("Content-Type".into(), b"text/plain; charset=utf-8".to_vec())], body: text.into() }
    }
    /// `has_body`: nobody waits for one after a HEAD.
    pub fn write(&self, mut to: impl Write, has_body: bool) -> Done<()> {
        let mut head = format!("HTTP/1.1 {} {}\r\n", self.code, self.words).into_bytes();
        for (name, value) in self.headers.iter().filter(|(name, _)| !is_of_the_connection(name)) {
            head.extend([name.as_bytes(), b": ", value, b"\r\n"].concat());
        }
        // These two never have a body, and then a length is not allowed.
        if !matches!(self.code, 204 | 304) {
            let length = header(&self.headers, "content-length").filter(|_| !has_body).map_or(self.body.len().to_string().into_bytes(), <[u8]>::to_vec);
            head.extend([b"Content-Length: ".as_slice(), &length, b"\r\n"].concat());
        }
        head.extend(b"Connection: close\r\n\r\n");
        to.write_all(&head)?;
        if has_body && !matches!(self.code, 204 | 304) {
            to.write_all(&self.body)?;
        }
        to.flush()
    }
}
/// For the few answers of our own.
fn words_for(code: u16) -> &'static str {
    match code {
        200 => "OK",
        400 => "Bad Request",
        404 => "Not Found",
        405 => "Method Not Allowed",
        413 => "Payload Too Large",
        _ => "No",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reads(text: &[u8]) -> Result<Request, Bad> {
        read(&mut &text[..], 100, std::io::sink())
    }
    fn body(text: &str) -> Result<Vec<u8>, Bad> {
        reads(text.as_bytes()).map(|r| r.body)
    }

    #[test]
    fn a_request_is_kept_byte_by_byte() {
        let request = reads(b"POST /from/disks/api/v2/write?org=a%20b&precision=ns HTTP/1.1\r\nHost: x\r\nAuthorization: Token  a\"b\\c=\r\nX-Empty:\r\nContent-Length: 6\r\n\r\na\0\xff\r\n\nrest").ok().unwrap();
        assert_eq!((request.method.as_str(), request.target.as_str()), ("POST", "/from/disks/api/v2/write?org=a%20b&precision=ns"));
        assert_eq!(header(&request.headers, "authorization"), Some(b"Token  a\"b\\c=".as_slice()));
        assert_eq!(header(&request.headers, "x-empty"), Some(b"".as_slice()));
        assert_eq!(request.body, b"a\0\xff\r\n\n");
    }

    #[test]
    fn a_body_can_come_in_pieces() {
        let pieces = |text: &str| body(&format!("POST / HTTP/1.1\r\nTransfer-Encoding: Chunked\r\n\r\n{text}"));
        assert_eq!(pieces("3\r\nabc\r\nA;x=1\r\n0123456789\r\n0\r\nT: 1\r\n\r\n"), Ok(b"abc0123456789".to_vec()));
        assert_eq!(pieces("3\r\nabc\r\n"), Err(Bad::Gone));
        assert_eq!(pieces("3\r\nabcd\r\n0\r\n\r\n"), Err(Bad::NotUnderstood));
        assert_eq!(pieces("-3\r\nabc\r\n0\r\n\r\n"), Err(Bad::NotUnderstood));
        assert_eq!(pieces("50\r\nabc"), Err(Bad::Gone));
        assert_eq!(pieces("65\r\nabc"), Err(Bad::TooLong));
        assert_eq!(pieces("ffffffffffffffffffff\r\nabc"), Err(Bad::TooLong));
    }

    /// We and the database could read these differently. Then somebody could hide a second request in the first one.
    #[test]
    fn whatever_could_be_read_in_two_ways_is_refused() {
        for head in [
            "Content-Length: 3\r\nContent-Length: 4", "Content-Length: +3", "Content-Length: 3, 3", "Content-Length:",
            "Content-Length: 3\r\nTransfer-Encoding: chunked", "Transfer-Encoding: gzip, chunked", "Transfer-Encoding: chunked\r\nTransfer-Encoding: chunked",
            "Content-Length : 3", " folded: x", "no colon", "@file: x", "X: a\0b", "X: a\rb",
        ] {
            assert_eq!(body(&format!("POST / HTTP/1.1\r\n{head}\r\n\r\nabcd")), Err(Bad::NotUnderstood), "{head}");
        }
        assert_eq!(body("POST / HTTP/1.1\r\nContent-Length: 3\r\nContent-Length: 3\r\n\r\nabcd"), Ok(b"abc".to_vec()));
        for first in ["POST /", "POST  / HTTP/1.1", "POST http://x/ HTTP/1.1", "POST /a\tb HTTP/1.1", "PRI * HTTP/2.0", "P@ST / HTTP/1.1", "POST /\u{e4} HTTP/1.1"] {
            assert_eq!(body(&format!("{first}\r\n\r\n")), Err(Bad::NotUnderstood), "{first}");
        }
    }

    #[test]
    fn nothing_grows_without_an_end_and_half_a_request_is_none() {
        assert_eq!(body("POST / HTTP/1.1\r\nContent-Length: 101\r\n\r\n"), Err(Bad::TooLong));
        assert_eq!(body("POST / HTTP/1.1\r\nContent-Length: 99999999999999999999999\r\n\r\n"), Err(Bad::TooLong));
        assert_eq!(body(&format!("POST / HTTP/1.1\r\nX: {}\r\n\r\n", "x".repeat(MOST_HEAD))), Err(Bad::TooLong));
        assert_eq!(body(&"x".repeat(MOST_HEAD * 2)), Err(Bad::TooLong));
        assert_eq!(body("POST / HTTP/1.1\r\nContent-Length: 5\r\n\r\nabc"), Err(Bad::Gone));
        assert_eq!(body("POST / HTTP/1.1\r\nContent-Length: 5"), Err(Bad::Gone));
        assert_eq!(body(""), Err(Bad::Gone));
    }

    #[test]
    fn whoever_asks_first_whether_it_may_send_its_body_hears_yes() {
        let heard = |text: &str| {
            let mut hello = vec![];
            let body = read(&mut text.as_bytes(), 100, &mut hello).map(|r| r.body);
            (body, String::from_utf8(hello).unwrap())
        };
        let yes = "HTTP/1.1 100 Continue\r\n\r\n".to_owned();
        assert_eq!(heard("POST / HTTP/1.1\r\nExpect: 100-continue\r\nContent-Length: 1\r\n\r\na"), (Ok(b"a".to_vec()), yes));
        assert_eq!(heard("POST / HTTP/1.1\r\nExpect: 100-continue\r\nContent-Length: 101\r\n\r\na"), (Err(Bad::TooLong), String::new()));
        assert_eq!(heard("POST / HTTP/1.1\r\nContent-Length: 1\r\n\r\na"), (Ok(b"a".to_vec()), String::new()));
    }

    #[test]
    fn an_answer_says_how_long_it_is() {
        let said = |code, has_body| {
            let headers = [("X-One", "a"), ("Transfer-Encoding", "chunked"), ("Connection", "keep-alive"), ("Content-Length", "77")];
            let reply = Reply { code, words: "So It Is".into(), headers: headers.map(|(n, v)| (n.into(), v.into())).to_vec(), body: b"abc".to_vec() };
            let mut text = vec![];
            reply.write(&mut text, has_body).unwrap();
            String::from_utf8(text).unwrap()
        };
        assert_eq!(said(400, true), "HTTP/1.1 400 So It Is\r\nX-One: a\r\nContent-Length: 3\r\nConnection: close\r\n\r\nabc");
        assert_eq!(said(204, true), "HTTP/1.1 204 So It Is\r\nX-One: a\r\nConnection: close\r\n\r\n");
        assert_eq!(said(200, false), "HTTP/1.1 200 So It Is\r\nX-One: a\r\nContent-Length: 77\r\nConnection: close\r\n\r\n");
    }
}
