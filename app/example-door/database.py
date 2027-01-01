"""An invented database that speaks just enough of InfluxDB's language: it takes lines, and keeps them in a file byte by byte.

    python3 database.py 8086 taken.lines

Create one of these files next to it to see what happens:
    refuse   it does not accept the login any more
    busy     it has too much to do
    slow     each answer takes three seconds
    hang     it does not answer at all, until this file is gone
"""
import json
import os
import sys
import threading
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

ONE = threading.Lock()


class Database(BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"

    def do_POST(self):
        body = self.rfile.read(int(self.headers["Content-Length"]))
        if os.path.exists("slow"):
            threading.Event().wait(3)
        while os.path.exists("hang"):
            threading.Event().wait(0.2)
        if os.path.exists("refuse"):
            return self.say(401, {"code": "unauthorized", "message": "unauthorized access"})
        if os.path.exists("busy"):
            return self.say(503, {"code": "unavailable", "message": "write buffer is full"})
        bad = [n for n, line in enumerate(body.split(b"\n"), 1) if line.strip() and b"=" not in line]
        if bad:
            return self.say(400, {"code": "invalid", "message": f"unable to parse line {bad[0]}"})
        with ONE, open(self.server.taken, "ab") as file:
            file.write(body + b"\n")
        self.send_response(204)
        self.end_headers()

    def say(self, code, what):
        text = json.dumps(what).encode()
        self.send_response(code)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(text)))
        self.end_headers()
        self.wfile.write(text)

    def log_message(self, *_):
        pass


if __name__ == "__main__":
    server = ThreadingHTTPServer(("127.0.0.1", int(sys.argv[1])), Database)
    server.daemon_threads = True
    server.taken = sys.argv[2]
    server.serve_forever()
