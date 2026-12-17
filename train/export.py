"""Write a trained model as the bytes the Solana program reads (model_t).

usage: export.py runs/name.pt build/name.bin
"""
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


def load(path):
    c = torch.load(path, map_location="cpu")
    m = SROK(c["d"], c["l"], c["v"])
    m.load_state_dict(c["model"])
    return m


if __name__ == "__main__":
    m = load(sys.argv[1])
    data = export(m)
    open(sys.argv[2], "wb").write(data)
    print(f"{sys.argv[2]}: {len(data)} bytes; build with: {m.d} {m.l} {m.v}")
