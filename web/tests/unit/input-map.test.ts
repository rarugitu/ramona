import assert from 'node:assert/strict';
import { test } from 'node:test';

import { Core } from '../../src/core/core.ts';
import { parseKeyMap, rawCodes } from '../../src/core/machine-json.ts';
import {
  ESCAPE_GRACE,
  EscapeGuard,
  JOYSTICK,
  JOYSTICK_KEYS,
  KeyboardInput,
  MACHINE_KEY_SHORTCUTS,
  AltGrWatch,
  shortcutOf,
  mouseButtonBits,
  mouseCounts,
  SHORTCUT_KEYS,
  type KeyEffect,
  type KeyLike,
} from '../../src/app/input-map.ts';
import { DEFAULT_CUSTOM_KEYS, layoutKeys } from '../../src/app/joystick-layouts.ts';
import { builtCore } from './helpers.ts';

/** The table of keys, from the core that the app ships. */
async function codes(): Promise<Map<string, number>> {
  const core = await Core.load(builtCore());
  return rawCodes(parseKeyMap(await core.keyMap()));
}

function key(code: string, more: Partial<KeyLike> = {}): KeyLike {
  return { code, ctrlKey: false, altKey: false, ...more };
}

const keyDown = (raw: number): KeyEffect => ({ type: 'key', raw, down: true });
const keyUp = (raw: number): KeyEffect => ({ type: 'key', raw, down: false });
const stick = (bits: number): KeyEffect => ({ type: 'joystick', bits });

test('an Esc that is for the browser does not reach the machine, nor does a second one', () => {
  const guard = new EscapeGuard();
  // A key of the game like any other.
  assert.equal(guard.keeps(false, 0), false);
  assert.equal(guard.keeps(false, 10), false);
  // The machine has the mouse: the press gives it back, and more presses do nothing.
  assert.equal(guard.keeps(true, 5000), true);
  assert.equal(guard.keeps(false, 5200), true);
  assert.equal(guard.keeps(false, 5200 + ESCAPE_GRACE - 1), true);
  // Then it is the game's again.
  assert.equal(guard.keeps(false, 5200 + 2 * ESCAPE_GRACE), false);
  // A browser that keeps the first press to itself: the page only sees the mouse come back.
  guard.left(20_000);
  assert.equal(guard.keeps(false, 20_300), true);
  assert.equal(guard.keeps(false, 20_300 + ESCAPE_GRACE), false);
  // Esc for the machine, whatever the browser does with the key.
  assert.equal(shortcutOf(key('KeyX', { ctrlKey: true, altKey: true })), 'escape');
});

test('the core lists every Amiga key with the keys that act as it', async () => {
  const core = await Core.load(builtCore());
  const keys = parseKeyMap(await core.keyMap());
  // Raw key codes are unique and within the range of the keyboard (HRM Appendix G).
  assert.equal(new Set(keys.map((entry) => entry.raw)).size, keys.length);
  assert.ok(keys.every((entry) => entry.raw >= 0 && entry.raw <= 0x67 && entry.legend !== ''));
  const map = rawCodes(keys);
  // Requirement IN-1: every key can be produced.
  assert.ok(keys.every((entry) => entry.codes.length > 0), 'a key has no key that acts as it');
  for (const [code, raw] of [
    ['KeyA', 0x20],
    ['Escape', 0x45],
    ['Space', 0x40],
    ['Enter', 0x44],
    ['F1', 0x50],
    ['F10', 0x59],
    ['ArrowUp', 0x4c],
    ['ArrowDown', 0x4d],
    ['ArrowRight', 0x4e],
    ['ArrowLeft', 0x4f],
    ['MetaLeft', 0x66],
    ['MetaRight', 0x67],
    ['CapsLock', 0x62],
  ] as const) {
    assert.equal(map.get(code), raw, code);
  }
  // Keys the Amiga does not have stay with the browser.
  for (const code of ['F11', 'F12']) assert.equal(map.get(code), undefined, code);
  // No code acts as two keys.
  assert.equal(map.size, keys.reduce((sum, entry) => sum + entry.codes.length, 0));
});

test('keys go down once and up once', async () => {
  const input = new KeyboardInput(await codes(), { joystickKeys: false });
  assert.deepEqual(input.down(key('KeyA')), { handled: true, effects: [keyDown(0x20)] });
  // The browser's repeats are swallowed: handled, and nothing sent.
  assert.deepEqual(input.down(key('KeyA', { repeat: true })), { handled: true, effects: [] });
  assert.deepEqual(input.down(key('KeyA')), { handled: true, effects: [] });
  assert.equal(input.heldKeys, 1);
  assert.deepEqual(input.up(key('KeyA')), { handled: true, effects: [keyUp(0x20)] });
  assert.deepEqual(input.up(key('KeyA')), { handled: true, effects: [] });
  // A key that is not on the Amiga is left to the browser.
  assert.deepEqual(input.down(key('F12')), { handled: false, effects: [] });
  assert.deepEqual(input.up(key('F12')), { handled: false, effects: [] });
  // With joystick keys off, the arrows are the cursor keys and space is the space bar.
  assert.deepEqual(input.down(key('ArrowUp')).effects, [keyDown(0x4c)]);
  assert.deepEqual(input.down(key('Space')).effects, [keyDown(0x40)]);
  assert.deepEqual(input.releaseAll(), [keyUp(0x4c), keyUp(0x40)]);
  assert.deepEqual(input.releaseAll(), []);
});

test('arrow keys and space are the joystick in port 2 while joystick keys are on', async () => {
  const input = new KeyboardInput(await codes());
  assert.equal(input.joystickKeys, true, 'on to begin with: requirement IN-5');
  assert.deepEqual(JOYSTICK_KEYS, { ArrowUp: 1, ArrowDown: 2, ArrowLeft: 4, ArrowRight: 8, Space: 16 });
  assert.deepEqual(input.down(key('ArrowUp')), { handled: true, effects: [stick(JOYSTICK.up)] });
  assert.deepEqual(input.down(key('ArrowUp', { repeat: true })), { handled: true, effects: [] });
  assert.deepEqual(input.down(key('ArrowRight')).effects, [stick(JOYSTICK.up | JOYSTICK.right)]);
  assert.deepEqual(input.down(key('Space')).effects, [stick(JOYSTICK.up | JOYSTICK.right | JOYSTICK.fire)]);
  assert.deepEqual(input.up(key('ArrowUp')).effects, [stick(JOYSTICK.right | JOYSTICK.fire)]);
  // Other keys go to the keyboard all the while.
  assert.deepEqual(input.down(key('KeyA')).effects, [keyDown(0x20)]);
  assert.equal(input.stick, JOYSTICK.right | JOYSTICK.fire);

  // Turning joystick keys off lets the stick go.
  assert.deepEqual(input.setJoystickKeys(false), [stick(0)]);
  assert.deepEqual(input.setJoystickKeys(false), []);
  // The keys are still down on the user's keyboard; letting them go sends nothing.
  assert.deepEqual(input.up(key('ArrowRight')), { handled: true, effects: [] });
  assert.deepEqual(input.down(key('ArrowLeft')).effects, [keyDown(0x4f)]);
  // Turning them on lets the cursor key go.
  assert.deepEqual(input.setJoystickKeys(true), [keyUp(0x4f)]);
  assert.deepEqual(input.down(key('ArrowLeft')).effects, [stick(JOYSTICK.left)]);
  assert.deepEqual(input.releaseAll(), [keyUp(0x20), stick(0)]);
});

test('Control and Alt with a letter is a shortcut of Ramona, and the letter is not sent', async () => {
  const input = new KeyboardInput(await codes());
  assert.deepEqual(SHORTCUT_KEYS, {
    KeyK: 'release',
    KeyP: 'pause',
    KeyF: 'fullscreen',
    KeyJ: 'joystick',
    KeyM: 'mute',
    KeyD: 'disk',
    KeyS: 'quick-save',
    KeyR: 'quick-load',
    KeyU: 'undo-load',
    KeyO: 'overlay',
    KeyE: 'key-strip',
    KeyT: 'speed',
  });
  // The two modifiers themselves are Amiga keys.
  assert.deepEqual(input.down(key('ControlLeft', { ctrlKey: true })).effects, [keyDown(0x63)]);
  assert.deepEqual(input.down(key('AltLeft', { ctrlKey: true, altKey: true })).effects, [keyDown(0x64)]);
  const chord = { ctrlKey: true, altKey: true };
  assert.deepEqual(input.down(key('KeyK', chord)), { handled: true, effects: [{ type: 'shortcut', action: 'release' }] });
  assert.deepEqual(input.down(key('KeyK', { ...chord, repeat: true })), { handled: true, effects: [] });
  assert.deepEqual(input.up(key('KeyK', chord)), { handled: true, effects: [] });
  assert.equal(input.heldKeys, 2, 'K never went down in the machine');
  for (const [code, action] of Object.entries(SHORTCUT_KEYS)) {
    assert.deepEqual(input.down(key(code, chord)).effects, [{ type: 'shortcut', action }]);
  }
  // Other letters with both modifiers are ordinary keys.
  assert.deepEqual(input.down(key('KeyA', chord)).effects, [keyDown(0x20)]);
  // One modifier is not enough.
  assert.deepEqual(input.down(key('KeyP', { ctrlKey: true, altKey: false })).effects, [keyDown(0x19)]);
});

test('a shortcut for an Amiga key lets go of Control and Alt first, and they stay up', async () => {
  const input = new KeyboardInput(await codes());
  const chord = { ctrlKey: true, altKey: true };
  assert.deepEqual(Object.entries(MACHINE_KEY_SHORTCUTS).filter(([code]) => code in SHORTCUT_KEYS), [], 'no key has two meanings');
  for (const [code, action] of Object.entries(MACHINE_KEY_SHORTCUTS)) {
    input.down(key('ControlLeft', { ctrlKey: true }));
    input.down(key('AltLeft', chord));
    assert.deepEqual(input.down(key(code, chord)).effects, [keyUp(0x63), keyUp(0x64), { type: 'shortcut', action }], code);
    // The system goes on repeating the modifier that is held.
    assert.deepEqual(input.down(key('AltLeft', { ...chord, repeat: true })).effects, []);
    assert.deepEqual(input.up(key(code, chord)).effects, []);
    input.up(key('AltLeft'));
    input.up(key('ControlLeft'));
    assert.equal(input.heldKeys, 0);
  }
  assert.equal(shortcutOf(key('Digit0', chord)), 'f10');
  assert.equal(shortcutOf(key('KeyO', chord)), 'overlay');
  assert.equal(shortcutOf(key('KeyO', { ctrlKey: true, altKey: false })), null);
  assert.equal(shortcutOf(key('KeyZ', chord)), null);
});

test('a character typed with AltGr is no shortcut, and Control with Alt still is', () => {
  // Windows reports AltGr as Control and Alt, and the browser names it as well.
  const typed = { ctrlKey: true, altKey: true, getModifierState: (name: string) => name === 'AltGraph' };
  const windows = new AltGrWatch(false);
  windows.key('ControlLeft', true);
  windows.key('AltRight', true);
  // On a Polish keyboard: ś, ó and ł; on a German one: the at sign and the euro sign.
  for (const code of ['KeyS', 'KeyO', 'KeyU', 'KeyE', 'KeyQ', 'Digit2']) assert.equal(shortcutOf(key(code, typed), windows), null, code);
  windows.key('AltRight', false);

  // A browser that says AltGraph of Control and the left Alt as well.
  windows.key('AltLeft', true);
  assert.equal(shortcutOf(key('KeyS', typed), windows), 'quick-save');
  // The release of the key went to another window.
  windows.forget();
  assert.equal(shortcutOf(key('KeyS', typed), windows), null);

  // The Option key of a Mac may be called AltGraph, on either side. A Mac makes no Control of it.
  assert.equal(shortcutOf(key('KeyS', typed), new AltGrWatch(true)), 'quick-save');
  // The right Alt of a keyboard without AltGr is an Alt.
  const plain = new AltGrWatch(false);
  plain.key('AltRight', true);
  assert.equal(shortcutOf(key('KeyS', { ctrlKey: true, altKey: true, getModifierState: () => false }), plain), 'quick-save');
});

test('another layout moves the joystick, and its keys are keys again when it changes', async () => {
  const input = new KeyboardInput(await codes(), { layout: layoutKeys('wasd-space', DEFAULT_CUSTOM_KEYS) });
  assert.deepEqual(input.down(key('KeyW')).effects, [{ type: 'joystick', bits: JOYSTICK.up }]);
  assert.deepEqual(input.down(key('KeyD')).effects, [{ type: 'joystick', bits: JOYSTICK.up | JOYSTICK.right }]);
  assert.deepEqual(input.down(key('ArrowUp')).effects, [keyDown(0x4c)], 'the arrow keys are cursor keys now');
  assert.deepEqual(input.setJoystickKeys(true, layoutKeys('numpad', DEFAULT_CUSTOM_KEYS)), [{ type: 'joystick', bits: 0 }]);
  // Two keys that share a switch: it opens when both are up.
  assert.deepEqual(input.down(key('Numpad7')).effects, [{ type: 'joystick', bits: JOYSTICK.up | JOYSTICK.left }]);
  assert.deepEqual(input.down(key('Numpad8')), { handled: true, effects: [] });
  assert.deepEqual(input.up(key('Numpad7')).effects, [{ type: 'joystick', bits: JOYSTICK.up }]);
  assert.deepEqual(input.up(key('Numpad8')).effects, [{ type: 'joystick', bits: 0 }]);
  assert.deepEqual(input.down(key('KeyS')).effects, [keyDown(0x21)]);
});

test('Caps Lock is one press per event that says so', async () => {
  const table = await codes();
  const press = [keyDown(0x62), keyUp(0x62)];
  // Most systems: a key-down and a key-up for every press of the key.
  const usual = new KeyboardInput(table);
  assert.deepEqual(usual.down(key('CapsLock')), { handled: true, effects: press });
  assert.deepEqual(usual.up(key('CapsLock')), { handled: true, effects: [] });
  assert.equal(usual.heldKeys, 0);
  // A Mac: a key-down when the lock goes on, a key-up when it goes off.
  const mac = new KeyboardInput(table, { capsLockPerEvent: true });
  assert.deepEqual(mac.down(key('CapsLock')).effects, press);
  assert.deepEqual(mac.up(key('CapsLock')).effects, press);
});

test('when a Command key goes up, the keys held with it go up as well', async () => {
  const input = new KeyboardInput(await codes());
  input.down(key('ShiftLeft'));
  input.down(key('MetaLeft'));
  input.down(key('KeyQ'));
  // A Mac sends no key-up for Q here.
  assert.deepEqual(input.up(key('MetaLeft')), { handled: true, effects: [keyUp(0x66), keyUp(0x10)] });
  assert.equal(input.heldKeys, 1, 'Shift is still down: its release is reported');
  assert.deepEqual(input.up(key('ShiftLeft')).effects, [keyUp(0x60)]);
});

test('the mouse: buttons and counts', () => {
  assert.equal(mouseButtonBits(0), 0);
  assert.equal(mouseButtonBits(1), 1);
  assert.equal(mouseButtonBits(2), 2);
  assert.equal(mouseButtonBits(1 | 2 | 4 | 8 | 16), 7, 'the back and forward buttons are not the Amiga’s');
  // Across the whole picture: as many counts as it has low-resolution pixels and lines.
  assert.deepEqual(mouseCounts(736, 568, 736, 568, 284), { dx: 368, dy: 284 });
  assert.deepEqual(mouseCounts(-10, 4, 1472, 1136, 284), { dx: -2.5, dy: 1 });
  assert.deepEqual(mouseCounts(10, 10, 0, 0, 284), { dx: 0, dy: 0 });
});
