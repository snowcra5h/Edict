"""Learn the word pieces and encode the stories.

usage: prepare.py 1024

Plain byte-pair encoding. The text is first cut into pieces: a run of letters
with the space before it, or one other character with the space before it.
Piece 0 marks the start and the end of a story. Every story is cut to the
first 128 tokens, because that is all the model can remember.
"""
import json
import re
import sys

import numpy as np
from tokenizers import Regex, Tokenizer, models, pre_tokenizers, trainers

T = 128
# curly quotes, long dashes, three dots, hard space, zero-width space
FIX = {"\u201c": '"', "\u201d": '"', "\u2018": "'", "\u2019": "'", "\u2014": " - ",
       "\u2013": "-", "\u2026": "...", "\u00a0": " ", "\u200b": ""}
OK = re.compile(r"[\n -~]*\Z")


def stories(path):
    buf = []
    for line in open(path, encoding="utf-8", errors="replace"):
        if line.startswith("<|endoftext|>"):
            yield "\n".join(buf)
            buf = []
        elif line.strip():
            buf.append(" ".join(line.split()))
    if buf:
        yield "\n".join(buf)


def clean(path):
    for s in stories(path):
        for a, b in FIX.items():
            s = s.replace(a, b)
        s = re.sub(" +", " ", s)
        if len(s) > 40 and OK.match(s):
            yield s


def encode(tok, path):
    rows, lens, text, pieces = [], [], 0, 0
    batch = []

    def flush():
        nonlocal text, pieces
        for s, e in zip(batch, tok.encode_batch(batch)):
            ids = [0] + e.ids + [0]
            text += len(s.split())
            pieces += len(e.ids)
            lens.append(min(len(ids), T + 1))
            row = np.zeros(T + 1, np.uint16)
            row[:lens[-1]] = ids[:T + 1]
            rows.append(row)
        batch.clear()

    for s in clean(path):
        batch.append(s)
        if len(batch) == 20000:
            flush()
    flush()
    print(f"{path}: {len(rows)} stories, {pieces / text:.2f} tokens per word, "
          f"{sum(l <= T for l in lens)} fit whole")
    return np.stack(rows), np.array(lens, np.uint8)


if __name__ == "__main__":
    V = int(sys.argv[1])
    tok = Tokenizer(models.BPE())
    tok.pre_tokenizer = pre_tokenizers.Split(Regex(r" ?[A-Za-z]+| ?[^A-Za-z]"), "isolated")
    sample = []
    for i, s in enumerate(clean("data/train.txt")):
        if i % 10 == 0:
            sample.append(s)
        if len(sample) == 200000:
            break
    tok.train_from_iterator(sample, trainers.BpeTrainer(
        vocab_size=V, special_tokens=["<end>"], show_progress=False,
        initial_alphabet=["\n"] + [chr(c) for c in range(32, 127)], max_token_length=16))
    assert tok.get_vocab_size() == V
    tok.save(f"data/tok{V}.json")
    d = json.load(open(f"data/tok{V}.json", encoding="utf-8"))
    print("merges", len(d["model"]["merges"]), d["model"]["merges"][-8:])
    for name in "valid", "train":
        rows, lens = encode(tok, f"data/{name}.txt")
        np.save(f"data/{name}{V}.npy", rows)
        np.save(f"data/{name}{V}-len.npy", lens)
