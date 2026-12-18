# train

How the two models were made. You do not need this to use them: the finished weights are in `model/`.

| File | What it is |
| --- | --- |
| `requirements.txt` | The Python packages, with exact versions. |
| `prepare.py` | Learns the word pieces and turns the stories into tokens. |
| `model.py` | The model in PyTorch, with the same whole-number arithmetic as `program/srok.c`. |
| `train.py` | Trains one model. |
| `export.py` | Writes a trained model as `model/NAME.bin` and `model/NAME.pieces`. |
| `expected.py` | Writes the files the tests compare against. |
| `score.py` | Scores a model on stories it has never seen. |

## The data

[TinyStories](https://huggingface.co/datasets/roneneldan/TinyStories) by Ronen Eldan and Yuanzhi Li
([paper](https://arxiv.org/abs/2305.07759)), license CDLA-Sharing-1.0. We used the GPT-4 version, revision
`f54c09fd23315a6f9c86f9dc80f725de7d8f9c64`:

| File | Bytes | SHA-256 |
| --- | ---: | --- |
| `TinyStoriesV2-GPT4-train.txt` | 2,227,753,162 | `6418d412de72888f52b5142c761ac21a582f7d1166f0bfbdb5f03ccfdec90443` |
| `TinyStoriesV2-GPT4-valid.txt` | 22,502,601 | `6874bae9a4c1a4e7edcf0e53b86c17817e9cf881fc75ff2368da457b80c0585d` |

The data is not in this repo. Save the two files as `data/train.txt` and `data/valid.txt`.

Stories with characters outside plain ASCII are left out (curly quotes and long dashes are replaced first). That
leaves 2,717,248 stories for training and 27,626 held out. Each story is cut to its first 128 tokens.

## The steps

    python train/prepare.py 1024
    python train/train.py srok-1m 128 5 1024 25000 512
    python train/export.py runs/srok-1m.pt model/srok-1m
    python train/expected.py answers srok-1m
    python train/score.py srok-1m

and the same with `2048` and `srok-3m 192 6 2048` for the larger model. `python train/expected.py pieces` writes
`tests/pieces.txt`.

## What training does

The model learns with the rounding the program will use: 4-bit weights, whole-number sums, the same cuts. The
gradient is passed through each rounding as if it were not there. For the first nine tenths of training, attention
uses PyTorch's fast version; for the last tenth it uses the program's table and rounding. Scores are always taken
with the exact version.

25,000 steps of 512 stories, AdamW, learning rate 0.004 for width 128 and 0.0033 for width 192, warm-up 500 steps,
then a cosine down to 2 percent. A tenth of each batch are stories short enough to be seen to their end.

On one RTX 5080: about 33 minutes for srok-1m and 106 minutes for srok-3m.

A second training run will not give the same weights bit for bit: the graphics card adds numbers in a different
order each time. The weights in `model/` are the ones the tests check.
