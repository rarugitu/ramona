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

test('the directional pad steers and the four buttons on the right fire, the two at the shoulders are the second button', () => {
  assert.equal(padBits(pad()), 0);
  assert.equal(padBits(pad([12])), JOYSTICK.up);
  assert.equal(padBits(pad([13])), JOYSTICK.down);
  assert.equal(padBits(pad([14])), JOYSTICK.left);
  assert.equal(padBits(pad([15])), JOYSTICK.right);
  assert.equal(padBits(pad([12, 15])), JOYSTICK.up | JOYSTICK.right);
  for (const button of [0, 1, 2, 3]) assert.equal(padBits(pad([button])), JOYSTICK.fire);
  for (const button of [4, 5]) assert.equal(padBits(pad([button])), JOYSTICK.fire2);
  assert.equal(padBits(pad([0, 4, 13])), JOYSTICK.fire | JOYSTICK.fire2 | JOYSTICK.down);
  for (const button of [6, 7, 8, 9, 10, 11, 16]) assert.equal(padBits(pad([button])), 0, `button ${button}`);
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
  // All gamepads play in the one port that takes them.
  const { bits, summary } = readPads([null, pad([12]), pad([0], [0, 0], { id: 'Other' }), pad([13], [0, 0], { mapping: '', id: 'Wheel' }), pad([13], [0, 0], { connected: false })], { ports: [1] });
  assert.deepEqual(bits, [0, JOYSTICK.up | JOYSTICK.fire]);
  assert.deepEqual(summary, { usable: ['Test Pad', 'Other'], ports: [1, 1], unknown: ['Wheel'] });
  assert.deepEqual(readPads([], { ports: [1] }), { bits: [0, 0], summary: { usable: [], ports: [], unknown: [] }, owners: new Map() });
  assert.equal(padName('054c-0ce6-Wireless Controller'), 'Wireless Controller');
  assert.equal(padName('()'), '()');
});

test('two gamepads get a port each, and keep it when one is unplugged (requirement IN-7)', () => {
  const one = pad([12], undefined, { index: 0, id: 'One' });
  const two = pad([13], undefined, { index: 1, id: 'Two' });
  const three = pad([0], undefined, { index: 2, id: 'Three' });
  const both = readPads([one, two, three], { ports: [1, 0] });
  assert.deepEqual(both.bits, [JOYSTICK.down, JOYSTICK.up]);
  assert.deepEqual(both.summary.ports, [1, 0, null]);
  // The first is pulled out: the second stays where it is, and the third takes the free port.
  const left = readPads([null, two, three], { ports: [1, 0], before: both.owners });
  assert.deepEqual(left.summary, { usable: ['Two', 'Three'], ports: [0, 1], unknown: [] });
  assert.deepEqual(left.bits, [JOYSTICK.down, JOYSTICK.fire]);
  // A port nobody is to have any more is given up.
  assert.deepEqual(readPads([null, two], { ports: [1], before: both.owners }).summary.ports, [1]);
  assert.deepEqual(readPads([one], { ports: [] }), { bits: [0, 0], summary: { usable: ['One'], ports: [null], unknown: [] }, owners: new Map() });
});

test('the buttons of a gamepad do what the user chose, and "up" on a button wins over a held "down"', () => {
  const actions = ['up', 'fire', 'none', 'none', 'none', 'fire', 'none', 'none'] as const;
  assert.equal(padBits(pad([0]), actions), JOYSTICK.up);
  assert.equal(padBits(pad([2]), actions), 0);
  assert.equal(padBits(pad([5]), actions), JOYSTICK.fire);
  assert.equal(padBits(pad([0, 1, 15]), actions), JOYSTICK.up | JOYSTICK.fire | JOYSTICK.right);
  assert.equal(padBits(pad([0, 13]), actions), JOYSTICK.up);
});
