#!/bin/sh
# Builds the Windows installer (ADR-012) into target/dist/: ais.exe
# cross-built with MinGW, packed by NSIS (mingw32-nsis on Fedora).
set -eu
cd "$(dirname "$0")/../.."
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
cargo build --release --locked --target x86_64-pc-windows-gnu
mkdir -p target/dist
out="$PWD/target/dist/ais-$version-x86_64-setup.exe"
makensis -V2 -DVERSION="$version" -DEXE="$PWD/target/x86_64-pc-windows-gnu/release/ais.exe" \
    -DOUT="$out" packaging/windows/ais.nsi
ls "$out"
