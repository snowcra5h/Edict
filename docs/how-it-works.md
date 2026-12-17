# How it works

## The model

SROK is a small transformer that reads tokens and picks the next one.

| | srok-1m | srok-3m |
| --- | ---: | ---: |
| Parameters | 1,130,496 | 3,072,000 |
| Width | 128 | 192 |
| Layers | 5 | 6 |
| Heads per layer (32 wide each) | 4 | 6 |
| Word pieces | 1,024 | 2,048 |
| Tokens it can hold | 128 | 128 |

Each layer has attention (query, key, value, output) and a feed-forward part four times the width.
The word vectors are also used to score the next word. There are no biases.

## Whole numbers only

A Solana program has no floating point worth using, and every instruction costs. So the model was trained to work with
the arithmetic below, and the program does exactly that arithmetic. Nothing is converted after training.

- **Weights** are 4 bits, from -8 to 7. Each matrix has one scale `m` with 16 bits after the point:
  `out = (sum * m + 32768) >> 16`.
- **The state** of a token is `x`, one 64-bit number per dimension. It starts as `(word + position) * 256`.
- **Norm.** `s = (1 + sum of x*x) / width`, `r` is the square root of `s` rounded down, and
  `out = (x * (2097152 / r) + 32768) >> 16`, cut to -63..63. So 32 stands for "one".
- **Attention.** Queries are cut to -63..63, keys and values to -8..7. Keys and values are kept in the conversation
  account, so earlier tokens are never worked out twice. A score is query times key. Scores become shares through a
  table: `i = ((best - score) * ms) >> 16`, at most 255, and `e = table[i]`, where the table holds
  `4095 * exp(-i / 32)` rounded down. The shares are `(e * ((4095 << 20) / sum of e)) >> 20`, so they add up to at
  most 4095. The result is `(sum of share * value + 256) >> 9`, cut to -63..63, then through the output matrix and
  added to `x`.
- **Feed-forward.** Norm, the up matrix, cut to 0..63, the down matrix, added to `x`.
- **Next word.** Norm, then one score per word piece. The highest score wins, the lower number on a tie.

There is no randomness. The same weights and the same prompt give the same answer, on any machine.

## Four products in one multiplication

A matrix is stored so that one 64-bit word holds 16 weights: from one input to 16 outputs, 4 bits each, lowest bits
first, each stored as `w + 8`.

The program masks out every fourth weight. That leaves four weights in four lanes of 16 bits. One multiplication by
the input adds all four products to four running sums at once. Shift by 4 bits, and the next four are done.
One input times 16 weights costs 20 compute units.

A lane must not spill into the next one. It cannot: an input is at most 63, a weight at most 8 in size, and inputs
are taken 64 at a time, so a lane holds at most 63 * 8 * 64 = 32,256, below 32,768. In attention the shares add up
to at most 4095, so a lane holds at most 4095 * 8 = 32,760. The `+ 8` is taken out again with one subtraction.

The tests run a second build of the same file in which every sum is a plain loop. Both must agree in every byte.

## Steps

A token needs `1 + 3 * layers` steps: one to look up its vectors, then attention, feed-forward up and feed-forward
down for each layer. When a new word is due, 8 more steps score the word pieces, an eighth of them each.

One instruction runs as many steps as the sender asks for. The conversation remembers which step is next, and the
sender must name it. That makes a repeated or reordered transaction fail instead of doing harm.
A Solana transaction may use 1.4 million compute units. The client simulates to find how many steps fit.

## Accounts

**Model** (one per model, read by everyone):

| Bytes | Content |
| --- | --- |
| 0-15 | `SROK`, width, layers, word pieces (four u32) |
| 16-23 | sealed: 1 once the weights are final |
| 24-55 | owner: who may write until it is sealed |
| 56-71 | unused |
| then | the share table (256 u64), the position vectors, the word vectors, the layers |

A layer is eight 64-bit scales (query, key, value, output, up, down, score, unused) and then the six matrices.
`model/*.bin` is this account with the seal and the owner left empty.

**Conversation** (one per user and question):

| Bytes | Content |
| --- | --- |
| 0-23 | `SROK`, position, next step, prompt length, tokens so far, finished (six u32) |
| 24-55 | user: who opened it |
| 56-327 | the tokens (u16) |
| then | the state, scratch space, and the keys and values of every token so far |

Every number is little-endian.

## Instructions

The data starts with a u64 that says what to do. Both accounts must belong to the program.

| | Accounts | Data | Effect |
| --- | --- | --- | --- |
| 0 RUN | model, conversation (writable) | u32 steps, u32 next step | Does the steps. Anyone may send it. |
| 1 WRITE | model (writable), owner (signs) | u64 offset, bytes | Writes weights. The first writer becomes the owner. |
| 2 SEAL | model (writable), owner (signs) | | The weights can never change again. |
| 3 OPEN | conversation (writable), user (signs) | u64 n, n tokens | Starts a conversation, or a new one in the same account. |
| 4 CLOSE | conversation (writable), user (signs, writable) | | Removes the account. The deposit goes back to the user. |

RUN only works on a sealed model. A prompt starts with token 0 and has 1 to 127 tokens.

Error numbers: 1 wrong accounts, 2 not a SROK account or unknown instruction, 3 wrong model shape or not sealed,
4 wrong step number, 5 conversation finished, 10 model account size, 11 conversation account, 12 data length,
13 account of another program, 14 signature or write access missing, 20 not the model's owner, 21 sealed,
22 bad offset, 30 not the conversation's user, 31 prompt length, 32 unknown token, 33 cannot close.

## Word pieces

Text is cut into pieces before it becomes tokens: a run of letters with the space before it, or one other character
with the space before it. Inside a piece, the pair of tokens that was learned first is joined, again and again, until
no known pair is left (byte-pair encoding).

`model/*.pieces` has one line per token: `end` (token 0, start and end of a text), `byte N`, or `join A B`.
Only printable ASCII and the line break exist. Other characters are dropped.

## What the program does not do yet

- It has never been deployed. Everything here ran in LiteSVM on a PC.
- Sealed weights cannot change, but a deployed program can be replaced by whoever holds its upgrade key.
  The weights are only as final as the program.
- The client talks to the local runtime only. It has no network code and adds no priority fees.
