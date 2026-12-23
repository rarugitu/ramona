// Checks on the built site as files, without a browser.

import assert from 'node:assert/strict';
import { readdirSync, readFileSync, statSync } from 'node:fs';
import path from 'node:path';
import { test } from 'node:test';

import { sha256, splitWorker } from '../../scripts/lib/app-version.ts';
import { parseBuildManifest } from '../../src/shared/build-manifest.ts';
import { distDir, repoDir } from './helpers.ts';

function allFiles(folder: string, prefix = ''): string[] {
  return readdirSync(folder, { withFileTypes: true }).flatMap((entry) =>
    entry.isDirectory()
      ? allFiles(path.join(folder, entry.name), `${prefix}${entry.name}/`)
      : [`${prefix}${entry.name}`],
  );
}

const files = allFiles(distDir);
const pages = files.filter((file) => file.endsWith('.html'));
const read = (file: string): string => readFileSync(path.join(distDir, file), 'utf8');

test('the site has its three parts', () => {
  for (const page of ['index.html', 'rom-guide/index.html', 'app/index.html', 'storage-test/index.html']) {
    assert.ok(pages.includes(page), `${page} is missing`);
  }
});

test('every page carries a content security policy that allows only its own address', () => {
  for (const page of pages) {
    const policy = /<meta http-equiv="Content-Security-Policy" content="([^"]+)">/.exec(read(page))?.[1];
    assert.ok(policy, `${page} has no policy`);
    assert.match(policy, /default-src 'none'/, page);
    // No source other than the page's own address and, for the app, its own WebAssembly.
    const sources = policy
      .split(';')
      .flatMap((directive) => directive.trim().split(/\s+/).slice(1));
    for (const source of sources) {
      assert.ok(["'none'", "'self'", "'wasm-unsafe-eval'"].includes(source), `${page} allows ${source}`);
    }
  }
  assert.ok(!read('index.html').includes('<script'), 'the project page runs no script');
});

test('pages load files only by relative addresses', () => {
  for (const page of pages) {
    const html = read(page);
    assert.ok(!html.includes('{{'), `${page} has an unfilled placeholder`);
    // The Polish pages are in folders called `pl` (decision D68).
    assert.match(html, page.split('/').includes('pl') ? /<html lang="pl">/ : /<html lang="en">/, page);
    // Everything the page loads by itself: scripts, styles, icons, manifests.
    const loaded = [...html.matchAll(/<(?:script|link|img|source|iframe)\b[^>]*?\b(?:src|href)="([^"]*)"/g)].map(
      (match) => match[1] as string,
    );
    for (const address of loaded) {
      assert.ok(!/^[a-z][a-z0-9+.-]*:|^\/\//i.test(address), `${page} loads ${address} from another address`);
      assert.ok(!address.startsWith('/'), `${page} loads ${address} from the root of the host`);
      const target = path.posix.normalize(path.posix.join(path.posix.dirname(page), address));
      assert.ok(files.includes(target), `${page} loads ${address}, which is not in the build`);
    }
    // Links to other sites are for people to follow, and open without access to this page.
    for (const link of html.match(/<a\b[^>]*href="https?:[^>]*>/g) ?? []) {
      if (page === 'index.html' || page === 'pl/index.html') continue;
      assert.match(link, /rel="noopener noreferrer"/, `${page}: ${link}`);
    }
  }
});

test('scripts and styles name no other address to load from', () => {
  for (const file of files.filter((name) => /\.(js|css)$/.test(name))) {
    const content = read(file);
    assert.ok(!/@import|url\(\s*["']?https?:/i.test(content), `${file} imports from another address`);
    assert.ok(!/\b(?:fetch|importScripts|import)\(\s*["'`]https?:/.test(content), `${file} fetches from another address`);
  }
});

test('the build manifest describes the app exactly', () => {
  const manifest = parseBuildManifest(JSON.parse(read('app/build-manifest.json')));
  const appFiles = files.filter((file) => file.startsWith('app/')).map((file) => file.slice(4));
  // Everything except the worker and the manifest itself is listed.
  assert.deepEqual(
    manifest.files.map((file) => file.path).sort(),
    appFiles.filter((file) => file !== 'sw.js' && file !== 'build-manifest.json').sort(),
  );
  for (const file of manifest.files) {
    const content = readFileSync(path.join(distDir, 'app', file.path));
    assert.equal(sha256(content), file.sha256, file.path);
    assert.equal(content.length, file.size, file.path);
  }
  // The worker carries the same manifest, and the page names the same build.
  assert.deepEqual(splitWorker(read('app/sw.js')).manifest, manifest);
  assert.ok(read('app/index.html').includes(`<meta name="ramona-build" content="${manifest.build}">`));
  const cargo = readFileSync(path.join(repoDir, 'Cargo.toml'), 'utf8');
  assert.ok(cargo.includes(`version = "${manifest.version}"`), 'the version is the one of the Cargo workspace');
});

test('the app names its files after their content', () => {
  const index = read('app/index.html');
  const script = /<script type="module" src="(app\.[0-9a-f]{10}\.js)">/.exec(index)?.[1];
  const style = /<link rel="stylesheet" href="(app\.[0-9a-f]{10}\.css)">/.exec(index)?.[1];
  assert.ok(script && style);
  for (const name of [script, style]) {
    const hash = name.split('.')[1];
    assert.equal(sha256(readFileSync(path.join(distDir, 'app', name))).slice(0, 10), hash, name);
  }
  const core = files.find((file) => /^app\/ramona-core\.[0-9a-f]{10}\.wasm$/.test(file));
  assert.ok(core);
  assert.ok(read(`app/${script}`).includes(path.posix.basename(core)), 'the script names the core it belongs to');

  // The worker that runs the machine and the audio worklet: named after
  // their content, named by the script, and part of the offline copy.
  const manifest = parseBuildManifest(JSON.parse(read('app/build-manifest.json')));
  for (const pattern of [/^app\/emu-worker\.[0-9a-f]{10}\.js$/, /^app\/inspect-worker\.[0-9a-f]{10}\.js$/, /^app\/audio-worklet\.[0-9a-f]{10}\.js$/]) {
    const found = files.filter((file) => pattern.test(file));
    assert.equal(found.length, 1, String(pattern));
    const name = path.posix.basename(found[0] ?? '');
    assert.equal(sha256(readFileSync(path.join(distDir, 'app', name))).slice(0, 10), name.split('.')[1], name);
    assert.ok(read(`app/${script}`).includes(name), `the script names ${name}`);
    assert.ok(manifest.files.some((file) => file.path === name), `the manifest lists ${name}`);
  }
});

test('the worker and the worklet are plain scripts that load nothing else', () => {
  const worker = read(`app/${path.posix.basename(files.find((file) => /^app\/emu-worker\./.test(file)) ?? '')}`);
  const worklet = read(`app/${path.posix.basename(files.find((file) => /^app\/audio-worklet\./.test(file)) ?? '')}`);
  for (const [name, content] of [['the worker', worker], ['the worklet', worklet]] as const) {
    // Classic scripts: a module worker or worklet does not start in every browser the app supports.
    assert.ok(!/^\s*(import|export)\s/m.test(content), `${name} is a module`);
    assert.ok(!/importScripts\s*\(/.test(content), `${name} loads another script`);
    assert.ok(!/https?:\/\//.test(content), `${name} names an address`);
  }
  // The worker fetches one thing, the core, from the address the page gives it.
  assert.equal(worker.match(/\bfetch\(/g)?.length, 1);
  assert.ok(!/\bfetch\(|XMLHttpRequest|WebSocket/.test(worklet), 'the worklet talks to no network');
  assert.ok(worklet.includes('registerProcessor'));
  // Nothing that needs a header from the host: no shared memory (constraint A2).
  for (const content of [worker, worklet, read(`app/${path.posix.basename(files.find((file) => /^app\/app\..*\.js$/.test(file)) ?? '')}`)]) {
    assert.ok(!/SharedArrayBuffer|Atomics\./.test(content));
  }
});

test('the ROM guide in the build is the one in the repository', () => {
  const source = readFileSync(path.join(repoDir, 'docs', 'rom-guide.md'), 'utf8');
  const script = read(`app/${files.find((file) => /^app\/app\..*\.js$/.test(file))?.slice(4)}`);
  const page = read('rom-guide/index.html');
  // Every checksum of the guide's table is in both renderings.
  const checksums = source.match(/\b[0-9a-f]{40}\b/g) ?? [];
  assert.ok(checksums.length >= 6);
  for (const checksum of checksums) {
    assert.ok(page.includes(checksum), `the guide page lacks ${checksum}`);
    assert.ok(script.includes(checksum), `the app's guide lacks ${checksum}`);
  }
});

test('the first load stays far below the limit', () => {
  // Requirement OFF-7: 5 MB.
  const appBytes = files
    .filter((file) => file.startsWith('app/'))
    .reduce((sum, file) => sum + statSync(path.join(distDir, file)).size, 0);
  // Far below: a guard of our own, which allows for every document in two languages.
  assert.ok(appBytes < 1.5 * 1024 * 1024, `the app is ${appBytes} bytes`);
});

test('the web app manifest and its icons are complete, relative, and part of the offline copy', () => {
  // Requirement OFF-6. What a browser needs to offer the installation.
  const manifest = JSON.parse(read('app/manifest.webmanifest')) as { name: string; description: string; start_url: string; scope: string; display: string; id?: string; icons: { src: string; sizes: string; type: string; purpose: string }[] };
  assert.equal(manifest.name, 'Ramona');
  assert.equal(manifest.description, 'An Amiga emulator for your web browser.');
  assert.equal(manifest.display, 'standalone');
  // Relative to the manifest, so that the app can lie in any folder; without an `id`, which would be taken from the root of the host.
  assert.equal(manifest.start_url, './');
  assert.equal(manifest.scope, './');
  assert.equal(manifest.id, undefined);
  const stored = parseBuildManifest(JSON.parse(read('app/build-manifest.json'))).files.map((file) => file.path);
  assert.ok(stored.includes('manifest.webmanifest'));
  for (const icon of manifest.icons) {
    assert.ok(stored.includes(icon.src), `${icon.src} is not in the offline copy`);
    if (icon.type !== 'image/png') continue;
    const png = readFileSync(path.join(distDir, 'app', icon.src));
    assert.equal(png.subarray(1, 4).toString('latin1'), 'PNG');
    assert.equal(`${png.readUInt32BE(16)}x${png.readUInt32BE(20)}`, icon.sizes, icon.src);
  }
  for (const [size, purpose] of [['192x192', 'any'], ['512x512', 'any'], ['512x512', 'maskable']]) {
    assert.ok(manifest.icons.some((icon) => icon.sizes === size && icon.purpose === purpose && icon.type === 'image/png'), `${size} ${purpose}`);
  }
  const touch = /<link rel="apple-touch-icon" href="([^"]+)">/.exec(read('app/index.html'))?.[1] ?? '';
  assert.ok(stored.includes(touch), 'the icon for the Dock and the home screen');
});

test('nothing copyrighted and nothing unexpected is in the build', () => {
  for (const file of files) {
    assert.match(file, /\.(html|js|css|wasm|svg|json|webmanifest)$|^app\/icon-[a-z0-9-]+\.[0-9a-f]{10}\.png$|^\.nojekyll$/, file);
  }
});
