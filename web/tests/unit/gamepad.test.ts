// A gamepad as the joystick (requirement IN-6), with made-up gamepads.

import assert from 'node:assert/strict';
import { test } from 'node:test';

import { DEAD_ZONE, padBits, padName, readPads, type PadLike } from '../../src/app/gamepad.ts';
import { JOYSTICK } from '../../src/app/joystick-layouts.ts';

function pad(pressed: number[] = [], axes: number[] = [0, 0, 0, 0], change: Partial<PadLike> = {}): PadLike {
  return {
    id: 'Test Pad (STANDARD GAMEPAD Vendor: 045e Product: 028e)',
    connected: true,
    mapping: 'standard',
    buttons: Array.from({ length: 17 }, (_, index) => ({ pressed: pressed.includes(index) })),
    axes,
    ...change,
  };
}

test('the directional pad steers and the four buttons on the right fire', () => {
  assert.equal(padBits(pad()), 0);
  assert.equal(padBits(pad([12])), JOYSTICK.up);
  assert.equal(padBits(pad([13])), JOYSTICK.down);
  assert.equal(padBits(pad([14])), JOYSTICK.left);
  assert.equal(padBits(pad([15])), JOYSTICK.right);
  assert.equal(padBits(pad([12, 15])), JOYSTICK.up | JOYSTICK.right);
  for (const button of [0, 1, 2, 3]) assert.equal(padBits(pad([button])), JOYSTICK.fire);
  for (const button of [4, 5, 6, 7, 8, 9, 10, 11, 16]) assert.equal(padBits(pad([button])), 0, `button ${button}`);
});

test('the left stick steers outside its dead zone, in eight directions', () => {
  assert.equal(padBits(pad([], [DEAD_ZONE - 0.01, 0])), 0);
  assert.equal(padBits(pad([], [DEAD_ZONE, 0])), JOYSTICK.right);
  const eight = [
    JOYSTICK.right,
    JOYSTICK.right | JOYSTICK.down,
    JOYSTICK.down,
    JOYSTICK.down | JOYSTICK.left,
    JOYSTICK.left,
    JOYSTICK.left | JOYSTICK.up,
    JOYSTICK.up,
    JOYSTICK.up | JOYSTICK.right,
  ];
  eight.forEach((bits, index) => {
    // The middle of the sector, and close to both of its edges.
    for (const off of [-22, 0, 22]) {
      const angle = ((index * 45 + off) * Math.PI) / 180;
      assert.equal(padBits(pad([], [Math.cos(angle), Math.sin(angle)])), bits, `${index * 45 + off} degrees`);
    }
  });
  // The other stick, and a stick that the directional pad overrules.
  assert.equal(padBits(pad([], [0, 0, 1, 1])), 0);
  assert.equal(padBits(pad([14], [1, 0])), JOYSTICK.left);
  assert.equal(padBits(pad([0], [0, -1])), JOYSTICK.up | JOYSTICK.fire);
  assert.equal(padBits(pad([], [])), 0);
});

test('a gamepad the browser cannot lay out, or that is gone, does nothing', () => {
  assert.equal(padBits(pad([12], [0, 0], { mapping: '' })), 0);
  assert.equal(padBits(pad([12], [0, 0], { connected: false })), 0);
  const { bits, summary } = readPads([null, pad([12]), pad([0], [0, 0], { id: 'Other' }), pad([13], [0, 0], { mapping: '', id: 'Wheel' }), pad([13], [0, 0], { connected: false })]);
  assert.equal(bits, JOYSTICK.up | JOYSTICK.fire);
  assert.deepEqual(summary, { usable: ['Test Pad', 'Other'], unknown: ['Wheel'] });
  assert.deepEqual(readPads([]), { bits: 0, summary: { usable: [], unknown: [] } });
  assert.equal(padName('054c-0ce6-Wireless Controller'), 'Wireless Controller');
  assert.equal(padName('()'), '()');
});
