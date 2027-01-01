#!/bin/sh
# Builds the program for Linux, inside an old one (AlmaLinux 8), so that it also runs on newer ones. It brings its own SQLite: we need
# 3.37 or newer, and the one of many servers is older. Then the own checks run with exactly this SQLite. Only those
# of the page do not: they need `node`, and run in check.yml.
#
#   sh packaging/linux.sh SQLITE.zip USER-NUMBER
#
# /rust holds the compiler, and CARGO_HOME everything that Cargo needs. Nothing is fetched by Cargo here.
set -eu
zip=$1 who=$2
dnf -q -y install gcc unzip python3.12 curl procps-ng >/dev/null
ln -sf /usr/bin/python3.12 /usr/local/bin/python3
mkdir -p /tmp/sqlite /opt/only
unzip -q -j "$zip" -d /tmp/sqlite
gcc -O2 -fPIC -DSQLITE_OMIT_LOAD_EXTENSION -c /tmp/sqlite/sqlite3.c -o /tmp/sqlite/sqlite3.o
# The linker looks here first, and there is nothing else in this folder. So it cannot take the one of the computer.
ar rcs /opt/only/libsqlite3.a /tmp/sqlite/sqlite3.o
# Some checks are about files that may not be read. Nothing is forbidden to root.
useradd -u "$who" builder
cat > /tmp/build.sh <<'BUILD'
set -eu
export PATH=/rust/bin:/usr/local/bin:/usr/bin:/bin RUSTFLAGS='-L native=/opt/only'
cargo build --release --locked --offline -p footprint-etl-app
cargo test --locked --offline --workspace --no-fail-fast
BUILD
runuser -u builder -- env CARGO_HOME="$CARGO_HOME" HOME=/tmp sh /tmp/build.sh
if ldd target/release/footprint-etl | grep -i sqlite; then
  echo 'it would use the SQLite of the computer' >&2
  exit 1
fi
echo "the newest part of glibc that it needs: $(grep -aoE 'GLIBC_[0-9.]+' target/release/footprint-etl | sort -uV | tail -1)"
