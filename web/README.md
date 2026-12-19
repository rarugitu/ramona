# The web shell

Everything that runs in the browser around the emulation core: the app shell, the public project page, the ROM guide page and the Safari storage test. The output is a plain folder of static files, `web/dist`, that works on any static host and in any sub-folder.

It identifies and stores Kickstart ROMs, works offline, and runs the emulated machine: picture, sound, keyboard, mouse, joystick and disk drives, on the Machine view. There is no game library yet. How the machine is connected to the browser is described under [The emulated machine](#the-emulated-machine).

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
src/shared/         code used by the app, the worker and the build: the Markdown converter, the build manifest
src/site/           the project page and the frame of the ROM guide page
src/storage-test/   the Safari storage test page, with a script and a worker of its own
scripts/            the build and the static server
tests/unit/         unit tests, run by Node
tests/test-rom.ts   the test ROM: a small 68000 program, written out word by word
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
| `src/emu/audio-ring.ts` | The buffer between the machine and the sound card, and what it does when they drift apart. |
| `src/worker/audio-worklet.ts` | Wraps that buffer for the browser's audio thread. |
| `src/emu/protocol.ts` | Every message between page, worker and worklet. |
| `src/app/emulator.ts` | The page's side: starts the worker, sends input, keeps what the views show. |
| `src/app/screen.ts` | Draws the picture on a canvas; fitting, proportions, interlace. |
| `src/app/sound.ts` | The audio context, volume and mute. |
| `src/app/input.ts`, `input-map.ts` | Keyboard, joystick keys and mouse; the rules are in `input-map.ts`. |
| `src/app/views/machine.ts` | The Machine view. |

Each of these files begins with a description of what it does and why; the short version follows.

**Pace.** A field of the machine covers 19.968 ms of machine time. The worker keeps the real time at which the next field is due and moves it on by the machine time each field covered, so the machine follows `performance.now()` exactly, however late timers fire. If it falls behind, it catches up by at most two fields in a row. If it is more than three fields behind, it gives the debt up and counts the fields as dropped: a machine that is too slow runs slow, and never tries to make up for it for ever. Speed and dropped fields are on the status line and in the diagnostics.

**Picture.** Each field is copied out of the core once, into a buffer that is transferred to the page and handed back afterwards. The page draws it on a 2D canvas when the browser asks for a picture. Rows are shown twice as high; the two fields of an interlaced picture are woven together. The picture is shown 1.347 times as wide as high, which follows from the PAL standard and the machine's pixel clock (the derivation is in `screen.ts`).

**Sound.** The machine produces samples at the rate of the browser's sound output. The worker sends them straight to an audio worklet, which keeps about 60 ms in a ring buffer. If the mean fill level leaves the band from 30 to 90 ms, one sample in 128 is left out or played twice, where the signal changes least. Running empty fades out; far too much sound is cut back to 60 ms. Sound starts with the Start button, because browsers allow it only after the user has done something. Without audio worklets the machine runs in silence, and the view says so.

**Keyboard and mouse.** The machine has the keyboard while its picture has the focus: every key the Amiga has goes to it, by key position, with the table of keys coming from the core. Control+Alt with a letter is a shortcut of Ramona and is not sent on; Control+Alt+K gives the keyboard back to the page, and so does a click elsewhere. The arrow keys and the space bar are the joystick in port 2 unless that is switched off. A click on the picture captures the mouse for port 1; Esc releases it.

**Disks.** A file chosen with "Insert disk…" or dropped on the Machine view is read by the core (ADF, ADZ, ZIP), and the first disk image in it goes into the drive. What the machine writes stays in memory; "Download disk as ADF" saves the disk as it is now. Storing disks and their changes in the browser comes with the game library.

**If the core stops.** A panic in the core is a trap in WebAssembly. The worker reads the panic message from the core, reports it and is ended; the view shows the message, and the next start makes a new worker.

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

No Kickstart ROM is in this repository, and none is used by any test. The files that the tests import are made up: random bytes of the right size, a file that only starts like an encoded ROM, and files that are no ROM at all. The app keeps none of them, which is what the tests check.

To test the list of stored ROMs and their deletion, a test puts a made-up record straight into the app's storage. The code for that is in `tests/browser/hooks/` and is bundled by the test itself; it is not part of the build.

The machine is tested with a ROM of its own, `tests/test-rom.ts`: two reset vectors and a 68000 program of about forty instructions, written out word by word with a comment for each. It shows one colour, made of what it reads from the keyboard and the joystick, and a second variant also plays a square wave. The browser tests store it in the app's storage under the identity of a Kickstart, by the same hook, and then start the machine with the Start button like a user. Disks in the tests are made-up bytes of the size of a disk image, plain, gzip-compressed and in a ZIP archive.
