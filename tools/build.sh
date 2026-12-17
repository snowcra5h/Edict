#!/bin/sh
# usage: build.sh name width layers vocabulary
set -e
cd "$(dirname "$0")/.."
mkdir -p build
DEF="-DD=$2 -DL=$3 -DV=$4"
clang -O2 -target bpfel -mcpu=v2 -ffreestanding -fno-builtin -fno-jump-tables \
  -mllvm -disable-loop-idiom-all -Wall -Wno-unused-function $DEF -c program/srok.c -o build/$1.o
python3 tools/mkso.py build/$1.o build/$1.so
clang -O2 -shared -fPIC $DEF -DNAIVE program/srok.c -o build/$1-naive.so
