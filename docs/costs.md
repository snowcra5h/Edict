# What it costs

Everything on this page was measured on a PC, with the program running in a local Solana runtime (LiteSVM 0.13.1,
sBPF version 3). Nothing here ran on devnet or mainnet. Compute units are counted the same way everywhere, so they
should carry over. Fees on a busy network, and speed, were not measured.

## By size, with random weights

Random weights say what a model costs, not what it writes. An answer is 10 tokens in and 40 tokens out, sent the way
the client sends it, with opening and closing the conversation included.

| Parameters | Compute units per token | Per parameter | Transactions per answer | Base fee per answer |
| ---: | ---: | ---: | ---: | ---: |
| 237,568 | 0.47 million | 1.96 | 17 | 0.000085 SOL |
| 1,130,496 | 1.92 million | 1.70 | 66 | 0.000330 SOL |
| 3,072,000 | 4.93 million | 1.60 | 171 | 0.000855 SOL |
| 9,994,240 | 15.68 million | 1.57 | 617 | 0.003085 SOL |

"Per token" is the mean over positions 10 to 127. A later token costs more than an early one, because attention
looks at everything before it: the 1.1M model needs 1.74 million units at position 11 and 2.10 million at 127.

A transaction may use 1.4 million compute units and costs 5,000 lamports (0.000005 SOL) as base fee.
Priority fees come on top and depend on how busy the network is.

## The two trained models

Seven story prompts of 5 to 13 tokens, 60 tokens written each, with opening and closing the conversation:

| | Transactions | Compute units | Base fees |
| --- | ---: | ---: | ---: |
| srok-1m | 87 to 97 | 114.9 to 128.7 million | 0.000435 to 0.000485 SOL |
| srok-3m | 233 to 257 | 299.7 to 330.1 million | 0.001165 to 0.001285 SOL |

## Deposits

Solana wants a deposit for every byte stored. It comes back when the account is closed. Worked out with the rate read
from mainnet on 17 Dec 2026: 2,575 lamports per byte, plus 128 bytes per account.

| Parameters | Model account | One conversation | Program |
| ---: | ---: | ---: | ---: |
| 237,568 | 0.312 SOL | 0.094 SOL | about 0.29 SOL |
| 1,130,496 | 1.462 SOL | 0.228 SOL | about 0.29 SOL |
| 3,072,000 | 3.962 SOL | 0.405 SOL | about 0.29 SOL |
| 9,994,240 | 12.875 SOL | 1.045 SOL | about 0.29 SOL |

Uploading the weights is one transaction per 960 bytes: 593 for the 1.1M model, 1,604 for the 3.1M model.

## Measure it again

    sh tests/run.sh

prints these numbers after the checks. It needs clang, python3 and cargo, on Linux or in WSL.
