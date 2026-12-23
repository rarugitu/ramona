// The app's service worker: it stores the complete app on the device and
// answers the app's requests from that copy (requirements OFF-1 to OFF-3).
//
// How versions change (requirement UPD-1 and constraint A4):
//
// - The build writes the manifest of its files into this script. A new
//   build therefore has a different worker script, which is how the browser
//   notices an update.
// - A new worker stores its version completely while the old one keeps
//   serving. It does not take over by itself: it waits until every page of
//   the app is closed, so the new version starts with the next start. The
//   page can ask it to take over earlier, after the user agreed.
// - When it takes over, it removes the caches of older versions. It then
//   takes charge of the pages that no worker serves yet: on a first visit
//   that is the page that is open, which can go on without a network from
//   then on. A page of another version gets nothing wrong from it: files are
//   named after their content, and what is not in the manifest is fetched.
//
// The logic is in `offline-cache.ts`; this file connects it to the browser.

import { parseBuildManifest, type BuildManifest } from '../shared/build-manifest.ts';
import type { WorkerMessage, WorkerRequest } from './messages.ts';
import {
  isStoredCompletely,
  manifestPathFor,
  removeOtherVersions,
  storedResponse,
  storeVersion,
  type OfflineEnvironment,
} from './offline-cache.ts';

declare const self: ServiceWorkerGlobalScope;
/** Replaced by the build with the manifest of this version. */
declare const __BUILD_MANIFEST__: unknown;

const manifest: BuildManifest = parseBuildManifest(__BUILD_MANIFEST__);

const environment: OfflineEnvironment = {
  caches: self.caches,
  fetch: (url, init) => self.fetch(url, init),
  scope: self.registration.scope,
};

async function tellPages(message: WorkerMessage): Promise<void> {
  const pages = await self.clients.matchAll({ type: 'window', includeUncontrolled: true });
  for (const page of pages) page.postMessage(message);
}

async function status(): Promise<WorkerMessage> {
  return {
    type: 'status',
    version: manifest.version,
    build: manifest.build,
    complete: await isStoredCompletely(manifest, environment),
  };
}

self.addEventListener('install', (event) => {
  event.waitUntil(
    storeVersion(manifest, environment).catch(async (error: unknown) => {
      const reason = error instanceof Error ? error.message : String(error);
      await tellPages({ type: 'store-failed', build: manifest.build, reason });
      // Failing the installation keeps the previous version, if there is
      // one, in charge.
      throw error;
    }),
  );
});

self.addEventListener('activate', (event) => {
  event.waitUntil(removeOtherVersions(manifest, environment).then(() => self.clients.claim()));
});

self.addEventListener('fetch', (event) => {
  const request = event.request;
  if (request.method !== 'GET') return;
  const path = manifestPathFor(request.url, environment.scope);
  if (path === null || !manifest.files.some((file) => file.path === path)) return;
  event.respondWith(
    storedResponse(request.url, manifest, environment).then(
      // The stored copy can be gone, for example when the browser cleared
      // it. The network then answers, and the page is told to repair.
      (stored) => stored ?? self.fetch(request),
    ),
  );
});

self.addEventListener('message', (event) => {
  const request = event.data as WorkerRequest | null;
  const reply = (message: WorkerMessage): void => {
    const port = event.ports[0];
    if (port !== undefined) port.postMessage(message);
    else event.source?.postMessage(message);
  };

  if (request?.type === 'status') {
    event.waitUntil(status().then(reply));
  } else if (request?.type === 'repair') {
    event.waitUntil(
      storeVersion(manifest, environment)
        .catch((error: unknown) =>
          tellPages({
            type: 'store-failed',
            build: manifest.build,
            reason: error instanceof Error ? error.message : String(error),
          }),
        )
        .then(status)
        .then(reply),
    );
  } else if (request?.type === 'apply-update') {
    event.waitUntil(self.skipWaiting());
  }
});
