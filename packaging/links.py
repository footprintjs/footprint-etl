"""The texts in a package point to files that only the repository has. Those links go to its page, in this version.

    python3 packaging/links.py FOLDER VERSION
"""
import re
import sys
from pathlib import Path

folder, version = Path(sys.argv[1]), sys.argv[2]
REPOSITORY = f"https://github.com/footprintjs/footprint-etl/blob/v{version}/"
for text in folder.glob("*.md"):

    def whole(found):
        to = found[1]
        return found[0] if to.startswith(("#", "http")) or (folder / to.split("#")[0]).exists() else f"]({REPOSITORY}{to})"

    text.write_text(re.sub(r"\]\(([^)\s]+)\)", whole, text.read_text()))
