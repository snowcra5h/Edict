# SROK

A decoder-only transformer that runs inside a Solana program. The
weights sit in one account, a conversation in another, and the program
computes every token in integer arithmetic: 4-bit weights, 64-bit
state, no floating point, no syscalls, no library. A `RUN` instruction
executes the number of steps it is given and the conversation account
keeps the position, so a token can span several transactions.

The program is one freestanding C file of about 450 lines. Two models
ship with it, `srok-1m` (1,130,496 parameters) and `srok-3m`
(3,072,000 parameters). Both were trained from scratch on the same
integer grid the program computes on, so `model/*.bin` holds exactly
the weights that were scored.

SROK is small because every compute unit on Solana is metered.

Built for [AgenC](https://agenc.ag).

**Status.** Tested in LiteSVM 0.13.1, an in-process Solana runtime, as
sBPF v3. Not deployed to devnet or mainnet.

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

`srok-3m`: 7 tokens in, 60 out, 240 transactions, 308.4 million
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

## How it works

- **Trained for the chain.** The model learned with the same arithmetic the program uses: 4-bit weights and
  whole-number sums. Nothing is converted or squeezed afterwards.
- **One file of C.** [`program/srok.c`](program/srok.c) is the whole program. No library, no system calls.
- **Four products per multiplication.** Sixteen weights sit in one 64-bit word. One multiplication adds four
  weight-times-input products at once, and the lanes provably cannot overflow.
- **Spread over transactions.** A word is a list of steps. One transaction does as many as fit, and the conversation
  account remembers where it stopped.
- **Checkable.** The same prompt gives the same answer every time. A second, plain version of the maths must match
  the program in every byte, and the answers must match what PyTorch wrote in training.

More: [docs/how-it-works.md](docs/how-it-works.md).

## Measured costs

Measured on a PC, with the program running in a local Solana runtime (LiteSVM 0.13.1). Not on devnet or mainnet.

| | srok-1m | srok-3m |
| --- | ---: | ---: |
| Parameters | 1,130,496 | 3,072,000 |
| Compute units per token | about 1.9 million | about 4.9 million |
| Transactions to upload the weights, once | 593 | 1,604 |
| Transactions for 60 tokens of story | 87 to 97 | 233 to 257 |
| Base fees for that | 0.00044 to 0.00049 SOL | 0.0012 to 0.0013 SOL |
| Deposit for the weights | 1.46 SOL | 3.96 SOL |
| Deposit for one conversation | 0.23 SOL | 0.40 SOL |

Deposits come back when an account is closed. They are worked out with the rate read from mainnet on 17 Dec 2026.
Priority fees and speed on a real network were not measured. More sizes: [docs/costs.md](docs/costs.md).

## Limits

- It is small. It writes simple stories and loses the thread. It does not answer questions or know facts.
- It holds 128 tokens, about 80 to 90 words, prompt included. Most stories do not fit, so it often stops mid-way.
- It always picks the most likely word. The same prompt always gives the same answer, and it tends to repeat itself.
- English only, plain ASCII only.
- Never deployed. The client talks to a local runtime, not to a network.
- Sealed weights cannot change, but a deployed program can be replaced by whoever holds its upgrade key.
- Others computed a language model in a Solana program before SROK. See [docs/others.md](docs/others.md).

## Next

None of this is done yet.

- Put SROK on devnet, then on mainnet, and measure fees and speed there.
- Offer SROK on the [AgenC](https://agenc.ag) marketplace. SROK is not on it today, and whether a Solana program
  can be listed there as an agent is not tested.

## Background

SROK follows [Brok](https://brok.agenc.ag), the language model Tetsuo put on Bitcoin. Brok is stored on Bitcoin and
runs in the browser. SROK runs inside a Solana program.

- Tetsuo's posts on Brok: [the announcement](https://x.com/tetsuoai/status/2131659108952703337) and
  [the details](https://x.com/tetsuoai/status/2131659566530392449)
- The Brok tracker: [brok.agenc.ag](https://brok.agenc.ag)

## Training data and license

Both models were trained from nothing on [TinyStories](https://huggingface.co/datasets/roneneldan/TinyStories)
by Ronen Eldan and Yuanzhi Li, the GPT-4 version, license CDLA-Sharing-1.0. The data is not in this repo.
How to repeat the training: [train/README.md](train/README.md).

The code and the weights in this repo are under the [MIT license](LICENSE).

## What is where

| Folder | What it is |
| --- | --- |
| [`program/`](program) | The part that runs on Solana. |
| [`model/`](model) | The finished weights and their word pieces. |
| [`client/`](client) | `ask`: put a prompt to SROK. |
| [`train/`](train) | How the models were trained. |
| [`tests/`](tests) | Checks that try to break it, and the cost measurement. |
| [`docs/`](docs) | How it works, what it costs, who did this before. |
