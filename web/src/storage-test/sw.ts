// The storage test page's own service worker. It keeps the page's files, so
// that the page opens without a network, and nothing else. Its scope is the
// page's folder.
//
// It never touches the marker cache (`ramona-storage-test-marker`): that one
// belongs to the test.

// Makes this file a module, so that its names stay its own.
export {};

declare const self: ServiceWorkerGlobalScope;
/** Replaced by the build: the files of the page, and an identifier of their content. */
declare const __FILES__: string[];
declare const __BUILD__: string;

const PREFIX = 'ramona-storage-test-page:';
const CACHE = `${PREFIX}${__BUILD__}`;

self.addEventListener('install', (event) => {
  event.waitUntil(
    (async () => {
      const cache = await caches.open(CACHE);
      await cache.addAll(__FILES__.map((file) => new Request(new URL(file, self.registration.scope), { cache: 'reload' })));
      await self.skipWaiting();
    })(),
  );
});

self.addEventListener('activate', (event) => {
  event.waitUntil(
    (async () => {
      for (const name of await caches.keys()) {
        if (name.startsWith(PREFIX) && name !== CACHE) await caches.delete(name);
      }
      await self.clients.claim();
    })(),
  );
});

self.addEventListener('fetch', (event) => {
  const request = event.request;
  if (request.method !== 'GET') return;
  const url = new URL(request.url);
  const scope = new URL(self.registration.scope);
  if (url.origin !== scope.origin || !url.pathname.startsWith(scope.pathname)) return;
  let path = url.pathname.slice(scope.pathname.length);
  if (path === '') path = 'index.html';
  if (!__FILES__.includes(path)) return;
  event.respondWith(
    (async () => {
      const cache = await caches.open(CACHE);
      return (await cache.match(new URL(path, scope).href)) ?? fetch(request);
    })(),
  );
});
