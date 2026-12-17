#!/usr/bin/env python3
"""Turn clang's BPF object into a file Solana loads.

The program is one function, with no calls and no data of its own, so all that
is needed is a new ELF header around .text. Anything else is refused.
usage: mkso.py in.o out.so
"""
import struct
import sys

src = open(sys.argv[1], "rb").read()
shoff, = struct.unpack_from("<Q", src, 40)
shentsize, shnum, shstrndx = struct.unpack_from("<HHH", src, 58)
secs = [struct.unpack_from("<IIQQQQIIQQ", src, shoff + i * shentsize) for i in range(shnum)]
stroff = secs[shstrndx][4]


def name(s):
    a = stroff + s[0]
    return src[a:src.index(b"\0", a)].decode()


text = None
for s in secs:
    n = name(s)
    if n == ".text":
        text = src[s[4]:s[4] + s[5]]
    elif s[5] and n.startswith((".rel.text", ".rela.text", ".rodata", ".data", ".bss")):
        sys.exit(f"mkso: the program has a {n} section, it must be plain code")
if not text:
    sys.exit("mkso: no code")
i = 0
while i < len(text):
    op = text[i]
    if op == 0x85 or op == 0x8D:
        sys.exit("mkso: the program calls something")
    i += 16 if op == 0x18 else 8

# sBPF version 3, the only one mainnet still takes: one header, code at 1 << 32
off = 64 + 56
base = 1 << 32
out = b"\x7fELF\x02\x01\x01" + bytes(9)
out += struct.pack("<HHIQQQIHHHHHH", 3, 247, 1, base, 64, 0, 3, 64, 56, 1, 64, 0, 0)
out += struct.pack("<IIQQQQQQ", 1, 1, off, base, base, len(text), len(text), 8)
out += text
open(sys.argv[2], "wb").write(out)
print(f"{sys.argv[2]}: {len(text) // 8} instructions, {len(out)} bytes")
