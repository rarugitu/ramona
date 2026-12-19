# ramona-core

The emulation core of Ramona: an Amiga 500 built from its chips, in Rust, with no dependencies outside this workspace and no `unsafe` code.

The crate has one module per chip (`cpu`, `agnus`, `denise`, `paula`, `blitter`, `cia`, `floppy`, `keyboard`) and the module `machine`, which wires them into a computer. `machine::Machine` is what a front end uses: it takes a ROM image, runs field by field, and gives back a frame buffer and audio samples. The documentation of each module says what it models, which manual each behaviour comes from, and what it leaves out. A behaviour that the manuals do not settle is marked `UNDOCUMENTED:` in the source, with the choice that was made.

Everything here is written from scratch from manuals, data sheets and published hardware documentation. The rules are in [CONTRIBUTING.md](../../CONTRIBUTING.md) and [AGENTS.md](../../AGENTS.md).

## No ROM is included

The crate contains no Kickstart ROM, no disk image and no other Amiga software, and its tests use none. The tests run small programs that are written in the tests themselves. To run real software you supply your own ROM file; [docs/rom-guide.md](../../docs/rom-guide.md) says which file is which. Whether your use of a ROM is covered by its licence is for you to check in your agreement.

## Tests

```sh
cargo test -p ramona-core
cargo clippy -p ramona-core --all-targets -- -D warnings
cargo fmt -p ramona-core --check
```

The tests whose names start with `machine_` test the whole computer. `machine_startup` lists the hardware behaviours that a system ROM relies on when it starts, each with the place in the manuals that documents it and a test.

`machine_fuzz` runs random programs. One round is part of the normal test run. For a longer search, with the checks of a debug build at the speed of a release build:

```sh
RAMONA_FUZZ_ROUNDS=200 RUSTFLAGS="-C debug-assertions=on -C overflow-checks=on" \
    cargo test --release -p ramona-core --test machine_fuzz
```

The speed of the machine is measured by a test that is not part of the normal run:

```sh
cargo test --release -p ramona-core --test machine_speed -- --ignored --nocapture
```

## The runner

`examples/run.rs` runs a machine on a ROM file without a window and reports what state it is in.

```sh
cargo run --release -p ramona-core --example run -- --rom <file> --frames 500 --screenshot out.ppm
```

When a ROM does not come up, start with `--report`:

```sh
cargo run --release -p ramona-core --example run -- --rom <file> --frames 1500 --report --frame-log 50
```

| Option | What it does |
|--------|--------------|
| `--rom <file>` | The ROM image, 262,144 or 524,288 bytes. Required. |
| `--df0 <adf>` | An ADF image for the internal drive. |
| `--chip <KB>`, `--slow <KB>`, `--ntsc` | Chip memory (256 or 512), slow memory (0 to 1536), an NTSC machine. |
| `--frames N` | How many fields to run. The default is 50, one second. |
| `--stop` | Stops early when the processor halts, executes outside ROM and RAM, or stays in the same small loop for more than `--loop-frames N` fields (default 100, 0 for never). |
| `--report` | `--stop` and all the lists below. |
| `--exceptions` | The exceptions taken, by vector, with the address of the first of each. |
| `--accesses` | Accesses where the machine has nothing, writes to the ROM, and accesses to custom chip registers in the direction they do not have: address, kind, count, and the address of the instruction that did it first. |
| `--colours` | The values the processor wrote to the background colour, in order. `--colour-notes <file>` adds your own notes on what a colour means. |
| `--where` | Where the processor is at the end: the addresses of its loop and the hardware registers the loop uses. |
| `--frame-log [K]` | One line of state every K fields. |
| `--screenshot out.ppm` | The last field as a PPM picture. With `--screenshot-every K`, also every K-th field, as numbered files. |
| `--trace [M]` | The addresses of the first M instructions. |

The comment at the top of `examples/run.rs` describes each option in full.

## Reporting a problem

A report must not contain copyrighted material. Do not attach a ROM, a disk image, a dump of memory or a disassembly of either, and do not paste them into an issue.

What helps:

- The output of the runner with `--report`. It holds addresses, counts, names and values of hardware registers and the registers of the processor. It does not print the contents of the ROM or of memory.
- Which ROM it was, by the name and version its owner gave it, and its size. Not the file.
- The command line you used, and what you expected to see.
- A screenshot, if the picture is the problem and it shows nothing but what the machine drew by itself. Leave out pictures of commercial software.
- Best of all, a small program of your own that shows the difference. The tests in `tests/machine_*.rs` are such programs, and a new one can be written the same way.

If you measured the behaviour on a real machine, say on which model and how. Results obtained with another emulator cannot be used here: see the clean-room rules in [CONTRIBUTING.md](../../CONTRIBUTING.md).
