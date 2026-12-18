# SROK

SROK is a small language model made to run inside a Solana program: the weights sit in an account, and the program
works out every word with whole numbers.

Built for [AgenC](https://agenc.ag).

**Status:** it runs on a local copy of Solana. It is not on devnet or mainnet yet.

## An example

Prompt: `One day, a little robot`

> One day, a little robot was very hungry. He wanted to eat some food. He saw a big tree and thought, "I will eat
> this tree."
> The robot tried to climb the tree. He tried and tried, but he could not reach it. He felt sad. He wanted to

Written by `srok-1m` (1.1 million parameters) inside the program, on a local copy of Solana: 60 tokens in
92 transactions, 121.8 million compute units, 0.00046 SOL in base fees. It stops there because it was asked for
60 tokens.

The larger model, `srok-3m` (3.1 million parameters), on the same prompt:

> One day, a little robot was walking in the park. The robot was very happy. It saw a big tree and wanted to climb
> it. The robot was a bit fearful, but it was also very brave.
> As the robot climbed the tree, it saw a little bird. The bird was also fearful

60 tokens in 240 transactions, 308.4 million compute units, 0.0012 SOL in base fees.

SROK writes short children's stories in simple English, because that is all it was trained on. It makes things up.

## Try it

You need Linux, or WSL on Windows, with `clang`, `python3` and Rust 1.97 or newer. No Solana tools, no wallet, no SOL.

    git clone https://github.com/snowcra5h/SROK
    cd SROK
    sh program/build.sh model/srok-1m.bin
    cargo run --release --bin ask -- "Once upon a time"

A build from nothing takes a few minutes. After that an answer takes under a second.

`ask` starts a Solana runtime inside the process, puts the program on it, uploads and seals the weights, opens a
conversation, runs it and closes it, all with transactions. It prints the text and what it cost.

For the larger model: `sh program/build.sh model/srok-3m.bin`, then add `--model model/srok-3m`.
To run all tests: `sh tests/run.sh`.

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
runs in the browser. SROK runs inside a Solana program, so far only on a local copy of Solana.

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
