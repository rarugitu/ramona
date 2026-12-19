import assert from 'node:assert/strict';
import { test } from 'node:test';

import { fitPicture, PIXEL_ASPECT } from '../../src/app/screen.ts';

const W = 736;
const H = 284;

test('a high-resolution pixel is 1.039 times as wide as half a row is high', () => {
  // 575 visible lines, 4:3, 52 microseconds per visible line; four pixels per colour clock.
  assert.ok(Math.abs(PIXEL_ASPECT - 1.0392) < 0.0001, String(PIXEL_ASPECT));
  assert.ok(Math.abs((W * PIXEL_ASPECT) / (2 * H) - 1.3466) < 0.0001);
});

test('the picture fills the space it has and keeps its proportions', () => {
  // Limited by the width.
  let fit = fitPicture(W, H, 900, 2000, 1, 'sharp');
  assert.deepEqual(fit, { cssWidth: 900, cssHeight: 668, width: 900, height: 668 });
  // Limited by the height.
  fit = fitPicture(W, H, 2000, 600, 1, 'smooth');
  assert.equal(fit.cssWidth, 807);
  // The width is cut to whole pixels first, so the height may be one short.
  assert.equal(fit.cssHeight, 599);
  assert.ok(Math.abs(fit.cssWidth / fit.cssHeight - (W * PIXEL_ASPECT) / (2 * H)) < 0.002);
  // A display with two pixels per CSS pixel gets a canvas of twice the size.
  fit = fitPicture(W, H, 900, 2000, 2, 'sharp');
  assert.deepEqual(fit, { cssWidth: 900, cssHeight: 668, width: 1800, height: 1336 });
  // Never nothing.
  fit = fitPicture(W, H, 0.5, 0.5, 1, 'sharp');
  assert.ok(fit.width >= 1 && fit.height >= 1);
});

test('whole-number steps: every pixel n wide and every row 2n high, in the display’s pixels', () => {
  assert.deepEqual(fitPicture(W, H, 902, 576, 1, 'whole'), { cssWidth: 736, cssHeight: 568, width: 736, height: 568 });
  assert.deepEqual(fitPicture(W, H, 1600, 1200, 1, 'whole'), { cssWidth: 1472, cssHeight: 1136, width: 1472, height: 1136 });
  // Two display pixels per CSS pixel: the same size on the page, twice the steps.
  assert.deepEqual(fitPicture(W, H, 902, 576, 2, 'whole'), { cssWidth: 736, cssHeight: 568, width: 1472, height: 1136 });
  // One and a half: three display pixels per two of the machine's are not whole; two per one are.
  assert.deepEqual(fitPicture(W, H, 1000, 800, 1.5, 'whole'), {
    cssWidth: (W * 2) / 1.5,
    cssHeight: (568 * 2) / 1.5,
    width: 1472,
    height: 1136,
  });
  // Too little room for one to one: fitted like the other kinds.
  assert.deepEqual(fitPicture(W, H, 500, 2000, 1, 'whole'), fitPicture(W, H, 500, 2000, 1, 'sharp'));
});
