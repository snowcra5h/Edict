# External packages

Nothing external is vendored. The build fetches the packages below,
each at one pinned version.

## Build and run (Rust)

From [crates.io](https://crates.io). `Cargo.toml` pins the eight
direct dependencies with `=`, `Cargo.lock` pins the whole tree with
checksums, and the build runs with `--locked`.

| Package | Version | Purpose |
| --- | --- | --- |
| `litesvm` | 0.13.1 | In-process Solana runtime. Runs the program without a network. |
| `solana-account` | 3.4.0 | Account type. |
| `solana-address` | 2.9.1 | Address type. Features `decode` (base58 text) and `sha2` (address with seed, for a coin's model). |
| `solana-compute-budget-interface` | 3.0.0 | The instruction that sets a transaction's compute unit limit. |
| `solana-instruction` | 3.2.0 | Instruction type. |
| `solana-message` | 3.1.0 | Transaction message type. |
| `solana-transaction` | 3.1.0 | Transaction type. |
| `libloading` | 0.9.1 | Tests only. Loads the `-DNAIVE` reference build to compare with the program. |

`Cargo.lock` lists 369 packages from crates.io. The other 361 are
transitive dependencies of `litesvm`. 103 of the 369 come from the
Solana and Agave projects, the rest are general Rust libraries for
cryptography, serialization and data structures. No git or path
sources.

`program/srok.c` has no dependencies.

LiteSVM contains the SPL Token and Token-2022 programs as binaries.
The coin tests create their mints and token accounts with them.

## Training (Python)

Only needed to retrain. `train/requirements.txt` pins all 25.

| Package | Version | Source | Purpose |
| --- | --- | --- | --- |
| `torch` | 2.11.0+cu128 | download.pytorch.org | Trains the model. |
| `numpy` | 2.5.5 | PyPI | Holds the tokenized stories. |
| `tokenizers` | 0.23.3 | PyPI | Trains the BPE vocabulary. |

Transitive, from `torch`: `filelock` 4.6.1, `fsspec` 2026.9.0,
`Jinja2` 3.1.6 (with `MarkupSafe` 3.0.3), `networkx` 3.7,
`setuptools` 78.1.0, `sympy` 1.14.0 (with `mpmath` 1.3.0),
`typing_extensions` 4.16.0.

Transitive, from `tokenizers`: `huggingface_hub` 2.8.0, which needs
`click` 8.5.1, `hf-xet` 1.8.2, `packaging` 26.4, `PyYAML` 6.0.5,
`tqdm` 4.70.2 (with `colorama` 0.4.6) and `httpx2` 2.18.1 (with
`httpcore2` 2.18.1, `h11` 0.16.0, `anyio` 4.16.0, `idna` 3.22,
`truststore` 0.10.5). The training scripts call none of these. They
serve downloads from Hugging Face, which the scripts do not do.

## Tools

Not fetched by the build. Tested with these versions on Ubuntu 22.04:

| Tool | Version | Purpose |
| --- | --- | --- |
| `clang` | 14.0.0 | Compiles `srok.c` to sBPF. |
| `cc` (gcc) | 11.4.0 | Compiles the `-DNAIVE` reference build for the tests. |
| `python3` | 3.10.12 | Runs `program/mkso.py`. Standard library only. |
| `rustc`, `cargo` | 1.97.0 | Builds the client and the tests. |
