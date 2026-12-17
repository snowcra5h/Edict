# Outside packages

Nothing from outside is stored in this repo. The build fetches the packages below, each at one exact version.

## To build and run (Rust)

From [crates.io](https://crates.io), the official Rust registry. `Cargo.toml` pins the eight we use,
`Cargo.lock` pins everything with a checksum, and the build runs with `--locked`.

| Package | Version | What it is for |
| --- | --- | --- |
| `litesvm` | 0.13.1 | A Solana runtime inside the process. Runs the program without a network. |
| `solana-account` | 3.4.0 | The type for an account. |
| `solana-address` | 2.9.1 | The type for an address. |
| `solana-compute-budget-interface` | 3.0.0 | The instruction that sets a transaction's compute limit. |
| `solana-instruction` | 3.2.0 | The type for an instruction. |
| `solana-message` | 3.1.0 | The type for a transaction's message. |
| `solana-transaction` | 3.1.0 | The type for a transaction. |
| `libloading` | 0.9.1 | Tests only. Loads the plain version of the maths to compare with the program. |

`Cargo.lock` lists 369 packages from crates.io in all. The other 361 are what `litesvm` needs to be a Solana
runtime. Of the 369, 103 come from the Solana and Agave projects, the rest are general Rust libraries for cryptography, serialization
and data structures. None comes from a git address or a local path.

The program itself (`program/srok.c`) uses no package at all.

## To train (Python)

Only needed to train again. `train/requirements.txt` pins all 25.

| Package | Version | From | What it is for |
| --- | --- | --- | --- |
| `torch` | 2.11.0+cu128 | download.pytorch.org | PyTorch. Trains the model. |
| `numpy` | 2.5.5 | PyPI | Holds the stories as arrays of tokens. |
| `tokenizers` | 0.23.3 | PyPI | Hugging Face's library. Learns the word pieces. |

Pulled in by `torch`: `filelock` 4.6.1, `fsspec` 2026.9.0, `Jinja2` 3.1.6 (with `MarkupSafe` 3.0.3),
`networkx` 3.7, `setuptools` 78.1.0, `sympy` 1.14.0 (with `mpmath` 1.3.0), `typing_extensions` 4.16.0.

Pulled in by `tokenizers`: `huggingface_hub` 2.8.0, which needs `click` 8.5.1, `hf-xet` 1.8.2, `packaging` 26.4,
`PyYAML` 6.0.5, `tqdm` 4.70.2 (with `colorama` 0.4.6) and `httpx2` 2.18.1 (with `httpcore2` 2.18.1, `h11` 0.16.0,
`anyio` 4.16.0, `idna` 3.22, `truststore` 0.10.5). Our code calls none of these. They are for downloading from
Hugging Face, which the training scripts do not do.

## Tools

Not fetched by the build. Tested with these versions on Ubuntu 22.04:

| Tool | Version | What it is for |
| --- | --- | --- |
| `clang` | 14.0.0 | Compiles `srok.c` for Solana. |
| `cc` (gcc) | 11.4.0 | Compiles the plain version for the tests. |
| `python3` | 3.10.12 | Runs `program/mkso.py`. Standard library only. |
| `rustc`, `cargo` | 1.97.0 | Builds the client and the tests. |
