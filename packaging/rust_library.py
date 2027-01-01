"""The Rust Project writes down whose work is in its library, but leaves some parts out. Their licences stand in `rust-library/`.

    python3 packaging/rust_library.py [COPYRIGHT-library.html] >> LICENCES-OF-OTHERS.txt

Every part must be in one of the two. Otherwise this ends with an error, and nothing is packed.
`PARTS-<version>` is what `library/Cargo.lock` names in the source of that Rust. A new Rust needs a new one.
"""
import re
import subprocess
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent / "rust-library"


def main():
    version = subprocess.run(["rustc", "--version"], check=True, capture_output=True, text=True).stdout.split()[1]
    parts = HERE / f"PARTS-{version}"
    if not parts.exists():
        sys.exit(f"nobody has written down yet what the library of Rust {version} is made of")
    parts = parts.read_text().split()
    texts = {path.stem: path for path in sorted(HERE.glob("*.txt"))}
    empty = [name for name, path in texts.items() if "Permission is hereby granted" not in path.read_text()]
    if empty or not parts:
        sys.exit(f"empty, or no licence: {', '.join(empty) or 'the list of the parts'}")
    if len(sys.argv) > 1:
        named = set(re.findall(r"📦 ([^<\s]+)", Path(sys.argv[1]).read_text()))
        missing = [part for part in parts if part not in named and part not in texts]
        if missing:
            sys.exit(f"no licence for these parts of Rust's library: {', '.join(missing)}")
    print("\nThe Rust Project's own list leaves these parts out. Each may be used under the MIT licence.")
    for name, path in texts.items():
        if name in parts:
            print(f"\n{'=' * 100}\n{name}: MIT\n\n{path.read_text().strip()}")


main()
