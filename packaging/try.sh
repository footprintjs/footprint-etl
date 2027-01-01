#!/bin/sh
# Takes a packed program, as somebody gets it, onto a fresh Linux, and compares what two databases get, with and without it in between.
#
#   sh packaging/try.sh PACKAGE.tar.gz
set -eu
if command -v dnf >/dev/null; then
  dnf -q -y install python3.12 curl tar gzip >/dev/null 2>&1 || dnf -q -y install python3 tar gzip >/dev/null
else
  apt-get -qq update && apt-get -qq -y install python3 curl >/dev/null
fi
python=$(command -v python3.12 || command -v python3)
folder=$(mktemp -d)
tar xzf "$1" -C "$folder"
. /etc/os-release
echo "$PRETTY_NAME, $(uname -m), $(curl --version | head -1 | cut -d' ' -f1-2), $("$python" --version)"
"$python" -IB judge/door.py "$folder"/*/footprint-etl 300
