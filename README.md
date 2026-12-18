# SROK

A language model that lives on Solana.

## In plain words

Most AI models run on a company's servers. SROK is made to run on
Solana. Its weights are stored in a Solana account, and every word it
writes is computed by a Solana program in ordinary transactions that
anyone can inspect.

It is tiny on purpose, because computing on Solana costs fees. It
writes short children's stories, and one story costs about 0.0005 SOL.

A model can belong to a coin. Then only wallets that hold that coin
can talk to it.

**Status.** Tested in LiteSVM 0.13.1, an in-process Solana runtime, as
sBPF v3. Not deployed to devnet or mainnet. The network run will be
signed by `6G15Nh66omvN3adWJFBd2DyC8Jbqt1nfiWdSg4hw6SZu`.

## In technical terms

A decoder-only transformer that runs inside a Solana program. The
weights sit in one account, a conversation in another, and the program
computes every token in integer arithmetic: 4-bit weights, 64-bit
state, no floating point, no syscalls, no library. A `RUN` instruction
executes the number of steps it is given and the conversation account
keeps the position, so a token can span several transactions.

The program is one freestanding C file of about 500 lines. Two models
ship with it, `srok-1m` (1,130,496 parameters) and `srok-3m`
(3,072,000 parameters). Both were trained from scratch on the same
integer grid the program computes on, so `model/*.bin` holds exactly
the weights that were scored.

SROK is small because every compute unit on Solana is metered.

Built for [AgenC](https://agenc.ag).

## What it writes

Prompt `One day, a little robot`, 60 tokens, greedy decoding. The
output is wrapped at 72 columns here.

`srok-1m`: 9 tokens in, 60 out, 92 transactions, 121.8 million compute
units, 0.00046 SOL in base fees.

```text
One day, a little robot was very hungry. He wanted to eat some food. He
saw a big tree and thought, "I will eat this tree."
The robot tried to climb the tree. He tried and tried, but he could not
reach it. He felt sad. He wanted to
```

`srok-3m`: 7 tokens in, 60 out, 240 transactions, 308.7 million
compute units, 0.0012 SOL in base fees.

```text
One day, a little robot was walking in the park. The robot was very
happy. It saw a big tree and wanted to climb it. The robot was a bit
fearful, but it was also very brave.
As the robot climbed the tree, it saw a little bird. The bird was also
fearful
```

Both stop because 60 tokens were requested, not at an end-of-text
token. The training set is TinyStories, so that is the only register
either model has.

## Quick start

Linux or WSL, `clang` with the BPF target, `cc`, `python3` and Rust
1.97 or newer. No Solana toolchain, no wallet, no SOL.

```sh
git clone https://github.com/snowcra5h/SROK
cd SROK
# the sBPF program, plus a host build for the tests
sh program/build.sh model/srok-1m.bin
cargo run --release --bin ask -- "Once upon a time"
```

`ask` boots LiteSVM in-process and loads the program into it. It then
creates the model account, uploads the weights in 960-byte chunks,
seals them, opens a conversation, runs it and closes it. Each of those
is a transaction. Signature verification is off. The text goes to
stdout and the cost to stderr. `--words N` sets how many tokens are
written, 40 by default. A cold build takes a few minutes. After that a
40-token answer takes 0.3 s with `srok-1m` and 1.0 s with `srok-3m`
on a desktop PC.

```sh
# the larger model
sh program/build.sh model/srok-3m.bin
cargo run --release --bin ask -- --model model/srok-3m --words 60 \
  "Once upon a time"
# every check on both models, then the cost measurement
sh tests/run.sh
```

## The model

| | srok-1m | srok-3m |
| --- | ---: | ---: |
| Parameters | 1,130,496 | 3,072,000 |
| Width | 128 | 192 |
| Layers | 5 | 6 |
| Heads, 32 wide each | 4 | 6 |
| Vocabulary, byte-level BPE | 1,024 | 2,048 |
| Context, tokens | 128 | 128 |
| Weight file, bytes | 567,688 | 1,538,504 |
| Held-out loss per token, nats | 1.390 | 1.265 |
| Held-out loss per word, nats | 2.14 | 1.73 |

Pre-norm blocks with an integer RMS norm, attention, and a
feed-forward of four times the width behind a clipped ReLU. Learned
position embeddings, one embedding table for input and output, no
biases. The loss is measured on 2,048 held-out stories with the
program's exact arithmetic. The two models tokenize differently, so
only the per-word row compares them.

## How it works

1. **Trained on the grid.** [`train/model.py`](train/model.py) runs the
   forward pass with the program's own rounding: weights from -8 to 7,
   one fixed-point scale per matrix with 16 fractional bits, the same
   clamps. Gradients pass through each rounding with a straight-through
   estimator. Nothing is quantized after training.
2. **Four products per multiplication.**
   [`program/srok.c`](program/srok.c) packs 16 weights into one
   64-bit word. Masking leaves four weights in four 16-bit lanes, and
   one multiplication by the input adds four products to four running
   sums. One input against 16 weights costs 20 compute units. A lane
   holds at most 63 * 8 * 64 = 32,256, below 32,768, so it cannot carry
   into its neighbour.
3. **Softmax from a table.** Scores go through 256 entries of
   `floor(4095 * exp(-i / 32))`, then one division per head. No `exp`
   at run time.
4. **Keys and values are cached on chain.** The conversation account
   keeps them for every token so far. Nothing is recomputed.
5. **Work is cut into steps.** A token is `1 + 3 * layers` steps, plus
   8 to score the vocabulary. A `RUN` names the step it expects to be
   next, so a replayed or reordered transaction fails with error 4
   and changes nothing.
6. **Weights can be sealed.** After `SEAL` every `WRITE` fails with
   error 21. `OPEN` refuses a model that is not sealed and binds the
   conversation to the model, so `RUN` with any other model fails
   with error 6.
7. **Deterministic.** Greedy decoding, ties to the lower token id. The
   same weights and prompt give the same tokens on any machine.

Five instructions, selected by a leading u64:

| | Accounts | Effect |
| --- | --- | --- |
| 0 `RUN` | model, conversation (writable) | Runs the given number of steps. Anyone may send it. |
| 1 `WRITE` | model (writable), owner (signer) | Writes weights at an offset. The signer of the initial write becomes the owner. |
| 2 `SEAL` | model (writable), owner (signer) | Freezes the weights. Optionally stores a token mint and a minimum balance. |
| 3 `OPEN` | conversation (writable), user (signer), model, token account if the model has a mint | Starts a conversation from 1 to 127 prompt tokens. |
| 4 `CLOSE` | conversation (writable), user (signer, writable) | Closes the account and returns the deposit. |

Account layouts, the fixed-point formulas and the error codes are in
[docs/how-it-works.md](docs/how-it-works.md).

## Coins

A coin can have a model of its own. A wallet that holds enough of the
coin can open a conversation with that model and get an answer; any
other wallet is refused.

A model can be sealed to one token mint, such as a pump.fun coin.
`SEAL` then stores the mint and a minimum balance in the model
account, and only holders can open a conversation: `OPEN` takes the
signer's token account as a fourth account. The program reads that
account and makes no call into the token program. It refuses unless
the account

- is owned by SPL Token or Token-2022 and is an initialized token
  account (error 41),
- holds the model's mint (42),
- belongs to the signer (43),
- has at least the minimum, in the token's smallest unit (44).

A coin's model sits at the system program's address with seed, made
from the deployer, the leading 32 characters of the mint address and
the program id. Whoever knows those three computes the address and
reads mint and minimum from the account. One deployer has one model
per coin.

```sh
cargo run --release --bin deploy -- --coin MINT --min 1000000000
cargo run --release --bin ask -- --coin MINT --holding 1000000000 \
  "Once upon a time"
```

Both commands run on the local runtime. `ask` creates the mint and
the wallet's token account there through the runtime's Token-2022
program. Without `--holding` the wallet has no token account and is
refused.

Tested in LiteSVM only, with mints and token accounts created by the
SPL Token and Token-2022 programs that LiteSVM ships. The layout
follows mainnet as read on 18 Dec 2026: the newest transactions of the
pump.fun program touched 10 mints, all owned by Token-2022, and the
six token accounts read were 170 bytes, which is the 165-byte account,
a type byte and the immutable owner extension. No account from mainnet
was run through the program.

- The balance is read once, at `OPEN`. An open conversation runs to
  its end after the balance drops, and a wallet can buy, open and
  sell.
- Only the token account passed in counts.
- Reading is not gated. Anyone can read a conversation account, and
  anyone can send `RUN` for it.
- The program does not derive addresses. Another deployer can seal
  another model to the same mint at another address, so a coin's model
  is identified by mint and deployer together.

## Evidence

`sh tests/run.sh` runs the real program in LiteSVM against both trained
models. A refusal only counts if the program returns the expected
error code.

- **Differential.** A second build of the same file computes every sum
  as a plain loop. After every single step, every byte of the
  conversation account must match it.
- **Against PyTorch.** The tokens for nine prompts must equal what
  PyTorch wrote with the same weights.
- **Packing.** The same answer sent one step per transaction and
  packed into as few transactions as fit comes out identical.
- **Ordering.** A repeated or skipped step is refused. A transaction
  that runs out of compute changes nothing.
- **Isolation.** Two conversations interleaved step by step give the
  same answers, and one user cannot reopen or close the other's.
- **Ownership.** Only the owner writes weights, nothing runs before
  the seal, a sealed model cannot change, and weights in another
  program's account are refused.
- **Input.** Empty, oversized and out-of-vocabulary prompts are
  refused. `RUN` on a finished conversation fails with error 5, and
  `CLOSE` returns the whole deposit.
- **Coins.** A holder with exactly the minimum opens a conversation
  and gets the same answer. Refused are a wallet with no token account
  or an empty one, a balance one unit below the minimum, a token
  account of another coin, another wallet's token account, and an
  account that no token program owns. SPL Token and Token-2022
  accounts both pass, each only for its own coin's model.

## Cost

Measured in LiteSVM 0.13.1 on a PC. LiteSVM executes the program with
Agave's `solana-program-runtime` 4.0.0 and `solana-sbpf` 0.14.4, so the
compute units should match a validator of that version. That is not
verified on a network. Priority fees and latency are not measured.

| | srok-1m | srok-3m |
| --- | ---: | ---: |
| Compute units per token | 1.925 million | 4.930 million |
| Compute units per parameter and token | 1.70 | 1.60 |
| Transactions to upload the weights, once | 593 | 1,604 |
| Transactions for 60 tokens | 87 to 97 | 233 to 258 |
| Base fees for 60 tokens | 0.00044 to 0.00049 SOL | 0.0012 to 0.0013 SOL |
| Rent deposit, model account | 1.462 SOL | 3.962 SOL |
| Rent deposit, one conversation | 0.228 SOL | 0.405 SOL |

Compute units per token are the mean over positions 10 to 127,
measured with random weights of the same shape. The 60-token rows are
the trained models on seven prompts. Deposits are refunded when an
account is closed and use the rate read from mainnet on 17 Dec 2026. A
later token costs more than an early one, because attention reads
every token before it. Four model sizes are in
[docs/costs.md](docs/costs.md).

## Limits

- Never deployed. The client drives a local runtime and has no network
  code.
- Context is 128 tokens, prompt included. Most stories do not fit.
- Greedy decoding only, so it repeats itself.
- Printable ASCII and newline. Curly quotes, dashes and the ellipsis
  are mapped to ASCII, anything else is dropped.
- It writes TinyStories English. It does not answer questions and it
  knows no facts.
- A sealed model account is final. The program is not: whoever holds
  the upgrade authority can replace it.
- The shape is fixed at build time, so each model has its own program.

## Prior work

Solana programs computed language models before SROK.

- **solana-llm** (npm, February 2026). GPT-2 style, TinyStories-1M,
  50,257 tokens, 32-bit weights. It ran on mainnet: 191 transactions
  and about 165 million compute units per token, read from the chain
  on 17 Dec 2026.
- **SOLAMA CORE.** A 1.5B-parameter transformer computed by a Solana
  program on a private validator. Its README states that all
  inference ran locally.

SROK needs about 1.9 million compute units per token, measured
locally. The comparison is not like for like. Details and sources:
[docs/others.md](docs/others.md).

## Next

Not done:

- Devnet, then mainnet, with fees and latency measured there.
- A listing on the [AgenC](https://agenc.ag) marketplace. Whether a
  Solana program can be listed there as an agent is untested.

## Background

SROK follows [Brok](https://brok.agenc.ag), the language model Tetsuo
put on Bitcoin. Brok is stored on Bitcoin and runs in the browser.
SROK runs inside a Solana program.

- [The announcement](https://x.com/tetsuoai/status/2131659108952703337)
- [The details](https://x.com/tetsuoai/status/2131659566530392449)

## Training

[TinyStories](https://huggingface.co/datasets/roneneldan/TinyStories)
by Ronen Eldan and Yuanzhi Li, the GPT-4 version, CDLA-Sharing-1.0. The
data is not in this repo. 2,717,248 stories, each truncated to 128
tokens. 25,000 steps of 512 stories with AdamW, 500 steps of warm-up
and a cosine schedule. 33 minutes for `srok-1m` and 106 minutes for
`srok-3m` on one RTX 5080. To repeat it:
[train/README.md](train/README.md).

## The map

| Folder | What is in it |
| --- | --- |
| [`program/`](program) | `srok.c`, the build script, and the sBPF v3 wrapper. No Solana toolchain. |
| [`model/`](model) | The weight files and their vocabularies, with SHA-256 sums. |
| [`client/`](client) | `ask` and `deploy`: tokenizer, the five instructions, the local runtime. |
| [`train/`](train) | PyTorch with the program's arithmetic: prepare, train, export, score. |
| [`tests/`](tests) | The checks above and the cost measurement. |
| [`docs/`](docs) | Arithmetic and layouts, costs by size, prior work, pinned packages. |

## License

Code and weights are under the [MIT License](LICENSE).
