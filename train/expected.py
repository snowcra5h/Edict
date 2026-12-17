"""Write what the tests expect, from the tools used in training.

usage: expected.py pieces           tests/pieces.txt: sentences as token numbers
       expected.py answers NAME     tests/answers-NAME.txt: what runs/NAME.pt writes

The client has its own encoder and the chain its own arithmetic. The tests
compare both with these files, so they need no Python.
"""
import sys

import torch
from tokenizers import Tokenizer

TEXT = [
    "Once upon a time",
    "One day, a little robot",
    "Tom found a shiny coin in the garden. He",
    "The dog was sad because",
    'Lily asked her mom, "Can I have',
    "Sara and Ben went to the beach. They saw",
    "It's 3 o'clock! Why? Because... well, I don't know.",
    "The Zebra's name was Qwerty-Xylophone, and he said: \"hello\"",
    "She ran.\nHe jumped!\n\"Wait for me,\" said Max.",
]
WORDS = 40


def pieces():
    toks = [Tokenizer.from_file(f"data/tok{v}.json") for v in (1024, 2048)]
    with open("tests/pieces.txt", "w", encoding="ascii", newline="\n") as f:
        for t in TEXT:
            ids = [" ".join(map(str, k.encode(t).ids)) for k in toks]
            f.write(" | ".join([t.replace("\n", "\\n")] + ids) + "\n")


def answers(name):
    from export import load
    m = load(f"runs/{name}.pt").freeze()
    tok = Tokenizer.from_file(f"data/tok{m.v}.json")
    with open(f"tests/answers-{name}.txt", "w", encoding="ascii", newline="\n") as f, torch.no_grad():
        for t in TEXT:
            ids, new = [0] + tok.encode(t).ids, []
            while len(new) < WORDS and len(ids) < 128:
                new.append(m(torch.tensor([ids]))[0, -1].argmax().item())
                ids.append(new[-1])
                if new[-1] == 0:
                    break
            f.write(" ".join(map(str, new)) + "\n")


if __name__ == "__main__":
    pieces() if sys.argv[1] == "pieces" else answers(sys.argv[2])
