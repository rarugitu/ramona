// Joining sound that does not follow on, while a machine loads fast (requirement DISK-5).

import assert from 'node:assert/strict';
import { test } from 'node:test';

import { AudioSeam, SEAM_MS } from '../../src/emu/audio-seam.ts';

const RATE = 48_000;
const FADE = (RATE * SEAM_MS) / 1000;

/** A chunk with one value on the left and another on the right. */
function flat(left: number, right: number, frames = 958): Int16Array {
  return Int16Array.from({ length: 2 * frames }, (_, index) => (index % 2 === 0 ? left : right));
}

/** The largest step from one sample to the next on the left, with the last one before. */
function largestStep(chunk: Int16Array, before: number): number {
  let last = before;
  let largest = 0;
  for (let index = 0; index < chunk.length; index += 2) {
    largest = Math.max(largest, Math.abs((chunk[index] as number) - last));
    last = chunk[index] as number;
  }
  return largest;
}

test('sound that follows on is left alone', () => {
  const seam = new AudioSeam();
  seam.join(flat(1000, -1000), RATE);
  const next = flat(-9000, 9000);
  seam.join(next, RATE);
  assert.deepEqual(next, flat(-9000, 9000));
});

test('after a gap the sound goes on from where it was, and is itself again a few milliseconds later', () => {
  const seam = new AudioSeam();
  seam.join(flat(12_000, -8000), RATE);
  seam.skipped();
  const next = flat(-12_000, 8000);
  seam.join(next, RATE);
  assert.deepEqual([next[0], next[1]], [12_000, -8000]);
  assert.ok(largestStep(next, 12_000) <= 24_000 / FADE + 1);
  assert.deepEqual(next.subarray(2 * FADE), flat(-12_000, 8000).subarray(2 * FADE));
  // Only the first chunk after the gap is touched.
  const later = flat(5000, 5000);
  seam.join(later, RATE);
  assert.deepEqual(later, flat(5000, 5000));
});

test('loud, short and empty chunks and a new start', () => {
  const seam = new AudioSeam();
  seam.join(flat(32_767, -32_768), RATE);
  seam.skipped();
  seam.join(new Int16Array(), RATE);
  // The gap is still there for the next one. A wave with the jump added would leave the range: it is held at its edge.
  const loud = flat(0, 0);
  for (let index = 2; index < loud.length; index += 2) loud[index] = 32_767;
  seam.join(loud, RATE);
  assert.equal(loud[0], 32_767);
  assert.equal(loud[2], 32_767);
  seam.skipped();
  const short = flat(0, 0, 10);
  seam.join(short, RATE);
  assert.equal(short[0], 32_767);
  seam.skipped();
  seam.restart();
  const fresh = flat(700, 700);
  seam.join(fresh, RATE);
  assert.deepEqual(fresh, flat(700, 700));
});
