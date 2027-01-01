"""Can anybody tell whether the door stands in between? Two invented databases get the same from the same scripts: one directly, the
other through the real program. Then everything is compared, byte by byte: what the databases got, and what the scripts heard.

    python3 judge/door.py target/release/footprint-etl [HOW-MANY]

The result goes into ../results/door.txt, with the sums of the code that it is about.
"""
import hashlib
import http.client
import json
import os
import random
import re
import signal
import socket
import statistics
import subprocess
import sys
import tempfile
import threading
import time
from concurrent.futures import ThreadPoolExecutor
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import judge  # noqa: E402

# What belongs to one connection, and not to what is in it.
OF_THE_CONNECTION = {"connection", "transfer-encoding", "content-length", "keep-alive", "host", "expect"}


SAID = []


def say(text):
    print(text, flush=True)
    SAID.append(text)


def hold(port):
    """Nothing when somebody has it."""
    one = socket.socket()
    try:
        one.bind(("127.0.0.1", port))
        one.listen()
        return one
    except OSError:
        one.close()


HELD = []  # the first port of our block. Whoever holds it has the whole block.


def free_port():
    """The program takes it a moment later, and again after each new start. Normally a computer gives ports from 32768 on to whoever asks for any, so ours come from below."""
    if not HELD:
        HELD.append(next(one for one in map(hold, range(20000, 32000, 100)) if one))
    first = HELD[0].getsockname()[1]
    for port in range(first + len(HELD), first + 100):
        HELD.append(None)
        one = hold(port)
        if one:
            one.close()
            return port
    raise SystemExit("the judge needs a larger block of ports")


def sum_of(body):
    return len(body), hashlib.sha256(body).hexdigest()


class Database:
    """It remembers each request by the number in its address. Its answer depends on that number and on the bytes that came."""

    def __init__(self):
        self.came, self.halves, self.lock, outer = {}, 0, threading.Lock(), self  # halves: whose body is not there, or not all of it

        class Handler(BaseHTTPRequestHandler):
            protocol_version = "HTTP/1.1"

            def do_POST(self):
                with outer.lock:
                    outer.halves += 1
                body = self.body()
                if body is None:
                    # It sees that a part is missing, and takes nothing.
                    self.close_connection = True
                    return
                with outer.lock:
                    outer.halves -= 1
                number = self.path.rsplit("n=", 1)[-1]
                with outer.lock:
                    outer.came.setdefault(number, []).append((self.command, self.path, sorted((k, v) for k, v in self.headers.items() if k.lower() not in OF_THE_CONNECTION), sum_of(body)))
                code, text, headers = answer(int(number), body)
                # Some databases need long.
                time.sleep(4 if int(number) % 149 == 7 else 0)
                if code is None:
                    self.close_connection = True
                    return
                self.send_response(code, f"Word \xfc {number}")
                for name, value in headers:
                    self.send_header(name, value)
                in_pieces = code != 204 and int(number) % 3 == 0
                if in_pieces:
                    self.send_header("Transfer-Encoding", "chunked")
                elif code != 204:
                    self.send_header("Content-Length", str(len(text)))
                self.end_headers()
                # With a line after its end, as the standard allows.
                self.wfile.write(b"%x\r\n%s\r\n0\r\nX-After: all\r\n\r\n" % (len(text), text) if in_pieces else text)

            do_GET = do_POST

            def body(self):
                if self.headers.get("Transfer-Encoding") == "chunked":
                    parts = []
                    while size := int(self.rfile.readline(), 16):
                        parts.append(self.rfile.read(size))
                        self.rfile.readline()
                    self.rfile.readline()
                    return b"".join(parts)
                length = int(self.headers.get("Content-Length") or 0)
                body = self.rfile.read(length)
                return body if len(body) == length else None

            def date_time_string(self, timestamp=None):
                return "the same for both"

            def log_message(self, *_):
                pass

        class Server(ThreadingHTTPServer):
            daemon_threads, request_queue_size = True, 128

        self.server = Server(("127.0.0.1", 0), Handler)
        self.port = self.server.server_address[1]
        threading.Thread(target=self.server.serve_forever, daemon=True).start()


def answer(number, body):
    """Mostly it takes the lines. Sometimes it refuses them in one of its ways, and sometimes it just hangs up."""
    dice = random.Random(number * 7919)
    code = dice.choice([204] * 12 + [200, 400, 401, 404, 413, 422, 429, 500, 503, None])
    text = b"" if code in (204, None) else json.dumps({"code": "invalid", "message": f"{len(body)} bytes \u00e4 {dice.random()}"}).encode() + dice.randbytes(dice.choice([0, 5, 70_000]))
    return code, text, [("X-Influxdb-Version", "2.7"), ("Retry-After", str(number % 60)), ("X-Odd", 'a"b\\c;  d'), ("x-tWice", "1"), ("x-tWice", "2")]


SIGNS = ["a", "B", "7", "\\ ", "\\,", "\\=", "-", "_", "\u00e4", "\u4e2d", "'", "#", "%", "$", "@", "&", "?", "\U0001f600"]


def lines(dice, count):
    name = lambda: "".join(dice.choices(SIGNS, k=dice.randint(1, 12)))
    field = lambda: dice.choice([f"{dice.randint(-10**18, 10**18)}i", repr(dice.uniform(-1e9, 1e9)), "true", '"a \\"text\\", with = signs"', "1e-7", "0"])
    names = [name() for _ in range(20)]
    one = lambda: f"{dice.choice(names)},k{name()}={dice.choice(names)} f={field()},g={field()} {time.time_ns()}"
    ends = dice.choice(["\n", "\n", "\n", "\r\n"])
    return (ends.join(one() for _ in range(count)) + dice.choice(["", "\n", "\n\n"])).encode()


def request(number):
    """The same number gives the same request. The times in it are made once."""
    dice = random.Random(number)
    kind = dice.choice(["lines"] * 8 + ["bytes", "nothing", "question"])
    body = {"lines": lambda: lines(dice, dice.choice([1, 3, 50, 500, 5000])), "bytes": lambda: dice.randbytes(dice.choice([1, 1000, 200_000])), "nothing": lambda: b"", "question": lambda: None}[kind]()
    if number % 71 == 3:
        # More than one piece of anything in between.
        kind, body = "bytes", dice.randbytes(9_000_000)
    headers = {"Authorization": 'Token an-invented"login\\==', "Content-Type": "text/plain; charset=utf-8", "User-Agent": "an-invented-script/1", "Accept": "*/*", "Accept-Encoding": "gzip, deflate", "X-Empty": "", "x-oDD-Name": "1"}
    if dice.random() < 0.3:
        del headers["Content-Type"], headers["User-Agent"], headers["Accept"]
    path = dice.choice(["/api/v2/write?org=a%20b&bucket=c/d&precision=ns", "/write?db=x&p=[1-3]{a,b}", "/../odd//path?x=%00"])
    in_pieces = body is not None and dice.random() < 0.2
    return ("GET" if body is None else "POST"), f"{path}&n={number}", body, headers, in_pieces


def send(port, before, one):
    """What the script hears: the number of the answer, its words, its headers and its bytes. Or that there was none."""
    method, path, body, headers, in_pieces = one
    link = http.client.HTTPConnection("127.0.0.1", port, timeout=60)
    try:
        if in_pieces:
            link.request(method, before + path, body=(body[at:at + 9000] for at in range(0, len(body), 9000)), headers=headers, encode_chunked=True)
        else:
            link.request(method, before + path, body=body, headers=headers)
        reply = link.getresponse()
        text = reply.read()
        return reply.status, reply.reason, sorted((k, v) for k, v in reply.getheaders() if k.lower() not in OF_THE_CONNECTION), text
    except (OSError, http.client.HTTPException):
        return "no answer"
    finally:
        link.close()


class Door:
    def __init__(self, program, folder, database):
        self.program, self.folder, self.port = program, Path(folder), free_port()
        settings = {"pace_s": 60, "book": "facts.db", "tell": {"file": "messages.jsonl"}, "pass": {"listen": f"127.0.0.1:{self.port}", "database": f"http://127.0.0.1:{database}", "scripts": [{"name": "one", "every_s": 60}]}}
        (self.folder / "settings.json").write_text(json.dumps(settings))
        self.open()

    def open(self):
        self.running = subprocess.Popen([self.program, "pass", str(self.folder / "settings.json")], stdout=subprocess.DEVNULL)
        end = time.monotonic() + 20
        while time.monotonic() < end:
            try:
                return socket.create_connection(("127.0.0.1", self.port), 1).close()
            except OSError:
                time.sleep(0.02)
        sys.exit("the door does not open")


def same(program, folder, count):
    direct, behind = Database(), Database()
    door = Door(program, folder, behind.port)
    wrong, sent, bytes_sent, times = [], 0, 0, {"directly": [], "through the door": []}

    def both(number):
        one = request(number)
        results = []
        for name, port, before in (("directly", direct.port, ""), ("through the door", door.port, "/from/one")):
            begun = time.monotonic()
            results.append(send(port, before, one))
            times[name].append(time.monotonic() - begun)
        return number, one[2] or b"", results

    with ThreadPoolExecutor(8) as scripts:
        for number, body, (alone, with_us) in scripts.map(both, range(count)):
            sent += sum(1 for line in body.split(b"\n") if line.strip())
            bytes_sent += len(body)
            if alone != with_us:
                wrong.append(f"{number}: the script heard something else: {str(alone)[:200]} / {str(with_us)[:200]}")
            if direct.came.get(str(number)) != behind.came.get(str(number)):
                wrong.append(f"{number}: the databases got something else")
    door.running.send_signal(signal.SIGTERM)
    if door.running.wait(30) != 0:
        wrong.append("the door did not end well")
    heard = [answer(n, b"")[0] for n in range(count)]
    say(f"{count} requests with {sent:,} lines and {bytes_sent / 1e6:.0f} MB, {sum(c == 204 or c == 200 for c in heard)} of them taken by the database, {heard.count(None)} without an answer: {len(wrong)} differences")
    say("  " + ", ".join(f"{name}: {statistics.median(all_) * 1000:.1f} ms in the middle, {max(all_) * 1000:.0f} ms at most" for name, all_ in times.items()))
    return wrong


def slow(program, folder):
    """A database that takes little at a time, and scripts that do not wait. Whoever has said everything may leave, and nothing is lost."""
    size, rate = 16_000_000, 1_000_000
    came, server = {}, socket.create_server(("127.0.0.1", 0), backlog=16)

    def take(link):
        with link:
            text = b""
            while b"\r\n\r\n" not in text:
                text += link.recv(65536)
            head, body = text.split(b"\r\n\r\n", 1)
            number, length, body = int(re.search(rb"n=(\d+)", head)[1]), int(re.search(rb"(?i)content-length: *(\d+)", head)[1]), bytearray(body)
            while len(body) < length and (part := link.recv(65536)):
                body += part
                time.sleep(len(part) / rate)
            came[number] = bytes(body)
            try:
                link.sendall(b"HTTP/1.1 204 No Content\r\n\r\n")
            except OSError:
                pass

    def serve():
        while True:
            link, _ = server.accept()
            threading.Thread(target=take, args=(link,), daemon=True).start()

    threading.Thread(target=serve, daemon=True).start()
    door = Door(program, folder, server.getsockname()[1])
    body = (b"load,node=n1 cpu=1i 1798621200000000000\n" * (size // 40))[:size]

    def script(number):
        # The first two leave at once, the others after two seconds. The even ones go directly.
        link = socket.create_connection(("127.0.0.1", door.port if number % 2 else server.getsockname()[1]))
        before = "/from/one" if number % 2 else ""
        link.sendall(f"POST {before}/api/v2/write?n={number} HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Length: {size}\r\n\r\n".encode() + body)
        time.sleep(0 if number < 2 else 2)
        link.close()

    begun = time.monotonic()
    scripts = [threading.Thread(target=script, args=(number,)) for number in range(4)]
    [one.start() for one in scripts]
    while len(came) < 4 and time.monotonic() < begun + 60:
        time.sleep(0.05)
    took = time.monotonic() - begun
    door.running.terminate()
    door.running.wait(30)
    wrong = [f"slow line: of number {number} the database got {len(came.get(number, b''))} of {size} bytes" for number in range(4) if came.get(number) != body]
    say(f"a database that takes 1 MB in a second, and scripts that send {size / 1e6:.0f} MB each and leave without waiting: after {took:.0f} seconds it has all of {len(came) - len(wrong)} of 4, two directly and two through the door: {len(wrong)} wrong")
    return wrong


def killed(program, folder):
    """The door is killed again and again while scripts are sending. Whoever heard "taken" must be in the database, whole and once."""
    database = Database()
    door, stop, told = Door(program, folder, database.port), threading.Event(), {}

    def script(place):
        number = 10_000_000 + place
        while not stop.is_set():
            number += 100
            if answer(number, b"")[0] != 204:
                continue
            # Most are larger than what fits into a pipe, so a part of them is on its way when the door dies.
            body = lines(random.Random(number), 300) * random.Random(number).choice([1, 50, 200])
            told[number] = (sum_of(body), send(door.port, "/from/one", ("POST", f"/api/v2/write?org=o&n={number}", body, {}, False)))

    scripts = [threading.Thread(target=script, args=(place,)) for place in range(6)]
    [one.start() for one in scripts]
    dice = random.Random(1)
    for _ in range(25):
        time.sleep(dice.uniform(0.05, 0.3))
        door.running.kill()
        door.running.wait()
        door.open()
    stop.set()
    [one.join() for one in scripts]
    door.running.terminate()
    door.running.wait(30)
    wrong, taken = [], 0
    for number, (body, heard) in told.items():
        came = [one[3] for one in database.came.get(str(number), [])]
        if heard != "no answer":
            taken += 1
            if heard[0] != 204 or came != [body]:
                wrong.append(f"{number}: the script heard {heard[0]}, and the database has it {len(came)} times")
        elif any(one != body for one in came) or len(came) > 1:
            wrong.append(f"{number}: the database has only a part of it, or it twice")
    # Whatever had begun and has no end was cut off. The notes may not say that it went well.
    notes = [json.loads(line) for line in (Path(folder) / "pass" / "passes.jsonl").read_text().splitlines() if line.endswith("}")]
    done = {note["done"]["id"] for note in notes if "done" in note}
    begun = {note["begun"]["id"] for note in notes if "begun" in note}
    say(f"killed 25 times in the middle: {len(told)} sendings, {taken} heard \"taken\" and all of those are in the database, {len(told) - taken} got no answer, {len(begun - done)} are noted as cut off, {database.halves} times the database still waited for the rest: {len(wrong)} wrong")
    if taken == 0 or len(told) == taken:
        wrong.append("this try shows nothing: nobody was cut off, or nobody came through")
    if database.halves == 0:
        wrong.append("this try shows too little: the door never died in the middle of a request")
    return wrong


def main():
    program, count = os.path.abspath(sys.argv[1]), int(sys.argv[2]) if len(sys.argv) > 2 else 600
    wrong = []
    with tempfile.TemporaryDirectory() as one, tempfile.TemporaryDirectory() as two, tempfile.TemporaryDirectory() as three:
        wrong += same(program, one, count)
        wrong += slow(program, two)
        wrong += killed(program, three)
    print("\n".join(wrong[:20]))
    about = ", ".join(f"{part} {judge.sum_of(part)}" for part in ("library", "app", "judge"))
    (judge.RESULTS / "door.txt").write_text("\n".join(["Can anybody tell whether the door stands in between? Made by judge/door.py.", f"{time.strftime('%Y-%m-%d')}, {sys.platform}, {about}", *SAID, f"wrong: {len(wrong)}", *wrong[:20], ""]))
    sys.exit(bool(wrong))


if __name__ == "__main__":
    main()
