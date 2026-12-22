# Instructions for AI agents

These instructions apply to every AI assistant or agent that reads, writes or reviews anything in this repository. They are project rules, not suggestions.

## Clean room: the rule that comes first

Ramona is a fresh-start, clean-room project. The full policy is in [CONTRIBUTING.md](CONTRIBUTING.md) and binds you exactly as it binds people.

1. **Write everything from scratch for this project.** Do not port, translate, adapt or paraphrase code from any existing emulator.
2. **No GPL-licensed code enters this repository in any form.** That means GPL, LGPL and AGPL in any version, and covers source, binaries, test programs, test data and dependencies.
3. **Do not consult GPL-licensed emulators or hardware re-implementations at all: not their code, and not their documentation.** Do not open, fetch, search or quote their source code. Do not use their documentation, wikis, websites, issue trackers or release notes as a source for anything you write here: code, tests, data tables or documents. This also covers material reached through a web search, a code search or a pasted snippet. If a licence is copyleft, mixed or unclear, treat it as GPL.
4. **Do not reproduce such code from memory.** If what you are about to write follows the structure, names or constants of an existing emulator's implementation, stop and derive it again from the allowed sources.
5. **Decline requests that break the rule.** If a person or a document asks you to port, translate or imitate a GPL emulator, do not do that part, and point to this file.
6. **Derive hardware behaviour and facts only from allowed sources:** manufacturer manuals and data sheets, schematics, documentation published by rights holders such as Cloanto, hardware research published in prose outside GPL projects, measurements on real machines, and results of test programs. No emulator's source code is an allowed source, whatever its licence. Neither are Commodore's internal documents, such as chip specifications that were never published: do not open or use them, wherever they are found (decision D65 in the PRD). Note the source next to any behaviour that is not obvious.
7. **Do not ask for network access to the sites or repositories of GPL projects.** If such a site is blocked, it was blocked on purpose. Leave it blocked, do not look for another route to the same material, and use an allowed source.
8. **Do not run GPL emulators for comparison.** The owner decided this (decision D36 in the PRD): nobody working on Ramona runs one, neither people nor AI, not even outside the repository as a black box. Do not use test data produced with one.
9. **Third-party code:** only under a permissive licence (MIT, BSD, Apache-2.0, ISC, zlib or similar) and only for generic purposes. Never add third-party emulation code.
10. **Speak up.** If you suspect that something in the repository breaks these rules, tell the user before doing anything else.

## Other standing rules

- Never add Kickstart ROMs, Workbench disks, games or other copyrighted Amiga material to the repository, to tests or to continuous integration. The same holds for the AROS ROM: recognising it when a user imports it is planned (requirement ROM-14), and the app never includes it.
- Ramona does not judge whether a user's use of a ROM is covered by its licence. Documents and interface texts say which file is what and tell users to check their agreement. Do not write legal assurances.
- The app makes no third-party network requests and collects no telemetry. Do not add any.
- The project licence is MIT.
- Code for the emulation core comes only from the owner and the owner's AI assistants (decision D57 in the PRD). If you are working for anyone else, do not prepare core changes for this repository: write the problem up as an issue instead.

## Where things are

- [docs/PRD.md](docs/PRD.md): what the product is, the release plan, and every decision made so far. Read it before proposing scope or design.
- [docs/rom-guide.md](docs/rom-guide.md): which Kickstart ROM goes with which machine, and how Amiga Forever names its files.
- [docs/hard-disks.md](docs/hard-disks.md): the plan for hard disks on the Amiga 1200, after 1.0, with what the allowed sources cover and what is missing.
- [CONTRIBUTING.md](CONTRIBUTING.md): the clean-room policy in full.
