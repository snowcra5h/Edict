"""Train one model on the prepared stories. usage: train.py name width layers vocabulary steps batch"""
import json
import math
import sys
import time

import numpy as np
import torch
import torch.nn.functional as F
from tokenizers import Tokenizer

from model import SROK, T

name = sys.argv[1]
D, L, V, STEPS, BATCH = map(int, sys.argv[2:7])
LR = 4e-3 * math.sqrt(128 / D)
torch.manual_seed(1)
torch.set_float32_matmul_precision("high")
dev = "cuda"


def load(part):
    x = torch.from_numpy(np.load(f"data/{part}{V}.npy").astype(np.int16)).to(dev)
    n = torch.from_numpy(np.load(f"data/{part}{V}-len.npy").astype(np.int16)).to(dev)
    return x, n, (n <= T).nonzero()[:, 0]


def batch(data, idx):
    x, n, _ = data
    x, n = x[idx].long(), n[idx].long()
    y = x[:, 1:].clone()
    y[torch.arange(T, device=dev)[None] >= n[:, None] - 1] = -100
    return x[:, :-1], y


def loss_of(m, data, idx, exact=True):
    x, y = batch(data, idx)
    return F.cross_entropy(m(x, exact).view(-1, V), y.reshape(-1), ignore_index=-100)


@torch.no_grad()
def check(m, data):
    """mean loss on the first 4096 held-out stories"""
    return sum(loss_of(m, data, torch.arange(i, i + 512, device=dev)).item()
               for i in range(0, 4096, 512)) / 8


@torch.no_grad()
def write(m, tok, text, n=60):
    t = [0] + tok.encode(text).ids
    for _ in range(n):
        c = m(torch.tensor([t], device=dev))[0, -1].argmax().item()
        if c == 0 or len(t) >= T:
            break
        t.append(c)
    return "".join(tok.id_to_token(i) for i in t[1:])


if __name__ == "__main__":
    tok = Tokenizer.from_file(f"data/tok{V}.json")
    train, valid = load("train"), load("valid")
    m = SROK(D, L, V).to(dev)
    print(name, sum(p.numel() for p in m.parameters()), "parameters", len(train[0]), "stories",
          len(train[2]), "short ones", flush=True)
    big = [p for p in m.parameters() if p.dim() > 1 and p.requires_grad]
    small = [p for p in m.parameters() if p.dim() < 2 and p.requires_grad]
    opt = torch.optim.AdamW([{"params": big, "weight_decay": 0.05}, {"params": small, "weight_decay": 0.0}],
                            lr=LR, betas=(0.9, 0.98), fused=True)
    t0 = time.time()
    log = []
    for step in range(STEPS + 1):
        if step % 1000 == 0 or step == STEPS:
            v = check(m, valid)
            log.append([step, v])
            print(f"{name} step {step} held-out loss {v:.4f} {time.time() - t0:.0f}s", flush=True)
            if step % 5000 == 0 or step == STEPS:
                print("   ", repr(write(m, tok, "Once upon a time")), flush=True)
                torch.save({"d": D, "l": L, "v": V, "model": m.state_dict(), "step": step}, f"runs/{name}.pt")
                json.dump(log, open(f"runs/{name}.json", "w"))
        if step == STEPS:
            break
        lr = LR * min(1, (step + 1) / 500) * (0.02 + 0.98 * 0.5 * (1 + math.cos(math.pi * step / STEPS)))
        for g in opt.param_groups:
            g["lr"] = lr
        # a tenth of the batch are stories short enough to be seen to their end
        a = torch.randint(len(train[0]), (BATCH - BATCH // 10,), device=dev)
        b = train[2][torch.randint(len(train[2]), (BATCH // 10,), device=dev)]
        # fast attention first, the program's exact one for the last tenth
        loss = loss_of(m, train, torch.cat([a, b]), step >= STEPS * 0.9)
        opt.zero_grad(set_to_none=True)
        loss.backward()
        torch.nn.utils.clip_grad_norm_(m.parameters(), 1.0)
        opt.step()
