#!/bin/sh
# Builds the program for one model shape: build/NAME.so for Solana, build/NAME-plain.so for the PC.
# usage: build.sh model/NAME.bin        or        build.sh NAME width layers vocabulary
set -e
cd "$(dirname "$0")/.."
if [ $# -eq 1 ]; then
  name=$(basename "$1" .bin)
  set -- "$name" $(od -A n -t u4 -j 4 -N 12 "$1")
fi
mkdir -p build
DEF="-DD=$2 -DL=$3 -DV=$4"
clang -O2 -target bpfel -mcpu=v2 -ffreestanding -fno-builtin -fno-jump-tables \
  -mllvm -disable-loop-idiom-all -Wall -Wno-unused-function $DEF -c program/srok.c -o "build/$1.o"
python3 program/mkso.py "build/$1.o" "build/$1.so"
cc -O2 -shared -fPIC $DEF -DNAIVE program/srok.c -o "build/$1-plain.so"
