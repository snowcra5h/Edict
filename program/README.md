# program

The on-chain program. One freestanding C file, no libc, no syscalls,
no Solana toolchain.

| File | Content |
| --- | --- |
| `srok.c` | The whole program: kernel, forward pass, step machine, entrypoint with five instructions. |
| `build.sh` | Builds `srok.c` for one model shape: sBPF for Solana and a host shared library for the tests. |
| `mkso.py` | Wraps clang's BPF object in an sBPF v3 ELF. |

```sh
sh program/build.sh model/srok-1m.bin
```

reads width, layers and vocabulary from the model file and writes into
`build/`:

- `srok-1m.so`, the sBPF v3 program
- `srok-1m-plain.so`, a host build with `-DNAIVE`, where every sum is
  a plain loop. The tests compare the program against it.

The shape is a compile-time constant (`-DD`, `-DL`, `-DV`), so each
model has its own program. `build.sh NAME width layers vocabulary`
builds an arbitrary shape.

The sBPF build uses `clang -O2 -target bpfel -mcpu=v2 -ffreestanding`.
`mkso.py` accepts the object only if it has `.text` and nothing else:
no relocations, no data sections, no calls. It writes one ELF header,
one program header and the code at virtual address `1 << 32`.

Needs `clang` with the BPF target, `cc` and `python3`. Tested with
clang 14.0.0, gcc 11.4.0 and Python 3.10.12 on Ubuntu 22.04.

Arithmetic, layouts and instructions:
[docs/how-it-works.md](../docs/how-it-works.md).
