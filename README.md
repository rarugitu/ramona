# Ramona

An Amiga emulator for your web browser. It runs entirely on your device and plays classic Amiga games: on a Mac first, on an iPad later.

> **Status: planning.** There is no emulator yet. What it will be is specified in the [product requirements](docs/PRD.md).

## What it will be

- **In the browser, on your device.** A static web app at `ramona.pieszy.dev`. After the first visit it works with no network. No account, no server, no tracking.
- **Your own files.** Ramona ships no Kickstart ROM and no games. You bring your own, for example from Amiga Forever, and they stay on your device.
- **Amiga 500 first, then Amiga 1200.** Games from floppy disk images, with save states and painless disk swapping.
- **Its own emulation core.** Written from scratch in Rust, compiled to WebAssembly, licensed under MIT.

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
| [Contributing](CONTRIBUTING.md) | The clean-room policy and the rules for contributions |
| [Instructions for AI agents](AGENTS.md) | The same rules, addressed to AI tools working in this repository |

## Licence and legal

Ramona is licensed under [MIT](LICENSE).

Ramona is an independent project. It is not affiliated with, or endorsed by, the owners of the Amiga trademarks, Cloanto or Hyperion Entertainment. "Amiga" is used only to describe what the software emulates, and all trademarks belong to their owners. Kickstart ROMs and games are copyrighted: use only files you have the right to use. Ramona does not judge whether a given use of a ROM is covered by its licence; that is for you to check.
