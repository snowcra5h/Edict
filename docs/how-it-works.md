# How it works

## Architecture

Decoder-only transformer, pre-norm, greedy decoding.

| | srok-1m | srok-3m |
| --- | ---: | ---: |
| Parameters | 1,130,496 | 3,072,000 |
| Width `D` | 128 | 192 |
| Layers `L` | 5 | 6 |
| Heads, 32 wide each | 4 | 6 |
| Vocabulary `V` | 1,024 | 2,048 |
| Context `T`, tokens | 128 | 128 |

A layer is attention (query, key, value and output matrices) and a
feed-forward of width `4 * D`. Position embeddings are learned. The
token embedding is also the output projection. No biases. The
parameter count is `V * D + T * D + L * 12 * D * D`. The seven scales
per layer are not counted.

## Integer arithmetic

sBPF has no floating-point instructions and every instruction costs
one compute unit. The model is trained on the arithmetic below and the
program computes exactly that. Nothing is converted after training.

- **Weights.** 4 bits, -8 to 7. Each matrix has one scale `m` with 16
  fractional bits: `out = (sum * m + 32768) >> 16`.
- **State.** `x`, one i64 per dimension, initialised to
  `(token + position) * 256` from the two 4-bit embeddings.
- **Norm.** `s = (1 + sum(x * x)) / D`, `r = max(isqrt(s), 1)`,
  `out = clamp((x * ((32 << 16) / r) + 32768) >> 16, -63, 63)`.
  32 represents 1.0.
- **Attention.** Queries are clamped to -63..63, keys and values to
  -8..7. Keys and values are written to the conversation account, so
  earlier tokens are not recomputed. A score is the dot product of
  query and key. Softmax is a table lookup:
  `i = min(((top - score) * ms) >> 16, 255)` and `e = table[i]`, with
  `table[i] = floor(4095 * exp(-i / 32))`. The attention weights are
  `a = (e * ((4095 << 20) / sum(e))) >> 20`, so they sum to at most
  4095. The head output is
  `clamp((sum(a * value) + 256) >> 9, -63, 63)`. It goes through the
  output matrix and is added to `x`.
- **Feed-forward.** Norm, the up matrix, clamp to 0..63, the down
  matrix, added to `x`.
- **Output.** Norm, then one dot product per vocabulary entry against
  the embedding table. The highest score wins, the lower token id on a
  tie.

No randomness. The same weights and prompt give the same tokens on any
machine.

## Four products per multiplication

A matrix is stored by output group. For group `g` and input `j`, one
u64 holds the 16 weights from input `j` to outputs `16g` to `16g + 15`,
4 bits each, lowest bits first, each stored as `w + 8`.

The kernel masks the word with `0x000F000F000F000F`. That leaves four
weights in four 16-bit lanes. One 64-bit multiplication by the input
adds four products to four running sums. A right shift by 4 bits
exposes the next four. One input against 16 weights is 20 sBPF
instructions, so 20 compute units. The inner loop is inline assembly,
because clang reloads the mask constant on every use otherwise.

A lane must not carry into its neighbour. An input is at most 63 in
magnitude, a weight at most 8, and inputs are taken 64 at a time, so a
lane holds at most 63 * 8 * 64 = 32,256, below 32,768. In attention
the weights sum to at most 4095, so a lane holds at most
4095 * 8 = 32,760. The `+ 8` bias is removed by subtracting
`8 * sum(x)` from every lane once.

The tests build the same file a second time with `-DNAIVE`, where
every sum is a plain loop. Both builds must agree in every byte.

## Steps

A token takes `1 + 3 * L` steps: one embedding lookup, then attention,
feed-forward up and feed-forward down per layer. When a new token is
due, 8 more steps score one eighth of the vocabulary each. Prompt
tokens before the last one skip those 8 steps.

`RUN` executes the number of steps given in its data. The conversation
account stores the next step and the sender must name it. A mismatch
fails with error 4, so a replayed or reordered transaction changes
nothing. A transaction is limited to 1.4 million compute units. The
client simulates to find how many steps fit.

## Accounts

Both accounts are owned by the program. All integers are
little-endian.

**Model.** One per model, 567,728 bytes for `srok-1m` and 1,538,544
for `srok-3m`.

| Bytes | Content |
| --- | --- |
| 0-15 | magic `SROK`, `D`, `L`, `V` (four u32) |
| 16-23 | sealed: 1 once the weights are final |
| 24-55 | owner: the key that may write until the seal |
| 56-71 | unused |
| 72- | softmax table (256 u64), position embeddings, token embeddings, layers |
| last 40 | coin: token mint (32 bytes) and minimum balance (u64), zero without a coin |

A layer is eight i64 scales (query, key, value, output, up, down,
score, unused) followed by the six matrices in that order.
`model/*.bin` is this account without the last 40 bytes, with seal
and owner zeroed. `WRITE` cannot reach the last 40 bytes.

**Conversation.** One per user and prompt, 88,440 bytes for `srok-1m`
and 157,048 for `srok-3m`.

| Bytes | Content |
| --- | --- |
| 0-23 | magic `SROK`, position, next step, prompt length, token count, done (six u32) |
| 24-55 | user: the key that opened it |
| 56-327 | tokens (u16) |
| 328- | state, scratch, running best score, key cache, value cache |
| last 32 | model: the account it was opened on |

The caches hold 4 bits per layer, position and dimension, `L * D * T`
bytes in total.

## Instructions

The data starts with a u64 tag and is padded to a multiple of 8 bytes.

| | Accounts | Data | Effect |
| --- | --- | --- | --- |
| 0 `RUN` | model, conversation (writable) | u32 steps, u32 next step | Runs the steps. Anyone may send it. |
| 1 `WRITE` | model (writable), owner (signer) | u64 offset, bytes | Writes weights. The signer of the initial write to an empty account becomes the owner. |
| 2 `SEAL` | model (writable), owner (signer) | nothing, or mint (32 bytes) and u64 minimum | Freezes the weights. With a mint, the model belongs to that coin. |
| 3 `OPEN` | conversation (writable), user (signer), model, token account if the model has a coin | u64 n, n tokens (u16) | Starts a conversation, or restarts one in the same account. |
| 4 `CLOSE` | conversation (writable), user (signer, writable) | | Moves all lamports to the user, which closes the account. |

`OPEN` requires a sealed model and stores its address in the
conversation. `RUN` with any other model fails with error 6. A prompt
has 1 to 127 tokens. The client starts every prompt with token 0.

Error codes:

| Code | Meaning |
| ---: | --- |
| 1 | wrong number of accounts, or a duplicate account |
| 2 | not a SROK account, or unknown instruction |
| 3 | model shape does not match the build, or model not sealed |
| 4 | wrong step number |
| 5 | conversation finished |
| 6 | conversation was opened on another model |
| 10 | model account size, or `RUN` data length |
| 11 | conversation account: owner, size or not writable |
| 12 | data length |
| 13 | account owned by another program |
| 14 | account not writable, or signature missing |
| 20 | signer is not the model's owner |
| 21 | model is sealed |
| 22 | bad offset or length |
| 23 | `SEAL` with a zero mint or a zero minimum |
| 30 | signer is not the conversation's user |
| 31 | prompt length |
| 32 | token id outside the vocabulary |
| 33 | cannot close |
| 40 | the model has a coin and no token account was passed |
| 41 | not an initialized token account of SPL Token or Token-2022 |
| 42 | token account of another mint |
| 43 | token account of another wallet |
| 44 | balance below the minimum |

## Coins

`SEAL` with 40 bytes of data stores a token mint and a minimum balance
behind the weights. The minimum is in the token's smallest unit and at
least 1. `OPEN` on such a model takes the signer's token account as
fourth account and reads it. There is no call into the token program.

A token account of SPL Token is 165 bytes. Token-2022 appends a type
byte (2 for an account) and extensions; a holder's account of a
pump.fun coin is 170 bytes with the immutable owner extension.

| Bytes | Content | Check |
| --- | --- | --- |
| account owner | the program that holds the account | SPL Token or Token-2022, else 41 |
| length | | at least 165 and not 355, the size of a multisig, else 41 |
| 0-31 | mint | equals the model's mint, else 42 |
| 32-63 | owner | equals the signer, else 43 |
| 64-71 | amount (u64) | at least the minimum, else 44 |
| 108 | state | 1 initialized or 2 frozen, else 41 |
| 165 | type, if longer than 165 | 2, else 41 |

The balance is read at `OPEN` only, also when a conversation is
restarted in the same account. `RUN` does not look at it.

The client puts a coin's model at
`createWithSeed(deployer, seed, program id)`, which is
`sha256(deployer, seed, program id)`, with the leading 32 characters of
the mint's base58 address as seed. The system program creates the
account there and refuses a second one. The program itself computes no
hash and does not check the address, so mint and deployer together
identify a coin's model.

## Tokenizer

Byte-pair encoding over printable ASCII and newline. Text is split
before merging: a run of letters with the preceding space, or one
other character with the preceding space. Inside a split, the known
merge with the lowest id is applied until none is left.

`model/*.pieces` has one line per token id: `end` (token 0, start and
end of text), `byte N`, or `join A B`. Curly quotes, dashes, the
ellipsis, tab and no-break space are mapped to ASCII, runs of spaces
collapse to one, and any other character is dropped.

## Not done

- Never deployed. Everything here ran in LiteSVM on a PC.
- A sealed model account cannot change, but the program can be
  replaced by its upgrade authority. The weights are as final as the
  program.
- The client drives the local runtime only. It has no network code and
  sets no priority fee.
