import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import path from 'node:path';
import { test } from 'node:test';
import { inflateSync } from 'node:zlib';

import { iconPng } from '../../scripts/lib/app-icon.ts';
import { webDir } from './helpers.ts';

const svg = readFileSync(path.join(webDir, 'src', 'site', 'icon.svg'), 'utf8');

/** The pixels of a PNG as `iconPng` writes it: one block of data, rows without a filter. */
function pixels(png: Uint8Array, size: number): (x: number, y: number) => number[] {
  const bytes = Buffer.from(png);
  const at = bytes.indexOf('IDAT', 0, 'latin1');
  const raw = inflateSync(bytes.subarray(at + 4, at + 4 + bytes.readUInt32BE(at - 4)));
  assert.equal(raw.length, size * (size * 4 + 1));
  return (x, y) => [...raw.subarray(y * (size * 4 + 1) + 1 + x * 4, y * (size * 4 + 1) + 5 + x * 4)];
}

test('the icon is drawn from its SVG', () => {
  const at = pixels(iconPng(svg, 64, false), 64);
  const blue = [0x0b, 0x5c, 0xad, 255];
  const white = [255, 255, 255, 255];
  assert.equal(at(0, 0)[3], 0, 'the corner is see-through');
  assert.deepEqual(at(32, 4), blue);
  assert.deepEqual(at(22, 25), white, 'the left eye');
  assert.deepEqual(at(42, 25), white, 'the right eye');
  assert.deepEqual(at(32, 25), blue, 'between the eyes');
  assert.deepEqual(at(32, 50), white, 'the lowest part of the mouth');
  assert.deepEqual(at(32, 40), blue, 'above the mouth');
  assert.deepEqual(at(17, 39), white, 'the left end of the mouth');
});

test('for places that cut out their own outline the whole square is filled, and the drawing stays inside the safe circle', () => {
  const at = pixels(iconPng(svg, 100, true), 100);
  for (const [x, y] of [[0, 0], [99, 0], [0, 99], [99, 99]] as const) assert.equal(at(x, y)[3], 255);
  // W3C, "Web Application Manifest", masks of icons: the safe zone is a circle of 40 % of the size.
  for (let y = 0; y < 100; y += 1) {
    for (let x = 0; x < 100; x += 1) {
      if (Math.hypot(x - 49.5, y - 49.5) > 40) assert.deepEqual(at(x, y).slice(0, 3), [0x0b, 0x5c, 0xad], `${x},${y}`);
    }
  }
});

test('a drawing with a shape that cannot be drawn stops the build', () => {
  assert.throws(() => iconPng('<svg viewBox="0 0 64 64"><ellipse cx="1"/></svg>', 8, false), /cannot draw/);
  assert.throws(() => iconPng('<svg viewBox="0 0 64 64"><path d="M0 0 L5 5" fill="none" stroke-linecap="round" stroke="#ffffff" stroke-width="1"/></svg>', 8, false), /cannot draw/);
});
