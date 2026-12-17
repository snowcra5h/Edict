# client

`ask` puts a prompt to SROK and prints what it writes.

It runs the real program on a copy of Solana inside your PC (LiteSVM). No network, no wallet, no SOL.
SROK is not on devnet or mainnet yet.

    sh program/build.sh model/srok-1m.bin
    cargo run --release --bin ask -- "Once upon a time"

Options: `--model model/srok-3m` picks the other model (build it first), `--words 60` sets how many tokens it may write.

Every run does the whole thing with transactions, as it would on a network: create the model account, upload the
weights, seal them, open a conversation, run it, close it. The text goes to standard output, the cost to standard error.

| File | What it is |
| --- | --- |
| `Cargo.toml` | The package and what it needs. |
| `src/main.rs` | `ask`, the command. |
| `src/lib.rs` | Sizes and layouts shared with the tests. |
| `src/pieces.rs` | Text to tokens and back. |
| `src/chain.rs` | The local chain and the five instructions. |

Needs Rust 1.97 or newer.
