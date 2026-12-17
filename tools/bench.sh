#!/bin/sh
# Builds and measures four sizes. Needs clang, python3 and cargo (Linux or WSL).
set -e
cd "$(dirname "$0")/.."
(cd bench && cargo build --release)
BIN="${CARGO_TARGET_DIR:-bench/target}/release/bench"
run() { sh tools/build.sh "$@" && "$BIN" "build/$1.so" "build/$1-naive.so" "$2" "$3" "$4"; }
run t230k 64 4 512
run t1m 128 5 1024
run t3m 192 6 2048
run t10m 256 12 2048
