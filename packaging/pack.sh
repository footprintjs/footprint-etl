#!/bin/sh
# Puts the built program into one file, with its guide, its example and all licences.
#
#   sh packaging/pack.sh linux-x86_64
set -eu
version=$(sed -n 's/^version = "\(.*\)"$/\1/p' Cargo.toml | head -1)
name="footprint-etl-$version-$1"
rm -rf "target/packages/$name"
mkdir -p "target/packages/$name/app"
cp target/release/footprint-etl LICENSE README.md WITH-INFLUXDB.md "target/packages/$name/"
# The same places as in the repository, so that the guide fits both.
cp -R app/example app/example-door "target/packages/$name/app/"
python3 -IB packaging/licences.py > "target/packages/$name/LICENCES-OF-OTHERS.txt"
# Without the extra files that a Mac would add.
COPYFILE_DISABLE=1 tar czf "target/packages/$name.tar.gz" -C target/packages "$name"
echo "target/packages/$name.tar.gz"
