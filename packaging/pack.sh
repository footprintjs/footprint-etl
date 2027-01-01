#!/bin/sh
# Puts the built program into one file, with its guide, its example and all licences.
#
#   sh packaging/pack.sh linux-x86_64
set -eu
version=$(sed -n 's/^version = "\(.*\)"$/\1/p' Cargo.toml | head -1)
name="footprint-etl-$version-$1"
# The guide and the notes name the version, too.
for text in WITH-INFLUXDB.md packaging/NOTES.md; do
  if grep -oE 'v[0-9]+\.[0-9]+\.[0-9]+|footprint-etl-[0-9]+\.[0-9]+\.[0-9]+' "$text" | grep -vqE "^(v|footprint-etl-)$version\$"; then
    echo "$text speaks of another version than $version" >&2
    exit 1
  fi
done
rm -rf "target/packages/$name"
mkdir -p "target/packages/$name/app"
cp target/release/footprint-etl LICENSE README.md WITH-INFLUXDB.md "target/packages/$name/"
# The same places as in the repository, so that the guide fits both.
cp -R app/example app/example-door "target/packages/$name/app/"
python3 -IB packaging/licences.py > "target/packages/$name/LICENCES-OF-OTHERS.txt"
# What the standard library of Rust is made of. It comes with the compiler of the Rust Project, but not with every other one.
rust="$(rustc --print sysroot)/share/doc/rust/COPYRIGHT-library.html"
if [ -f "$rust" ]; then
  cp "$rust" "target/packages/$name/LICENCES-OF-RUST.html"
  python3 -IB packaging/rust_library.py "$rust" >> "target/packages/$name/LICENCES-OF-OTHERS.txt"
else
  python3 -IB packaging/rust_library.py >> "target/packages/$name/LICENCES-OF-OTHERS.txt"
  echo 'this compiler came without the licences of its library: do not give this package to anybody' >&2
  test -z "${CI:-}"
fi
python3 -IB packaging/links.py "target/packages/$name" "$version"
# Without the extra files that a Mac would add.
COPYFILE_DISABLE=1 tar czf "target/packages/$name.tar.gz" -C target/packages "$name"
echo "target/packages/$name.tar.gz"
