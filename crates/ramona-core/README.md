# ramona-core

The emulation core of Ramona: an Amiga 500 or an Amiga 500 Plus built from its chips, in Rust, with no dependencies outside this workspace and no `unsafe` code.

The crate has one module per chip (`cpu`, `agnus`, `denise`, `paula`, `blitter`, `cia`, `floppy`, `keyboard`), the module `machine`, which wires them into a computer, and the module `state`, which turns a machine into bytes and back. `machine::Machine` is what a front end uses: it takes a ROM image, runs field by field, and gives back a frame buffer and audio samples. The documentation of each module says what it models, which manual each behaviour comes from, and what it leaves out. A behaviour that the manuals do not settle is marked `UNDOCUMENTED:` in the source, with the choice that was made.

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

So are the time it takes to save and to load a state, and the size of a state:

```sh
cargo test --release -p ramona-core --test machine_state_speed -- --ignored --nocapture
```

How much fast loading gains on your computer:

```sh
cargo test --release -p ramona-core --test machine_disk -- --ignored --nocapture
```

## The two machines

`MachineConfig::a500()` is an Amiga 500 with the original chip set. `MachineConfig::a500_plus()` is an Amiga 500 Plus with the Enhanced Chip Set and 1 MB of Chip memory, for Kickstart 2.04. The second one does what Appendix C of the Hardware Reference Manual describes. Its battery-backed clock is missing, because the sources this project works from do not describe the clock's registers.

## Fast loading

`Machine::set_fast_loading` changes nothing in the emulated machine. While it is on and a program reads from a floppy disk, `Machine::may_run_unthrottled` tells the host that it may run field after field without waiting for real time. The documentation of the module `machine` shows the loop and says what a user can notice.

## Saved states

`Machine::save_state` gives the complete state of a machine as bytes, between any two instructions. `Machine::from_state` builds the machine again, and `Machine::load_state` puts a state into a machine that exists; the machine then goes on exactly as the one that was saved. The format is Ramona's own and has a version. The documentation of the module `state` describes it, says what a state holds and what it leaves out, and lists what a later version has to do to keep reading the states of this one.

A state does not contain the ROM or the disk images. It names them by length and CRC-32, and the host gives the same files again when it loads the state; `state::inspect` says which files a state needs. What a program wrote to a disk is in the state, track by track.

A state is treated as untrusted input. Every length and every value in it is checked before it is used, and a file that is damaged, cut short, written by a version this build does not read, or saved with another ROM, disk or configuration gives a `StateError` that says which. Nothing of such a file is loaded.

The tests are in `machine_state` (states at many moments of busy programs, and every way a file can be wrong), in `machine_old_states` (states written by earlier versions of this code, kept as files, still load and go on as they did), in `machine_disk` (states in the middle of reading and writing a disk) and in `machine_fuzz` (states at random moments of random programs). `RAMONA_FUZZ_ROUNDS` makes these longer too.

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
| `--save-state <file>` | Writes the state of the machine to the file when the run is over. |
| `--load-state <file>` | Starts from the state in the file. `--rom` must be the ROM the state was saved with, and `--df0` the disk image of the disk it has in the internal drive, if it has one. `--chip`, `--slow` and `--ntsc` are not used: the machine is the one of the state. |
| `--frames N` | How many fields to run. The default is 50, one second. |
| `--stop` | Stops early when the processor halts, executes outside ROM and RAM, or stays in the same small loop for more than `--loop-frames N` fields (default 100, 0 for never). |
| `--report` | `--stop` and all the lists below. |
| `--exceptions` | The exceptions taken, by vector, with the address of the first of each. |
| `--accesses` | Accesses where the machine has nothing, writes to the ROM, and accesses to custom chip registers in the direction they do not have: address, kind, count, and the address of the instruction that did it first. |
| `--colours` | The values the processor wrote to the background colour, in order. `--colour-notes <file>` adds your own notes on what a colour means. |
| `--blits [M]` | The blits the processor started: how many of each sort, and the blitter's registers for the first M (default 200). Not part of `--report`. |
| `--chip-watch FIRST-LAST` | Who writes to these addresses of Chip memory (hexadecimal), the disk transfers started, and the changes of the Copper's location registers. Not part of `--report`. |
| `--register-watch LIST` | The processor's accesses to these registers of the custom chips and the 8520s, in order, with the values: hexadecimal addresses and ranges, such as `DFF004-DFF007,BFE801`. Repeated accesses of an instruction are one line. Not part of `--report`. |
| `--where` | Where the processor is at the end: the addresses of its loop and the hardware registers the loop uses. |
| `--frame-log [K]` | One line of state every K fields. |
| `--screenshot out.ppm` | The last field as a PPM picture. With `--screenshot-every K`, also every K-th field, as numbered files. |
| `--trace [M]` | The addresses of the first M instructions. |

The comment at the top of `examples/run.rs` describes each option in full.

## Reporting a problem

A report must not contain copyrighted material. Do not attach a ROM, a disk image, a dump of memory or a disassembly of either, and do not paste them into an issue.

A state file written with `--save-state` contains the contents of the machine's memory, and the tracks a program wrote to its disk. For a report it is the same as a dump of memory: do not attach it.

What helps:

- The output of the runner with `--report`. It holds addresses, counts, names and values of hardware registers and the registers of the processor. It does not print the contents of the ROM or of memory.
- Which ROM it was, by the name and version its owner gave it, and its size. Not the file.
- The command line you used, and what you expected to see.
- A screenshot, if the picture is the problem and it shows nothing but what the machine drew by itself. Leave out pictures of commercial software.
- Best of all, a small program of your own that shows the difference. The tests in `tests/machine_*.rs` are such programs, and a new one can be written the same way.

If you measured the behaviour on a real machine, say on which model and how. Results obtained with another emulator cannot be used here: see the clean-room rules in [CONTRIBUTING.md](../../CONTRIBUTING.md).
