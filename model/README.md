# model

The finished weights. These are the files a Solana account would hold, and the word pieces that go with them.

| File | What it is |
| --- | --- |
| `srok-1m.bin` | 1,130,496 parameters, 567,688 bytes. Width 128, 5 layers, 1,024 word pieces. |
| `srok-1m.pieces` | Its 1,024 word pieces, one per line. |
| `srok-3m.bin` | 3,072,000 parameters, 1,538,504 bytes. Width 192, 6 layers, 2,048 word pieces. |
| `srok-3m.pieces` | Its 2,048 word pieces, one per line. |

A `.bin` file is the model account byte for byte, with the seal and the owner left empty. The layout is in
[docs/how-it-works.md](../docs/how-it-works.md). Four bits per weight.

## How good they are

Scored on 2,048 stories neither model saw in training, with the program's exact arithmetic:

| | Loss per token | Loss per word | Perplexity per word |
| --- | ---: | ---: | ---: |
| srok-1m | 1.390 | 2.14 | 8.5 |
| srok-3m | 1.265 | 1.73 | 5.7 |

Lower is better. The two models cut text into different pieces, so only the per-word columns can be compared.

Both write short stories in simple English and make things up. They do not answer questions.

## Where they come from

Trained from nothing on TinyStories (CDLA-Sharing-1.0), see [train/README.md](../train/README.md).

SHA-256:

    bcf655c251459b65ae246bf6aaddcc1feaec64b7d82fe0783fd30821f249cfa5  srok-1m.bin
    7140b57668cfa30660f82c9c658d0483bf281bf12ff6821918f4a585f880cbbd  srok-1m.pieces
    0f79f65c8f0a4db41e12907b20a2798ea985921da71a029e7c8fba82f226a03d  srok-3m.bin
    12503263d459727e9b754942fe83700e1bd9f66e4edcf5b85bdb7c30d8c48888  srok-3m.pieces
