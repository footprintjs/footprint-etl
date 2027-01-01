"""An invented collecting script, like thousands out there: it runs on its own timer and saves into the database by itself.

    DATABASE_URL=http://127.0.0.1:8086 python3 script.py disks 5

It knows nothing of footprint-etl. Only its address decides whether footprint-etl stands in between. Create one of these files next
to it to see what happens:
    NAME.stop    this script does not come any more
    NAME.half    the last of its systems is not in its lines
"""
import os
import random
import sys
import time
import urllib.request

KINDS = {
    "disks": ("disk_space", "disk", ["north-1", "north-2", "south-1", "south-2"], lambda: f"free_gb={random.randint(200, 900)}i,used_percent={random.uniform(20, 95):.1f}"),
    "clients": ("client_load", "host", ["web-1", "web-2", "web-3", "mail-1", "build-1"], lambda: f"reads={random.randint(0, 5000)}i,writes={random.randint(0, 900)}i"),
    "network": ("link", "port", ["a1", "a2", "b1"], lambda: f"errors={random.choice([0, 0, 0, 1, 4])}i,speed_gbit={random.choice([10, 25, 100])}i"),
}


def save(lines):
    request = urllib.request.Request(
        os.environ["DATABASE_URL"].rstrip("/") + "/api/v2/write?org=example&bucket=example&precision=ns",
        data="\n".join(lines).encode(), headers={"Authorization": "Token an-invented-login", "Content-Type": "text/plain; charset=utf-8"}, method="POST")
    with urllib.request.urlopen(request, timeout=30):
        pass


def main(name, every):
    line, label, systems, numbers = KINDS[name]
    while True:
        begun = time.time()
        if not os.path.exists(f"{name}.stop"):
            there = systems[:-1] if os.path.exists(f"{name}.half") else systems
            try:
                save([f"{line},{label}={system} {numbers()} {time.time_ns()}" for system in there])
            except OSError as error:
                print(f"{name}: {error}", file=sys.stderr, flush=True)
        time.sleep(max(0.0, begun + every - time.time()))


if __name__ == "__main__":
    main(sys.argv[1], float(sys.argv[2]))
