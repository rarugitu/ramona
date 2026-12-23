# Contributing to Ramona

Before anything else, read the clean-room policy below. It is the one rule in this project that cannot be bent, and it applies to everyone who contributes: people, AI assistants and AI agents alike.

## What you can contribute

- **Code for the interface, tests and documents** is welcome from anyone, under the rules below.
- **The emulation core takes no outside code.** Processors, custom chips, CIAs, floppy drive and controller, keyboard, board logic and disk encoding are written only by the owner and the owner's AI assistants. Core code from people the owner does not know is the hardest thing to check for hidden copying. A pull request that changes the core is not merged: describe the problem in an issue instead.
- **Bug reports are welcome from anyone, and so are results measured on a real Amiga.** The project has no real machine of its own, so such a result is especially valuable. Say which model and which chips the machine has, and how you measured.

The owner decided this: it is decision D57 in the [PRD](docs/PRD.md#15-decision-log).

## Clean-room policy

### The rule

**Ramona is a fresh start, written in a clean room.**

- Every line in this repository is written for this project.
- **No GPL-licensed code may be used in this repository, in any form.**
- **No GPL-licensed project is consulted while working on Ramona:** not its source code, and not its documentation, wiki or website.
- This binds AI tools exactly as it binds people. There is no exception for generated code.

### Why

Ramona is licensed under MIT and is meant to stay that way. Code derived from GPL-licensed code would have to be GPL as well. Deriving can happen without copying a single line: translating code into another language, or rewriting it while looking at it, is enough.

The only dependable protection is not to look. That is why the line is drawn around the whole project and not only around its source files: a project's documentation is written by the people who wrote its code, describes how that code works, and is one click away from it.

A clean room also gives the project something it wants for its own sake: an emulator that is understood from the hardware up, not inherited.

### What counts as GPL-licensed code

- Anything under the GNU GPL, LGPL or AGPL, in any version.
- In any form: source code, compiled code, generated code, snippets, test programs, test data, and code "translated" into another language.
- If the licence of something is copyleft, mixed or unclear, treat it as GPL.

A **GPL project**, in this policy, is an emulator or a hardware re-implementation with code under such a licence, together with everything published as part of it: repository, documentation, wiki, website, issue tracker and release notes.

### The rules in full

1. **Fresh start.** Nothing is ported, translated, adapted or paraphrased from an existing emulator or from an earlier project.
2. **Nothing GPL in the repository.** Not copied in, not vendored, not linked, not as a dependency, not as a test program or test data.
3. **All emulation code is our own.** Processors, custom chips, CIAs, floppy drive and controller, keyboard, board logic and disk encoding are written here. Third-party code is accepted only for generic purposes (see [Dependencies](#dependencies)).
4. **Do not consult GPL projects: not their code, and not their documentation.** Do not read, search, fetch or quote the source code of a GPL-licensed emulator or hardware re-implementation. Do not use its documentation, wiki, website, issue tracker or release notes as a source for anything that goes into this repository: code, tests, data tables or documents. Comments inside source are part of the source. Material from such a project that turns up in a web search or a pasted snippet is covered as well.
5. **Use only the allowed sources of knowledge.** No emulator's source code is among them, whatever its licence.
   - Published manufacturer documentation: hardware reference manuals, processor manuals, data sheets. Commodore's internal documents, such as chip specifications that were never published, are not used, wherever they are found (decision D65).
   - Schematics.
   - Documentation published by rights holders, for example Cloanto's knowledge base and its list of Kickstart versions.
   - Hardware research published in prose outside GPL projects: articles, books, wiki pages and forum posts that describe how the hardware behaves.
   - Measurements on real machines.
   - Results of test programs.
6. **Do not run GPL emulators for comparison.** Nobody working on Ramona runs a GPL emulator to compare pictures, sound or test results: neither people nor AI, and not even outside the repository as a black box. Test data produced with such an emulator is not used. The owner decided this: it is decision D36 in the [PRD](docs/PRD.md#15-decision-log). Compare against real machines, recordings of them, and the allowed sources.
7. **Record where knowledge came from.** When you implement hardware behaviour that is not obvious, note the source next to it: the document and section, the test, or the measurement. What no allowed source settles is marked `UNDOCUMENTED:`, with the choice that was made.

Ordinary development tools that happen to be GPL-licensed, such as Git or a compiler, are not affected: their code does not enter the repository or the app.

### AI assistants and agents

The policy applies in full to any AI tool used on this project. In particular:

- Never give an AI tool GPL source as context, and never ask it to port, translate or imitate a GPL emulator.
- An AI tool must not open, fetch or search GPL projects while working here: not their repositories, and not their documentation, wikis or websites.
- An AI tool must not ask for network access to the sites of such projects. Where access is blocked, it stays blocked.
- An AI tool must not reproduce such code from memory. Output that follows the structure, names or constants of an existing emulator's implementation is rejected and written again from the allowed sources.
- Whoever submits a change answers for it, however it was produced.

AI agents working in this repository get the same rules as direct instructions in [AGENTS.md](AGENTS.md).

### If you have seen GPL emulator source before

Having read such code in the past does not bar you from contributing, but it puts a duty on you. Do not reproduce it from memory, do not build something "the way that emulator does it", and derive what you write from the allowed sources. If you have worked closely on a particular part of a GPL emulator, leave the matching part of Ramona to someone else, and say so in your pull request.

### Dependencies

Third-party code may be added only when all of these hold:

- It is under a permissive licence: MIT, BSD, Apache-2.0, ISC, zlib or similar.
- It serves a generic purpose such as compression, hashing, WebAssembly bindings, user interface or testing. It never emulates Amiga hardware.
- If any of it ends up in the app, it is listed with its licence in the third-party notices of the app ([web/docs/notices.md](web/docs/notices.md)). Tools that only build or test the app are not in the notices: they are listed with their licences in [web/package-lock.json](web/package-lock.json).

Continuous integration checks the licence of every Rust crate (`cargo deny`, [deny.toml](deny.toml)) and of every npm package in the lockfile ([tools/check_npm_licences.py](tools/check_npm_licences.py)). A licence that is not on their lists fails the build. A version is deployed only from a commit that has passed.

### What you confirm with every contribution

By opening a pull request or pushing a commit you confirm that:

1. The change was written by you, or generated by an AI tool under your direction, and you have the right to submit it under MIT.
2. No part of it is copied, translated or adapted from GPL-licensed code, and no GPL project was consulted to produce it: neither its source code nor its documentation.
3. Any third-party code it adds meets the rules under [Dependencies](#dependencies).
4. Any AI tool involved was used in line with this policy.

### If something slips through

If you suspect that something in this repository derives from GPL-licensed code, or was written with the help of a GPL project's documentation, open an issue or tell the owner. Affected material is removed and written again from the allowed sources. It is not patched up.

## No copyrighted Amiga material

Never add Kickstart ROMs, Workbench disks, games or any other copyrighted Amiga material to this repository, to its tests or to its continuous integration. Tests that need such files run only on the machine of someone who owns them.

The same holds for the AROS ROM. Recognising it when a user imports it is planned; Ramona never includes it.

## Practicalities

- Contributions are accepted under the project's licence, [MIT](LICENSE).
- What the product is, and every decision made so far, is in the [PRD](docs/PRD.md). Read it before proposing scope or design.
