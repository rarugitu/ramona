// What several unit tests share.

import { readdirSync, readFileSync } from 'node:fs';
import path from 'node:path';

export const webDir = path.resolve(import.meta.dirname, '../..');
export const repoDir = path.resolve(webDir, '..');
export const distDir = path.join(webDir, 'dist');

/** The built core. These tests need `npm run build` to have run; `npm test` does that first. */
export function builtCore(): Uint8Array<ArrayBuffer> {
  const appDir = path.join(distDir, 'app');
  let names: string[];
  try {
    names = readdirSync(appDir);
  } catch {
    throw new Error('web/dist does not exist. Run "npm run build" first.');
  }
  const name = names.find((file) => /^ramona-core\.[0-9a-f]+\.wasm$/.test(file));
  if (name === undefined) throw new Error('web/dist/app has no core. Run "npm run build" first.');
  // A copy with a buffer of its own, which is what WebAssembly.compile is declared to take.
  return new Uint8Array(readFileSync(path.join(appDir, name)));
}

/**
 * Bytes from a fixed formula, the same on every run. They stand in for file
 * content in tests: no real ROM is part of this repository.
 */
export function madeUpBytes(length: number, seed = 1): Uint8Array<ArrayBuffer> {
  const bytes = new Uint8Array(length);
  let state = seed >>> 0;
  for (let index = 0; index < length; index += 1) {
    // A linear congruential generator; the constants are the usual ones
    // from Numerical Recipes.
    state = (Math.imul(state, 1664525) + 1013904223) >>> 0;
    bytes[index] = state >>> 24;
  }
  return bytes;
}

/** A file that starts like an encoded Amiga Forever ROM (docs/rom-guide.md, "Encoded ROMs"). */
export function encodedRomBytes(): Uint8Array<ArrayBuffer> {
  const bytes = madeUpBytes(262_144 + 11, 7);
  bytes.set(new TextEncoder().encode('AMIROMTYPE1'));
  return bytes;
}
