// Turning a folder of app files into one version of the app: the build
// manifest, the build identifier and the service worker that carries them.
//
// The build uses this, and so do the browser tests, which make a second
// version of the app to check how an update is applied.

import { createHash } from 'node:crypto';

import type { BuildManifest, ManifestFile } from '../../src/shared/build-manifest.ts';

export function sha256(content: Uint8Array | string): string {
  return createHash('sha256').update(content).digest('hex');
}

/** The placeholder in `index.html` that the build identifier replaces. */
export const BUILD_PLACEHOLDER = '{{build}}';

export interface AppVersion {
  manifest: BuildManifest;
  /** The files of the version, with the build identifier written into `index.html`. */
  files: Map<string, Uint8Array>;
}

/**
 * Makes a version out of the files of the app.
 *
 * `files` holds every file that the app needs to run, by its path, and
 * `index.html` still contains {@link BUILD_PLACEHOLDER}. The build
 * identifier is a checksum over all of it, so two builds of the same sources
 * are the same version, and any change in any file makes a new one.
 */
export function makeAppVersion(files: ReadonlyMap<string, Uint8Array>, version: string): AppVersion {
  const index = files.get('index.html');
  if (index === undefined) throw new Error('The app has no index.html.');
  const indexText = new TextDecoder().decode(index);
  if (!indexText.includes(BUILD_PLACEHOLDER)) {
    throw new Error(`index.html has no ${BUILD_PLACEHOLDER} for the build identifier.`);
  }

  const paths = [...files.keys()].sort();
  const identity = createHash('sha256');
  identity.update(`version\0${version}\n`);
  for (const path of paths) {
    identity.update(`${path}\0${sha256(files.get(path) as Uint8Array)}\n`);
  }
  const build = identity.digest('hex').slice(0, 16);

  const finished = new Map<string, Uint8Array>(files);
  finished.set('index.html', new TextEncoder().encode(indexText.replaceAll(BUILD_PLACEHOLDER, build)));

  const manifestFiles: ManifestFile[] = paths.map((path) => {
    const content = finished.get(path) as Uint8Array;
    return { path, sha256: sha256(content), size: content.length };
  });
  return { manifest: { format: 1, version, build, files: manifestFiles }, files: finished };
}

const MANIFEST_LINE = /^const __BUILD_MANIFEST__ = (.*);$/;

/**
 * The service worker script of a version: the manifest on the first line,
 * followed by the worker's code, which is the same for every version.
 */
export function composeWorker(manifest: BuildManifest, workerCode: string): string {
  return `const __BUILD_MANIFEST__ = ${JSON.stringify(manifest)};\n${workerCode}`;
}

/** Splits a service worker script made by {@link composeWorker} into its two parts. */
export function splitWorker(script: string): { manifest: unknown; workerCode: string } {
  const end = script.indexOf('\n');
  const match = MANIFEST_LINE.exec(end === -1 ? script : script.slice(0, end));
  if (match === null) throw new Error('The service worker script does not start with a build manifest.');
  return { manifest: JSON.parse(match[1] as string) as unknown, workerCode: script.slice(end + 1) };
}
