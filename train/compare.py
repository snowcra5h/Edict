"""Let trained models write inside the Solana program, side by side.

usage: compare.py words name [name ...]        (runs/name.pt, prompts in train/prompts.txt)
"""
import os
import subprocess
import sys

import torch
from tokenizers import Tokenizer

from export import export, load

BIN = os.environ.get("SROK_WRITE", "bench/target/release/write")
SH = ["wsl", "-d", "Ubuntu-22.04", "--", "sh", "-c"] if os.name == "nt" else ["sh", "-c"]


def greedy(m, t, n):
    with torch.no_grad():
        out = []
        while len(out) < n and len(t) <= 128:
            c = m(torch.tensor([t]))[0, -1].argmax().item()
            out.append(c)
            t = t + [c]
            if c == 0:
                break
    return out


if __name__ == "__main__":
    n = int(sys.argv[1])
    prompts = [p.rstrip("\n") for p in open("train/prompts.txt", encoding="utf-8") if p.strip()]
    os.makedirs("build", exist_ok=True)
    res = {}
    for name in sys.argv[2:]:
        m = load(f"runs/{name}.pt")
        tok = Tokenizer.from_file(f"data/tok{m.v}.json")
        open(f"build/{name}.bin", "wb").write(export(m))
        m64 = load(f"runs/{name}.pt").double()
        ids = [[0] + tok.encode(p).ids for p in prompts]
        cmd = (f"sh tools/build.sh {name} {m.d} {m.l} {m.v} >&2 && "
               f"{BIN} build/{name}.so build/{name}-naive.so build/{name}.bin {m.l} {n}")
        r = subprocess.run(SH + [cmd], input="\n".join(" ".join(map(str, i)) for i in ids) + "\n",
                           capture_output=True, text=True)
        if r.returncode:
            sys.exit(r.stderr)
        same = 0
        for p, i, line in zip(prompts, ids, r.stdout.strip().split("\n")):
            w, txs, cu = line.split("|")
            w = [int(x) for x in w.split()]
            same += w == greedy(m64, i, n)
            text = "".join(tok.id_to_token(x) for x in w if x)
            res.setdefault(p, []).append((name, text + (" [end]" if w[-1] == 0 else ""), len(w), int(txs), int(cu)))
        print(f"{name}: {same} of {len(prompts)} answers also the same in PyTorch")
    for p, rows in res.items():
        print(f"\n> {p}")
        for name, text, k, txs, cu in rows:
            print(f"  {name} ({k} tokens, {txs} transactions, {cu / 1e6:.0f} M units):\n    {p}{text}".replace("\n\n", "\n"))
