# tests

Two binaries. Both run the real program in LiteSVM.

```sh
sh tests/run.sh
```

builds everything, runs `check` on both trained models and `cost` on
four shapes. It takes a few minutes and needs what `program/` and
`client/` need.

**check** tries to break the program with a trained model. A refusal
only counts if the program returns the expected error code.

- Ownership: a `WRITE` or `SEAL` from another key fails with 20, a
  `WRITE` into the header, past the weights or into the coin with 22,
  `OPEN` before the seal with 3, `SEAL` with a zero mint or a zero
  minimum with 23, `WRITE` after the seal with 21. The account then
  holds the file's weights byte for byte. A model account owned by
  another program fails with 13, and `RUN` with a copy of the model at
  another address with 6.
- Differential: nine prompts, 40 tokens each, one step per
  transaction. After every step, every byte of the conversation
  account equals the `-DNAIVE` reference build.
- Packing: the same answers packed into as few transactions as fit
  leave identical accounts.
- PyTorch: the generated tokens equal what PyTorch wrote with the same
  weights.
- Ordering: a repeated or skipped step fails with 4 and changes
  nothing.
- Compute: a transaction that exceeds the compute limit fails and
  changes nothing, and the answer still comes out the same.
- Isolation: two conversations interleaved step by step, with one
  user paying for the other's steps, give the same answers. `OPEN` or
  `CLOSE` on another user's conversation fails with 30.
- Input: an empty prompt and a 128-token prompt fail with 31, a token
  id outside the vocabulary with 32.
- End: `RUN` on a finished conversation fails with 5. `OPEN` in the
  same account restarts it and gives the same answer. `CLOSE` empties
  the account and returns the whole deposit.
- Coins: three mints and their token accounts are created by the
  Token-2022 and SPL Token programs in LiteSVM. A model sealed to a
  mint sits at the address derived from deployer and mint, and a
  second one for the same pair fails in the system program. A holder
  with exactly the minimum opens and gets the same answer. `OPEN`
  fails with 40 without a token account, 44 with an empty one or one
  unit below the minimum, 42 with another coin's account, 43 with
  another wallet's account, and 41 with the mint, a wallet, or a
  copied token account that no token program owns. After a burn below
  the minimum, `OPEN` fails with 44 and the open conversation still
  runs. A second coin on SPL Token gets its own model, a 165-byte
  account passes there, and neither coin opens the other's model.

**cost** measures compute units, transactions and fees for a shape
with random weights, and compares every byte with the reference build
after every position. Its output is in
[docs/costs.md](../docs/costs.md).

| File | Content |
| --- | --- |
| `run.sh` | Builds and runs both binaries. |
| `Cargo.toml` | The package and its dependencies. |
| `src/lib.rs` | Loads the reference build with `libloading`. |
| `src/bin/check.rs` | The checks above. |
| `src/bin/cost.rs` | The cost measurement. |
| `pieces.txt` | Nine prompts and their token ids for both vocabularies, from the `tokenizers` library. |
| `answers-srok-1m.txt`, `answers-srok-3m.txt` | The tokens PyTorch generated for those nine prompts, one line each. |

The `.txt` files are written by `train/expected.py`. They hold token
ids and nine prompts written for this repo, no training data.
