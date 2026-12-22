# The web shell

Everything that runs in the browser around the emulation core: the app shell, the public project page, the ROM guide page and the Safari storage test. The output is a plain folder of static files, `web/dist`, that works on any static host and in any sub-folder.

It identifies and stores Kickstart ROMs, works offline, and runs the emulated machine: picture, sound, keyboard, mouse, joystick and disk drives, on the Machine view. Games are kept in a library in the browser, with what they write to their disks: see [The game library](#the-game-library). The machine can be saved as a whole and brought back, and all saves can be exported to one file: see [Save states and the file of saves](#save-states-and-the-file-of-saves). How the machine is connected to the browser is described under [The emulated machine](#the-emulated-machine).

## What you need

- Node.js 24 or newer. The scripts and tests are TypeScript files that Node runs directly.
- The Rust toolchain named in `rust-toolchain.toml`, with the `wasm32-unknown-unknown` target.
- Optional: `wasm-opt` from Binaryen. If it is installed, the build optimises the core with `wasm-opt -O2`; if not, the build says so and goes on.
- For the browser tests: Chromium and WebKit, as described under [Browsers for the tests](#browsers-for-the-tests).

## Commands

Run them in `web/`.

| Command | What it does |
|---|---|
| `npm ci` | Installs the development tools. |
| `npm run build` | Builds `web/dist` and prints the size of every file. |
| `npm run dev` | Builds, then serves `web/dist` at `http://127.0.0.1:4173/`. |
| `npm run serve` | Serves the existing build. Options: `--port`, `--host`, `--base`. |
| `npm run check` | Type-checks everything with `tsc --noEmit`. |
| `npm run test:unit` | Runs the unit tests with Node's own test runner. Needs a build. |
| `npm run test:browser` | Runs the browser tests in Chromium and WebKit. Needs a build. |
| `npm test` | Builds, then runs the unit tests and the browser tests. |

To pass options to the server, put them after `--`, for example `npm run serve -- --host 0.0.0.0 --base /ramona/`. The server listens on `127.0.0.1` unless told otherwise; `--host 0.0.0.0` makes it reachable from outside a container.

## Installing the tools

The four packages in `package.json` are development tools with permissive licences. Nothing from npm is part of what users receive.

npm does not run the install scripts of packages unless the project allows them. One package, esbuild, has such a script. `package.json` turns it down on purpose (`"allowScripts": { "esbuild": false }`): the script only checks and tunes the installation, and esbuild works without it. So `npm ci` runs no third-party code, and prints no warning about it.

## What the build produces

```
dist/
  index.html        the project page
  rom-guide/        the ROM guide, converted from docs/rom-guide.md
  app/              the app shell
    index.html
    app.<hash>.js, app.<hash>.css, ramona-core.<hash>.wasm, icon.<hash>.svg
    the web app manifest and its icons, for installing the app
    emu-worker.<hash>.js      the worker that runs the emulated machine
    audio-worklet.<hash>.js   the audio worklet that plays its sound
    sw.js                 the service worker, with the build manifest in its first line
    build-manifest.json   the same manifest, for tools and tests
  storage-test/     the Safari storage test page
  .nojekyll
```

Every address in the build is relative, so the folder can be published at the root of a domain or below any path. Every page carries a Content-Security-Policy that allows only files from its own address.

The app's files are named after their content. The build manifest lists each file with its SHA-256 checksum, and one identifier for the whole version. The service worker stores a version only if every file arrives with the expected checksum, and switches versions as a whole: a running app never mixes files of two versions. A new version is fetched in the background and starts the next time the app is opened.

The build fails if the first load of the app exceeds 5 MB.

## Layout of the sources

```
src/app/            the app shell; all interface texts are in texts.ts
src/core/           loading the WebAssembly core and reading its answers
src/emu/            what the page, the machine's worker and the audio worklet share: messages, pacing, the sound buffer
src/worker/         the worker that runs the emulated machine, and the audio worklet
src/sw/             the service worker and the logic of the offline copy
src/shared/         code used by the app, the worker and the build: the Markdown converter, the build manifest, CRC-32, the writer and reader of stored ZIP archives
src/site/           the project page and the frame of the ROM guide page
src/storage-test/   the Safari storage test page, with a script and a worker of its own
docs/               documents that the build puts into the app's Help view: the help pages, the changelog, the notices with their licence texts, and the format of the file of saves
scripts/            the build and the static server; lib/app-icon.ts draws the icons of the installed app
tests/unit/         unit tests, run by Node
tests/test-rom.ts   the test ROM: a small 68000 program, written out word by word
tests/mfm.ts        a standard floppy track as the words a program writes, for the test ROM
tests/disks.ts      made-up disk images for the tests
tests/zip.ts        a writer for small ZIP archives, for the tests
tests/browser/      browser tests, run by Playwright
```

## The emulated machine

The core (`crates/ramona-wasm`) is one WebAssembly module. The page loads it once to identify ROMs; the machine runs in a second instance, in a worker of its own, so that the interface stays responsive whatever the machine does. Nothing is shared between the two threads, and nothing needs a response header from the host: bytes move by transfer.

| File | What it does |
|---|---|
| `src/core/machine-core.ts` | The machine's side of the core's interface: start, run a field, picture, sound, input, disks, status. Synchronous, and used unchanged by the worker and by the unit tests under Node. |
| `src/core/machine-json.ts` | Reads the core's answers and its status block. |
| `src/worker/emu-worker.ts` | Owns the core and the machine. Runs one field at a time, hands pictures to the page and sound to the worklet. |
| `src/emu/pacing.ts` | When the next field is due, and how fast the machine runs. |
| `src/emu/audio-seam.ts` | Joins sound where fields were left out while a machine loads fast. |
| `src/emu/audio-ring.ts` | The buffer between the machine and the sound card, and what it does when they drift apart. |
| `src/worker/audio-worklet.ts` | Wraps that buffer for the browser's audio thread. |
| `src/emu/protocol.ts` | Every message between page, worker and worklet. |
| `src/app/emulator.ts` | The page's side: starts the worker, sends input, keeps what the views show. |
| `src/app/screen.ts` | Draws the picture on a canvas, fits it and enters full screen. |
| `src/app/picture-area.ts` | Which part of the frame buffer is shown, its proportions, and the weaving of interlaced fields, with the derivation of the numbers. |
| `src/app/sound.ts` | The audio context, volume and mute. |
| `src/app/input.ts`, `input-map.ts` | Keyboard, joystick keys, gamepads and mouse; the rules for keys are in `input-map.ts`. |
| `src/app/joystick-layouts.ts`, `gamepad.ts` | The joystick layouts, and what a gamepad does at a moment. |
| `src/app/pad-bindings.ts`, `control-profiles.ts` | What each part of a gamepad can do and the ready-made profiles; the user's own profiles, and what the two ports, their profiles and the settings of a game come to together. |
| `src/app/key-map.ts` | The keys of the user's keyboard that stand for other keys of the Amiga. |
| `src/app/key-strip.ts`, `machine-keys.ts` | The Amiga keys below the picture: sticky keys, the keyboard reset. |
| `src/app/keyboard-layout.ts` | Where the keys of the Amiga 500 are, for the drawing, and what the user's keys are called. |
| `src/app/ports.ts`, `controls.ts` | What is connected to the two ports, and the description of the controls in words, made from the active settings. |
| `src/app/session-settings.ts` | What a machine is started and played with; the play settings and every game hold one set. |
| `src/app/overlay-visibility.ts` | When the overlay over the picture shows and goes away. |
| `src/app/views/machine.ts` | The Machine view. |
| `src/app/views/overlay.ts`, `key-strip-view.ts`, `keyboard-map.ts`, `controls-sheet.ts`, `play-fields.ts` | The overlay, the Amiga keys, the keyboard map, the controls of the current game, and the fields for a machine's setup and the two ports. |
| `src/app/views/profiles.ts`, `key-fields.ts` | The Profiles view: the list of control profiles and everything one of them says. |

Each of these files begins with a description of what it does and why; the short version follows.

**Pace.** A field of the machine covers 19.968 ms of machine time. The worker keeps the real time at which the next field is due and moves it on by the machine time each field covered, so the machine follows `performance.now()` exactly, however late timers fire. If it falls behind, it catches up by at most two fields in a row. If it is more than three fields behind, it gives the debt up and counts the fields as dropped: a machine that is too slow runs slow, and never tries to make up for it for ever. Speed and dropped fields are on the status line and in the diagnostics.

**Fast loading.** With the option on, the worker fills the wait for the next field with further fields for as long as the core says that the machine is loading (`may_run_unthrottled`), one per turn, so that input, a pause and a change of disks get their turn in between, and only if one more is expected to be over in time. Those fields have no picture and no sound, and the time at which the next field is due does not move: there is nothing to catch up with when loading ends. The sound of the fields between which others were left out is joined without a click (`audio-seam.ts`). The speed counts every field. The option belongs to the game; a loaded state does not change it.

**Picture.** Each field is copied out of the core once, into a buffer that is transferred to the page and handed back afterwards. The page draws it on a 2D canvas when the browser asks for a picture. Rows are shown twice as high; the two fields of an interlaced picture are woven together. Of the 736 by 284 pixels of a field, the normal display window is shown, 640 by 256 (PAL) or 640 by 200 (NTSC), and a setting shows the border as well. If a program puts its picture higher or lower, so that this window would cut it, the shown part moves with it; the core says in the status block which rows show bit-planes. A high-resolution pixel is 1.039 (PAL) or 0.854 (NTSC) times as wide as half a row is high, which follows from the television standards and the machine's pixel clock: the normal window is 1.299 (PAL) or 1.367 (NTSC) times as wide as high. `picture-area.ts` has the derivation; a test in `crates/ramona-wasm/src/session.rs` checks where the window lies.

**Overlay and full screen.** The element that fills the display holds the picture, the overlay over it and the Amiga keys below it, so all of them are there in full screen. The overlay shows when the pointer comes near the lower edge, on a touch, and on Control+Alt+O, and goes 2.5 seconds later unless it is in use or the machine is paused. A click on one of its buttons leaves the focus, and with it the keyboard, with the machine.

**What is started.** Kickstart, chip and slow memory, television standard and drives are chosen while the machine is off. The choices come from the core (`options` in `ramona_machines`); `null` in a setting leaves a value to the preset.

**Sound.** The machine produces samples at the rate of the browser's sound output. The worker sends them straight to an audio worklet, which keeps about 60 ms in a ring buffer. If the mean fill level leaves the band from 30 to 90 ms, one sample in 128 is left out or played twice, where the signal changes least. Running empty fades out; far too much sound is cut back to 60 ms. Sound starts with the Start button, because browsers allow it only after the user has done something. Without audio worklets the machine runs in silence, and the view says so.

**Keyboard and mouse.** The machine has the keyboard while its picture has the focus: every key the Amiga has goes to it, by key position, with the table of keys coming from the core. Control+Alt (Control+Option on a Mac; the app names every key as the user's platform does) with a letter or a digit can be a shortcut of Ramona and is then not sent on; Help lists them all (`#/help/keyboard`). Some stand for an Amiga key that a browser or system may keep: Control+Alt+1 to 0 for F1 to F10, H for Help, X for Esc, comma and period for the two Amiga keys, B for the keyboard reset. Before those, Ctrl and Alt go up in the machine. Control+Alt+K gives the keyboard back to the page, and so does a click elsewhere. Control+Alt+S, R and U are quick save, quick load and "Undo load"; the letter L is left alone, because Control+Alt+L locks the screen on some desktops. A click on the picture captures the mouse; Esc releases it. While the mouse is captured or the picture fills the screen, and for a second after that, Esc is not sent to the machine, so that a press too many does not end a game.

**Ports.** Each port has the mouse, a joystick (the keys and any gamepad together), the keys alone, a gamepad alone, or nothing. The mouse is in port 1 and the joystick in port 2 unless the user changes it. There is one mouse, so choosing it for one port when the other has it swaps the two; there is one set of joystick keys, so choosing it for one port leaves the other its gamepad. Each port with a joystick has a control profile, or the default one for the kind of gamepad. The profile of the port that has the keys says what the keyboard does: the joystick keys are the arrow keys and the space bar unless it has another layout, one more key can be "up", and one is the second fire button: End to begin with, a key that the Amiga does not have, so that a game with one button loses nothing. Of a gamepad with the browser's standard layout, every button but the start button, the directional pad and both sticks do what the profile of its port says: joystick, mouse, a key of the Amiga or nothing. In the standard profile the directional pad and the left stick steer, the four buttons on the right are fire and the two at the shoulders second fire. A profile can name the joystick of a port outright, and then that port has a joystick. Keys and buttons that were changed in a session or a game before there were profiles still count while no profile is chosen there. The user's own profiles are in `localStorage` (`ramona.control-profiles`). Gamepads are read once per picture while one is connected and the machine runs; `gamepad.ts` says which one goes to which port.

**Disks.** Every disk in a drive is a disk of the library. A file chosen with "Insert disk…" or dropped on the Machine view is imported like any other, and the first disk image in it goes into the drive. The drive also offers the other disks of the game by name, and any disk of the library. What the machine writes is stored in the browser, as described below; "Download disk as ADF" saves the disk as it is now.

**If the core stops.** A panic in the core is a trap in WebAssembly. The worker reads the panic message from the core, reports it and is ended; the view shows the message, and the next start makes a new worker.

## The game library

Games and their disks are kept in the browser's IndexedDB, in the database `ramona` that also holds the ROMs. Nothing about a game comes from anywhere but the user's own files: titles are made from file names and volume names, there is no table of games, and nothing is fetched.

| File | What it does |
|---|---|
| `src/app/database.ts` | The database: its stores, and the step from each version to the next. |
| `src/app/library-model.ts` | The decisions that need no browser: titles from file names, which disks are one game, what an import adds and reports, merging, splitting, searching, sorting. |
| `src/app/library-store.ts` | Reading and writing the stores, each operation in one transaction. |
| `src/app/library.ts` | The library while the app runs: import, play, disks in drives, what machines write. |
| `src/emu/disk-changes.ts` | Changed tracks as bytes: the block that travels to the core and back, applying changes to an image. |
| `src/app/play-settings.ts` | The settings that are kept across visits. |
| `src/app/game-picture.ts` | The picture the user chooses for a game, covers from a file, and screenshots. |
| `src/app/data-care.ts`, `data-watch.ts`, `views/data-notices.ts` | The reminder to export saves, and the notice that stored data has gone: the rules, what they follow, and what is shown. |
| `src/app/views/library.ts`, `storage.ts` | The Library view and the Storage view. |

The database is at version 4. Version 1 had the first three stores, version 2 added the five of the library, version 3 the five of the save states, and version 4 adds `game-pictures`. Each step only adds stores and changes nothing that was there; the browser tests build databases of versions 1, 2 and 3 by hand and check that everything in them is still there.

| Store | Key | Holds |
|---|---|---|
| `rom-meta` | `sha1` | one record per stored ROM |
| `rom-data` | SHA-1 | the bytes of each ROM |
| `settings` | a name | small named values (not used yet) |
| `disk-meta` | `sha256` | one record per stored disk image: size, volume name, when it was added |
| `disk-data` | SHA-256 | the bytes of each disk image, as imported, never changed afterwards |
| `games` | `id` | one record per library entry: title, machine, settings, favourite, note, where its chosen picture came from, and its disks in order, each with an identity of its own and the SHA-256 of its image |
| `game-pictures` | game id | the picture the user chose for a game, a PNG or JPEG file of at most 96 KB |
| `disk-changes` | `[disk id, track]` | one track that a machine wrote to one disk of one game |
| `disk-changes-meta` | `diskId` | how many tracks and bytes are stored for that disk |
| `states` | `id` | one record per save state: its game, its kind (slot, quick save, resume point), name, time, the versions of the state format and of the app, its size and SHA-256, the machine, the Kickstart and the disks it needs, the keys that were down |
| `state-data` | state id | the bytes of each save state, as the core wrote them |
| `state-pictures` | state id | the small picture of each save state, a PNG file |
| `load-undo` | `last` | what "Undo load" needs: the machine as it was before the last load, and the tracks that the load replaced |
| `waiting-saves` | `id` | one record per save state, set of changed tracks or save disk from an imported file of saves whose game is not in the library: the checksums of the disk images that the game must have, and where the item itself is stored |

**Import.** The core reads each file (ADF, ADZ, ZIP, RP9) and hands back the plain disk images and, for everything else, the reason it was left out. An image is stored under its SHA-256, so identical images are stored once. The images of one archive are one game; loose files and files from a folder are one game when their names differ only in a disk number ("Disk 1 of 3", "Disk B"). A numbered disk that arrives later joins its game. An RP9 package is one game by itself: the core reads its manifest and hands over the floppy disks in its order, the title, the machine and a picture, and `src/app/rp9.ts` says which of Ramona's machines and Kickstarts that is. Entries can be merged, split and reordered by hand.

**What a game writes.** The imported image is never changed. The worker hands the page every track the machine wrote: when the drive's motor stops, about once a second while it keeps running, and before a disk leaves its drive, the machine pauses or is switched off, or the page is hidden. The page stores each batch in one transaction, per disk of a game, so a closed tab or a stopped core costs at most the last second of writing. A standard track is stored as its eleven sectors; a track in any other format (a game's own, or copy protection) is stored as its bit cells, exactly as it lies on the disk, and no ADF file can hold it. When the disk goes into a drive again, the machine gets the image together with the stored tracks. "Restore original disk" deletes them.

**Disks to save on.** All of them share one stored image of zeroes and differ only in what is written to them. The formatting of a formatted disk, made by the core with the user's local time, is stored in the same way, as changed tracks, so states, exports and imports need no rule for it. The record of the disk keeps the name and the time of the formatting (`formatted`): that is how "Empty this disk" can format it again, and how a disk with nothing but its formatting on it is told from one that holds a save.

**Settings.** Volume, mute, picture scaling, the border, the Amiga keys, joystick keys and layout, fast loading, pausing while hidden, and the machine with its Kickstart, memory, television standard and drives are kept in `localStorage`, as one small JSON text with a version number: it is read before the first screen is drawn, and a change is stored at once. A text that cannot be read gives the defaults; a text from a newer version of Ramona is left as it is. What a game remembers for itself (the machine with all of that, joystick keys) is part of its record in the database; a record from an earlier version gets the defaults for what it lacks.

**Pictures.** A game shows the picture of its latest save state, the resume point included, and a neutral placeholder until there is one. The user can choose another: the picture on the screen, that of any save state, or a picture file. The choice is a copy, so it stays when the state is deleted. A picture file is drawn anew, at most 368 by 284 pixels, and nothing else of it is kept.

**Data that has gone.** A short list of the stored games, ROMs and save states is kept in `localStorage` and compared with the database at the next start. What is on the list and not stored is named in a notice until the user has read it. When a browser clears all data of the site, the list goes as well and there is nothing to compare; the empty library therefore links to the help. The reminder to export appears when five saves are newer than the last export, and can be switched off.

**A ROM that the table does not list** can be kept if its size is one the core accepts (`rom_sizes` in `ramona_machines`). It is stored under its SHA-1 like any other and can be chosen by hand, and is never chosen automatically.

## Save states and the file of saves

A save state is made by the core (`crates/ramona-wasm`, exports `ramona_state_*`) and is kept in the browser with a record that says what it needs. A state never holds a ROM or a disk image: it names them, and holds only the tracks that the machine had written.

| File | What it does |
|---|---|
| `src/core/state-json.ts` | Reads the core's answers about states, and its refusals, each with a name of its own. |
| `src/app/saves-model.ts` | The decisions that need no browser: names and order of slots, the rule for the disks after a load, matching the games of an imported file. The rule is written out at the top of the file. |
| `src/app/saves-store.ts` | Reading and writing the stores, each operation in one transaction. |
| `src/app/saves.ts` | Save states while the app runs: saving, loading, the resume point, "Undo load", export and import. |
| `src/app/saves-file.ts` | The writer and the strict reader of the file of saves. |
| `src/shared/stored-zip.ts`, `crc32.ts` | The container of that file: a ZIP archive of stored entries, written and read by our own code. |
| `src/app/state-picture.ts` | The small picture of a state. |
| `src/app/views/saves-panel.ts` | The quick controls and the list of states on the Machine view. |

**Whose states.** States belong to the game that is on: the game that was started from the library, or else the game of the disk in the first drive that has one. A machine with no disk of the library in a drive has states of its own, "the machine without a game", with a quick save and slots but no resume point. Each owner has at most one quick save, one resume point and 99 slots.

**The resume point** is written when the machine is switched off, when another game is started, when the page goes out of sight (`visibilitychange`) and when it is put away (`pagehide`). The record, the bytes and the picture go into the stores in one transaction.

**Loading.** Ramona finds the Kickstart and the disk images that the state names, by their checksums, and hands them to the core with the state. The core checks all of it before it changes anything; a state that is damaged, of another version, or missing a ROM or a disk is refused with a sentence that says which, and the machine goes on as it was.

**The disks after a load.** A state carries the tracks that the machine had written to the disks in its drives. After a load they are the truth for those disks: for each disk in a drive, what the library has stored is replaced by the state's tracks. What was replaced goes into `load-undo` in the same transaction, together with the machine as it was, so that "Undo load" brings both back; undoing is itself a load and can be undone. Disks that are not in a drive of the state are not touched. Before a load that would change what is stored for a disk, Ramona names the disk and asks; it knows this beforehand from a stamp of the stored tracks that each state records.

**The file of saves.** "Export saves" on the Storage view, and "Export this game's saves" in the details of a game, write one file; "Import saves" reads it. The format is Ramona's own and is described in [docs/saves-file.md](docs/saves-file.md), which the build also puts into the Help view (`#/help/saves-format`). The download uses a `blob:` address with a link that has the `download` attribute, as the download of a disk does; the Content-Security-Policy is unchanged, and the pictures of states are drawn on canvases, so `img-src` did not have to allow `blob:` either.

**Times.** Each save and each load is timed as the user experiences it: from the request to the moment the state is stored, or the machine runs again. The diagnostics on the Help view list the count, the last, the median and the slowest, against the guides of 0.3 s for a save and 0.5 s for a load.

## Updates, version and notices

The browser looks for a newer version when the app is opened. A page that stays open looks again every hour, and after ten minutes when it comes back into sight or the network returns (`src/app/update-state.ts`, `offline.ts`). A newer version is stored beside the running one. A bar below the header then offers "Update now", which is switched off while a machine is on; a machine that is on in another window is noticed by a Web Lock. Otherwise the newer version starts the next time the app is opened. After an update the bar says so once.

[docs/changelog.md](docs/changelog.md) is the "What's new" page. The build stops if it has no section for the version that is built, so a new version needs its section first.

**A new version.** Before a deployment, raise the version in `Cargo.toml`, `Cargo.lock`, `web/package.json` and `web/package-lock.json`, and describe it in `docs/changelog.md` and `docs/changelog.pl.md`. The `deploy` workflow stops if that version was already deployed from another commit, and tags the commit it deploys, for example `v0.1.0` (`tools/release_version.py`). What the numbers mean is in section 5.2 of the [product requirements](../docs/PRD.md).

[docs/notices.md](docs/notices.md) names the third-party parts of the core, with the licence texts in `docs/licences/`; check it when the Rust toolchain changes. The list comes from `share/doc/rust/COPYRIGHT-library.html` of the toolchain and from the source paths that the built core contains.

## Browsers for the tests

The browser tests run in two Playwright projects, `chromium` and `webkit`, against the built site served by `scripts/serve.ts` below a sub-folder.

Chromium is chosen by the environment variable `RAMONA_CHROMIUM_PATH`:

| Value | Browser |
|---|---|
| not set | `/usr/bin/chromium` if that file exists, otherwise the Chromium that Playwright installs |
| `bundled` | the Chromium that Playwright installs |
| a path | the browser at that path |

WebKit is always the build that Playwright installs: `npx playwright install webkit`, and on a fresh Linux machine `npx playwright install --with-deps chromium webkit`.

The test server uses port 4173. Set `RAMONA_TEST_PORT` to use another one.

At the end of a run, the tests list everything that was skipped or could not be tested, with the reason. A check that did not run never counts as passed.

## Tests and ROMs

No Kickstart ROM is in this repository, and none is used by any test. The files that the tests import are made up: random bytes of the right size, a file that only starts like an encoded ROM, and files that are no ROM at all. The app keeps none of them by itself, which is what the tests check; one test keeps an unrecognised ROM by hand, and that ROM is the test ROM described below.

To test the list of stored ROMs and their deletion, a test puts a made-up record straight into the app's storage. The code for that is in `tests/browser/hooks/` and is bundled by the test itself; it is not part of the build.

The machine is tested with a ROM of its own, `tests/test-rom.ts`: two reset vectors and a 68000 program of about forty instructions, written out word by word with a comment for each. It shows one colour, made of what it reads from the keyboard and the joystick, and a second variant also plays a square wave. A key press changes the colour, which is how the tests of save states tell one moment of the machine from another. One variant shows an interlaced picture whose two fields have different colours. Two more variants write to the disk in DF0 first: one a track in no standard format, the other a standard track, whose words `tests/mfm.ts` encodes from the manuals. The browser tests store the ROM in the app's storage under the identity of a Kickstart, by the same hook, and then start the machine with the Start button, or with "Play" in the library, like a user. Disks in the tests are made-up bytes of the size of a disk image (`tests/disks.ts`), plain, gzip-compressed and in a ZIP archive; where a volume name is needed, the few fields of AmigaDOS that the library reads are filled in. No game and no Workbench disk is used, and the titles in the tests are invented.
