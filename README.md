# Ramona

An Amiga emulator for your web browser. It runs entirely on your device and plays classic Amiga games: on a Mac first, on an iPad later.

> **Status: public preview.** Try it at [ramona.pieszy.dev](https://ramona.pieszy.dev/app/). The Amiga 500 starts and runs games, but only a few games have been tried so far, and the Amiga 1200 is a first version. What it will be is specified in the [product requirements](docs/PRD.md).

## What it will be

- **In the browser, on your device.** A static web app at `ramona.pieszy.dev`. After the first visit it works with no network. No account, no server, no tracking.
- **Your own files.** Ramona ships no Kickstart ROM and no games. You bring your own, for example from Amiga Forever, and they stay on your device.
- **Amiga 500 first, then Amiga 1200.** Games from floppy disk images, with save states and painless disk swapping.
- **Its own emulation core.** Written from scratch in Rust, compiled to WebAssembly, licensed under MIT.

## Where things stand

Written, each with tests derived from the manufacturers' manuals:

- the 68000 processor, with clock counts from Motorola's tables;
- the 68EC020 processor of the Amiga 1200;
- the custom chips of the original chip set: Agnus (beam, DMA slots, Copper, blitter), Denise (bitplanes, sprites, collisions) and Paula (interrupts, audio, serial port, disk controller);
- the two 8520 interface adapters, the keyboard and the floppy drives;
- the Amiga 500 itself, which wires them together and shares the chip bus between the processor and the chips one colour clock at a time, and the Amiga 500 Plus with its battery-backed clock;
- a first version of the Amiga 1200 with the AGA chips, with no games tried on it yet;
- reading of ADF, ADZ and ZIP disk files and of RP9 packages with floppy disks, and the MFM encoding of tracks;
- identification of Kickstart ROM files by checksum;
- the web shell: ROM setup, offline use, the ROM guide, the machine with picture, sound and input, a game library that keeps imported disks and what a game writes to them in the browser, save states with a resume point per game, and the export and import of saves in one file.

Not done yet: testing with many more games and fixing what they show, and the rest of the Amiga 1200. The tests use small test programs written for this project, because no ROM and no game may be part of this repository. Details that the manuals leave open are marked `UNDOCUMENTED` in the code and will be settled with test programs.

## Building and running

You need the Rust toolchain named in `rust-toolchain.toml` and, for the web shell, Node.js 24.

```sh
cargo test --workspace          # the tests of the core and the other crates
cd web && npm ci && npm test    # builds the web shell and tests it in two browser engines
cd web && npm run dev           # serves the build at http://127.0.0.1:4173/
```

To try the core with a Kickstart ROM of your own, without a browser:

```sh
cargo run --release -p ramona-core --example run -- --rom <your ROM file> --frames 500 --screenshot out.ppm
```

It runs the given number of frames, prints the state of the machine and writes the last picture as a PPM file. Which ROM file is which is in the [ROM guide](docs/rom-guide.md). More about the web shell is in [web/README.md](web/README.md).

## Clean-room project

> [!IMPORTANT]
> **Ramona is a fresh start, written in a clean room.**
>
> - Every line in this repository is written for this project.
> - **No GPL-licensed code may be used in this repository, in any form:** not copied, adapted, translated, vendored or linked. That covers the GPL, LGPL and AGPL in every version.
> - **No GPL-licensed emulator is consulted while working on Ramona:** not its source code, and not its documentation or website. None is run for comparison either.
> - **This applies to everyone: people, AI assistants and AI agents alike.**
>
> The full policy is in [CONTRIBUTING.md](CONTRIBUTING.md). AI agents get it as direct instructions in [AGENTS.md](AGENTS.md).

## Documents

| Document | What it covers |
|---|---|
| [Product requirements](docs/PRD.md) | What Ramona is, who it is for, the release plan, requirements, risks and decisions |
| [ROM guide](docs/rom-guide.md) | Which Kickstart ROM goes with which machine, and where to find the files in Amiga Forever |
| [Hard disks on the Amiga 1200](docs/hard-disks.md) | A plan for after 1.0: how hard disks could be done from the allowed sources |
| [Contributing](CONTRIBUTING.md) | The clean-room policy and the rules for contributions |
| [Instructions for AI agents](AGENTS.md) | The same rules, addressed to AI tools working in this repository |

## Licence and legal

Ramona is licensed under [MIT](LICENSE).

Ramona is an independent project. It is not affiliated with, or endorsed by, the owners of the Amiga trademarks, Cloanto or Hyperion Entertainment. "Amiga" is used only to describe what the software emulates, and all trademarks belong to their owners. Kickstart ROMs and games are copyrighted: use only files you have the right to use. Ramona does not judge whether a given use of a ROM is covered by its licence; that is for you to check.
