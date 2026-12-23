# Ramona: Product Requirements Document

| | |
|---|---|
| **Product** | Ramona: an Amiga emulator for your web browser |
| **Status** | Draft 1, reviewed with the owner: assumptions and risks have been gone through, and six questions are open (Q3, Q14, Q15, Q16, Q17, Q18) |
| **Date** | 2026-12-18 |
| **Owner** | Repository owner (see `.github/CODEOWNERS`) |
| **Companion documents** | [ROM guide](rom-guide.md) · [Hard disks on the Amiga 1200](hard-disks.md) · [Contributing and clean-room policy](../CONTRIBUTING.md) |

This document records what Ramona is, who it is for, what version 1.0 must do and in what order it gets there. It was produced from a question-and-answer session with the owner on 2026-12-18. Every decision from that session is listed in [section 15](#15-decision-log). The assumptions made while writing it were put to the owner as well and are settled. The open questions are in [section 14](#14-assumptions-and-open-questions).

## Contents

1. [Summary](#1-summary)
2. [Background](#2-background)
3. [Goals, non-goals and principles](#3-goals-non-goals-and-principles)
4. [Users and journeys](#4-users-and-journeys)
5. [Release plan](#5-release-plan)
6. [Functional requirements](#6-functional-requirements)
7. [Non-functional requirements](#7-non-functional-requirements)
8. [Emulation core](#8-emulation-core)
9. [Architecture constraints](#9-architecture-constraints)
10. [Content and legal](#10-content-and-legal)
11. [Definition of done and success measures](#11-definition-of-done-and-success-measures)
12. [Risks](#12-risks)
13. [Family must-play list](#13-family-must-play-list)
14. [Assumptions and open questions](#14-assumptions-and-open-questions)
15. [Decision log](#15-decision-log)
16. [Glossary](#16-glossary)
17. [References](#17-references)

## 1. Summary

Ramona is an Amiga emulator that runs entirely in a web browser. It exists so that the owner, the owner's family and anyone else with their own Amiga software can open a web address and play classic Amiga games: on a Mac first, on an iPad later.

Three properties define the product:

1. **Everything lives on the user's device.** The site is a set of static files. After the first visit the app is stored in the browser; the user imports their own Kickstart ROM and game disk images once; from then on everything works with no network. There is no backend, no account, no telemetry and no third-party request.
2. **Nothing copyrighted is shipped.** No Kickstart ROM and no game is included, hosted or linked. Instead the app makes bringing your own files as painless as it can, with particular care for owners of Cloanto's Amiga Forever.
3. **The emulation core is our own.** It is written from scratch in Rust, compiled to WebAssembly and licensed under MIT. The project is a fresh start under a clean-room rule: no GPL-licensed code is used in this repository in any form, and no GPL-licensed emulator is consulted, by people or by AI assistants.

Version 1.0 emulates the Amiga 500 and the Amiga 1200 and runs games from floppy disk images. It is released in stages: the Amiga 500 first, as public 0.x previews, then the Amiga 1200, which completes 1.0.

## 2. Background

### 2.1 Why this project

The owner wants to play the games they grew up with, together with their family, by opening a web page: no installer, no configuration files, and no dependence on a connection once it is set up. The owner's own measure of success is "a smile on my face when I or other people run old-school games". The project is also wanted for the craft of building it, which is why the emulation core is written here instead of being ported.

### 2.2 What exists today

Amiga emulators already exist, for the desktop and for the browser. This document does not survey them. Under the clean-room rule in [section 8.2](#82-clean-room-rule) they are not a source for this project, and no decision recorded here depends on what they do.

The one existing product that Ramona relies on is [Amiga Forever](https://www.amigaforever.com/), a commercial package from Cloanto with licensed Kickstart ROMs, operating system disks and games. It is the legal source of ROMs that this project points users to.

### 2.3 What Ramona does differently

Ramona is not trying to out-feature existing emulators. Its reasons to exist are:

- **Its own core under a permissive licence.** The core is written from scratch, is licensed under MIT, and covers the Amiga 500 and the Amiga 1200.
- **A product shaped around a family game library**, not around an emulator control panel. The control panel is still there, one switch away.
- **Strictly local and own-files-only**, as a design rule and not as an option.
- **The craft.** The owner wants to build it.

## 3. Goals, non-goals and principles

### 3.1 Goals

| ID | Goal |
|---|---|
| G1 | **Play.** Every title on the family must-play list plays correctly (see [section 11](#11-definition-of-done-and-success-measures)) in Safari and in Chrome on a Mac: A500 titles by 0.9, A1200 titles by 1.0. |
| G2 | **Offline.** After the first load and the import of the user's files, every feature works with no network connection. |
| G3 | **Local only.** User files and data never leave the device unless the user exports them. Nothing is measured or reported. |
| G4 | **Own files, easily.** The app ships no ROM and no game, and an Amiga Forever owner gets from first visit to first game in minutes, guided only by the app. |
| G5 | **No lost progress.** Save states and in-game saves persist, are protected against the browser clearing them as far as the platform allows, and can be exported and imported. |
| G6 | **Own core.** All emulation code is written for this project in Rust under MIT, following the clean-room rule in [section 8.2](#82-clean-room-rule). |
| G7 | **Ready for the iPad.** Nothing built for 1.0 has to be redone to add iPad support afterwards. |
| G8 | **Polish.** A family member can start a game without knowing what a Kickstart is. |

### 3.2 Non-goals for 1.0

Never, by principle:

- Shipping, hosting, downloading or linking to ROMs or games.
- Accounts, cloud synchronisation, any server-side component, analytics or error reporting to a server.
- Fetching game information, cover art or anything else from the network.
- Monetisation.

Decided against for now:

- A bundled replacement ROM. The owner chose own ROMs only. An AROS ROM that a user imports is recognised (ROM-14), but none is shipped.
- User profiles and a child mode. Everybody who uses the same browser shares one library, and the save slots of each game keep people's progress apart (decision D39).

After 1.0, as optional milestones (see [section 5.3](#53-after-10-optional-milestones)):

- Hard-disk content: WHDLoad packages, hard-disk images, RP9 packages with a hard disk.
- More disk formats: DMS, and formats that preserve copy protection, such as IPF.
- Local two-player, CRT shaders, audio tuning controls, drive sounds.
- The iPad as a supported, tested platform, with touch controls.
- A Polish interface.
- Backup and transfer of the whole library.
- Demoscene, Workbench and development use as explicit targets. They may work incidentally before then.
- Other machines (A600, A2000, A3000, A4000, CD32, CDTV), accelerators, faster CPUs, graphics cards, networking, MIDI, printers.

Nice to have, with no time set:

- A timeline of automatic save points, to go back to an earlier moment of play (see [section 5.4](#54-nice-to-have-timeline-of-automatic-save-points)).

Not planned:

- Phones, online multiplayer, achievements, cheats, and exact rewind to any single picture (going back to automatic save points is a nice-to-have, decision D76).

### 3.3 Principles

1. **Games first.** When two wishes compete, the one that gets a family-list game running wins.
2. **Local by construction.** The app has nowhere to send data, so it cannot leak any.
3. **Nothing borrowed.** No copyrighted content is shipped and no code is taken from other emulators.
4. **Authentic by default, comfort on request.** The emulated machine behaves like the real one. Conveniences such as save states, fast loading and assisted disk swaps are layered on top and can be switched off.
5. **No jargon on the main path.** Chipsets, drives and ROM versions appear only in the machine view and in settings.
6. **Fix causes, not titles.** The core never contains a special case for one game.

## 4. Users and journeys

### 4.1 Who it is for

| Persona | Description | Needs |
|---|---|---|
| **Curator** (the owner) | Owns Amiga Forever and a personal collection of disk images. Understands emulators. | Set up ROMs and the library once per computer, tune a game that misbehaves, keep saves safe. |
| **Player** (a family member of any age) | Wants to pick a game by its picture and play, with keyboard, mouse or gamepad. | Never meet the words Kickstart, chipset or drive. Never lose progress. |
| **Visitor** (anyone on the public site) | Has, or is willing to obtain legally, their own ROM and disk images. | An immediate, honest explanation of what is required and why nothing is included. |

### 4.2 Key journeys

**J1. First-time setup (Curator, Visitor)**

1. Open `https://ramona.pieszy.dev`. The app loads, stores itself and confirms that it is ready for offline use.
2. A setup screen explains in two sentences what is needed: a Kickstart ROM and game disk images, both the user's own.
3. The user drops their Amiga Forever `rom` folder, or individual files, onto the page. The app finds the usable ROMs and reports which machines are now available, for example: "Amiga 500: ready. Amiga 1200: needs Kickstart 3.1, file `amiga-os-310-a1200.rom`."
4. The user drops a folder of disk images. Games appear in the library with multi-disk sets grouped.
5. The app asks the browser to keep its storage, shows the answer in plain words and suggests installing the app. In Safari the order of installing and importing is still to be chosen (question Q3).

**J2. Play (Player).** Open the app with or without a network. Click a game. It boots on the right machine. Play. Quit. Next time the game offers "Continue".

**J3. Change disk (Player).** The game asks for disk 2. The app offers it, or inserts it by itself; one key or click at most.

**J4. Save and resume (Player).** Quick save and quick load at any moment. Closing the tab in the middle of a game loses nothing.

**J5. Protect progress (Curator).** Settings, "Export saves", one file. On a new browser or computer: import ROMs and games again, then import that file.

**J6. Machine view (Curator).** Choose a machine, put disks into drives, power on, experiment. Save the setup as a library entry.

**J7. Update (everyone).** A new version arrives in the background and is applied at the next start. Saves are intact.

## 5. Release plan

No calendar dates are set. Stages are ordered by exit criteria.

### 5.1 Stages

| Stage | Public | Delivers | Exit criteria |
|---|---|---|---|
| **M0 Foundations** | No | Repository structure; Rust core crate with a native test runner; web shell skeleton; continuous integration with licence checks; clean-room policy in force; ROM identification data; deployment pipeline to GitHub Pages; a storage test page for Safari (decision D33) | CI is green; policy and ROM guide are in the repository (decision D66) |
| **M1 A500 first light** | No | 68000 CPU, memory map, CIAs, the OCS chipset far enough to produce a picture | CPU passes instruction-level test vectors; Kickstart 1.3 boots to its "insert disk" screen in the browser at full speed |
| **M2 A500 first game** | No | Floppy drive and disk controller, blitter, copper, sprites, audio, keyboard, mouse, joystick | One family-list title is playable from start to finish with sound |
| **0.1 Public preview** | Yes | The app as it stands on 2026-12-22, labelled as a preview: the Amiga 500 and 500 Plus, a first version of the Amiga 1200, and the shell with library, saves, controls and offline use | The repository is public, CI is green and the build is deployed at the public address (decision D78) |
| **0.2, 0.3 and so on** | Yes, as many as needed | New features, and more titles of the family list that are confirmed to play correctly | What is new is described in the app |
| **0.9 A500 Complete** | Yes | All A500 family-list titles; what is still missing of the requirements marked 0.1 and 0.x | All A500 titles on the family list play correctly in Safari and Chrome; every requirement marked 0.1 or 0.x is met; no known bug that loses data; the two-week Safari storage test, run at the public address, is finished and Q3 is decided (decision D78) |
| **M3 A1200 first light** | No; may overlap 0.x | 68EC020 CPU, AGA chipset, A1200 board logic | CPU passes 68020 test vectors; Kickstart 3.1 boots to its "insert disk" screen at full speed |
| **1.0** | Yes | Amiga 1200 preset; all A1200 family-list titles; everything marked 1.0 | The whole family list plays correctly in both browsers; every Must requirement is met; the save-state compatibility promise (SAVE-5) starts |

### 5.2 The public address and version numbers

The public address serves a short project page: what Ramona is, its status, and links to the app, the repository and the ROM guide. The app is under `/app/` and is labelled as a preview until 1.0. Test pages, such as the Safari storage test, sit under their own paths (decision D44). When the app itself takes the address is open (question Q18).

Every deployed version has a number of its own (decision D78):

- **The last number** rises for corrections: 0.1.1.
- **The middle number** rises for new features: 0.2.0. It also marks the stage 0.9.
- **1.0.0** is the stage 1.0.

A version is deployed from one commit, which is tagged with it, for example `v0.1.0`.

### 5.3 After 1.0: optional milestones

The owner's instruction is that everything beyond playing classic games goes into optional milestones. Hard-disk games come first, as the owner said. The order of the others is decided when 1.0 ships (decision D43): the list is not ranked.

**First: hard-disk games.** Hard-disk emulation, WHDLoad packages and import of Amiga Forever RP9 packages whose titles are on a hard disk.

How this could be done on the Amiga 1200 with the allowed sources alone is worked out in [Hard disks on the Amiga 1200](hard-disks.md) (decision D75). In short:

- **How the disk is connected.** The recommended way is an expansion board of our own, with a boot ROM written for this project: Commodore's published manuals describe everything it needs. The IDE port of the real machine would let Kickstart's own driver do the work, but no allowed source has been found for the addresses and interrupt registers of its gate array (question Q17, risk R14).
- **Precondition.** Fast memory for the Amiga 1200 (MACH-7, in 1.0). It is needed by many WHDLoad games, and shares its mechanism, autoconfig, with the board.
- **Order.** The board with the native runner first, then storage and import of HDF files, then RP9 packages, then WHDLoad packages.
- **Done when** a hard-disk image of the owner's starts from the library, what is written to it is kept, an RP9 package with a hard disk starts with one click, and an agreed list of WHDLoad games plays correctly.

The others, in no particular order:

- **Polish interface.** Brought forward: the owner asked for it before 1.0 (decision D68), so it is no longer an optional milestone.
- **iPad.** Touch controls (on-screen joystick and keyboard), Home Screen installation flow, iPadOS Safari as a release-gating platform.
- **Local two-player.** Second joystick or gamepad, second mouse.
- **CRT look and sound.** Scanline and CRT shader, audio filter and stereo-separation controls, drive sounds.
- **Full backup and transfer.** One file with the whole library (ROMs, games, saves, settings) for moving to another device.
- **More disk formats.** DMS, and IPF and other preservation formats for original disks with copy protection.
- **Demoscene and music.** Accuracy work driven by demos; module playback.
- **Workbench and applications.** Hard-disk images, exchanging files with the host.
- **Development tools.** Run an executable directly, debugger, serial log.
- **CD32 pad.** The seven-button pad of the CD32 as a further device for a port, for the A1200 games that read it (decision D73). How it sends its buttons has to come from an allowed source, which is still to be found.
- **Analogue joystick.** A proportional joystick as a further device for a port, for the few games that read one (decision D73). A stick of a gamepad passes its position on directly, with a range the user can adjust. The core already models the analogue inputs of the ports.
- **More machines.** A600, CD32 and others.

### 5.4 Nice to have: timeline of automatic save points

The owner would like to have this, but no time is set for it: it belongs to no stage and no milestone, and no release waits for it (decision D76). It gets requirement IDs and a stage when it is taken up.

While a game runs, Ramona makes save points by itself. A bar in the overlay shows them along the time played, and the player goes back by dragging along it, without having made quick saves by hand.

- **Save points.** One every 10 seconds of play, thinned out with age: one every 30 seconds after 2 minutes, and one every 2 minutes after 10 minutes. That is about 55 points for the first hour. These are starting values, to be tuned with real games. Making a point must not disturb picture or sound.
- **Going back.** While the player drags, the game is paused and only the small pictures of the points are shown. The machine changes only on "Continue from here".
- **Marks.** The bar marks disk swaps, writes to a disk (often a save made inside the game) and quick saves.
- **Keeping a point.** "Keep" turns a point into an ordinary slot (SAVE-2).
- **Later points.** When the player goes back and plays on, the points after that moment are dropped. The moment the player left stays on the bar as a marked point.
- **Disks.** Going back takes the disks back as well, as with every save state (decision D59), so saves made inside the game after that moment are undone. The app asks once, on "Continue from here", and only if what is stored for a disk would change.
- **After closing the game.** The timeline is still there next time, with fewer points: recent points are held in memory only, and the sparser ones are stored, up to a size limit per game. They count as saves on the storage screen (DATA-6). The export of saves (DATA-4) leaves them out, except those kept as slots.

What is known of the cost: in a native build, on a synthetic test of an Amiga 500, saving a state took 0.6 ms, or 1.8 ms with ten changed disk tracks, of the 20 ms a picture lasts. A state took 176 KB, and 1.1 MB when memory held nothing that packs, so an hour needs about 60 MB at that size. An Amiga 1200 is estimated at twice that. Browsers and real games have not been measured, and that comes first if the idea is taken up.

## 6. Functional requirements

### 6.1 Conventions

- **Priority.** *Must*: the stage cannot ship without it. *Should*: expected, and may slip only with the owner's agreement. *Could*: welcome if cheap.
- **By.** The stage in which the requirement has to be present: `M0`, `0.1`, `0.x` or `1.0`. What is marked `0.1` or `0.x` is met by 0.9 at the latest (decision D78).
- Requirements describe behaviour, not implementation.
- IDs are not reused. A requirement that was dropped leaves a gap in the numbering.

### 6.2 Emulated machines

| ID | Requirement | Priority | By |
|---|---|---|---|
| MACH-1 | **Amiga 500 preset**: 68000 CPU, OCS chipset, 512 KB chip memory plus 512 KB slow memory, Kickstart 1.3, PAL. | Must | 0.1 |
| MACH-2 | **Amiga 1200 preset**: 68EC020 CPU, AGA chipset, 2 MB chip memory, Kickstart 3.1 (3.0 accepted), PAL. | Must | 1.0 |
| MACH-3 | **Amiga 500 Plus preset**: 68000 CPU, ECS chipset, 1 MB chip memory, Kickstart 2.04. For titles that need more chip memory or Kickstart 2; also the natural step from OCS towards AGA. | Should | 0.x |
| MACH-4 | Each machine has its internal floppy drive (DF0) and up to three external drives (DF1 to DF3), each of which can be switched on or off. | Must | 0.1 |
| MACH-5 | The emulated machine runs at the speed of the real one (PAL: 50 pictures per second), unless the user asks for more (requirement PLAY-10). | Must | 0.1 |
| MACH-6 | Behaviour is deterministic: the same ROM, disks and input always give the same result. | Must | 0.1 |
| MACH-7 | Memory can be changed per game as an advanced option: A500 without the slow-memory expansion; A1200 with 4 or 8 MB of fast memory added. | Should | 1.0 |
| MACH-8 | NTSC timing can be selected per game. | Should | 1.0 |

### 6.3 Kickstart ROMs

The owner's decision is own ROMs only, on the condition that the app tells users exactly which files to supply, because an Amiga Forever installation contains many files in many folders. The companion [ROM guide](rom-guide.md) carries the details.

| ID | Requirement | Priority | By |
|---|---|---|---|
| ROM-1 | The app ships with no ROM. Until a usable ROM is present it explains what a Kickstart ROM is, that it is copyrighted and has to be the user's own, and where one can come from (Amiga Forever, reading it out of a real machine, or the free AROS ROM as a substitute). It says that Ramona does not judge whether a given use of a ROM is covered by its licence, and that this is for the user to check, for example in the Amiga Forever licence agreement. It never links to unlicensed downloads. | Must | 0.1 |
| ROM-2 | ROMs are imported with a file picker (several files at once) or by dragging files or whole folders onto the app. The user can drop an entire Amiga Forever `rom` folder: the app examines everything, keeps what it recognises and reports what it left out. Encoded ROM files are not used: the app does not decode them, and the report says which files are encoded. | Must | 0.1 |
| ROM-3 | ROMs are identified by their content: the SHA-1 checksum of the file is compared with a built-in table of known Kickstart images. The file name and the Amiga Forever edition play no part. Each recognised ROM is shown with a plain name such as "Kickstart 1.3 (34.5) for Amiga 500". | Must | 0.1 |
| ROM-5 | A ROM status screen lists every machine preset with the Kickstart it needs and whether that is present. For a missing ROM it gives the exact Amiga Forever file name and the folder to look in. | Must | 0.1 |
| ROM-6 | The built-in table covers every ROM in the "which goes with which" table of the ROM guide, including the variants distributed with Amiga Forever. | Must | 0.1 for A500 ROMs, 1.0 for A1200 ROMs |
| ROM-7 | Starting a game whose machine lacks a ROM leads to the ROM status screen with the missing item highlighted, never to a black screen. | Must | 0.1 |
| ROM-8 | Imported ROMs are kept only in the browser's local storage, can be listed and deleted, and are never part of any export. | Must | 0.1 |
| ROM-9 | The ROM guide is readable inside the app without a network and stays in step with the built-in table. | Must | 0.1 |
| ROM-10 | A different Kickstart can be chosen per game from the imported ROMs, for example Kickstart 1.2 for an early title. | Should | 0.x |
| ROM-11 | Any other ROM may be used at the user's own discretion. A file that looks like a ROM but is not in the table is reported as unrecognised, with its size and SHA-1 checksum, and can still be chosen from the machine view. | Must | 0.x |
| ROM-12 | Common faulty images are detected and explained: wrong size, swapped bytes, the same data repeated. | Could | 1.0 |
| ROM-14 | An AROS ROM that the user imports is recognised from its content and shown by name. It comes as two files, a main ROM and an extension ROM, and the app keeps them together. The user can choose it for a machine at their own discretion. It is never bundled with the app. No compatibility is promised for it: games are tested with the original Kickstarts, and the AROS manual asks for a larger machine than the standard presets. | Must | 1.0 |

### 6.4 Games: import and library

| ID | Requirement | Priority | By |
|---|---|---|---|
| LIB-1 | Game disk images are imported with a file picker (several files at once) or by dragging files or folders onto the app. Supported: ADF, ADZ (compressed ADF), ZIP archives containing ADF files, and RP9 packages with floppy disks (LIB-17). | Must | 0.1 |
| LIB-2 | Imported files are copied into local storage. The originals are not needed again. Identical files are stored once. | Must | 0.1 |
| LIB-3 | The import reports what was added, what was skipped and why (not a disk image, unsupported format, damaged archive). | Must | 0.1 |
| LIB-4 | The disks of one game form a single library entry. The user can merge entries, split them and reorder disks by hand. | Must | 0.1 |
| LIB-5 | Disks are grouped into games automatically, from file-name conventions such as "Disk 1 of 3" and from arriving in the same archive or folder. | Must | 0.x |
| LIB-6 | The title of a game is derived from its file names with the usual naming clutter removed, and can be edited. | Must | 0.1 |
| LIB-7 | Library view: a grid of games with picture and title, with search, and sorting by name and by last played. | Must | 0.1 |
| LIB-8 | One click starts a game on its remembered machine with its remembered settings and the first disk in DF0. | Must | 0.1 |
| LIB-9 | Settings are remembered per game: machine preset, Kickstart choice, drives, controls, video standard, fast loading. | Must | 0.1 |
| LIB-10 | A game can be removed, after confirmation. The user chooses whether its saves go too. | Must | 0.1 |
| LIB-11 | No information about games is fetched from the network. | Must | 0.1 |
| LIB-12 | The picture of a game is a screenshot taken automatically during the user's own play. Before the first session a neutral placeholder is shown. The user can choose a different moment. | Must | 0.x |
| LIB-13 | A new game starts on the Amiga 500 preset, or on the Amiga 1200 preset when its file name carries an AGA marker. If a game fails to start, "try another machine" offers the other presets. | Should | 1.0 |
| LIB-15 | Favourites, and a free-text note per game, for example "F1 starts a one-player game". | Could | 1.0 |
| LIB-16 | A cover picture chosen by the user from a local file. | Could | 1.0 |
| LIB-17 | An RP9 package of Amiga Forever becomes one game: its floppy disks in the order of the package, and, where the package has them, its title, its machine (model, Kickstart and television standard) and its picture. A title that comes on a hard disk or a CD is left out, and the report says so (decision D74). | Should | 0.x |

### 6.5 Floppy disks

"Smart disk handling" is one of the two comforts the owner made mandatory for 1.0.

| ID | Requirement | Priority | By |
|---|---|---|---|
| DISK-1 | Standard double-density disk images (880 KB) are read and written through emulated drive mechanics and the disk controller, so that games with their own loading routines work, not only disks in the operating system's format. | Must | 0.1 |
| DISK-2 | Quick swap: while a game runs, any disk of its set can be put into a drive with one click or one keyboard shortcut. | Must | 0.1 |
| DISK-3 | Writes are kept: whatever a game writes to a disk is still there after the app is closed. The imported image itself is never changed; changes are stored beside it, and "restore original disk" discards them. | Must | 0.1 |
| DISK-4 | Drive activity is visible during play without covering the picture. | Must | 0.1 |
| DISK-5 | Fast loading: an option per game that shortens floppy loading times. It can be switched off for titles that depend on real drive timing. | Must | 0.x |
| DISK-6 | A blank save disk can be created and added to a game's disk set, for games that ask for a separate disk to save on. | Must | 0.x |
| DISK-7 | Assisted swap: when a game is evidently waiting for a different disk, the app offers the likely one or inserts it by itself. The user can always override it, and the app never swaps while a disk is being written. | Should | 0.x |
| DISK-8 | Multi-drive start: a game can be set to begin with its disks spread across the enabled drives. | Should | 0.x |
| DISK-9 | Write protection can be switched per disk. | Should | 0.x |
| DISK-10 | A changed disk can be saved to a file as a standard ADF. | Should | 0.x |

### 6.6 Playing: session, picture, sound

| ID | Requirement | Priority | By |
|---|---|---|---|
| PLAY-1 | Session controls: pause and resume, reset, quit to the library. | Must | 0.1 |
| PLAY-2 | Full-screen mode. | Must | 0.1 |
| PLAY-3 | The picture is scaled to fit, with the right aspect ratio and crisp pixels. An option shows the border area that is normally cropped. | Must | 0.1 |
| PLAY-4 | Sound: four-channel stereo without dropouts, with volume and mute. | Must | 0.1 |
| PLAY-5 | When the tab or window is hidden the session pauses and goes silent; it continues when the user returns. This can be switched off. | Must | 0.1 |
| PLAY-6 | A small overlay gives access to pause, save and load state, disk swap, full screen, mute and settings. It hides itself during play. | Must | 0.1 |
| PLAY-7 | High-resolution and interlaced screen modes are displayed correctly. | Must | 0.x |
| PLAY-8 | A "controls" overlay shows how the current game is controlled: which keys or gamepad buttons act as joystick, mouse and special Amiga keys. | Should | 0.x |
| PLAY-9 | A screenshot can be saved to a local file. | Could | 1.0 |
| PLAY-10 | On request, the machine that is on runs at twice or four times its speed, without sound, for long loading and waiting. Every start, and every game that is continued, is at the speed of the real machine, and the choice is not kept (decision D69). | Could | 0.x |

### 6.7 Input

| ID | Requirement | Priority | By |
|---|---|---|---|
| IN-1 | Keyboard: every key of the Amiga keyboard can be produced from a Mac keyboard. The default mapping follows key positions and is shown in the app, with the key names of the user's platform. | Must | 0.1 |
| IN-2 | Keys and combinations that the browser or macOS keeps for itself have a substitute, either another shortcut or an on-screen button. This covers the two Amiga keys, Help, the function keys, the keyboard reset and Esc. An Esc that releases the mouse or leaves full screen does not reach the game. | Must | 0.1 |
| IN-3 | Mouse: while playing, the pointer is captured so that movement is relative, with left and right buttons. A documented key releases it. Mice and trackpads both work. | Must | 0.1 |
| IN-4 | Joystick from the keyboard: direction keys and fire, with a layout the user can change. | Must | 0.1 |
| IN-5 | Sensible defaults need no setup: mouse in port 1, joystick in port 2, both active at once. | Must | 0.1 |
| IN-6 | Joystick from a gamepad: standard controllers are recognised when connected, including during a game. Directional pad or stick for directions, a button for fire. | Must | 0.x |
| IN-7 | Controls can be set per game: what is connected to each of the two ports, the control profile of each (IN-12), and an option to put "up" on a button for platform games. A button of a gamepad can also press a key of the Amiga keyboard, for example F1 or Space. The start button stays with the overlay (IN-9). | Should | 0.x |
| IN-8 | A second fire button is supported. | Should | 0.x |
| IN-9 | A game can be played without the keyboard: the start button of a gamepad opens the overlay and leads back from it, and while the overlay has the focus the gamepad moves between its controls, chooses and goes back. Presses that begin in the overlay never reach the machine (decision D70). | Should | 0.x |
| IN-10 | The right stick of a gamepad moves the mouse, and two buttons, the triggers to begin with, are its buttons. The stick can be switched off per game. | Should | 0.x |
| IN-11 | With a PlayStation controller connected, its buttons are named as the controller names them, in the settings and in "Controls". | Could | 0.x |
| IN-12 | Control profiles: a named set of assignments that can be used for several games. A profile says what each button, the directional pad and each stick of a gamepad does: a direction or fire button of the joystick in either port, movement or a button of the mouse, a key of the Amiga keyboard, or nothing. It also says how fast a stick moves the mouse, which keys of the user's keyboard act as the joystick, and which keys stand for another key of the Amiga. A few profiles come ready-made, and the user can copy, change, name and delete their own. Profiles are made and changed on a view of their own in the main menu, "Profiles". One profile is the default for the keyboard and for each type of controller, and each port of a game can use another (decision D73). | Should | 0.x |
| IN-13 | A profile can split one gamepad into two joysticks, for example the left stick and L1 for port 1 and the right stick and R1 for port 2. The mouse is then not connected. Like two joysticks in general, this is not advertised before the two-player milestone (decision D60). | Could | 0.x |

### 6.8 Save states and progress

Save states are the other comfort the owner made mandatory for 1.0.

| ID | Requirement | Priority | By |
|---|---|---|---|
| SAVE-1 | The complete state of the machine can be saved at any moment and restored later. Quick save and quick load work by shortcut and from the overlay. | Must | 0.x |
| SAVE-2 | Each game has several slots, each with time and picture. Slots can be deleted. | Must | 0.x |
| SAVE-3 | Resume: on leaving a game (quitting, closing or hiding the tab) a resume point is stored automatically. Starting the game again offers "Continue" and "Start from the beginning". | Must | 0.x |
| SAVE-4 | A save state refers to its ROM and disk images by checksum and does not contain them. Restoring when a ROM or disk is missing gives a clear message that names what is missing. | Must | 0.x |
| SAVE-5 | Save states from older versions of the app keep working. From 1.0 this is a promise: every later version loads states made by 1.0 or newer. During 0.x it is best effort, and a state that cannot be loaded is reported and never loaded wrongly. | Must | 1.0 |
| SAVE-6 | Help explains that saves made inside a game on its disk are the long-lived form of progress, and how they differ from save states. | Should | 0.x |
| SAVE-7 | Loading a state can be undone once. | Should | 1.0 |

Save states must not ship before saves can be exported (DATA-4): the two arrive in the same release.

### 6.9 Machine view

The owner chose to have both a library and a machine view, each one switch away from the other.

| ID | Requirement | Priority | By |
|---|---|---|---|
| ADV-1 | A second main view shows the machine itself: preset, Kickstart, memory options, video standard and the drives DF0 to DF3. The user can switch between it and the library at any time. | Must | 0.1 |
| ADV-2 | Disks are inserted and ejected per drive, taken from the library or from a local file. A disk inserted from a file is stored locally like any import. | Must | 0.1 |
| ADV-3 | Power on, power off and reset. The machine can run without a disk, showing Kickstart's own screen, which doubles as the check that a ROM works. | Must | 0.1 |
| ADV-4 | A session started from the library can be inspected and changed in the machine view while it runs. | Should | 0.x |
| ADV-5 | The current setup can be saved as a new library entry. | Should | 0.x |

### 6.10 Offline use and installation

| ID | Requirement | Priority | By |
|---|---|---|---|
| OFF-1 | After the first successful load the complete app is stored on the device: interface, emulation core, help and ROM guide. Every feature works with no network. Nothing is fetched later on demand. | Must | 0.1 |
| OFF-2 | The app says when it is ready for offline use, and says so if storing itself failed or is incomplete. | Must | 0.1 |
| OFF-3 | With no network the app starts from its address or bookmark in the same browser, and from its icon when installed. | Must | 0.1 |
| OFF-4 | While running, the app contacts only its own address, and only to fetch its own files. There are no third-party requests of any kind: no fonts, scripts or analytics from elsewhere. A content security policy enforces this. | Must | 0.1 |
| OFF-5 | The app works on a static host that cannot set HTTP response headers, which is the case for GitHub Pages. A browser feature that normally needs special headers is obtained another way or has a fallback. | Must | 0.1 |
| OFF-6 | The app can be installed: through Chrome's install flow and through "Add to Dock" in Safari. Installing is optional. | Must | 0.x |
| OFF-7 | The first load transfers no more than 5 MB. | Should | 0.1 |

### 6.11 Storage and data safety

The owner chose "protect and export saves": ask for persistent storage, show a clear status, encourage installation, and provide export and import of saves and save states.

| ID | Requirement | Priority | By |
|---|---|---|---|
| DATA-1 | After the first import the app asks the browser to keep its storage permanently and shows the answer in plain words: protected, or not protected and what that means. | Must | 0.1 |
| DATA-2 | Saving never damages existing data. An interrupted write (crash, closed tab, empty battery) leaves the previous version intact. | Must | 0.1 |
| DATA-3 | User data leaves the device only through an export that the user starts. | Must | 0.1 |
| DATA-4 | Export saves: one file containing save states, resume points, disk changes and save disks, for all games or for one. It contains no ROM and no imported game image. | Must | 0.x |
| DATA-5 | Import saves: each item is matched to its game by checksum. Items whose game is not in the library are listed and kept until that game is imported. | Must | 0.x |
| DATA-6 | Storage screen: space used and space available, divided into ROMs, games and saves. Items can be deleted from here. | Must | 0.x |
| DATA-7 | When storage is not protected, the app recommends installing it and gives the reason in one sentence. | Must | 0.x |
| DATA-8 | The export format is documented and carries a version number. Saves that live on a disk are stored in it as ordinary ADF data where possible, so that other emulators can use them. | Should | 0.x |
| DATA-9 | A reminder appears when saves newer than the last export have built up. It can be switched off. | Should | 1.0 |
| DATA-10 | If stored data has gone missing, for example because the browser cleared it, the app says what is missing and how to bring it back, instead of failing silently. | Should | 1.0 |

**Safari.** WebKit documents that a web app added to the Dock does not receive what the site stored in a Safari tab: only cookies are copied. ROMs and games imported in a tab would have to be imported again in the Dock app. How Ramona deals with this, and with Safari's seven-day rule (risk R3), is chosen after the test in M0 (question Q3, decision D33). DATA-1 and DATA-7 are revised then.

### 6.12 Updates

| ID | Requirement | Priority | By |
|---|---|---|---|
| UPD-1 | When a network is available the app looks for a newer version in the background. An update is applied at the next start or when the user agrees, never during a running game. | Must | 0.1 |
| UPD-2 | An update keeps all user data. Stored data is converted when its format changes, and a failed conversion leaves the old data untouched. | Must | 0.1 |
| UPD-3 | The app shows which version is running and what changed in it, readable offline. Versions before 1.0 are labelled as previews. | Must | 0.1 |

### 6.13 Help and documentation

| ID | Requirement | Priority | By |
|---|---|---|---|
| DOC-1 | An "About" screen shows the licence, third-party notices, the version, and a statement that the project is not affiliated with the owners of the Amiga trademarks, with Cloanto or with Hyperion Entertainment. | Must | 0.1 |
| DOC-2 | The repository publishes the clean-room rule in `README.md`, `CONTRIBUTING.md` and `AGENTS.md`, and the [ROM guide](rom-guide.md). | Must | M0 |
| DOC-3 | Help inside the app, readable offline: getting started, ROM guide, importing games, controls and keyboard map, saving, troubleshooting, legal notes. | Must | 0.x |
| DOC-4 | The saves export format is described in the repository. | Should | 0.x |
| DOC-5 | Help explains the Amiga to people who never used one: the machines Ramona has, their lights, switches and ports, ROMs, Kickstart, Workbench and disk images, the keyboards, peripherals, the chipsets, a short history, and further reading from public sources. | Should | 0.x |
| DOC-6 | Key combinations in the page's text are shown as keycaps, with the symbols of the Mac's modifier keys on a Mac. The emulated Amiga's keys are not changed. | Should | 0.x |
| DOC-7 | The interface, Help, the ROM guide and the project page are in English and Polish (decision D68). | Should | 0.x |

## 7. Non-functional requirements

### 7.1 Platforms

| Tier | Platforms | Meaning |
|---|---|---|
| **1: release-gating** | macOS with Safari and with Chrome, the current and the previous major version of each | A release ships only when the family list passes here |
| **2: designed for** | iPadOS Safari | Not tested for 1.0, but 1.0 must not stand in its way; see the rules below |
| **3: best effort** | Other Chromium browsers; Chrome and Edge on Windows, Linux and ChromeOS; Firefox; Android tablets | Built on web standards, so expected to work; problems are fixed when cheap |
| **Unsupported** | Phones | Not blocked, not designed for |

No particular Mac is named as the reference device: the app runs in the browser, and the browsers are what tier 1 names (decision D29). Hardware matters in one respect only, which is speed. The targets in section 7.2 apply to Macs with Apple silicon (decision D37). Intel Macs are best effort: the app works the same there, with no promise of full speed.

**iPad readiness rules.** These apply to all work for 1.0:

1. Safari on the Mac is tier 1, so Apple's browser engine is exercised from the first release.
2. The shell works from 1024 × 768 upwards, never depends on hovering, and its controls are large enough for touch.
3. No feature depends on a browser capability that iPadOS Safari lacks unless a fallback exists. The capabilities to check are pointer capture, full keyboard capture and direct access to folders.
4. There is performance headroom: see section 7.2.
5. Storage is designed around Safari's rules, not Chrome's: see risk R3.
6. The resume point (SAVE-3) is written whenever the app moves to the background, because tablets end background tabs without warning.

### 7.2 Performance

These numbers are guides that steer the work. At M2 they are measured, and corrected numbers are put to the owner to confirm (decision D45). All apply to a Mac with Apple silicon (decision D37).

| Aspect | Target |
|---|---|
| Emulation speed | 100% of real speed on both presets in both tier-1 browsers, for sessions of an hour or more |
| Headroom | The A500 preset needs at most half of one processor core, the A1200 preset at most three quarters |
| Picture | No dropped or repeated emulated pictures beyond what the display makes unavoidable (50 Hz content on a 60 Hz screen) |
| Sound | No audible dropouts; delay of at most 100 ms |
| Input | A key, button or mouse movement reaches the emulated machine within one emulated picture (20 ms) |
| App start | The library is usable within 2 seconds when started offline |
| Game start | The emulated machine begins to boot within 1 second of the click |
| Save state | Saving takes at most 0.3 seconds and loading at most 0.5 seconds as the user experiences them |
| Import | 100 disk images in at most 30 seconds |
| Memory | A running session stays below 512 MB |
| Idle | An open, idle library uses no measurable processor time; a hidden tab runs no emulation |

### 7.3 Privacy and security

- No telemetry, no analytics, no crash or error reports, no cookies, no third-party requests (OFF-4, decision D38).
- User files are processed only in the browser.
- Imported files are untrusted input. Every reader of archives, compressed images, disk images, ROMs, save states and export files is written in memory-safe code, limits the sizes it accepts and is covered by fuzz tests.
- Software running inside the emulated machine cannot reach files on the host, the network or the data of other sites.
- The public address `https://ramona.pieszy.dev` is permanent: see risk R10.

### 7.4 Reliability

- Data integrity as in DATA-2 and UPD-2.
- If the core fails during play, the app stays usable and offers to continue from the last resume point.
- Every release is tested for upgrading from the previous release with data in place.

### 7.5 Accessibility and language

- The shell can be operated by keyboard alone, shows where the focus is, labels its controls for screen readers, keeps adequate contrast and honours the system's reduced-motion setting. The emulated screen is a picture and is not accessible to assistive technology.
- Every control assignment can be changed (IN-7), which also serves players who cannot use the defaults.
- Help notes that old games can contain flashing images.
- The interface is in English and Polish (decision D68). The language follows the browser's languages, and a switch at the foot of every page changes it at once and is remembered. Interface texts are kept apart from code, and every document the app shows exists in both languages, with the same sections, so that addresses into Help lead to the same place in each.

### 7.6 Diagnostics

Because nothing is reported automatically, the app offers "Copy diagnostics": a text with the app version, browser, settings and recent log entries, which the user can paste into an issue. It contains no ROM or game data.

## 8. Emulation core

### 8.1 Constraints

| ID | Constraint |
|---|---|
| C1 | **Language.** The core is written in Rust. The same code builds to WebAssembly for the app and to a native library with a command-line runner for tests. |
| C2 | **Licence.** MIT, like the rest of the repository. Third-party code may only be under a permissive licence (MIT, BSD, Apache-2.0, ISC, zlib or similar). CI checks the licence of every dependency. |
| C3 | **Boundary.** The core is a self-contained library that knows nothing about browsers. The shell uses it through one documented interface: supply ROM and disks, send input, advance time, receive picture and sound, save and restore state, read drive status. |
| C4 | **Determinism.** As MACH-6. Tests, save states and reproducible bug reports depend on it. |
| C5 | **State.** Saving and restoring the complete machine state is built in from M1, with a version number. |
| C6 | **No special cases for titles.** The core never changes its behaviour according to which game is running. Per-game configuration (preset, Kickstart, memory, video standard) is allowed and belongs to the library. |
| C7 | **Stock speed.** The core emulates the machines as built. Faster processors and run-time code translation are out of scope. |

### 8.2 Clean-room rule

The owner's instructions, given on 2026-12-18: *this code should be a fresh start, clean room, for AI and all, and no GPL-licensed code may be used in this repo*, and later the same day: *no GPL may be consulted for coding*. The binding text is in [CONTRIBUTING.md](../CONTRIBUTING.md); AI agents are bound to it through [AGENTS.md](../AGENTS.md). In summary:

1. **Fresh start.** Everything in this repository is written for this project. Nothing is ported, translated or adapted from an existing emulator.
2. **No GPL code.** No code under the GPL, LGPL or AGPL, in any version, enters the repository in any form: not copied, adapted, translated, vendored or linked, and not as a test program or test data.
3. **All emulation is our own.** Processors, custom chips, CIAs, floppy drive and controller, keyboard, board logic and disk encoding are written here. Third-party code serves only generic purposes such as compression, hashing, WebAssembly bindings, interface and testing tools.
4. **No consulting of GPL projects.** GPL-licensed emulators and hardware re-implementations are not a source for anything in this repository: neither their source code nor their documentation, wikis, websites, issue trackers or release notes. A licence that is copyleft, mixed or unclear counts as GPL.
5. **Where knowledge comes from.** Only from manufacturer documentation (hardware reference manuals, processor manuals, data sheets), schematics, documentation published by rights holders such as Cloanto, hardware research published in prose outside GPL projects, measurements on real machines, and the results of test programs. No emulator's source code is among these sources, whatever its licence. Neither are Commodore's internal documents (decision D65).
6. **Comparison.** Results are compared with the sources in point 5, with our own tests and with how the games are remembered. The owner has no real Amiga (decision D50), so measurements on real machines count when others provide them. GPL emulators are never run for comparison, neither by people nor by AI, not even as black boxes outside the repository. No data produced with one is used (decision D36).
7. **For AI and all.** The rule binds AI assistants and agents exactly as it binds people. An assistant is never pointed at a GPL project or asked to reproduce one. It does not fetch or search such projects and does not ask for network access to them. The person who submits a change answers for it.
8. **Recorded origin.** Hardware behaviour that is not obvious is implemented with a note of where the knowledge came from.
9. **Who writes the core.** The emulation core takes no outside code: it is written only by the owner and the owner's AI assistants (decision D57).

### 8.3 Accuracy

The family list is the gate, not exactness for its own sake. Still, many titles depend on exact timing, and adding exactness later costs more than starting with it. The core therefore models time at the level of single bus cycles and of the chipset's fixed memory-access slots from M1 onwards.

### 8.4 Verification

| Level | What is checked | Where it runs |
|---|---|---|
| Processor | Each instruction of the 68000 and the 68020 against instruction-level test vectors, including bus timing for the 68000. Published vectors are used only where their licence is permissive and their origin fits the clean-room rule; otherwise vectors are produced for this project | Public CI |
| Chips | Test programs written for this project, run on a small test ROM of our own | Public CI |
| System | Kickstart start-up and hardware diagnostics, using the owner's ROMs | Locally only |
| Games | The family list: the checks of section 11.1 for each release, plus automated comparison of picture and sound, up to the title screen, with earlier accepted runs of our own core | Locally only |
| App | The shell in both tier-1 browser engines: offline start, import, save and restore, update with data conversion | Public CI |
| Speed | Benchmarks of the core, tracked for every change | Public CI |

Public CI never needs and never contains a copyrighted ROM or game. Whatever needs them runs on the owner's machine.

No real Amiga is at hand to confirm what the test programs should show (decision D50). Their expected results are derived from manufacturer documentation and carry a note of the source. A result measured on a real machine, when someone provides one, takes precedence.

## 9. Architecture constraints

This section fixes only what the product depends on. The design is a separate piece of work.

```mermaid
flowchart LR
  subgraph Host["Static host: GitHub Pages at ramona.pieszy.dev"]
    files["App files: HTML, JavaScript, WebAssembly, help"]
  end
  subgraph Device["The user's browser"]
    cache["Stored copy of the app"]
    shell["Shell: library, machine view, settings"]
    core["Emulation core: Rust compiled to WebAssembly"]
    store[("Local storage: ROMs, games, saves, settings")]
  end
  own["The user's own files: ROMs and disk images"]
  saves["Saves export file"]
  files -- "first load and updates only" --> cache
  cache --> shell
  shell <--> core
  shell <--> store
  own -- "import" --> shell
  shell -- "export and import" --> saves
```

| ID | Constraint |
|---|---|
| A1 | **Static files only.** There is no server-side code. The public instance is GitHub Pages under the custom domain `ramona.pieszy.dev`, served over HTTPS. |
| A2 | **Any static host.** The build is a plain folder that works on any static host, so forks and private copies are possible. A copy at another address has its own, separate storage. |
| A3 | **No reliance on response headers.** As OFF-5. |
| A4 | **Whole-app updates.** A version is stored completely or not at all; the app never runs a mixture of two versions. |
| A5 | **Responsive shell.** Emulation does not block the interface. |
| A6 | **Storage inside the browser.** All user data is in storage that belongs to the app's address. Large items are not held in memory until they are needed. |
| A7 | **Room to grow.** Nothing in 1.0 may rule out hard-disk controllers, further machines or a touch interface. |

GitHub Pages limits that matter: a published site of at most 1 GB, a soft limit of 100 GB of traffic per month, and no custom response headers. The app is a few megabytes and hosts no user content, so the limits are far away.

## 10. Content and legal

This section states the project's position. It is not legal advice.

- **Kickstart ROMs and Workbench.** They are copyrighted and may be distributed only under licence. Rights are held by several parties, among them Amiga Corporation, Cloanto and Hyperion Entertainment. Ramona ships none of this and works with what the user owns. The route it recommends is Amiga Forever.
- **Amiga Forever's licence.** Cloanto states that use of its ROM and operating system files outside Amiga Forever is subject to the applicable licence, and describes its licence agreement as allowing emulation use on two systems where the software is installed. Ramona does not judge whether a given use is covered. The setup screen and the ROM guide tell users to check their agreement (decision D24).
- **AROS.** The AROS ROM is published by the AROS project under the AROS Public License. Ramona recognises it when a user imports it and never bundles it (decision D25), so the licence's conditions for passing the ROM on do not arise for this project.
- **Documentation only.** What Ramona adds is documentation of which file is what, in Amiga Forever and in AROS. It is written in the project's own words from facts that the rights holders publish themselves, and it names its sources. Ramona distributes no ROM, decodes no encoded ROM and links to no unlicensed copy.
- **Games.** They are copyrighted unless their owners have released them. "Abandonware" is not a licence. Ramona ships none, hosts none and links to none.
- **User responsibility.** Users may import only files they have the right to use. Any ROM may be used at the user's own discretion, and whether a use is lawful is for the user to consult or decide. The first-run text and the help say so.
- **Trademarks.** The names Amiga, Kickstart, Workbench and Amiga Forever are used only to say what the software emulates and which products it works with. Cloanto's legal notes name Amiga Corporation as the owner of the first three and Cloanto Corporation as the owner of the last. No logos or artwork are used. The product is called Ramona (decision D48) and is described as "An Amiga emulator for your web browser." The Amiga name appears only in plain descriptions like this one, never in a slogan, logo, domain or icon (decision D27). See risk R8.
- **Project licence.** MIT, with third-party notices shipped in the app.
- **Clean room.** As in section 8.2.

## 11. Definition of done and success measures

### 11.1 When a game "plays correctly"

In each tier-1 browser on a Mac with Apple silicon (decision D37), with the original Kickstart for the game's machine:

1. It starts from a click in the library with no further configuration.
2. Picture and sound show no fault caused by the emulation, judged against a recording that is known to come from a real machine, or against how the game is remembered. The owner has no real Amiga (decision D50).
3. The speed is right and the sound has no dropouts.
4. It can be played to the full depth without a crash or hang caused by the emulation. The full depth is to the end, or one hour including every disk for games without an end.
5. Disk swapping works, and what the game saves to disk is still there after the app is restarted.
6. From the release that introduces save states: a state saved at three different points restores correctly each time.

How much is played (decision D46): each title is played to the full depth once, in one browser: the A500 titles before 0.9, the A1200 titles before 1.0 (decision D78). For every release after that each title is rechecked for about 15 minutes in each tier-1 browser.

### 11.2 Success measures

Nothing is measured automatically, so these are checked by hand at each release.

| Measure | Target |
|---|---|
| Family list | 100% plays correctly: A500 titles at 0.9, all titles at 1.0. A title without a working plain disk image does not count (decision D53) |
| Offline | With networking off: start the app, play, save, quit, start again, continue |
| Setup | An Amiga Forever owner gets from first visit to a running game in at most 5 minutes, using only what the app tells them |
| Ease | A family member starts a game unaided in at most three clicks after opening the app |
| Data | No save is ever lost through an update |
| Core tests | All processor test vectors and all of our own chip tests pass |
| The owner's test | "A smile on my face when I or other people run old-school games." |

## 12. Risks

| ID | Risk | Mitigation |
|---|---|---|
| R1 | **Writing our own core is the largest possible effort**, and AGA with the 68EC020 is the hardest part. The project could stall before 1.0. | A500 first, with public previews that are already useful. The family list defines "done", not general compatibility. Exact timing and state saving from the start. Tests before features. A core written from scratch is a sustained effort, not a weekend project, and the plan treats it as one. If the Amiga 1200 work drags on, 1.0 still means both machines, and the Amiga 500 releases stay available in the meantime (decision D49). |
| R2 | **The clean-room rule slows problem solving**, because the usual shortcut, looking at how an existing emulator does it, is closed. AI assistants add a contamination risk of their own. No real Amiga is at hand to confirm results (decision D50). | The policy is published and binds people and AI alike. Knowledge sources are recorded. The references are manufacturer documentation, our own test programs, recordings known to come from real machines, and results that others measure on real Amigas. Whether to get or borrow a machine is open (question Q15). GPL emulators are not run for comparison (decision D36). CI rejects dependencies with the wrong licence. |
| R3 | **The browser clears the app's storage.** Safari removes a site's stored data after seven days of Safari use in which the user has not interacted with that site; web apps added to the Dock or Home Screen are counted separately. WebKit also documents that an app added to the Dock starts without the data that the site stored in a Safari tab. The user would lose the stored app, ROMs, games and saves. | Ask for persistent storage and show the answer honestly (DATA-1). Recommend installation, strongly in Safari (DATA-7). Export of saves (DATA-4) and reminders (DATA-9). Detect loss and explain recovery (DATA-10). Measure the real behaviour on the owner's Mac with a test page built in M0, then choose how Ramona handles Safari (question Q3, decision D33). |
| R4 | **Speed.** Exact emulation of the A1200 in WebAssembly might not reach full speed in Safari, or might leave no headroom for an iPad. | Benchmarks in CI from M1. Headroom targets in section 7.2. Stock machines only (C7). If exactness and full speed collide on the Amiga 1200, the owner chooses with the benchmark numbers in hand (question Q14, decision D51). |
| R5 | **Uneven motion.** The machines produce 50 pictures per second and most Mac screens show 60, so smooth scrolling can stutter slightly. | Accepted for 1.0 and explained in the help (decision D52). Keep sound free of dropouts as the priority. Look at smoothing options with the CRT milestone. |
| R6 | **Setup puts visitors off**, since nothing runs without a ROM. | This is an accepted consequence of the own-ROMs decision. The setup screen and ROM guide carry the load. The free AROS ROM gives a visitor a way to start without buying anything, though they have to fetch it themselves (ROM-14). A demo that runs without a ROM is not planned (decision D34). |
| R7 | **Plain disk images have limits.** Many original disks used formats that an ADF cannot hold, and images from other sources vary in quality. Some titles on a user's list may not be runnable in 1.0. | Say so in the help and in the import report. Check the owner's images for the family list early, in M2. IPF support is an optional milestone. A family title without a working plain image stays on the list, marked as waiting for a better format, and does not block a release (decision D53). |
| R8 | **Legal exposure**: trademark complaints, for example over the use of the Amiga name; blame for what users import; or use of Amiga Forever's ROMs beyond what its licence allows. | Ship nothing copyrighted and link to nothing unlicensed. Use the Amiga name only in plain descriptions, with no slogan and no logos (decision D27), and state clearly that the project is not affiliated (DOC-1). Leave the lawfulness of a use to the user and say so (section 10, decision D24). Do not decode encoded ROMs (decision D26). Be ready to change the product name. No legal check is a condition for a release; advice is taken if a rights holder objects (decision D54). |
| R9 | **Limits of GitHub Pages**: no response headers and short caching rules chosen by the host. | Requirement OFF-5 and constraint A2: the build must not depend on the host. |
| R10 | **The address is the key to the data.** Everything a user stores is tied to `https://ramona.pieszy.dev`. If the address changes, the data stays behind. If the domain lapsed and someone else registered it, their pages could read what users stored. | The address is permanent, and the owner keeps the domain renewed, ideally automatically (decision D55). Export of saves, and later of the whole library, gives users a way out. A planned move would be announced in the app well ahead. |
| R11 | **Save states break between versions** while the core changes quickly. | Version numbers in every state (C5). Best effort with honest messages during 0.x, a firm promise from 1.0 (SAVE-5, decision D56). In-game saves as the long-lived form (SAVE-6). |
| R12 | **One maintainer.** Progress depends on one person's time. | Strict scope: the family list. Written decisions and policies so that others, and AI assistants, can help safely. Outside code is accepted for everything except the emulation core; reports and results measured on real Amigas are welcome from anyone (decision D57). |
| R13 | **Keyboard conflicts.** The browser and macOS keep some keys for themselves. | Substitutes for every such key (IN-2). |
| R14 | **Sources for the Amiga 1200's IDE port are missing.** The schematics show the wiring, but not the addresses and registers of the gate array. What describes them is mostly off limits: Commodore's internal specification (decision D65) and source code that the clean-room rule excludes. Concerns only the hard-disk milestone after 1.0. | A board of our own instead, which needs none of these facts ([Hard disks on the Amiga 1200](hard-disks.md)). The IDE port is added only if a published book, prose research of known origin or a measurement gives the facts. |

## 13. Family must-play list

The owner asked for a starter list and kept it as it is (decision D28). These twenty well-known titles are the release gate: the A500 titles for 0.9, and all titles for 1.0. A title for which no working plain disk image exists stays on the list, marked as waiting for a better disk format, and does not block a release (decision D53).

Each title needs disk images that the owner has the right to use, in plain ADF form (see risk R7). The "Machine" and "Controls" columns are to be checked against the actual images.

| # | Title | Machine | Controls | Why it is a useful test | Licence and terms found |
|---|---|---|---|---|---|
| 1 | Lemmings | A500 | Mouse | Mouse-driven play that anyone in the family can pick up | Commercial. No reliable permission found: one website calls it free without a source that could be checked, another says it is not freeware. |
| 2 | Sensible World of Soccer | A500 | Joystick | Fast scrolling; careers saved to floppy | Commercial. No permission to download found. |
| 3 | Cannon Fodder | A500 | Mouse | Mouse aiming; several disks; progress saved to floppy | Commercial. No permission to download found. |
| 4 | The Secret of Monkey Island | A500 | Mouse | Many disks, frequent swapping, a separate save disk | Commercial. No reliable permission found: one website calls it free without a source that could be checked. |
| 5 | Turrican II | A500 | Joystick and keyboard | Demanding scrolling and sprites; its soundtrack is a reference for audio | Commercial. Its developer Factor 5 offers the disk images on its own site as backups, only for people who legally own the original Amiga game. Not freeware, and not to be copied or passed on. The image is reported to have an incomplete last track. |
| 6 | Speedball 2 | A500 | Joystick | Fast action that shows any input delay | Commercial. No permission to download found. |
| 7 | Pinball Dreams | A500 | Keyboard | Played entirely on the keyboard; smooth vertical scrolling | Commercial. No permission to download found. |
| 8 | Lotus Turbo Challenge 2 | A500 | Joystick | Road effects that depend on exact picture timing | Commercial. No permission to download found. |
| 9 | Another World | A500 | Joystick | Polygon graphics and cinematic sequences | Commercial. No permission to download found. |
| 10 | Shadow of the Beast | A500 | Joystick | Many layers of parallax scrolling: a classic stress test for picture timing | Commercial. No permission to download found. |
| 11 | The Settlers | A500 | Mouse | Long sessions and large saved games | Commercial. No permission to download found. |
| 12 | Superfrog | A500 | Joystick | Fast platform game; a candidate for "up on a button" | Commercial. Offered as ADF by the fan site Dream17; the introduction is only in its IPF version. The site states that Team17 permits it to host Team17's Amiga titles, and that nobody may pass them on without Team17's consent. |
| 13 | Worms | A500 | Keyboard and mouse | Several players take turns on one machine, so the family can play together before the two-player milestone | Commercial. Offered by the fan site Dream17, but for floppy only as IPF, which Ramona does not read. The site states that Team17 permits it to host Team17's Amiga titles, and that nobody may pass them on without Team17's consent. |
| 14 | Stunt Car Racer | A500 | Joystick | 3D game whose feel depends on correct speed | Commercial. No permission to download found. |
| 15 | Alien Breed 3D | A1200 | Joystick or keyboard | AGA first-person game that leans on processor speed | Commercial. Offered as ADF by the fan site Dream17. The site states that Team17 permits it to host Team17's Amiga titles, and that nobody may pass them on without Team17's consent. |
| 16 | Super Stardust | A1200 | Joystick | AGA shooter with 3D tunnel sections | Commercial. Offered as ADF by the fan site Dream17. Bloodhouse developed it and Team17 published it. The site states that Team17 permits it to host Team17's Amiga titles, and that nobody may pass them on without Team17's consent. Whether that covers the developer's rights was not found. |
| 17 | Slam Tilt | A1200 | Keyboard | AGA pinball | Commercial. No permission to download found. |
| 18 | Pinball Illusions | A1200 | Keyboard | AGA pinball | Commercial. No permission to download found. |
| 19 | Worms: The Director's Cut | A1200 | Keyboard and mouse | AGA only; several players take turns on one machine | Commercial. Offered as ADF by the fan site Dream17. The site states that Team17 permits it to host Team17's Amiga titles, and that nobody may pass them on without Team17's consent. |
| 20 | Banshee | A1200 | Joystick | AGA vertical shooter | Commercial. No permission to download found. |

The last column says what was found in public sources on 2026-12-19. It is not legal advice, and "no permission found" does not prove that there is none. No title was found to be freeware. An offer to download is not a permission to pass a game on: no game enters the repository, the app or the tests. Whether a particular use is covered is for the user to check.

## 14. Assumptions and open questions

### 14.1 Assumptions

None are left to confirm. The assumptions made while this document was written were put to the owner one by one, and each is settled by a decision:

| Assumption | Settled by |
|---|---|
| A1, Macs | D37 |
| A2, error reports | D38 |
| A3, language of the interface | D32 |
| A4, one library | D39 |
| A5, Amiga 500 Plus | D40 |
| A6, DMS | D41 |
| A7, gamepads | D42 |
| A8, order after 1.0 | D43 |
| A9, address before 0.1 | D44 |
| A10, performance targets | D45 |
| A11, depth of game testing | D46 |
| A12, Kickstart for the Amiga 1200 | D47 |
| A13, product name | D48 |

### 14.2 Open questions

| ID | Question | Needed by |
|---|---|---|
| Q3 | How should Ramona handle Safari's storage rules? The choice is made after a two-week test on the owner's Mac (decision D33). The test shows whether a normal tab is granted persistent storage, whether its data survives seven days of Safari use without a visit, and whether an app in the Dock keeps its data. The candidates are: ask for the Dock before the first import, warn only, or require the Dock. | 0.9 |
| Q14 | If exact emulation of the Amiga 1200 does not reach full speed, which gives way: speed or exactness? The owner chooses when the first Amiga 1200 benchmarks exist (decision D51). | M3 |
| Q15 | Should a real Amiga be bought or borrowed to confirm the results of test programs? The owner has none (decision D50). | M2 |
| Q16 | Should Kickstart 3.1 revision 40.071 also be accepted for the Amiga 1200? The owner decides when the Amiga 1200 works. | M3 |
| Q17 | How is the hard disk of the Amiga 1200 connected: by an expansion board of our own, or by the IDE port of the real machine? The recommendation is the board, since the IDE port lacks allowed sources ([Hard disks on the Amiga 1200](hard-disks.md), risk R14). | The hard-disk milestone, after 1.0 |
| Q18 | When does the app itself take the public address, instead of the project page with the app under `/app/`? | 0.9 |
| Q19 | Which of these sources are allowed? The include files and autodocs of the Native Developer Kit 3.2, which are published but proprietary. "How to Code 7", whose authors are not known. The documentation of WHDLoad, whose licence has not been read. The website and manual of AROS, published by a project under the AROS Public License: does "copyleft, mixed or unclear" cover it? The first two are cited in the core, the others in the ROM guide and the plan for hard disks. | 0.9; for AROS before ROM-14 |

Closed: Q1 by decision D28, Q2 by D29, Q4 by D30, Q5 by D31, Q6 by D32, Q7 by D27, Q8 by D25, Q9 by D34, Q10 by D35, Q11 by D36, and Q12 by D24.

## 15. Decision log

The owner made decisions D1 to D57 on 2026-12-18, D58 to D65 on 2026-12-19, D66 and D67 on 2026-12-20, and D73 to D78 on 2026-12-22.

| # | Topic | Decision |
|---|---|---|
| D1 | Scope of the brief | A web-only Amiga simulator for modern browsers on desktops and tablets. Once opened and its assets downloaded, everything lives on the user's side and works offline. |
| D2 | Product type | A hardware emulator that runs original, unmodified Amiga software. |
| D3 | Use cases | Playing classic games is the must-have. Everything else goes into optional milestones. |
| D4 | Project goal | Open source, public and polished; aimed at users but mostly for the owner and family. Success is "a smile on my face when I or other people run old-school games". |
| D5 | Machines | Amiga 500 and Amiga 1200 (AGA) in version 1. |
| D6 | Game content | Import of the user's own files only. |
| D7 | Kickstart ROMs | Own ROMs only. The app must tell users which files to supply, because Amiga Forever ships many files in many folders, and documentation must explain which ROM goes with which machine. |
| D8 | Devices | The Mac is the acceptance target. The iPad is kept in mind but not required in version 1. |
| D9 | Formats | Floppy images for version 1. WHDLoad and RP9 after version 1. Changed by D74 for RP9. |
| D10 | Browsers on the Mac | Safari and the Chrome family. |
| D11 | Main screen | Both a game library and a machine view, switchable. |
| D12 | Comforts in version 1 | Save states and smart disk handling. Local two-player and the CRT look come later. |
| D13 | Compatibility target | The family must-play list. |
| D14 | Engine | Write our own core. |
| D15 | Data safety | Protect storage and export saves. |
| D16 | Hosting | GitHub Pages, served under `ramona.pieszy.dev`. |
| D17 | Documents | This PRD and the ROM guide, in English, in the repository on the main branch. |
| D18 | Release plan | Amiga 500 first as public previews, then Amiga 1200 to complete 1.0. |
| D19 | Core language | Rust. |
| D20 | Origin of code | Clean room, all our own: GPL emulator source is never consulted and every emulation component is written here. |
| D21 | Must-play list | Start from a suggested list (section 13). |
| D22 | Public clean-room statement | "This code should be a fresh start, clean room, for AI and all, and no GPL-licensed code may be used in this repo." Published in `README.md`, `CONTRIBUTING.md` and `AGENTS.md`. |
| D23 | GPL projects are not consulted | "No GPL may be consulted for coding." It extends D20 and D22: the documentation, wikis and websites of GPL projects are off limits, not only their source code. |
| D24 | Lawful use of ROMs | Ramona does not judge whether a given use is covered. The setup screen and the ROM guide tell users to check their agreement. Whether a use is lawful is for the user to consult or decide. Ramona only documents which file is what, in Amiga Forever and in AROS. Closes Q12. |
| D25 | AROS and other ROMs | An AROS ROM is recognised when a user imports it, and is never bundled. Any other ROM may be used at the user's own discretion. Closes Q8. |
| D26 | Encoded ROMs | No encoded ROMs. Ramona does not decode encoded ROM files and does not use them. |
| D27 | Product description | "An Amiga emulator for your web browser." There is no tagline that contains the Amiga name, and the word Commodore is not used to describe the product. Closes Q7. |
| D28 | Must-play list is final | The suggested list in section 13 stays as it is. Nothing is added. Closes Q1. |
| D29 | Reference devices | No particular Mac is named as the reference device: the app runs in the browser. Closes Q2. |
| D30 | The owner's Amiga Forever installation | It is not needed, and the edition does not matter. Users go by file name and checksum, which the ROM guide gives. Encoded ROMs are not supported in any case (D26). Closes Q4. |
| D31 | RP9 | Everything about RP9 comes after 1.0. `.rp9` files are not accepted before then, not even as plain archives. Closes Q5. Changed by D74. |
| D32 | Polish interface | Wanted after 1.0. The interface is in English until then. Closes Q6. Changed by D68. |
| D33 | Storage in Safari | Measure first. Nothing is decided before a test: a small test page is built in M0 and stays on the owner's Mac for two weeks. How Ramona handles Safari is chosen from what really happens. Q3 stays open until then. |
| D34 | Self-test image | Tests only. It stays a development tool for the automated tests and is not offered to visitors. Requirement ROM-13 is dropped. Closes Q9. |
| D35 | Players and fire buttons | The plan stays: one player at a time through 1.0, local two-player as an optional milestone after 1.0, and a second fire button in 0.x. Closes Q10. |
| D36 | Running GPL emulators | No, never. Nobody working on Ramona runs a GPL emulator for comparison, neither people nor AI, and no data produced with one is used. Closes Q11. |
| D37 | Macs | Apple silicon only: the speed targets apply to Macs with Apple silicon. Intel Macs are best effort. Settles A1. |
| D38 | Error reports | Nothing automatic: no crash reports, no statistics, and no network requests except for the app's own files. Settles A2. |
| D39 | Library | One shared library per browser. No profiles and no child mode. Settles A4. |
| D40 | Amiga 500 Plus | Kept as planned: a Should in the 0.x releases. Settles A5. |
| D41 | DMS | After 1.0, with the other disk formats. Version 1 reads ADF, ADZ and ZIP. Requirement LIB-14 is dropped. Settles A6. |
| D42 | Gamepads | In 0.x, as planned. The first preview is played with keyboard and mouse. Settles A7. |
| D43 | Order after 1.0 | Decided after 1.0. Only "hard-disk games first" is fixed. The other optional milestones are an unordered list, ranked when 1.0 ships. Settles A8. |
| D44 | Address before 0.1 | A short project page. Test pages sit under their own paths. Settles A9. Changed by D78: the page stays after 0.1. |
| D45 | Performance targets | Guides, revised at M2: they are measured then, and corrected numbers are put to the owner to confirm. Settles A10. |
| D46 | Depth of game testing | To the end once, then short checks. Each title is played to the end, or for one hour, once, in one browser, before the first release that includes it. Later releases recheck each title for about 15 minutes in each browser. Settles A11. The releases are named by D78. |
| D47 | Kickstart for the Amiga 1200 | 3.1 is the default and 3.0 is accepted. Settles A12. |
| D48 | Product name | Ramona stays. The precaution of being ready to change it remains (risk R8). Settles A13. |
| D49 | Size of the job | The plan stays: 1.0 means both machines, however long it takes. The Amiga 500 releases stay available in the meantime. Response to risk R1. |
| D50 | Real Amiga | The owner has no real Amiga. Correctness rests on manufacturer documentation, our own test programs and how the games behave. Whether to get or borrow a machine is decided later (Q15). Response to risk R2. |
| D51 | Speed against exactness | Decide with numbers. No rule is set now: when the first Amiga 1200 benchmarks exist, the owner chooses. Opens Q14. Response to risk R4. |
| D52 | Uneven motion | Accepted for 1.0 and explained in the help. Speed and sound stay exact. Response to risk R5. |
| D53 | Titles without a working plain image | Such a title stops being a gate: it stays on the family list, marked as waiting for a better disk format after 1.0, and does not block a release. Nothing is added to the list. Response to risk R7. |
| D54 | Legal check | The owner left this to the assistant, and neither is a lawyer. No legal check is made a condition for a release. The risk is accepted with the mitigations of risk R8, and advice is taken if a rights holder objects. This is a judgement about risk, not legal advice, and the owner can change it at any time. |
| D55 | Permanent address | `ramona.pieszy.dev` is permanent. The owner keeps the domain renewed for as long as Ramona is public. Response to risk R10. |
| D56 | Save states in the previews | Best effort in 0.x, as planned: a save state may be lost after an update, and the app says so and never loads a state wrongly. The firm promise starts with 1.0. Response to risk R11. |
| D57 | Outside contributions | Not the emulation core. Outside code is welcome for the interface, tests and documents. The core is written only by the owner and the owner's AI assistants. Bug reports and results measured on real Amigas are welcome from anyone. Response to risk R12. |
| D58 | Game data in the file of saves | Of a disk of a game, the file of saves holds only the sectors that the game changed, not whole tracks. Concerns DATA-4. |
| D59 | Disks after loading a save state | Loading a save state also takes the disks back to that moment. The app asks first if that changes what is stored. This stays. |
| D60 | Two joysticks | Two joysticks at once may be used, but they are not advertised before the two-player milestone after 1.0 (decision D35). |
| D61 | AROS in the help | The ROM guide in the help keeps the link to the AROS project's download page. |
| D62 | Default joystick keys | The arrow keys and the space bar are the joystick unless the user chooses otherwise. |
| D63 | Sources of disk facts | Facts about the disk format are cited from manuals and books instead of Wikipedia where those give them. |
| D64 | Abacus books | The two published books "Amiga Disk Drives Inside and Out" (1988) and "Amiga Intern" (1992) stay as sources for facts. Their program listings are not used. |
| D65 | Internal documents | Commodore's internal documents, such as unpublished chip specifications, are not used. The Amiga 1200 is built from published sources only. |
| D66 | Publishing and M0 | M0 ends without publishing. The repository is private for now, and deployment is started by hand. Making the repository public, deploying to the public address and the Safari storage test (decision D33) come before 0.1 instead. The test runs at the public address, because a browser keeps the data of each address apart. Changed by D77: the repository is public. Changed by D78: the storage test comes before 0.9. |
| D67 | AROS ROM | Recognising it is not worked on for now. Requirement ROM-14 stays planned for 1.0, and the documents say that this version does not recognise it. |
| D68 | Polish interface now | The owner asked for the interface, Help and the project page in Polish now, with the language taken from the browser and a switch, together with keycaps for key combinations and Help pages about the Amiga itself (requirements DOC-5 to DOC-7). Replaces the timing of D32. |
| D69 | Faster on request | The owner asked for the machine at twice and four times its speed, because some games load for a long time (requirement PLAY-10). It is a choice for the machine that is on: every start is at the speed of the real machine (MACH-5), and nothing keeps the choice. Above 1× there is no sound, as the owner chose. The emulated machine stays as built: all of it runs faster against real time, not only its processor, so constraint C7 holds. Fast loading (DISK-5) stays the automatic option for each game. |
| D70 | Fuller gamepad support | The owner asked for PlayStation 5 controller support. It goes through the browsers' standard gamepad layout, which every browser offers for such a controller, as for others: the overlay from the gamepad (IN-9), the mouse on the right stick (IN-10), and the controller's own button names (IN-11). Its touchpad, light bar, adaptive triggers and motion sensors are left out: browsers do not pass them to a page through that layout, Safari offers no other way, and there is no allowed source for a way around it. |
| D71 | Deployment on hold | On 2026-12-21 the owner put deploying to the public address off, with no date. The exit items of 0.1 that need it, the repository made public, the build at the public address and the Safari storage test run there (D66), wait until it is taken up again. Next comes a container image with instructions to serve the app on one's own computer. Replaced by D77. |
| D73 | Control profiles | The owner asked for profiles that bind the controls of a gamepad freely, up to splitting one gamepad into two joysticks (requirements IN-12 and IN-13, and Amiga keys on buttons in IN-7). A profile does not choose between "gamepad" and "joystick": to the Amiga, a simple gamepad and a joystick are the same device, a set of switches. The CD32 pad and the analogue joystick are different devices and wait until after 1.0. Profiles have their own view in the main menu, with the list, the assignments and the key mapping; "Sound, controls and picture" only chooses a profile for each port. |
| D74 | RP9 with floppy disks | The owner asked for RP9 support before 1.0, for four things: the floppy disks, and, where a package has them, the title, the machine and the picture (requirement LIB-17). Titles on hard disks are read as soon as Ramona has hard disks, which stay after 1.0, as WHDLoad does. Changes D31. |
| D75 | Plan for hard disks | Hard disks stay after 1.0. Until then only the documents are worked on: how hard disks could be done on the Amiga 1200, from the allowed sources only. The result is [Hard disks on the Amiga 1200](hard-disks.md); its choices are proposals (question Q17). |
| D76 | Timeline of automatic save points | Nice to have, with no time set and not to be built yet: automatic save points on a bar, as described in section 5.4. Until now rewind was not planned at all. Exact rewind to any single picture stays unplanned. |
| D77 | Hosted by GitHub | GitHub Pages hosts the app at `ramona.pieszy.dev` (D16, D55). The workflow `deploy` puts it there and is started by hand. Deployment is no longer on hold, and the repository is public since 2026-12-22. The container image named in D71 is dropped. Of the exit items of 0.1, the build at the public address and the Safari storage test run there (D66) are still to be done. Changes D66 and replaces D71. Changed by D78. |
| D78 | Version numbers, and 0.1 now | The app is released as 0.1.0, a public preview, although only a few games have been tried: most of what is planned for 1.0 is built, and the site is public. What was the gate of 0.1, the A500 titles of the family list, the requirements and the Safari storage test, becomes the gate of 0.9. The gate of 1.0 stays. Every deployed version has a number of its own, as described in section 5.2. The first build has been at the public address since 2026-12-22. The project page stays there for now (question Q18). Changes D44, D46, D66 and D77. |

## 16. Glossary

| Term | Meaning |
|---|---|
| ADF | Amiga Disk File: a plain image of a floppy disk, 880 KB for a standard disk |
| ADZ | An ADF compressed with gzip |
| AGA | Advanced Graphics Architecture: the chipset of the Amiga 1200 and 4000 |
| Autoconfig | The way an Amiga finds its expansion boards after a reset and gives each an address |
| AROS | An open-source re-implementation of the Amiga operating system, including a replacement for Kickstart |
| Chip, slow and fast memory | The three kinds of Amiga memory: shared with the custom chips, the A500's expansion, and memory for the processor alone |
| Clean room | Writing software without reference to existing implementations, so that nothing can be carried over from them |
| DMS | DiskMasher: an old compressed format for floppy images |
| HDF | Hard Disk File: an image of an Amiga hard disk, or of one partition of it |
| IDE | The connection for hard disks inside the Amiga 1200, standardised as ATA |
| IPF | Interchangeable Preservation Format: a disk image format that keeps copy protection intact |
| Kickstart | The Amiga's built-in system software, held in a ROM chip |
| OCS, ECS | Original and Enhanced Chip Set: the chipsets of the Amiga 500 and of the Amiga 500 Plus and 600 |
| PAL, NTSC | The European and American television standards: 50 and 60 pictures per second |
| RDB | Rigid Disk Block: the block near the start of an Amiga hard disk from which the list of its partitions is found |
| RP9 | Cloanto's package format used by Amiga Forever: an archive with disk images and a description of the machine they need |
| Save point | A save state that Ramona would make by itself during play, for the timeline (section 5.4) |
| Save state | A copy of the complete state of the emulated machine at one moment |
| Shell | Everything in the app that is not the emulation core: library, machine view, settings, storage |
| WHDLoad | A system for running floppy games from hard disk |
| Workbench | The Amiga's desktop, started from disk |

## 17. References

ROMs and Amiga Forever:

- [Amiga Forever](https://www.amigaforever.com/)
- [Cloanto: AmigaOS "Kickstart" ROM versions](https://cloanto.com/amiga/roms/)
- [Cloanto: distribution of ROM and operating system files](https://cloanto.com/kb/13-122)
- [Amiga Forever: ROM and operating system files by edition](https://www.amigaforever.com/kb/13-114)
- [Amiga Forever: use of the ROM and operating system files it provides](https://www.amigaforever.com/kb/13-145)
- [Amiga Forever: where ROM files are stored](https://www.amigaforever.com/kb/15-110)
- [Amiga Forever: structure and names of its files](https://www.amigaforever.com/kb/15-101)
- [Amiga Forever: encoded ROMs](https://www.amigaforever.com/kb/16-128)
- [Amiga Forever: model-specific ROM differences](https://www.amigaforever.com/kb/15-127)
- [Amiga Forever: WHDLoad support, with the ROM file name for each Kickstart](https://www.amigaforever.com/kb/15-120)
- [RetroPlatform: RP9 format](https://www.retroplatform.com/kb/15-122), with the [examples of manifests](https://www.retroplatform.com/kb/19-109), the [preview images](https://www.retroplatform.com/kb/19-108) and the [XML schema](https://www.retroplatform.com/xsd/rp9.xsd)
- [WHDLoad: requirements, with Amiga Forever's ROM file names](https://www.whdload.de/docs/en/need.html)
- [WHDLoad: options](https://www.whdload.de/docs/en/opt.html)
- [Cloanto: legal notes, with trademark owners](https://www.amigaforever.com/legal/)
- [AROS: download page](https://aros.sourceforge.io/download.html) and [licence](https://aros.sourceforge.io/license.html)
- [AROS manual on Wikibooks: 68k support](https://en.wikibooks.org/wiki/Aros/Platforms/68k_support)
- [Wikipedia: AROS Research Operating System](https://en.wikipedia.org/wiki/AROS_Research_Operating_System)
- [Wikipedia: AROS Public License](https://en.wikipedia.org/wiki/AROS_Public_License)

Hard disks (the full list is in [Hard disks on the Amiga 1200](hard-disks.md#sources)):

- [AmigaOS documentation wiki: expansion library](https://wiki.amigaos.net/wiki/Expansion_Library)
- [AmigaOS documentation wiki: SCSI device](https://wiki.amigaos.net/wiki/SCSI_Device)

Browser platform:

- [WebKit: updates to storage policy](https://webkit.org/blog/14403/updates-to-storage-policy/)
- [WebKit: the seven-day cap on script-writable storage](https://webkit.org/blog/10218/full-third-party-cookie-blocking-and-more/)
- [WebKit: tracking prevention, with the exemption for Home Screen web apps](https://webkit.org/tracking-prevention/)
- [WebKit: web apps on Mac, in the notes on Safari 17.0](https://webkit.org/blog/14445/webkit-features-in-safari-17-0/)
- [MDN: storage quotas and eviction criteria](https://developer.mozilla.org/en-US/docs/Web/API/Storage_API/Storage_quotas_and_eviction_criteria)
- [web.dev: persistent storage](https://web.dev/articles/persistent-storage)
- [GitHub Pages limits](https://docs.github.com/en/pages/getting-started-with-github-pages/github-pages-limits)
- [GitHub community: custom headers on GitHub Pages](https://github.com/orgs/community/discussions/13309)
