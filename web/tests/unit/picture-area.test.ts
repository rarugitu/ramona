// Which part of the frame buffer is shown, its proportions (requirement
// PLAY-3), and the weaving of interlaced fields (PLAY-7).

import assert from 'node:assert/strict';
import { test } from 'node:test';

import { AreaFollower, belongTogether, PIXEL_ASPECTS, shownArea, STEADY_FIELDS, weaveFields } from '../../src/app/picture-area.ts';

test('normally the normal display window is shown, and with the border every row a field has', () => {
  assert.deepEqual(shownArea('pal', false, 736, 284), { x: 48, y: 15, width: 640, height: 256 });
  assert.deepEqual(shownArea('ntsc', false, 736, 284), { x: 48, y: 23, width: 640, height: 200 });
  assert.deepEqual(shownArea('pal', true, 736, 284), { x: 0, y: 0, width: 736, height: 284 });
  assert.deepEqual(shownArea('ntsc', true, 736, 284), { x: 0, y: 0, width: 736, height: 242 });
  // A frame buffer the window does not fit into is shown whole.
  assert.deepEqual(shownArea('pal', false, 320, 200), { x: 0, y: 0, width: 320, height: 200 });
});

test('the shown part moves only for a picture that the normal window would cut', () => {
  const pal = (first: number, end: number, border = false): number[] => {
    const area = shownArea('pal', border, 736, 284, { first, end });
    return [area.x, area.y, area.width, area.height];
  };
  // Inside the normal window, rows 15 to 270: nothing moves.
  assert.deepEqual(pal(15, 271), [48, 15, 640, 256]);
  assert.deepEqual(pal(15, 215), [48, 15, 640, 256]);
  assert.deepEqual(pal(40, 100), [48, 15, 640, 256]);
  // 240 lines from raster line $24 on: in the middle, as far as there are rows.
  assert.deepEqual(pal(7, 247), [48, 0, 640, 256]);
  assert.deepEqual(pal(12, 252), [48, 4, 640, 256]);
  assert.deepEqual(pal(5, 45), [48, 0, 640, 256]);
  // Lower than usual.
  assert.deepEqual(pal(24, 274), [48, 21, 640, 256]);
  assert.deepEqual(pal(80, 284), [48, 28, 640, 256]);
  // More lines than the normal window has.
  assert.deepEqual(pal(0, 283), [48, 0, 640, 283]);
  assert.deepEqual(pal(8, 272), [48, 8, 640, 264]);
  // With the border everything is there anyway.
  assert.deepEqual(pal(7, 247, true), [0, 0, 736, 284]);
  assert.deepEqual(shownArea('ntsc', false, 736, 284, { first: 13, end: 213 }), { x: 48, y: 13, width: 640, height: 200 });
  // Wherever a picture lies, all of it is shown.
  for (let first = 0; first < 284; first += 1) {
    for (let end = first + 1; end <= 284; end += 1) {
      const area = shownArea('pal', false, 736, 284, { first, end });
      assert.ok(area.y >= 0 && area.y <= first && area.y + area.height >= end && area.y + area.height <= 284, `${first} to ${end}`);
      assert.ok(area.height >= 256);
    }
  }
});

test('the shown part follows a picture that stays, and not one that shakes', () => {
  const follower = new AreaFollower();
  const usual = { first: 15, end: 271 };
  const high = { first: 7, end: 247 };
  const take = (rows: typeof usual | null, times: number): boolean[] => Array.from({ length: times }, () => follower.take(rows));
  assert.equal(follower.rows, null);
  assert.deepEqual(take(null, 10).includes(true), false);
  const first = take(usual, STEADY_FIELDS);
  assert.deepEqual(first, [...first.slice(1).map(() => false), true]);
  assert.deepEqual(follower.rows, usual);
  assert.equal(take(usual, 20).includes(true), false);
  // One field too few, then back.
  assert.equal(take(high, STEADY_FIELDS - 1).includes(true), false);
  assert.equal(take(usual, 1).includes(true), false);
  assert.equal(take(high, STEADY_FIELDS - 1).includes(true), false);
  assert.deepEqual(follower.rows, usual);
  assert.deepEqual(take(high, 1), [true]);
  assert.deepEqual(follower.rows, high);
  // A shaking picture, and fields without one.
  for (let field = 0; field < 50; field += 1) assert.equal(follower.take({ first: 7 + (field % 3), end: 247 + (field % 3) }), false);
  assert.equal(take(null, 50).includes(true), false);
  assert.deepEqual(follower.rows, high);
  follower.clear();
  assert.equal(follower.rows, null);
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
