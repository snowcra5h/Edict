# client

`ask` sends a prompt to SROK and prints the generated text.

It runs the real program in LiteSVM, an in-process Solana runtime. No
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

| File | Content |
| --- | --- |
| `Cargo.toml` | The package and its dependencies. |
| `src/main.rs` | `ask`. |
| `src/lib.rs` | Constants, account sizes and the conversation header, shared with the tests. |
| `src/pieces.rs` | Tokenizer: text to token ids and back. |
| `src/chain.rs` | The LiteSVM wrapper and the five instructions. |

Needs Rust 1.97 or newer.
