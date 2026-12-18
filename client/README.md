# client

`ask` sends a prompt to SROK and prints the generated text. `deploy`
seals a model to a coin.

Both run the real program in LiteSVM, an in-process Solana runtime. No
network, no wallet, no SOL. SROK is not deployed to devnet or
mainnet.

```sh
sh program/build.sh model/srok-1m.bin
cargo run --release --bin ask -- "Once upon a time"
```

| Option | Effect |
| --- | --- |
| `--model model/srok-3m` | Selects the model. Its program must be built. Default `model/srok-1m`. |
| `--words N` | Tokens to generate. Default 40. |
| `--tokens` | Reads lines from stdin and prints their token ids. Runs nothing. |

Every run goes through transactions: create the model account,
`WRITE` the weights in 960-byte chunks, `SEAL`, create a conversation
account and `OPEN` it, `RUN` until done, `CLOSE`. `RUN` transactions
carry a compute unit limit of 1.4 million and as many steps as a
simulation shows will fit. The text goes to stdout, the cost to
stderr.

Two things differ from a network: the program is loaded into the
runtime directly, not deployed, and signature verification is off, so
an address stands in for a wallet.

## A model for a coin

```sh
cargo run --release --bin deploy -- --coin MINT --min 1000000000
cargo run --release --bin ask -- --coin MINT --holding 1000000000 \
  "Once upon a time"
```

`deploy` uploads the weights to the address derived from the deployer
and `MINT` and seals them with `MINT` and the minimum. `--min` is in
the token's smallest unit: with 6 decimals, 1000000000 is 1,000
tokens. The local chain ends with the process, so `deploy` saves the
sealed account to `build/coin-MINT.account` and the model path,
program id and deployer to `build/coin-MINT.txt`.

`ask --coin MINT` restores that account, computes its address from
the mint, and opens a conversation with the wallet's token account.
The local chain has no such coin. `ask` creates a Token-2022 mint at
`MINT` and, with `--holding AMOUNT`, a 170-byte token account of the
asking wallet with that balance, both through the Token-2022 program
in the runtime. Without `--holding` the wallet has no token account.
A refusal prints the reason and exits with status 1.

| File | Content |
| --- | --- |
| `Cargo.toml` | The package and its dependencies. |
| `src/main.rs` | `ask`. |
| `src/deploy.rs` | `deploy`. |
| `src/lib.rs` | Constants, account sizes and the conversation header, shared with the tests. |
| `src/pieces.rs` | Tokenizer: text to token ids and back. |
| `src/chain.rs` | The LiteSVM wrapper, the five instructions, a coin's model address, mints and token accounts. |

Needs Rust 1.97 or newer.
