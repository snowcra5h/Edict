# Prior work

Solana programs computed language models before SROK.

## solana-llm (npm), February 2026

GPT-2 style, TinyStories-1M, vocabulary 50,257. Its README gives the
weights as about 10.78 MB and says: "I have no idea if this actually
works on mainnet."

It ran on mainnet. Read from the chain on 17 Dec 2026:

- Program `Dwu4RUjRPhYkvmwVaY6NdRZMyN5yKuxWR3Vi1SQrwEma`: 17,464 calls
  between 14 Feb 2026 22:35 and 15 Feb 2026 23:11 UTC, 12 of them
  failed. Its program data account no longer exists.
- The last 2,465 calls were decoded. They match the instruction tags
  in the npm package and contain 7 generated tokens in two sessions:
  " a", " so", " so", then "!" and three newlines.
- For the 5 tokens that could be measured end to end: 191
  transactions, 164.8 to 166.7 million compute units, 76 to 109
  seconds and 0.014325 SOL in fees, each.

## SOLAMA CORE

Its README: "A Solana program computed all 28 layers of a
1.5B-parameter transformer on an unmodified private Agave validator."
And: "Solana mainnet holds the V3 model archive. All inference
experiments here ran locally." It reports 258,946,347,047 compute
units and 222,894 transactions for a two-turn dialogue (CORE 59). Not
reproduced here.

## Where SROK stands

Measured locally, `srok-1m` needs about 1.9 million compute units per
token, a little more than one transaction. That is roughly 85 times
less than the 165 million measured for solana-llm on mainnet. The
comparison is not like for like: solana-llm ran on mainnet with a
vocabulary of 50,257 and 32-bit weights. SROK has 4-bit weights, a
vocabulary of 1,024, and has only run in LiteSVM.
