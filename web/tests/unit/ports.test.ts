// What is in the controller ports (requirement IN-7) and the panel that says
// how a game is controlled (PLAY-8).

import assert from 'node:assert/strict';
import { test } from 'node:test';

import { describePadMenu, describePorts, describeSpecialKeys, keysAreJoystick, padButtonNames } from '../../src/app/controls.ts';
import type { PadSummary } from '../../src/app/gamepad.ts';
import { JOYSTICK, JOYSTICK_LAYOUTS } from '../../src/app/joystick-layouts.ts';
import {
  connect,
  DEFAULT_PAD_ACTIONS,
  DEFAULT_PORTS,
  gamepadPorts,
  joystickKeysOf,
  keysPort,
  mousePort,
  PORT_DEVICES,
  PORTS,
  readPadActions,
  readPorts,
  usesKeys,
} from '../../src/app/ports.ts';
import { DEFAULT_SESSION_SETTINGS, readSessionSettings, sameSession, type SessionSettings } from '../../src/app/session-settings.ts';

const NO_PADS = { usable: [], ports: [], unknown: [], playstation: false };

test('a first visit has the mouse in port 1 and the joystick of keys and gamepads in port 2', () => {
  assert.deepEqual(readPorts({}), { port1: 'mouse', port2: 'joystick' });
  assert.equal(mousePort(DEFAULT_PORTS), 0);
  assert.equal(keysPort(DEFAULT_PORTS), 1);
  assert.deepEqual(gamepadPorts(DEFAULT_PORTS), [1]);
  // What an earlier version stored has no ports: nothing changes for it.
  const before = readSessionSettings({ joystickKeys: false, joystickLayout: 'numpad' });
  assert.ok(sameSession(before, { ...DEFAULT_SESSION_SETTINGS, joystickKeys: false, joystickLayout: 'numpad' }));
});

test('the one mouse and the one set of keys are never in both ports: the ports change places', () => {
  assert.deepEqual(connect(DEFAULT_PORTS, 0, 'joystick'), { port1: 'joystick', port2: 'mouse' });
  assert.deepEqual(connect(DEFAULT_PORTS, 1, 'mouse'), { port1: 'joystick', port2: 'mouse' });
  assert.deepEqual(connect(DEFAULT_PORTS, 0, 'gamepad'), { port1: 'gamepad', port2: 'joystick' });
  assert.deepEqual(connect({ port1: 'mouse', port2: 'gamepad' }, 0, 'keys'), { port1: 'keys', port2: 'gamepad' });
  assert.deepEqual(connect({ port1: 'gamepad', port2: 'gamepad' }, 1, 'none'), { port1: 'gamepad', port2: 'none' });
  // Whatever is chosen from whatever state, the result is one that can be, and the choice holds.
  for (const port1 of PORT_DEVICES) {
    for (const port2 of PORT_DEVICES) {
      const start = readPorts({ port1, port2 });
      for (const port of PORTS) {
        for (const device of PORT_DEVICES) {
          const next = connect(start, port, device);
          assert.equal(port === 0 ? next.port1 : next.port2, device);
          assert.deepEqual(readPorts({ ...next }), next);
          assert.ok(!(next.port1 === 'mouse' && next.port2 === 'mouse') && !(usesKeys(next.port1) && usesKeys(next.port2)));
        }
      }
    }
  }
});

test('stored ports and buttons that cannot be give the defaults', () => {
  assert.deepEqual(readPorts({ port1: 'mouse', port2: 'mouse' }), DEFAULT_PORTS);
  assert.deepEqual(readPorts({ port1: 'wheel', port2: 'none' }), { port1: 'mouse', port2: 'none' });
  assert.equal(readPadActions(['fire']), DEFAULT_PAD_ACTIONS);
  assert.equal(readPadActions(Array.from({ length: 8 }, () => 'jump')), DEFAULT_PAD_ACTIONS);
  const none = Array.from({ length: 8 }, () => 'none');
  assert.deepEqual(readPadActions(none), none);
  // Stored before the gamepad had the mouse: the triggers that did nothing are its buttons (requirement IN-10).
  assert.deepEqual(readPadActions(none, false, true), [...none.slice(0, 6), 'mouse-left', 'mouse-right']);
  assert.deepEqual(readPadActions(['fire', 'fire', 'fire', 'fire', 'none', 'none', 'none', 'up'], true), ['fire', 'fire', 'fire', 'fire', 'none', 'none', 'mouse-left', 'up']);
  assert.equal(readSessionSettings({ joystickUpKey: 'Escape' }).joystickUpKey, null);
  assert.equal(readSessionSettings({ joystickUpKey: 'KeyX' }).joystickUpKey, 'KeyX');
});

test('with two gamepads the port that has nothing else gets the first, and else port 2', () => {
  assert.deepEqual(gamepadPorts({ port1: 'gamepad', port2: 'gamepad' }), [1, 0]);
  assert.deepEqual(gamepadPorts({ port1: 'gamepad', port2: 'joystick' }), [0, 1]);
  assert.deepEqual(gamepadPorts({ port1: 'mouse', port2: 'keys' }), []);
});

test('one more key does "up" with every layout, unless the layout uses it', () => {
  const keys = joystickKeysOf({ ...DEFAULT_SESSION_SETTINGS, joystickUpKey: 'KeyX' });
  assert.equal(keys['KeyX'], JOYSTICK.up);
  assert.equal(keys['ArrowUp'], JOYSTICK.up);
  assert.equal(joystickKeysOf({ ...DEFAULT_SESSION_SETTINGS, joystickUpKey: 'Space' })['Space'], JOYSTICK.fire);
});

test('the second fire button has one key with every layout, and gives way to every other use (requirement IN-8)', () => {
  for (const joystickLayout of JOYSTICK_LAYOUTS) {
    const keys = joystickKeysOf({ ...DEFAULT_SESSION_SETTINGS, joystickLayout });
    assert.equal(keys['End'], JOYSTICK.fire2);
    assert.equal(Object.values(keys).filter((bits) => bits === JOYSTICK.fire2).length, 1);
  }
  // The key is one that the Amiga does not have: a game with one button loses none.
  assert.equal(joystickKeysOf({ ...DEFAULT_SESSION_SETTINGS, joystickFire2Key: null })['End'], undefined);
  assert.equal(joystickKeysOf({ ...DEFAULT_SESSION_SETTINGS, joystickFire2Key: 'Space' })['Space'], JOYSTICK.fire);
  assert.equal(joystickKeysOf({ ...DEFAULT_SESSION_SETTINGS, joystickFire2Key: 'KeyX', joystickUpKey: 'KeyX' })['KeyX'], JOYSTICK.up);
});

test('the controls panel says what the settings say', () => {
  const describe = (change: Partial<SessionSettings>, pads = NO_PADS) => describePorts({ ...DEFAULT_SESSION_SETTINGS, ...change }, pads, false);
  const row = (rows: { does: string; with: string }[], does: string): string | undefined => rows.find((entry) => entry.does === does)?.with;

  const [mouse, stick] = describe({});
  assert.equal(mouse?.heading, 'Port 1: mouse');
  assert.equal(row(mouse?.rows ?? [], 'Pointer'), 'your mouse');
  assert.equal(stick?.heading, 'Port 2: joystick');
  assert.equal(row(stick?.rows ?? [], 'Up'), 'Up arrow');
  assert.match(row(stick?.rows ?? [], 'Fire') ?? '', /^Space bar or lower button \(A or cross\) or /);
  assert.match(row(stick?.rows ?? [], 'Second fire') ?? '', /^End or .* or /);
  assert.match(stick?.note ?? '', /No gamepad is connected/);
  assert.equal(row(describe({ joystickFire2Key: null, padActions: Array.from({ length: 8 }, () => 'fire' as const) })[1]?.rows ?? [], 'Second fire'), undefined);

  // A key and a button for "up", the numeric pad's diagonals, a connected gamepad.
  const jump = describe({ joystickUpKey: 'KeyX', padActions: ['up', 'fire', 'none', 'none', 'none', 'none', 'none', 'none'] }, { usable: ['Pad A'], ports: [1], unknown: [] } as never)[1];
  assert.equal(row(jump?.rows ?? [], 'Up'), 'Up arrow or X or lower button (A or cross)');
  assert.equal(row(jump?.rows ?? [], 'Fire'), 'Space bar or right button (B or circle)');
  assert.match(jump?.note ?? '', /Connected here: Pad A/);
  assert.match(row(describe({ joystickLayout: 'numpad' })[1]?.rows ?? [], 'Diagonals') ?? '', / or .* or .* or /);

  // Joystick keys that are off, an empty port, and two joysticks.
  const off = describe({ joystickKeys: false, port2: 'keys' })[1];
  assert.deepEqual(off?.rows, []);
  assert.match(off?.note ?? '', /switched off/);
  const two = describe({ port1: 'keys', port2: 'gamepad' });
  assert.equal(row(two[0]?.rows ?? [], 'Fire'), 'Space bar');
  assert.doesNotMatch(row(two[1]?.rows ?? [], 'Fire') ?? '', /Space bar/);
  assert.deepEqual(describe({ port1: 'none' })[0], { port: 0, device: 'none', heading: 'Port 1: nothing', rows: [], note: null });
  assert.equal(keysAreJoystick({ ...DEFAULT_SESSION_SETTINGS, port2: 'gamepad' }), false);
  assert.match(describeSpecialKeys(true)[0]?.with ?? '', /Command/);
  // Every shortcut is named as on the keyboard at hand.
  const all = (mac: boolean): string => describeSpecialKeys(mac).map((entry) => entry.with).join('; ');
  assert.match(all(true), /Control\+Option\+X.*Fn.*Control\+Option\+B/);
  assert.doesNotMatch(all(true), /Alt|Ctrl|Windows/);
  assert.match(all(false), /Ctrl\+Alt\+X.*Ctrl\+Alt\+B/);
  assert.doesNotMatch(all(false), /Option|Command|Control|Fn/);
  const fires = (mac: boolean) => describePorts({ ...DEFAULT_SESSION_SETTINGS, joystickLayout: 'arrows-ctrl', port2: 'keys' }, NO_PADS, mac)[1]?.rows.find((entry) => entry.does === 'Fire')?.with;
  assert.equal(fires(true), 'Right Control or Right Option');
  assert.equal(fires(false), 'Right Ctrl');
});

test('a gamepad is named in the controls panel as the mouse and in the overlay, as a PlayStation controller names its buttons if it is one (requirements IN-9 to IN-11)', () => {
  const pads = (playstation: boolean): PadSummary => ({ usable: ['Pad A'], ports: [1], unknown: [], playstation });
  const row = (rows: readonly { does: string; with: string }[] | undefined, does: string): string | undefined => rows?.find((entry) => entry.does === does)?.with;

  const [mouse, stick] = describePorts(DEFAULT_SESSION_SETTINGS, pads(false), false);
  assert.equal(row(mouse?.rows, 'Pointer'), 'your mouse or right stick of the gamepad');
  assert.equal(row(mouse?.rows, 'Left mouse button'), 'left button or left trigger');
  assert.equal(row(mouse?.rows, 'Right mouse button'), 'right button or right trigger');
  // Without a gamepad, or with its stick not the mouse.
  assert.deepEqual(
    describePorts(DEFAULT_SESSION_SETTINGS, NO_PADS, false)[0]?.rows.map((entry) => entry.with),
    ['your mouse', 'left button', 'right button'],
  );
  assert.equal(row(describePorts({ ...DEFAULT_SESSION_SETTINGS, padMouse: false }, pads(false), false)[0]?.rows, 'Pointer'), 'your mouse');
  assert.equal(row(stick?.rows, 'Second fire'), 'End or left shoulder button or right shoulder button');

  // A PlayStation controller.
  const [psMouse, psStick] = describePorts(DEFAULT_SESSION_SETTINGS, pads(true), false);
  assert.equal(row(psMouse?.rows, 'Left mouse button'), 'left button or L2');
  assert.equal(row(psMouse?.rows, 'Right mouse button'), 'right button or R2');
  assert.equal(row(psStick?.rows, 'Fire'), 'Space bar or cross ✕ or circle ○ or square □ or triangle △');
  assert.equal(row(psStick?.rows, 'Second fire'), 'End or L1 or R1');
  assert.equal(padButtonNames({ playstation: true }).length, padButtonNames({ playstation: false }).length);

  // How the overlay is worked, while a gamepad is connected.
  assert.equal(describePadMenu(NO_PADS), null);
  assert.deepEqual(describePadMenu(pads(false)), [
    { does: 'Overlay over the picture', with: 'start button (Options or Menu), also to go back to the game' },
    { does: 'Moving in the overlay', with: 'directional pad or left stick' },
    { does: 'Choosing', with: 'lower button (A or cross)' },
    { does: 'Going back', with: 'right button (B or circle)' },
  ]);
  assert.deepEqual(
    describePadMenu(pads(true))?.map((entry) => entry.with),
    ['Options, also to go back to the game', 'directional pad or left stick', 'cross ✕', 'circle ○'],
  );
});
