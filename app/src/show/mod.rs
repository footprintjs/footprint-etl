//! The live screen: one page, only for this computer, and only to look at. It reads what the other programs have written down. So it
//! can never hold them up, and when it breaks, nobody misses a line.
mod state;
use crate::Kit;
use crate::screen::begin_the_loop;
use crate::settings::App;
use footprint_etl::door::system;
use footprint_etl::pass::{Bad, Reply, header, listen, read};
use footprint_etl::reasons::Kind;
use serde_json::json;
use state::State;
use std::io::BufReader;
use std::net::{SocketAddr, TcpStream};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;
use std::time::Duration;

const PAGE: &str = concat!(
    "<!doctype html>\n<html lang=\"en\">\n<head>\n<meta charset=\"utf-8\">\n<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n<title>THIS-APP</title>\n<style>\n",
    include_str!("page/screen.css"), "</style>\n</head>\n<body>\n", include_str!("page/body.html"), "<script>\n", include_str!("page/says.js"), include_str!("page/screen.js"), "</script>\n</body>\n</html>\n"
);
/// So many at the same time. A browser opens a few in advance and says nothing on them.
const MOST_AT_ONCE: usize = 32;
const SILENCE: Duration = Duration::from_secs(5);

pub fn show(kit: &Kit, app: &App) -> Result<(), String> {
    let listener = listen(app.show.as_ref().ok_or("there is no \"show\" in the settings")?)?;
    let at = listener.local_addr().map_err(|e| e.kind().to_string())?;
    listener.set_nonblocking(true).map_err(|e| e.kind().to_string())?;
    let (stop, state, busy) = (system::listen_for_the_end(), Mutex::new(State::new(kit.name, app)), AtomicUsize::new(0));
    let page = PAGE.replace("THIS-APP", kit.name);
    let lines = begin_the_loop();
    lines.say(format_args!("The live screen is at http://{at}"));
    std::thread::scope(|threads| {
        while !stop.load(Ordering::Relaxed) {
            let Some((stream, _)) = Some(()).filter(|()| busy.load(Ordering::Acquire) < MOST_AT_ONCE).and_then(|()| listener.accept().ok()) else {
                system::has_something(&listener, Duration::from_millis(200));
                continue;
            };
            busy.fetch_add(1, Ordering::AcqRel);
            let (state, busy, page) = (&state, &busy, page.as_str());
            let one = std::thread::Builder::new().spawn_scoped(threads, move || {
                // One question that breaks is only this one.
                let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| answer(&stream, at, page, state)));
                busy.fetch_sub(1, Ordering::AcqRel);
            });
            if one.is_err() {
                busy.fetch_sub(1, Ordering::AcqRel);
            }
        }
    });
    lines.end();
    Ok(())
}

fn answer(stream: &TcpStream, at: SocketAddr, text: &str, state: &Mutex<State>) {
    let is_ready = stream.set_nonblocking(false).and_then(|()| stream.set_read_timeout(Some(SILENCE))).and_then(|()| stream.set_write_timeout(Some(SILENCE)));
    if is_ready.is_err() {
        return;
    }
    let mut reply = match read(&mut BufReader::new(stream), 0, std::io::sink()) {
        Err(Bad::Gone) => return,
        Err(bad) => Reply::plain(bad.code().unwrap_or(400), "not understood\n"),
        // A page from elsewhere could give its own name to this address, and then read all of this with the browser of somebody here.
        Ok(request) if !is_ours(header(&request.headers, "host"), at) => Reply::plain(403, "only for this computer\n"),
        Ok(request) if request.method != "GET" => Reply::plain(405, "only to look at\n"),
        Ok(request) => {
            let state = || state.lock().unwrap_or_else(|e| e.into_inner());
            let (path, rest) = request.target.split_once('?').unwrap_or((&request.target, ""));
            match path {
                "/" => page(text),
                "/now" => data(&state().now()),
                "/source" => rest.parse().ok().and_then(|n| state().source(n)).map_or_else(|| Reply::plain(404, "no such source\n"), |found| data(&found)),
                "/legend" => data(&legend()),
                _ => Reply::plain(404, "nothing here\n"),
            }
        }
    };
    for (name, value) in [("Cache-Control", "no-store"), ("X-Content-Type-Options", "nosniff"), ("Referrer-Policy", "no-referrer"), ("Content-Security-Policy", "default-src 'none'; style-src 'unsafe-inline'; script-src 'unsafe-inline'; connect-src 'self'; img-src data:; base-uri 'none'; form-action 'none'; frame-ancestors 'none'")] {
        reply.headers.push((name.into(), value.into()));
    }
    let _ = reply.write(stream, true);
}
fn legend() -> serde_json::Value {
    let calm: Vec<&str> = Kind::ALL.iter().filter(|kind| kind.is_calm()).map(|kind| kind.word()).collect();
    let mut legend = footprint_etl::legend();
    legend["calm"] = json!(calm);
    legend
}
fn page(text: &str) -> Reply {
    let mut reply = Reply::plain(200, text);
    reply.headers = vec![("Content-Type".into(), b"text/html; charset=utf-8".to_vec())];
    reply
}
fn data(what: &serde_json::Value) -> Reply {
    let mut reply = Reply::plain(200, &json!(what).to_string());
    reply.headers = vec![("Content-Type".into(), b"application/json".to_vec())];
    reply
}
fn is_ours(host: Option<&[u8]>, at: SocketAddr) -> bool {
    let names = [at.to_string(), format!("localhost:{}", at.port())];
    host.is_some_and(|host| names.iter().any(|name| host.eq_ignore_ascii_case(name.as_bytes())))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_our_own_names_are_answered() {
        let at = "127.0.0.1:8088".parse().unwrap();
        assert!(["127.0.0.1:8088", "LocalHost:8088"].iter().all(|host| is_ours(Some(host.as_bytes()), at)));
        assert!(["evil.example:8088", "127.0.0.1", "127.0.0.1:80", ""].iter().all(|host| !is_ours(Some(host.as_bytes()), at)) && !is_ours(None, at));
    }
}
