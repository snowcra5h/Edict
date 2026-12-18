# Costs

Everything on this page was measured on a PC in LiteSVM 0.13.1, with
the program built as sBPF v3. Nothing ran on devnet or mainnet.
LiteSVM executes the program with Agave's `solana-program-runtime`
4.0.0 and `solana-sbpf` 0.14.4, so the compute units should match a
validator of that version. That is not verified on a network. Priority
fees and latency are not measured.

## By size, random weights

Random weights give the cost of a shape, not its output. An answer is
10 prompt tokens and 40 generated tokens, sent the way the client
sends it, including `OPEN` and `CLOSE`.

| Parameters | Width | Layers | Vocabulary | Compute units per token | Per parameter | Transactions per answer | Base fee per answer |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 237,568 | 64 | 4 | 512 | 0.466 million | 1.96 | 17 | 0.000085 SOL |
| 1,130,496 | 128 | 5 | 1,024 | 1.925 million | 1.70 | 66 | 0.000330 SOL |
| 3,072,000 | 192 | 6 | 2,048 | 4.930 million | 1.60 | 171 | 0.000855 SOL |
| 9,994,240 | 256 | 12 | 2,048 | 15.689 million | 1.57 | 617 | 0.003085 SOL |

"Per token" is the mean over positions 10 to 127. Cost grows with the
position, because attention reads every earlier token:

| Parameters | Position 11 | Position 64 | Position 127 |
| ---: | ---: | ---: | ---: |
| 237,568 | 0.394 million | 0.458 million | 0.536 million |
| 1,130,496 | 1.745 million | 1.904 million | 2.101 million |
| 3,072,000 | 4.605 million | 4.892 million | 5.246 million |
| 9,994,240 | 14.822 million | 15.589 million | 16.531 million |

The most expensive single step uses 68,484, 183,908, 345,197 and
553,015 compute units for the four sizes. A transaction is limited to
1.4 million compute units and costs 5,000 lamports (0.000005 SOL) in
base fee. Priority fees come on top.

## The two trained models

Seven prompts of 5 to 13 tokens, 60 tokens generated each, including
`OPEN` and `CLOSE`:

| | Transactions | Compute units | Base fees |
| --- | ---: | ---: | ---: |
| srok-1m | 87 to 97 | 114.9 to 128.7 million | 0.000435 to 0.000485 SOL |
| srok-3m | 233 to 258 | 300.0 to 330.4 million | 0.001165 to 0.001290 SOL |

## Rent

Rent-exempt deposits, refunded when the account is closed. Computed
with the rate read from mainnet on 17 Dec 2026: 2,575 lamports per
byte, with 128 bytes of overhead per account.

| Parameters | Model account | One conversation | Program |
| ---: | ---: | ---: | ---: |
| 237,568 | 0.312 SOL | 0.094 SOL | about 0.29 SOL |
| 1,130,496 | 1.462 SOL | 0.228 SOL | about 0.30 SOL |
| 3,072,000 | 3.962 SOL | 0.405 SOL | about 0.30 SOL |
| 9,994,240 | 12.875 SOL | 1.045 SOL | about 0.30 SOL |

The program is 112,832 to 115,832 bytes. Uploading the weights takes
one transaction per 960 bytes plus one `SEAL`: 593 for `srok-1m`,
1,604 for `srok-3m`.

## Measure it again

```sh
sh tests/run.sh
```

prints these numbers after the checks. It needs `clang`, `cc`,
`python3` and `cargo`, on Linux or in WSL.
