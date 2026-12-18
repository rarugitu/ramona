// The build manifest: the list of every file of one version of the app, each
// with the SHA-256 of its content. The build writes it, and the service
// worker stores the app from it.

export interface ManifestFile {
  /** Path relative to the app's folder, with forward slashes: `index.html`. */
  path: string;
  /** SHA-256 of the content: 64 small hexadecimal digits. */
  sha256: string;
  /** Size in bytes. */
  size: number;
}

export interface BuildManifest {
  /** The layout of this document. */
  format: 1;
  /** The version of Ramona, for people. */
  version: string;
  /** Identifies this exact build: derived from the content of all its files. */
  build: string;
  files: ManifestFile[];
}

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === 'object' && value !== null && !Array.isArray(value);
}

/** Checks a manifest read from JSON. Throws with a plain reason if it is not one. */
export function parseBuildManifest(value: unknown): BuildManifest {
  if (!isRecord(value)) throw new Error('The build manifest is not an object.');
  if (value['format'] !== 1) throw new Error('The build manifest has an unknown format.');
  const { version, build, files } = value;
  if (typeof version !== 'string' || version === '') throw new Error('The build manifest names no version.');
  if (typeof build !== 'string' || !/^[0-9a-f]{12,64}$/.test(build)) {
    throw new Error('The build manifest names no build.');
  }
  if (!Array.isArray(files) || files.length === 0) throw new Error('The build manifest lists no files.');
  const seen = new Set<string>();
  const checked = files.map((file: unknown): ManifestFile => {
    if (!isRecord(file)) throw new Error('The build manifest has an entry that is not an object.');
    const { path, sha256, size } = file;
    if (typeof path !== 'string' || !isSafePath(path)) {
      throw new Error(`The build manifest has an unusable path: ${String(path)}`);
    }
    if (seen.has(path)) throw new Error(`The build manifest lists ${path} twice.`);
    seen.add(path);
    if (typeof sha256 !== 'string' || !/^[0-9a-f]{64}$/.test(sha256)) {
      throw new Error(`The build manifest has no checksum for ${path}.`);
    }
    if (typeof size !== 'number' || !Number.isSafeInteger(size) || size < 0) {
      throw new Error(`The build manifest has no size for ${path}.`);
    }
    return { path, sha256, size };
  });
  if (!seen.has('index.html')) throw new Error('The build manifest does not list index.html.');
  return { format: 1, version, build, files: checked };
}

/** A relative path that stays inside the app's folder. */
export function isSafePath(path: string): boolean {
  if (path === '' || path.startsWith('/') || path.includes('\\') || path.includes('?') || path.includes('#')) {
    return false;
  }
  return path.split('/').every((part) => part !== '' && part !== '.' && part !== '..');
}

const CONTENT_TYPES: Record<string, string> = {
  html: 'text/html; charset=utf-8',
  js: 'text/javascript; charset=utf-8',
  css: 'text/css; charset=utf-8',
  json: 'application/json; charset=utf-8',
  webmanifest: 'application/manifest+json; charset=utf-8',
  wasm: 'application/wasm',
  svg: 'image/svg+xml',
  png: 'image/png',
  ico: 'image/x-icon',
  txt: 'text/plain; charset=utf-8',
};

/**
 * The media type of a file of the app, from its extension. The stored copy
 * and the development server both use this, so that the app does not depend
 * on how a particular host labels its files (constraint A2 in PRD section 9).
 */
export function contentTypeFor(path: string): string {
  const extension = path.slice(path.lastIndexOf('.') + 1).toLowerCase();
  return CONTENT_TYPES[extension] ?? 'application/octet-stream';
}
