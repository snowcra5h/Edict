# model

The trained weights and their vocabularies.

| File | Content |
| --- | --- |
| `srok-1m.bin` | 1,130,496 parameters, 567,688 bytes. Width 128, 5 layers, vocabulary 1,024. |
| `srok-1m.pieces` | Its vocabulary, one token per line. |
| `srok-3m.bin` | 3,072,000 parameters, 1,538,504 bytes. Width 192, 6 layers, vocabulary 2,048. |
| `srok-3m.pieces` | Its vocabulary, one token per line. |

A `.bin` file is the model account byte for byte, with seal and owner
zeroed: a 72-byte header, the softmax table, then 4 bits per weight.
The layout and the `.pieces` format are in
[docs/how-it-works.md](../docs/how-it-works.md).

## Held-out loss

2,048 stories outside the training set, scored with the program's
exact arithmetic. Loss in nats.

| | Loss per token | Loss per word | Perplexity per word |
| --- | ---: | ---: | ---: |
| srok-1m | 1.390 | 2.14 | 8.5 |
| srok-3m | 1.265 | 1.73 | 5.7 |

The two models tokenize differently (1.54 and 1.37 tokens per word),
so only the per-word columns compare them.

Both models write TinyStories English. They do not answer questions.

## Provenance

Trained from scratch on TinyStories (CDLA-Sharing-1.0), see
[train/README.md](../train/README.md).

SHA-256:

```text
bcf655c251459b65ae246bf6aaddcc1feaec64b7d82fe0783fd30821f249cfa5  srok-1m.bin
7140b57668cfa30660f82c9c658d0483bf281bf12ff6821918f4a585f880cbbd  srok-1m.pieces
0f79f65c8f0a4db41e12907b20a2798ea985921da71a029e7c8fba82f226a03d  srok-3m.bin
12503263d459727e9b754942fe83700e1bd9f66e4edcf5b85bdb7c30d8c48888  srok-3m.pieces
```
