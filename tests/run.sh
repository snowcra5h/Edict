#!/bin/sh
# Runs everything: the checks on both trained models, then the cost of four sizes.
# Needs clang, python3 and cargo (Linux, or WSL on Windows).
set -e
cd "$(dirname "$0")/.."
cargo build --release --locked
BIN="${CARGO_TARGET_DIR:-target}/release"
for m in model/*.bin; do
  sh program/build.sh "$m"
  "$BIN/check" "${m%.bin}"
done
cost() { sh program/build.sh "$@" && "$BIN/cost" "$@"; }
cost size-240k 64 4 512
cost size-1m 128 5 1024
cost size-3m 192 6 2048
cost size-10m 256 12 2048
