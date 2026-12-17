# What it costs to run

Measured 17 Dec 2026 on a PC, inside a local Solana runtime (LiteSVM 0.13.1),
with the program in sBPF v3. Nothing here ran on devnet or mainnet.
The weights are random: this says what a model costs, not what it writes.

An answer is 10 tokens in and 40 tokens out.

| Parameters | Units per token | Units per parameter | Transactions per answer | Base fee per answer |
| ---: | ---: | ---: | ---: | ---: |
| 237,568 | 0.47 M | 1.96 | 15 | 0.000075 SOL |
| 1,130,496 | 1.93 M | 1.71 | 65 | 0.000325 SOL |
| 3,072,000 | 4.93 M | 1.61 | 175 | 0.000875 SOL |
| 9,994,240 | 15.69 M | 1.57 | 613 | 0.003065 SOL |

Units per token is the mean over positions 10 to 128. Priority fees come on top.

Deposits, read from mainnet the same day. They come back when an account is closed.

| Parameters | Model | Program | One conversation |
| ---: | ---: | ---: | ---: |
| 237,568 | 0.312 SOL | 0.29 SOL | 0.093 SOL |
| 1,130,496 | 1.462 SOL | 0.29 SOL | 0.228 SOL |
| 3,072,000 | 3.962 SOL | 0.29 SOL | 0.405 SOL |
| 9,994,240 | 12.875 SOL | 0.29 SOL | 1.045 SOL |

Checked in every run: the program's memory equals a plain version of the same
maths, bit for bit, after each of 128 positions; a repeated or skipped step is
refused.

Not measured: speed on a real network, trained weights.

Run it: `sh tools/bench.sh` (Linux or WSL; clang, python3, cargo).
