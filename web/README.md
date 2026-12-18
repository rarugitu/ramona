# The web shell

Everything that runs in the browser around the emulation core: the app shell, the public project page, the ROM guide page and the Safari storage test. The output is a plain folder of static files, `web/dist`, that works on any static host and in any sub-folder.

This is a skeleton. It identifies and stores Kickstart ROMs, works offline and shows where things stand; it does not emulate anything yet.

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
src/sw/             the service worker and the logic of the offline copy
src/shared/         code used by the app, the worker and the build: the Markdown converter, the build manifest
src/site/           the project page and the frame of the ROM guide page
src/storage-test/   the Safari storage test page, with a script and a worker of its own
scripts/            the build and the static server
tests/unit/         unit tests, run by Node
tests/browser/      browser tests, run by Playwright
```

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
