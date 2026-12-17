# program

The part that runs on Solana. One C file, no library, no system calls.

| File | What it is |
| --- | --- |
| `srok.c` | The whole program: the model's arithmetic and the five instructions. |
| `build.sh` | Builds `srok.c` for one model shape: once for Solana, once as a plain library for the PC. |
| `mkso.py` | Wraps the compiler's output in the file header Solana wants (sBPF version 3). |

Build:

    sh program/build.sh model/srok-1m.bin

This reads width, layers and vocabulary from the model file and writes two files into `build/`:

- `srok-1m.so`, the Solana program
- `srok-1m-plain.so`, the same steps with every sum written as a simple loop, for the tests to compare against

The shape is fixed when the program is built, so each model has its own program.

Needs `clang` with the BPF target, `cc` and `python3`. Tested with clang 14.0.0 and Python 3.10.12 on Ubuntu 22.04.
The official Solana build tools are not used. That is why `mkso.py` exists.

How the arithmetic and the instructions work: [docs/how-it-works.md](../docs/how-it-works.md).
