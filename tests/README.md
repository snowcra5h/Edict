# tests

Two commands. Both run the real program on a local copy of Solana.

    sh tests/run.sh

runs everything (a few minutes). It builds first, so it needs what `program/` and `client/` need.

**check** tries to break the program with a trained model:

- weights: only the owner can write them, nothing runs before they are sealed, a sealed model cannot change,
  weights in another program's account are refused
- answers: after every single step, every byte of the conversation equals the plain version of the maths
- the same answers packed into few transactions come out identical
- the answers are word for word what PyTorch wrote with the same weights
- a repeated or skipped step is refused
- a transaction that runs out of compute changes nothing
- two conversations mixed step by step give the same answers, and one user cannot reopen or close the other's
- empty, too long and unknown prompts are refused
- a finished conversation stays finished, and closing gives the whole deposit back

A refusal only counts if the program answers with the expected error number.

**cost** measures what a model of a given size costs, with random weights. Its output is in
[docs/costs.md](../docs/costs.md).

| File | What it is |
| --- | --- |
| `run.sh` | Builds and runs both commands. |
| `Cargo.toml` | The package and what it needs. |
| `src/lib.rs` | Loads the plain version of the maths. |
| `src/bin/check.rs` | The checks above. |
| `src/bin/cost.rs` | The cost measurement. |
| `pieces.txt` | Nine sentences and their token numbers for both piece lists, from the `tokenizers` library. |
| `answers-srok-1m.txt`, `answers-srok-3m.txt` | The tokens PyTorch wrote for those nine sentences, one line each. |

The two kinds of `.txt` files are written by `train/expected.py`. They hold only numbers and our own sentences.
