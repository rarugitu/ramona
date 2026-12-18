// How the app is stored for offline use. The service worker in `sw.ts` is a
// thin layer over these functions, which are tested without a browser.
//
// The rules (PRD requirements OFF-1 to OFF-3 and constraint A4):
//
// - One version of the app is one cache, named after the build.
// - A version is stored completely or not at all. Every file is fetched and
//   its checksum compared with the build manifest before anything is
//   written, and a marker is written last. A cache without the marker is
//   never served from.
// - A request is answered from the cache of this worker's own build and from
//   no other, so the app never runs as a mixture of two versions.

import { contentTypeFor, type BuildManifest } from '../shared/build-manifest.ts';

/** The part of a browser cache that is used here. */
export interface CacheLike {
  match(url: string): Promise<Response | undefined>;
  put(url: string, response: Response): Promise<void>;
}

/** The part of the browser's cache storage that is used here. */
export interface CacheStorageLike {
  open(name: string): Promise<CacheLike>;
  has(name: string): Promise<boolean>;
  delete(name: string): Promise<boolean>;
  keys(): Promise<string[]>;
}

export interface OfflineEnvironment {
  caches: CacheStorageLike;
  fetch(url: string, init: RequestInit): Promise<Response>;
  /** The folder the app is served from, as an absolute address ending in `/`. */
  scope: string;
}

/** Why a version could not be stored. */
export class StoreError extends Error {
  constructor(message: string) {
    super(message);
    this.name = 'StoreError';
  }
}

/** The entry written last; its presence says that the cache is complete. */
export const COMPLETE_MARKER = '__ramona-stored-completely__';

/**
 * Caches of all versions of the app at one address share this prefix. The
 * path is part of it, so that a second copy of Ramona in another folder of
 * the same site keeps its own caches.
 */
export function cachePrefix(scope: string): string {
  return `ramona-app:${new URL(scope).pathname}:`;
}

export function cacheName(scope: string, build: string): string {
  return `${cachePrefix(scope)}${build}`;
}

/**
 * Maps the address of a request to a path in the manifest, or to `null` if
 * the request is not for a file of the app. The folder itself means
 * `index.html`. A query string is ignored.
 */
export function manifestPathFor(requestUrl: string, scope: string): string | null {
  let url: URL;
  let base: URL;
  try {
    url = new URL(requestUrl);
    base = new URL(scope);
  } catch {
    return null;
  }
  if (url.origin !== base.origin || !url.pathname.startsWith(base.pathname)) return null;
  let path: string;
  try {
    path = decodeURIComponent(url.pathname.slice(base.pathname.length));
  } catch {
    return null;
  }
  if (path === '') return 'index.html';
  if (path.endsWith('/')) return `${path}index.html`;
  return path;
}

async function sha256Hex(bytes: ArrayBuffer): Promise<string> {
  const digest = await crypto.subtle.digest('SHA-256', bytes);
  return Array.from(new Uint8Array(digest), (byte) => byte.toString(16).padStart(2, '0')).join('');
}

/**
 * Stores the version described by `manifest`, completely or not at all.
 * Throws a {@link StoreError} and leaves no cache behind if any file cannot
 * be fetched or does not match its checksum.
 */
export async function storeVersion(manifest: BuildManifest, environment: OfflineEnvironment): Promise<void> {
  const name = cacheName(environment.scope, manifest.build);

  // Everything is fetched and checked before anything is written.
  const fetched = await Promise.all(
    manifest.files.map(async (file) => {
      const url = new URL(file.path, environment.scope).href;
      let response: Response;
      try {
        // `no-store` goes past the browser's ordinary cache, which could
        // still hold a file of the previous version under the same name.
        response = await environment.fetch(url, { cache: 'no-store', credentials: 'omit', redirect: 'follow' });
      } catch {
        throw new StoreError(`${file.path} could not be fetched`);
      }
      if (!response.ok) throw new StoreError(`${file.path} could not be fetched (status ${response.status})`);
      const bytes = await response.arrayBuffer();
      if ((await sha256Hex(bytes)) !== file.sha256) {
        // Typical causes: the site was updated while this version was being
        // stored, or the host changes files on the way.
        throw new StoreError(`${file.path} is not the file this version expects`);
      }
      return { url, path: file.path, bytes };
    }),
  );

  try {
    // Leftovers of an earlier, interrupted attempt go first.
    await environment.caches.delete(name);
    const cache = await environment.caches.open(name);
    for (const file of fetched) {
      await cache.put(
        file.url,
        new Response(file.bytes, {
          status: 200,
          headers: { 'Content-Type': contentTypeFor(file.path), 'Content-Length': String(file.bytes.byteLength) },
        }),
      );
    }
    await cache.put(new URL(COMPLETE_MARKER, environment.scope).href, new Response(manifest.build));
  } catch (error) {
    await environment.caches.delete(name);
    throw new StoreError(
      `the browser refused to store the files (${error instanceof Error ? error.message : String(error)})`,
    );
  }
}

/** Whether this version is stored, with the marker and every file in place. */
export async function isStoredCompletely(manifest: BuildManifest, environment: OfflineEnvironment): Promise<boolean> {
  const name = cacheName(environment.scope, manifest.build);
  if (!(await environment.caches.has(name))) return false;
  const cache = await environment.caches.open(name);
  const marker = await cache.match(new URL(COMPLETE_MARKER, environment.scope).href);
  if (marker === undefined || (await marker.text()) !== manifest.build) return false;
  for (const file of manifest.files) {
    if ((await cache.match(new URL(file.path, environment.scope).href)) === undefined) return false;
  }
  return true;
}

/** Removes the caches of every other version of the app at this address. */
export async function removeOtherVersions(manifest: BuildManifest, environment: OfflineEnvironment): Promise<string[]> {
  const prefix = cachePrefix(environment.scope);
  const keep = cacheName(environment.scope, manifest.build);
  const removed: string[] = [];
  for (const name of await environment.caches.keys()) {
    if (name.startsWith(prefix) && name !== keep) {
      await environment.caches.delete(name);
      removed.push(name);
    }
  }
  return removed;
}

/**
 * The stored answer to a request, or `undefined` if the request is not for a
 * file of this version or the version is not stored. The caller then lets
 * the network answer.
 */
export async function storedResponse(
  requestUrl: string,
  manifest: BuildManifest,
  environment: OfflineEnvironment,
): Promise<Response | undefined> {
  const path = manifestPathFor(requestUrl, environment.scope);
  if (path === null || !manifest.files.some((file) => file.path === path)) return undefined;
  const name = cacheName(environment.scope, manifest.build);
  if (!(await environment.caches.has(name))) return undefined;
  const cache = await environment.caches.open(name);
  return cache.match(new URL(path, environment.scope).href);
}
