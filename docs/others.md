# Others

SROK is not the first language model computed by a Solana program.

## solana-llm (npm), February 2026

A GPT-2 style model, TinyStories-1M, with a vocabulary of 50,257. Its README says the weights take about 10.78 MB,
and also: "I have no idea if this actually works on mainnet."

It did run on mainnet. We read this from the chain on 17 Dec 2026:

- Program `Dwu4RUjRPhYkvmwVaY6NdRZMyN5yKuxWR3Vi1SQrwEma`: 17,464 calls between 14 Feb 2026 22:35 and
  15 Feb 2026 23:11 UTC, 12 of them failed. Its code account no longer exists.
- We decoded the last 2,465 calls. They match the instruction numbers in the npm package and contain 7 chosen tokens
  in two sessions: " a", " so", " so", then "!" and three line breaks.
- For the 5 tokens we could measure from one to the next: 191 transactions, 164.8 to 166.7 million compute units,
  76 to 109 seconds and 0.014325 SOL in fees, each.

## SOLAMA CORE

Its README: "A Solana program computed all 28 layers of a 1.5B-parameter transformer on an unmodified private Agave
validator." And: "Solana mainnet holds the V3 model archive. All inference experiments here ran locally."
It reports 258,946,347,047 compute units and 222,894 transactions for a two-turn dialogue (CORE 59). We did not run it.

## Where SROK stands

Measured locally, the 1.1M model needs about 1.9 million compute units per token, a little more than one transaction.
That is roughly 85 times less than the 165 million measured for solana-llm on mainnet. The comparison is not like for
like: solana-llm ran on mainnet with a 50,257-word vocabulary and 32-bit weights; SROK has 4-bit weights, 1,024 word
pieces, and has only run on a PC so far.
