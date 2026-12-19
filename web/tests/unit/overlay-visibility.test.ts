// When the overlay over the picture is there (requirement PLAY-6).

import assert from 'node:assert/strict';
import { test } from 'node:test';

import { HIDE_AFTER_MS, NEAR_MARGIN, nearOverlay, OverlayVisibility } from '../../src/app/overlay-visibility.ts';

test('without a machine there is no overlay, whatever the pointer does', () => {
  const rules = new OverlayVisibility();
  rules.poke(0);
  rules.update({ focusInside: true, panelOpen: true }, 0);
  assert.equal(rules.visible(1), false);
  assert.equal(rules.hidesIn(1), null);
});

test('it shows when the machine starts and when the pointer comes near, and goes by itself', () => {
  const rules = new OverlayVisibility();
  rules.update({ on: true }, 1000);
  assert.equal(rules.visible(1000), true);
  assert.equal(rules.hidesIn(1000), HIDE_AFTER_MS);
  assert.equal(rules.visible(1000 + HIDE_AFTER_MS - 1), true);
  assert.equal(rules.visible(1000 + HIDE_AFTER_MS), false);
  // Every movement counts anew.
  rules.poke(10_000);
  rules.poke(11_000);
  assert.equal(rules.visible(11_000 + HIDE_AFTER_MS - 1), true);
  assert.equal(rules.visible(11_000 + HIDE_AFTER_MS), false);
  assert.equal(rules.hidesIn(20_000), null);
});

test('it stays while it is used or the machine is paused, and goes a moment after that', () => {
  for (const use of ['paused', 'focusInside', 'pointerInside', 'panelOpen'] as const) {
    const rules = new OverlayVisibility(100);
    rules.update({ on: true }, 0);
    rules.update({ [use]: true }, 50);
    assert.equal(rules.held, true, use);
    assert.equal(rules.visible(1_000_000), true, use);
    assert.equal(rules.hidesIn(1_000_000), null, use);
    rules.update({ [use]: false }, 1_000_000);
    assert.equal(rules.visible(1_000_099), true, use);
    assert.equal(rules.visible(1_000_100), false, use);
  }
});

test('going back to the game hides it at once, and switching the machine off does too', () => {
  const rules = new OverlayVisibility();
  rules.update({ on: true }, 0);
  rules.dismiss();
  assert.equal(rules.visible(1), false);
  rules.update({ paused: true }, 2);
  rules.dismiss();
  assert.equal(rules.visible(3), true, 'a paused machine keeps it');
  rules.update({ on: false }, 4);
  assert.equal(rules.visible(5), false);
});

test('near is the lowest quarter of the picture, or a margin above the overlay', () => {
  assert.equal(nearOverlay(749, 1000, 60), false);
  assert.equal(nearOverlay(750, 1000, 60), true);
  assert.equal(nearOverlay(1000, 1000, 60), true);
  assert.equal(nearOverlay(1001, 1000, 60), false);
  assert.equal(nearOverlay(400 - 110 - NEAR_MARGIN, 400, 110), true);
  assert.equal(nearOverlay(400 - 111 - NEAR_MARGIN, 400, 110), false);
});
