import assert from 'node:assert/strict';
import { test } from 'node:test';

import { composeWorker, makeAppVersion, sha256, splitWorker } from '../../scripts/lib/app-version.ts';
import { contentTypeFor, isSafePath, parseBuildManifest, type BuildManifest } from '../../src/shared/build-manifest.ts';
import {
  cacheName,
  COMPLETE_MARKER,
  isStoredCompletely,
  manifestPathFor,
  removeOtherVersions,
  storedResponse,
  StoreError,
  storeVersion,
  type CacheLike,
  type CacheStorageLike,
  type OfflineEnvironment,
} from '../../src/sw/offline-cache.ts';

const SCOPE = 'https://example.org/sub/app/';

/** Cache storage in memory, with the few operations the app uses. */
class FakeCaches implements CacheStorageLike {
  readonly stores = new Map<string, Map<string, Response>>();
  /** Makes writing fail, as a full disk would. */
  failWrites = false;

  open(name: string): Promise<CacheLike> {
    let store = this.stores.get(name);
    if (store === undefined) {
      store = new Map();
      this.stores.set(name, store);
    }
    const entries = store;
    return Promise.resolve({
      match: (url: string) => Promise.resolve(entries.get(url)?.clone()),
      put: (url: string, response: Response) => {
        if (this.failWrites) return Promise.reject(new Error('quota exceeded'));
        entries.set(url, response);
        return Promise.resolve();
      },
    });
  }
  has(name: string): Promise<boolean> {
    return Promise.resolve(this.stores.has(name));
  }
  delete(name: string): Promise<boolean> {
    return Promise.resolve(this.stores.delete(name));
  }
  keys(): Promise<string[]> {
    return Promise.resolve([...this.stores.keys()]);
  }
}

const FILES: Record<string, string> = {
  'index.html': '<!doctype html><title>app</title>',
  'app.abc.js': 'console.log("app")',
  'core.def.wasm': 'not really wasm',
};

function manifestOf(files: Record<string, string>, build = 'aaaaaaaaaaaaaaaa'): BuildManifest {
  return {
    format: 1,
    version: '0.0.0',
    build,
    files: Object.entries(files).map(([path, content]) => ({
      path,
      sha256: sha256(content),
      size: Buffer.byteLength(content),
    })),
  };
}

function environmentWith(served: Record<string, string>): OfflineEnvironment & { caches: FakeCaches; requests: string[] } {
  const requests: string[] = [];
  return {
    caches: new FakeCaches(),
    requests,
    scope: SCOPE,
    fetch: (url, init) => {
      requests.push(url);
      assert.equal(init.cache, 'no-store', 'files are fetched past the browser cache');
      const path = url.slice(SCOPE.length);
      const content = served[path];
      return Promise.resolve(content === undefined ? new Response('missing', { status: 404 }) : new Response(content));
    },
  };
}

test('a version is stored with every file and the marker', async () => {
  const manifest = manifestOf(FILES);
  const environment = environmentWith(FILES);
  await storeVersion(manifest, environment);

  const name = cacheName(SCOPE, manifest.build);
  assert.deepEqual([...environment.caches.stores.keys()], [name]);
  const stored = environment.caches.stores.get(name);
  assert.deepEqual(
    [...(stored?.keys() ?? [])].sort(),
    [COMPLETE_MARKER, 'app.abc.js', 'core.def.wasm', 'index.html'].map((path) => SCOPE + path).sort(),
  );
  assert.equal(stored?.get(`${SCOPE}core.def.wasm`)?.headers.get('Content-Type'), 'application/wasm');
  assert.equal(await isStoredCompletely(manifest, environment), true);
});

test('a file with the wrong content stops everything: nothing is stored', async () => {
  const manifest = manifestOf(FILES);
  // The site was updated in the meantime: one file is already the next version.
  const environment = environmentWith({ ...FILES, 'app.abc.js': 'console.log("newer")' });
  await assert.rejects(storeVersion(manifest, environment), (error: unknown) => {
    assert.ok(error instanceof StoreError);
    assert.match(error.message, /app\.abc\.js is not the file this version expects/);
    return true;
  });
  assert.equal(environment.caches.stores.size, 0);
  assert.equal(await isStoredCompletely(manifest, environment), false);
});

test('a file that cannot be fetched stops everything', async () => {
  const manifest = manifestOf(FILES);
  const { 'core.def.wasm': _, ...withoutCore } = FILES;
  const environment = environmentWith(withoutCore);
  await assert.rejects(storeVersion(manifest, environment), /core\.def\.wasm could not be fetched \(status 404\)/);
  assert.equal(environment.caches.stores.size, 0);

  const offline: OfflineEnvironment = { ...environment, fetch: () => Promise.reject(new TypeError('offline')) };
  await assert.rejects(storeVersion(manifest, offline), StoreError);
  assert.equal(environment.caches.stores.size, 0);
});

test('a failed attempt leaves an earlier complete copy alone, and a failed write leaves none', async () => {
  const manifest = manifestOf(FILES);
  const environment = environmentWith(FILES);
  await storeVersion(manifest, environment);

  // Repairing while offline: the fetches fail, the stored copy stays.
  const offline: OfflineEnvironment = { ...environment, fetch: () => Promise.reject(new TypeError('offline')) };
  await assert.rejects(storeVersion(manifest, offline), StoreError);
  assert.equal(await isStoredCompletely(manifest, environment), true);

  // The browser refuses to write: no half-written cache is left behind.
  environment.caches.failWrites = true;
  await assert.rejects(storeVersion(manifest, environment), /refused to store/);
  assert.equal(environment.caches.stores.size, 0);
});

test('a cache without its marker or with a file missing is not complete', async () => {
  const manifest = manifestOf(FILES);
  const environment = environmentWith(FILES);
  await storeVersion(manifest, environment);
  const stored = environment.caches.stores.get(cacheName(SCOPE, manifest.build));
  assert.ok(stored);

  const marker = stored.get(SCOPE + COMPLETE_MARKER);
  stored.delete(SCOPE + COMPLETE_MARKER);
  assert.equal(await isStoredCompletely(manifest, environment), false);
  assert.ok(marker);
  stored.set(SCOPE + COMPLETE_MARKER, marker);
  assert.equal(await isStoredCompletely(manifest, environment), true);

  stored.delete(`${SCOPE}app.abc.js`);
  assert.equal(await isStoredCompletely(manifest, environment), false);
});

test('requests are answered from this version only', async () => {
  const manifest = manifestOf(FILES);
  const environment = environmentWith(FILES);
  await storeVersion(manifest, environment);

  const text = async (url: string): Promise<string | undefined> =>
    (await storedResponse(url, manifest, environment))?.text();
  assert.equal(await text(`${SCOPE}app.abc.js`), FILES['app.abc.js']);
  assert.equal(await text(SCOPE), FILES['index.html'], 'the folder itself is index.html');
  assert.equal(await text(`${SCOPE}index.html?x=1#y`), FILES['index.html'], 'query and fragment are ignored');
  assert.equal(await text(`${SCOPE}unknown.js`), undefined);
  assert.equal(await text('https://example.org/sub/other/app.abc.js'), undefined, 'outside the folder');
  assert.equal(await text('https://elsewhere.example/sub/app/app.abc.js'), undefined, 'another site');

  // A file that only another version has is not served, even if it is in a cache.
  const other = manifestOf({ ...FILES, 'extra.js': 'x' }, 'bbbbbbbbbbbbbbbb');
  const otherEnvironment = { ...environmentWith({ ...FILES, 'extra.js': 'x' }), caches: environment.caches };
  await storeVersion(other, otherEnvironment);
  assert.equal(await text(`${SCOPE}extra.js`), undefined);
});

test('taking over removes the other versions of this app, and nothing else', async () => {
  const manifest = manifestOf(FILES, 'bbbbbbbbbbbbbbbb');
  const environment = environmentWith(FILES);
  await storeVersion(manifestOf(FILES, 'aaaaaaaaaaaaaaaa'), environment);
  await storeVersion(manifest, environment);
  await environment.caches.open('ramona-storage-test-marker');
  await environment.caches.open('ramona-app:/another/folder/:aaaaaaaaaaaaaaaa');

  const removed = await removeOtherVersions(manifest, environment);
  assert.deepEqual(removed, [cacheName(SCOPE, 'aaaaaaaaaaaaaaaa')]);
  assert.deepEqual([...environment.caches.stores.keys()].sort(), [
    'ramona-app:/another/folder/:aaaaaaaaaaaaaaaa',
    'ramona-app:/sub/app/:bbbbbbbbbbbbbbbb',
    'ramona-storage-test-marker',
  ]);
});

test('request addresses map to manifest paths', () => {
  assert.equal(manifestPathFor(SCOPE, SCOPE), 'index.html');
  assert.equal(manifestPathFor(`${SCOPE}a/b.js`, SCOPE), 'a/b.js');
  assert.equal(manifestPathFor(`${SCOPE}a/`, SCOPE), 'a/index.html');
  assert.equal(manifestPathFor(`${SCOPE}a%20b.js`, SCOPE), 'a b.js');
  assert.equal(manifestPathFor('https://example.org/sub/', SCOPE), null);
  assert.equal(manifestPathFor('https://example.org/sub/apple/x.js', SCOPE), null);
  assert.equal(manifestPathFor('not a url', SCOPE), null);
});

test('build manifests are checked', () => {
  const good = manifestOf(FILES);
  assert.deepEqual(parseBuildManifest(JSON.parse(JSON.stringify(good))), good);
  const broken: unknown[] = [
    null,
    [],
    { ...good, format: 2 },
    { ...good, version: '' },
    { ...good, build: 'short' },
    { ...good, files: [] },
    { ...good, files: good.files.filter((file) => file.path !== 'index.html') },
    { ...good, files: [...good.files, good.files[0]] },
    { ...good, files: [...good.files, { path: '../escape.js', sha256: sha256('x'), size: 1 }] },
    { ...good, files: [...good.files, { path: 'a.js', sha256: 'abc', size: 1 }] },
    { ...good, files: [...good.files, { path: 'a.js', sha256: sha256('x'), size: -1 }] },
  ];
  for (const value of broken) assert.throws(() => parseBuildManifest(value), Error, JSON.stringify(value));
});

test('paths and media types', () => {
  for (const path of ['index.html', 'a/b/c.js', 'app.1234.css']) assert.ok(isSafePath(path), path);
  for (const path of ['', '/a.js', '../a.js', 'a/../b.js', 'a//b.js', './a.js', 'a\\b.js', 'a.js?x', 'a.js#x']) {
    assert.ok(!isSafePath(path), path);
  }
  assert.equal(contentTypeFor('ramona-core.abc.wasm'), 'application/wasm');
  assert.equal(contentTypeFor('index.html'), 'text/html; charset=utf-8');
  assert.equal(contentTypeFor('app.abc.JS'), 'text/javascript; charset=utf-8');
  assert.equal(contentTypeFor('unknown.bin'), 'application/octet-stream');
});

test('a version is identified by the content of all its files', () => {
  const encode = (text: string): Uint8Array => new TextEncoder().encode(text);
  const files = new Map([
    ['index.html', encode('<meta name="ramona-build" content="{{build}}">')],
    ['app.js', encode('one')],
  ]);
  const first = makeAppVersion(files, '0.0.0');
  assert.match(first.manifest.build, /^[0-9a-f]{16}$/);
  assert.equal(makeAppVersion(files, '0.0.0').manifest.build, first.manifest.build, 'the same files give the same build');

  const index = new TextDecoder().decode(first.files.get('index.html'));
  assert.equal(index, `<meta name="ramona-build" content="${first.manifest.build}">`);
  assert.equal(first.manifest.files.find((file) => file.path === 'index.html')?.sha256, sha256(index));
  assert.deepEqual(parseBuildManifest(first.manifest), first.manifest);

  const changed = makeAppVersion(new Map([...files, ['app.js', encode('two')]]), '0.0.0');
  assert.notEqual(changed.manifest.build, first.manifest.build);
  assert.notEqual(makeAppVersion(files, '0.0.1').manifest.build, first.manifest.build);
  assert.throws(() => makeAppVersion(new Map([['app.js', encode('one')]]), '0.0.0'), /no index\.html/);
  assert.throws(() => makeAppVersion(new Map([['index.html', encode('<html>')]]), '0.0.0'), /build identifier/);
});

test('the manifest travels in the first line of the service worker', () => {
  const manifest = manifestOf(FILES);
  const script = composeWorker(manifest, '(()=>{"worker code"})();\n');
  const parts = splitWorker(script);
  assert.deepEqual(parts.manifest, manifest);
  assert.equal(parts.workerCode, '(()=>{"worker code"})();\n');
  assert.throws(() => splitWorker('(()=>{})();'), /does not start with a build manifest/);
});
