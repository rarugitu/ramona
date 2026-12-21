// Moving the focus with a gamepad (requirement IN-9).

import assert from 'node:assert/strict';
import { test } from 'node:test';

import { nearestBox, type Box } from '../../src/app/pad-focus.ts';

const box = (left: number, top: number, width = 40, height = 20): Box => ({ left, top, right: left + width, bottom: top + height });

/** The boxes with the one that has the focus left out, as the overlay gives them. */
const without = (boxes: readonly Box[], index: number): (Box | null)[] => boxes.map((entry, at) => (at === index ? null : entry));

test('the focus moves along a row of buttons, and stops at its ends', () => {
  const bar = [box(0, 0), box(50, 0), box(100, 0), box(150, 0)];
  const from = (index: number) => bar[index] ?? box(0, 0);
  assert.equal(nearestBox(from(1), without(bar, 1), 'right'), 2);
  assert.equal(nearestBox(from(1), without(bar, 1), 'left'), 0);
  assert.equal(nearestBox(from(0), without(bar, 0), 'left'), null);
  assert.equal(nearestBox(from(3), without(bar, 3), 'right'), null);
  assert.equal(nearestBox(from(3), without(bar, 3), 'up'), null);
  assert.equal(nearestBox(from(3), without(bar, 3), 'down'), null);
});

test('the focus moves between a bar and a panel above it to the control nearest in line', () => {
  // Two controls side by side, a wide one below them, and a bar of buttons at the bottom.
  const all = [box(0, 0, 90), box(100, 0, 90), box(0, 30, 180), box(0, 60), box(50, 60), box(100, 60), box(150, 60)];
  const from = (index: number) => all[index] ?? box(0, 0);
  assert.equal(nearestBox(from(5), without(all, 5), 'up'), 2);
  // Up from the wide control: the one of the two whose middle is nearest its own.
  assert.equal(nearestBox(from(2), without(all, 2), 'up'), 0);
  assert.equal(nearestBox(from(1), without(all, 1), 'down'), 2);
  // Down from the wide control: the button nearest its middle.
  assert.equal(nearestBox(from(2), without(all, 2), 'down'), 4);
  assert.equal(nearestBox(from(1), without(all, 1), 'left'), 0);
});

test('a control in line comes before one off to the side that is about as near, and one behind never counts', () => {
  const from = box(0, 0);
  // In line 60 away, or 50 away and 20 below the row.
  assert.equal(nearestBox(from, [box(90, 40), box(100, 0)], 'right'), 1);
  // Much nearer off to the side wins.
  assert.equal(nearestBox(from, [box(45, 22), box(300, 0)], 'right'), 0);
  // A control whose middle is not beyond the one that has the focus is not in that direction.
  assert.equal(nearestBox(from, [box(10, 30, 10, 10)], 'right'), null);
  assert.equal(nearestBox(from, [box(10, 30, 10, 10)], 'down'), 0);
  assert.equal(nearestBox(from, [null, box(0, -40)], 'up'), 1);
  assert.equal(nearestBox(from, [], 'up'), null);
});
