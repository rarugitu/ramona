// A gamepad as the joystick (requirement IN-6), as the mouse (IN-10) and in
// the overlay (IN-9), with made-up gamepads.

import assert from 'node:assert/strict';
import { test } from 'node:test';

import {
  DEAD_ZONE,
  MENU_STICK,
  MOUSE_DEAD_ZONE,
  MOUSE_SPEED,
  PadMenu,
  padFamily,
  padName,
  padOutput,
  pressedControls,
  readPads,
  REPEAT_DELAY_MS,
  REPEAT_EVERY_MS,
  stickMouseCounts,
  type PadLike,
} from '../../src/app/gamepad.ts';
import { MOUSE_BUTTON } from '../../src/app/input-map.ts';
import { JOYSTICK } from '../../src/app/joystick-layouts.ts';
import { READY_PROFILES, STANDARD, type PadBindings } from '../../src/app/pad-bindings.ts';

/** The switches a gamepad closes in its own port. */
const padBits = (pad: PadLike, bindings?: PadBindings): number => padOutput(pad, bindings).own;

/** What gamepads together do to the mouse. */
function readPadMouse(pads: readonly (PadLike | null)[], bindings: PadBindings = STANDARD): { x: number; y: number; buttons: number } {
  const { x, y, buttons } = readPads(pads, { ports: [1], bindings: () => bindings }).mouse;
  return { x, y, buttons };
}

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
  // The triggers are the buttons of the mouse, and the rest are not the joystick's.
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
  assert.deepEqual(summary, { usable: ['Test Pad', 'Other'], ports: [1, 1], families: ['other', 'other'], unknown: ['Wheel'], playstation: false });
  assert.deepEqual(readPads([], { ports: [1] }), { bits: [0, 0], mouse: { x: 0, y: 0, speed: 1, buttons: 0 }, keys: [], summary: { usable: [], ports: [], families: [], unknown: [], playstation: false }, owners: new Map() });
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
  assert.deepEqual(left.summary, { usable: ['Two', 'Three'], ports: [0, 1], families: ['other', 'other'], unknown: [], playstation: false });
  assert.deepEqual(left.bits, [JOYSTICK.down, JOYSTICK.fire]);
  // A port nobody is to have any more is given up.
  assert.deepEqual(readPads([null, two], { ports: [1], before: both.owners }).summary.ports, [1]);
  assert.deepEqual(readPads([one], { ports: [] }), { bits: [0, 0], mouse: { x: 0, y: 0, speed: 1, buttons: 0 }, keys: [], summary: { usable: ['One'], ports: [null], families: ['other'], unknown: [], playstation: false }, owners: new Map() });
});

test('the buttons of a gamepad do what the user chose, and "up" on a button wins over a held "down"', () => {
  const actions: PadBindings = { ...STANDARD, b0: 'up', b2: 'none', b5: 'fire' };
  assert.equal(padBits(pad([0]), actions), JOYSTICK.up);
  assert.equal(padBits(pad([2]), actions), 0);
  assert.equal(padBits(pad([5]), actions), JOYSTICK.fire);
  assert.equal(padBits(pad([0, 1, 15]), actions), JOYSTICK.up | JOYSTICK.fire | JOYSTICK.right);
  assert.equal(padBits(pad([0, 13]), actions), JOYSTICK.up);
});

test('keys of the Amiga, the mouse and single directions can be on any part of a gamepad (requirements IN-7 and IN-12)', () => {
  const bindings: PadBindings = { ...STANDARD, dpad: 'each', 'dpad-up': 'key-80', 'dpad-left': 'left', 'dpad-right': 'fire2', left: 'mouse', right: 'joystick', b0: 'key-64', b10: 'key-64', b8: 'mouse-right' };
  const keys = padOutput(pad([12, 0, 10]), bindings);
  assert.deepEqual(keys.keys, [80, 64], 'a key that two buttons hold is held once');
  assert.equal(keys.own, 0);
  assert.equal(padBits(pad([14]), bindings), JOYSTICK.left);
  assert.equal(padBits(pad([15]), bindings), JOYSTICK.fire2);
  // A direction on a button takes the place of the opposite one of the stick.
  assert.equal(padBits(pad([14], [0, 0, 1, 0]), bindings), JOYSTICK.left);
  assert.equal(padBits(pad([], [0, 0, 0, 1]), bindings), JOYSTICK.down);
  assert.deepEqual(padOutput(pad([8], [0.5, 0]), bindings).mouse, { x: 0.5, y: 0, speed: 1 });
  assert.equal(padOutput(pad([8]), bindings).mouseButtons, MOUSE_BUTTON.right);
  // The directional pad as the mouse: a steady push, no faster on a diagonal.
  const aim = { ...STANDARD, dpad: 'mouse', 'mouse-speed': 'fast' };
  const straight = padOutput(pad([15]), aim).mouse;
  const diagonal = padOutput(pad([13, 15]), aim).mouse;
  assert.ok(straight.x > 0.5 && straight.y === 0 && straight.speed === 2);
  assert.ok(Math.abs(Math.hypot(diagonal.x, diagonal.y) - straight.x) < 1e-9);
  assert.equal(padOutput(pad([12, 13]), aim).mouse.y, 0);
  // The start button is the overlay's, whatever is stored for it.
  assert.deepEqual(padOutput(pad([9]), { ...bindings, b9: 'key-80' }).keys, []);
  // The keys of all gamepads together.
  assert.deepEqual(readPads([pad([0]), pad([12])], { ports: [1], bindings: () => bindings }).keys.sort(), [64, 80]);
});

test('what is pressed on a gamepad is told by the parts of it', () => {
  assert.deepEqual(pressedControls(pad([0, 9, 10, 12], [0, 0, 1, 0])), ['dpad', 'dpad-up', 'right', 'right-right', 'b0', 'b10']);
  assert.deepEqual(pressedControls(pad([], [DEAD_ZONE / 2, 0])), []);
  assert.deepEqual(pressedControls(pad([0], undefined, { mapping: '' })), []);
});

test('one gamepad is two joysticks (requirement IN-13)', () => {
  const split = READY_PROFILES.split;
  const both = readPads([pad([4, 5], [-1, 0, 0, -1])], { ports: [1, 0], bindings: () => split });
  assert.deepEqual(both.bits, [JOYSTICK.left | JOYSTICK.fire, JOYSTICK.up | JOYSTICK.fire]);
  assert.deepEqual(both.summary.ports, ['both']);
  assert.deepEqual([...both.owners], [[0, 1]]);
  assert.deepEqual(both.mouse, { x: 0, y: 0, speed: 1, buttons: 0 });
  // Another gamepad plays beside it in the other port, with the profile of that port.
  const two = readPads([pad([], undefined, { index: 0 }), pad([12], undefined, { index: 1, id: 'Two' })], { ports: [1, 0], bindings: (_family, port) => (port === 1 ? split : STANDARD) });
  assert.deepEqual(two.summary.ports, ['both', 0]);
  assert.deepEqual(two.bits, [JOYSTICK.up, 0]);
});

test('the right stick moves the mouse faster the further it is pushed, and not at all in its dead zone (requirement IN-10)', () => {
  assert.deepEqual(stickMouseCounts(0, 0, 16), { dx: 0, dy: 0 });
  assert.deepEqual(stickMouseCounts(MOUSE_DEAD_ZONE - 0.01, 0, 16), { dx: 0, dy: 0 });
  assert.deepEqual(stickMouseCounts(1, 0, 0), { dx: 0, dy: 0 });
  // After a pause in the readings, such as a hidden page, the mouse does not jump: a reading counts for a tenth of a second at most.
  assert.ok(Math.abs(stickMouseCounts(1, 0, 1000).dx - MOUSE_SPEED / 10) < 1e-9);
  // All the way: the full speed, to the right and down.
  const right = stickMouseCounts(1, 0, 50);
  assert.ok(Math.abs(right.dx - MOUSE_SPEED / 20) < 1e-9);
  assert.equal(right.dy, 0);
  const down = stickMouseCounts(0, 1, 50);
  assert.equal(down.dx, 0);
  assert.ok(Math.abs(down.dy - MOUSE_SPEED / 20) < 1e-9);
  // Up and to the left are negative, and a diagonal is as fast as a straight line.
  const diagonal = stickMouseCounts(-Math.SQRT1_2, -Math.SQRT1_2, 50);
  assert.ok(diagonal.dx < 0 && diagonal.dy < 0);
  assert.ok(Math.abs(Math.hypot(diagonal.dx, diagonal.dy) - MOUSE_SPEED / 20) < 1e-9);
  // Half way out of the dead zone is a quarter of the speed: fine aiming.
  const half = stickMouseCounts(MOUSE_DEAD_ZONE + (1 - MOUSE_DEAD_ZONE) / 2, 0, 50);
  assert.ok(Math.abs(half.dx - MOUSE_SPEED / 80) < 1e-9);
  assert.ok(Math.abs(stickMouseCounts(1, 0, 50, 0.5).dx - MOUSE_SPEED / 40) < 1e-9, 'the slow mouse');
  // A stick pushed past its edge goes no faster.
  assert.deepEqual(stickMouseCounts(1.2, 0, 50), right);
});

test('the gamepads move the mouse with the stick pushed furthest, and hold the buttons that any of them holds', () => {
  assert.deepEqual(readPadMouse([]), { x: 0, y: 0, buttons: 0 });
  assert.deepEqual(readPadMouse([null, pad([], [0, 0, 0.5, -0.25])]), { x: 0.5, y: -0.25, buttons: 0 });
  assert.deepEqual(readPadMouse([pad([], [0, 0, 0.3, 0]), pad([], [0, 0, 0, -0.9])]), { x: 0, y: -0.9, buttons: 0 });
  // The left stick is the joystick's.
  assert.deepEqual(readPadMouse([pad([], [1, 1, 0, 0])]), { x: 0, y: 0, buttons: 0 });
  // The triggers are the left and the right button, on any gamepad.
  assert.equal(readPadMouse([pad([6])]).buttons, MOUSE_BUTTON.left);
  assert.equal(readPadMouse([pad([7])]).buttons, MOUSE_BUTTON.right);
  assert.equal(readPadMouse([pad([6]), pad([7])]).buttons, MOUSE_BUTTON.left | MOUSE_BUTTON.right);
  // Or whichever buttons the user chose; the fire buttons are not the mouse's.
  const actions: PadBindings = { ...STANDARD, b0: 'mouse-left', b6: 'none', b7: 'none' };
  assert.equal(readPadMouse([pad([0])], actions).buttons, MOUSE_BUTTON.left);
  assert.equal(readPadMouse([pad([1, 6, 7])], actions).buttons, 0);
  assert.equal(padBits(pad([0]), actions), 0);
  // A gamepad that cannot be laid out does nothing here either.
  assert.deepEqual(readPadMouse([pad([6], [0, 0, 1, 0], { mapping: '' })]), { x: 0, y: 0, buttons: 0 });
});

test('a PlayStation controller is known by its maker or by its name (requirement IN-11)', () => {
  for (const id of [
    'DualSense Wireless Controller (STANDARD GAMEPAD Vendor: 054c Product: 0ce6)',
    'Wireless Controller (STANDARD GAMEPAD Vendor: 054c Product: 09cc)',
    '054c-0ce6-Wireless Controller',
    'DUALSHOCK 4',
    'PLAYSTATION(R)3 Controller',
  ])
    assert.equal(padFamily(id), 'playstation', id);
  for (const id of ['Xbox Wireless Controller (STANDARD GAMEPAD Vendor: 045e Product: 0b13)', '045e-054c-Some Pad', 'Test Pad (STANDARD GAMEPAD Vendor: 045e Product: 054c)', ''])
    assert.equal(padFamily(id), 'other', id);
  const sony = pad([], undefined, { index: 0, id: 'Wireless Controller (STANDARD GAMEPAD Vendor: 054c Product: 0ce6)' });
  const other = pad([], undefined, { index: 1 });
  assert.equal(readPads([sony], { ports: [1] }).summary.playstation, true);
  // The buttons are named as a PlayStation controller names them only if every gamepad there is is one.
  assert.equal(readPads([sony, other], { ports: [1] }).summary.playstation, false);
  assert.equal(readPads([sony, pad([], undefined, { index: 1, mapping: '' })], { ports: [1] }).summary.playstation, true);
});

/** A gamepad with the index the browser gives it. */
const at = (pressed: number[] = [], axes: number[] = [0, 0, 0, 0]): PadLike => pad(pressed, axes, { index: 0 });

test('the start button opens and leaves the overlay, and never reaches the machine (requirement IN-9)', () => {
  const menu = new PadMenu();
  assert.deepEqual(menu.read([at()], false, 0).commands, []);
  const pressed = menu.read([at([9])], false, 10);
  assert.deepEqual(pressed.commands, ['menu']);
  assert.equal(pressed.forMachine[0]?.buttons[9]?.pressed, false);
  // Held: once only.
  assert.deepEqual(menu.read([at([9])], true, 20).commands, []);
  assert.deepEqual(menu.read([at()], true, 30).commands, []);
  assert.deepEqual(menu.read([at([9])], true, 40).commands, ['menu']);
});

test('in the overlay the gamepad moves, chooses and goes back, and the machine sees none of it', () => {
  const menu = new PadMenu();
  menu.read([at()], true, 0);
  const pressed = menu.read([at([0, 13], [0.9, 0, 0.9, 0])], true, 10);
  assert.deepEqual(pressed.commands, ['press', 'down']);
  const machine = pressed.forMachine[0];
  assert.ok(machine !== null && machine !== undefined);
  assert.equal(padBits(machine), 0);
  assert.deepEqual(readPadMouse(pressed.forMachine), { x: 0, y: 0, buttons: 0 });
  assert.deepEqual(menu.read([at([1])], true, 20).commands, ['back']);
  // The four buttons on the top and the shoulders do nothing in the overlay.
  assert.deepEqual(menu.read([at([2, 3, 4, 5, 6, 7])], true, 30).commands, []);
  // The left stick moves when it is pushed well out.
  menu.read([at()], true, 40);
  assert.deepEqual(menu.read([at([], [-(MENU_STICK - 0.05), 0])], true, 50).commands, []);
  menu.read([at()], true, 60);
  assert.deepEqual(menu.read([at([], [-0.9, 0.2])], true, 70).commands, ['left']);
  menu.read([at()], true, 80);
  assert.deepEqual(menu.read([at([], [0.1, -0.8])], true, 90).commands, ['up']);
});

test('a direction held in the overlay moves again after a while, and then often', () => {
  const menu = new PadMenu();
  menu.read([at()], true, 0);
  assert.deepEqual(menu.read([at([15])], true, 1000).commands, ['right']);
  assert.deepEqual(menu.read([at([15])], true, 1000 + REPEAT_DELAY_MS - 1).commands, []);
  assert.deepEqual(menu.read([at([15])], true, 1000 + REPEAT_DELAY_MS).commands, ['right']);
  assert.deepEqual(menu.read([at([15])], true, 1000 + REPEAT_DELAY_MS + REPEAT_EVERY_MS - 1).commands, []);
  assert.deepEqual(menu.read([at([15])], true, 1000 + REPEAT_DELAY_MS + REPEAT_EVERY_MS).commands, ['right']);
  // Another direction moves at once.
  assert.deepEqual(menu.read([at([12])], true, 1000 + REPEAT_DELAY_MS + REPEAT_EVERY_MS + 1).commands, ['up']);
});

test('a press belongs to whoever had the gamepad when it began', () => {
  const menu = new PadMenu();
  // Fire held in the game, and a direction: they do nothing in the overlay and stay with the game.
  const game = menu.read([at([0, 12], [0, 0, 0.5, 0])], false, 0);
  assert.equal(padBits(game.forMachine[0] ?? at()), JOYSTICK.fire | JOYSTICK.up);
  assert.deepEqual(readPadMouse(game.forMachine).x, 0.5);
  const opened = menu.read([at([0, 12], [0, 0, 0.5, 0])], true, 10);
  assert.deepEqual(opened.commands, []);
  // The machine is not given them while the overlay has the gamepad.
  assert.equal(padBits(opened.forMachine[0] ?? at()), 0);
  assert.equal(readPadMouse(opened.forMachine).x, 0);
  // A press that began in the overlay stays out of the game after the overlay is left, until it is let go.
  menu.read([at()], true, 20);
  menu.read([at([0], [0.9, 0])], true, 30);
  const left = menu.read([at([0], [0.9, 0])], false, 40);
  assert.equal(padBits(left.forMachine[0] ?? at()), 0);
  menu.read([at()], false, 50);
  assert.equal(padBits(menu.read([at([0], [0.9, 0])], false, 60).forMachine[0] ?? at()), JOYSTICK.fire | JOYSTICK.right);
});

test('a gamepad that is unplugged and plugged again starts afresh', () => {
  const menu = new PadMenu();
  menu.read([at([0])], true, 0);
  menu.read([null], false, 10);
  assert.equal(padBits(menu.read([at([0])], false, 20).forMachine[0] ?? at()), JOYSTICK.fire);
  // One the browser cannot lay out is passed on as it is: `readPads` leaves it out.
  const unknown = pad([0], undefined, { mapping: '' });
  assert.equal(menu.read([unknown], true, 30).forMachine[0], unknown);
});
