// Which part of the frame buffer is shown, its proportions (requirement
// PLAY-3), and the weaving of interlaced fields (PLAY-7).

import assert from 'node:assert/strict';
import { test } from 'node:test';

import { belongTogether, PIXEL_ASPECTS, shownArea, weaveFields } from '../../src/app/picture-area.ts';

test('normally the normal display window is shown, and with the border every row a field has', () => {
  assert.deepEqual(shownArea('pal', false, 736, 284), { x: 48, y: 15, width: 640, height: 256 });
  assert.deepEqual(shownArea('ntsc', false, 736, 284), { x: 48, y: 23, width: 640, height: 200 });
  assert.deepEqual(shownArea('pal', true, 736, 284), { x: 0, y: 0, width: 736, height: 284 });
  assert.deepEqual(shownArea('ntsc', true, 736, 284), { x: 0, y: 0, width: 736, height: 242 });
  // A frame buffer the window does not fit into is shown whole.
  assert.deepEqual(shownArea('pal', false, 320, 200), { x: 0, y: 0, width: 320, height: 200 });
});

test('the proportions follow the television standards', () => {
  assert.ok(Math.abs(PIXEL_ASPECTS.pal - 1.0392) < 0.0005, String(PIXEL_ASPECTS.pal));
  assert.ok(Math.abs(PIXEL_ASPECTS.ntsc - 0.8541) < 0.0005, String(PIXEL_ASPECTS.ntsc));
  // Width by height of the whole picture as shown.
  const aspect = (video: 'pal' | 'ntsc', border: boolean): number => {
    const area = shownArea(video, border, 736, 284);
    return (area.width * PIXEL_ASPECTS[video]) / (area.height * 2);
  };
  assert.ok(Math.abs(aspect('pal', false) - 1.299) < 0.001);
  assert.ok(Math.abs(aspect('pal', true) - 1.3466) < 0.001);
  assert.ok(Math.abs(aspect('ntsc', false) - 1.3665) < 0.001);
  assert.ok(Math.abs(aspect('ntsc', true) - 1.2987) < 0.001);
});

test('two fields are woven row by row, the long field first', () => {
  const rows = 3;
  const rowBytes = 8;
  const field = (first: number): Uint8Array => Uint8Array.from({ length: rows * rowBytes }, (_, index) => first + Math.floor(index / rowBytes));
  const woven = new Uint8ClampedArray(2 * rows * rowBytes);
  weaveFields(field(10), field(20), rowBytes, rows, woven);
  const firstOfRow = Array.from({ length: 2 * rows }, (_, y) => woven[y * rowBytes]);
  assert.deepEqual(firstOfRow, [10, 20, 11, 21, 12, 22]);
  for (let y = 0; y < 2 * rows; y += 1) {
    const row = woven.subarray(y * rowBytes, (y + 1) * rowBytes);
    assert.ok(row.every((value) => value === row[0]));
  }
});

test('only a long and a short interlaced field belong together', () => {
  const long = { interlace: true, longFrame: true };
  const short = { interlace: true, longFrame: false };
  assert.equal(belongTogether(long, short), true);
  assert.equal(belongTogether(short, long), true);
  assert.equal(belongTogether(long, long), false);
  assert.equal(belongTogether(long, null), false);
  assert.equal(belongTogether({ ...long, interlace: false }, short), false);
  assert.equal(belongTogether(long, { ...short, interlace: false }), false);
});
