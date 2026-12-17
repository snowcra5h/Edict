"""Score a trained model on stories it has never seen, with the program's exact numbers.

usage: score.py NAME      (runs/NAME.pt; prints the mean loss per token and per word)
"""
import math
import sys

import numpy as np
import torch
import torch.nn.functional as F

from export import load
from model import T

if __name__ == "__main__":
    m = load(f"runs/{sys.argv[1]}.pt").freeze()
    x = torch.from_numpy(np.load(f"data/valid{m.v}.npy").astype(np.int64))[:2048]
    n = torch.from_numpy(np.load(f"data/valid{m.v}-len.npy").astype(np.int64))[:2048]
    y = x[:, 1:].clone()
    y[torch.arange(T)[None] >= n[:, None] - 1] = -100
    total = 0.0
    with torch.no_grad():
        for i in range(0, len(x), 128):
            logits = m(x[i:i + 128, :-1])
            total += F.cross_entropy(logits.view(-1, m.v), y[i:i + 128].reshape(-1), ignore_index=-100, reduction="sum").item()
    tokens = int((y != -100).sum())
    per_word = {1024: 1.54, 2048: 1.37}[m.v]        # tokens per word, printed by prepare.py
    print(f"{sys.argv[1]}: loss {total / tokens:.4f} per token, {total / tokens * per_word:.3f} per word, "
          f"perplexity per word {math.exp(total / tokens * per_word):.1f} ({tokens} tokens of 2048 stories)")
