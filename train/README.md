# train

How the two models were trained. Not needed to run them: the weights
are in `model/`.

| File | Content |
| --- | --- |
| `requirements.txt` | The Python packages, pinned. |
| `prepare.py` | Trains the BPE vocabulary and tokenizes the stories. |
| `model.py` | The model in PyTorch, with the integer arithmetic of `program/srok.c`. |
| `train.py` | Trains one model. |
| `export.py` | Writes a checkpoint as `model/NAME.bin` and `model/NAME.pieces`. |
| `expected.py` | Writes the reference files the tests compare against. |
| `score.py` | Held-out loss with the program's exact arithmetic. |

## Data

[TinyStories](https://huggingface.co/datasets/roneneldan/TinyStories)
by Ronen Eldan and Yuanzhi Li
([paper](https://arxiv.org/abs/2305.07759)), license
CDLA-Sharing-1.0. The GPT-4 version, revision
`f54c09fd23315a6f9c86f9dc80f725de7d8f9c64`:

| File | Bytes | SHA-256 |
| --- | ---: | --- |
| `TinyStoriesV2-GPT4-train.txt` | 2,227,753,162 | `6418d412de72888f52b5142c761ac21a582f7d1166f0bfbdb5f03ccfdec90443` |
| `TinyStoriesV2-GPT4-valid.txt` | 22,502,601 | `6874bae9a4c1a4e7edcf0e53b86c17817e9cf881fc75ff2368da457b80c0585d` |

The data is not in this repo. Save the two files as `data/train.txt`
and `data/valid.txt`.

Curly quotes, dashes and the ellipsis are replaced by ASCII. Stories
that still contain a non-ASCII character, or have 40 characters or
fewer, are dropped. That leaves 2,717,248 stories for training and
27,626 held out. Each story is truncated to 128 tokens.

## Steps

```sh
python train/prepare.py 1024
python train/train.py srok-1m 128 5 1024 25000 512
python train/export.py runs/srok-1m.pt model/srok-1m
python train/expected.py answers srok-1m
python train/score.py srok-1m
```

and the same with `2048` and `srok-3m 192 6 2048` for the larger
model. `python train/expected.py pieces` writes `tests/pieces.txt`.

## Method

Quantization-aware training. The forward pass rounds where the program
rounds: 4-bit weights, integer sums, the same clamps. Gradients pass
through each rounding with a straight-through estimator. For the
initial 90 percent of the steps, attention uses PyTorch's
`scaled_dot_product_attention` under bfloat16 autocast. For the final
10 percent it uses the program's softmax table and rounding. Held-out
loss is always computed with the exact path.

25,000 steps, batch size 512, AdamW with betas 0.9 and 0.98 and weight
decay 0.05 on the matrices, gradient clipping at 1.0. Learning rate
0.004 for width 128 and 0.0033 for width 192, linear warm-up over 500
steps, then a cosine decay to 2 percent. A tenth of each batch is
drawn from stories short enough to fit the context whole.

On one RTX 5080: 33 minutes for `srok-1m`, 106 minutes for
`srok-3m`.

A second run will not reproduce the weights bit for bit, because
floating-point sums on the GPU are not ordered deterministically. The
weights in `model/` are the ones the tests check.
