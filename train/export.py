"""Write a trained model as the two files the program and the client read.

usage: export.py runs/name.pt model/name      (writes name.bin and name.pieces)

name.bin is model_t from program/srok.c, with the seal and the owner left empty.
name.pieces has one line per token: end, byte N, or join A B.
"""
import json
import struct
import sys

import numpy as np
import torch

from model import SROK, T


def pack(w):
    """[16 * g, n] weights to [g, n] u64, 16 weights in each, stored as w + 8"""
    w = (w + 8).astype(np.uint64)
    assert w.max() < 16
    w = w.reshape(-1, 16, w.shape[1])
    return np.bitwise_or.reduce(w << (4 * np.arange(16, dtype=np.uint64))[None, :, None], axis=1)


def export(m):
    ints = lambda w: w.ints().detach().cpu().numpy().astype(np.int64)
    out = struct.pack("<4I", 0x4B4F5253, m.d, m.l, m.v) + bytes(56)
    out += np.floor(4095 * np.exp(-np.arange(256) / 32)).astype("<u8").tobytes()
    out += pack(ints(m.pos).T).T.astype("<u8").tobytes()      # row by row
    out += pack(ints(m.emb)).astype("<u8").tobytes()
    for x in m.layers:
        mats = [x.q, x.k, x.v, x.o, x.up, x.down]
        out += struct.pack("<8q", *(int(w.scale()) for w in mats), int(torch.floor(x.ms.exp() + 0.5)), 0)
        for w in mats:
            out += pack(ints(w)).astype("<u8").tobytes()
    return out


def pieces(v):
    d = json.load(open(f"data/tok{v}.json", encoding="utf-8"))["model"]
    ids, lines = d["vocab"], [None] * v
    lines[0] = "end"
    for t, i in ids.items():
        if len(t) == 1:
            lines[i] = f"byte {ord(t)}"
    for a, b in d["merges"]:
        lines[ids[a + b]] = f"join {ids[a]} {ids[b]}"
        assert max(ids[a], ids[b]) < ids[a + b]
    assert all(lines)
    return "\n".join(lines) + "\n"


def load(path):
    c = torch.load(path, map_location="cpu")
    m = SROK(c["d"], c["l"], c["v"])
    m.load_state_dict(c["model"])
    return m


if __name__ == "__main__":
    m = load(sys.argv[1])
    data = export(m)
    open(sys.argv[2] + ".bin", "wb").write(data)
    open(sys.argv[2] + ".pieces", "w", encoding="ascii", newline="\n").write(pieces(m.v))
    print(f"{sys.argv[2]}.bin: {len(data)} bytes, width {m.d}, layers {m.l}, vocabulary {m.v}")
