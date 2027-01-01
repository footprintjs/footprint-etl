"""The licences of everything that is inside the program. When one has no text, this ends with an error, and nothing is packed.

    python3 packaging/licences.py > LICENCES-OF-OTHERS.txt
"""
import json
import subprocess
import sys
from pathlib import Path

SQLITE = "SQLite (sqlite.org) is in the public domain. In the programs for Linux it is inside. On a Mac it is the one of the computer."


def texts(folder):
    """All licence texts of one package."""
    return [path for path in sorted(folder.iterdir()) if path.is_file() and path.name.upper().startswith(("LICENSE", "LICENCE", "COPYING", "NOTICE", "COPYRIGHT"))]


def packages():
    """What the program is made of, without our own packages and what only the checks need."""
    all_ = json.loads(subprocess.run(["cargo", "metadata", "--locked", "--format-version", "1"], check=True, capture_output=True, text=True).stdout)
    known = {package["id"]: package for package in all_["packages"]}
    needs = {node["id"]: [dep["pkg"] for dep in node["deps"] if any(kind["kind"] is None for kind in dep["dep_kinds"])] for node in all_["resolve"]["nodes"]}
    left, seen = [id_ for id_, package in known.items() if package["name"] == "footprint-etl-app"], set()
    while left:
        id_ = left.pop()
        if id_ not in seen:
            seen.add(id_)
            left += needs[id_]
    return sorted((known[id_] for id_ in seen if known[id_]["source"]), key=lambda package: package["name"])


def main():
    ours = Path(__file__).resolve().parent.parent / "LICENSE"
    parts = [(f"{package['name']} {package['version']}", package["license"], texts(Path(package["manifest_path"]).parent), package) for package in packages()]
    print("footprint-etl holds parts that others wrote. These are their licences.\n")
    print(SQLITE)
    for name, licence, files, package in parts:
        if not files and "github.com/footprintjs/" in (package["source"] or ""):
            # Our own engine. It has the same owner and the same licence as this program.
            files = [ours]
        if not files:
            sys.exit(f"{name} has no licence text")
        print(f"\n{'=' * 100}\n{name}: {licence or 'MIT'}")
        for path in files:
            print(f"\n{path.read_text()}")
    mit = ours.read_text()
    print(f"\n{'=' * 100}\nThe standard library of Rust (rust-lang.org): MIT OR Apache-2.0\n\nCopyright (c) The Rust Project Contributors\n")
    print(mit[mit.index("Permission is hereby granted"):])
    print("It holds parts of others, too. They stand in LICENCES-OF-RUST.html, as the Rust Project wrote them down, and below.")


main()
