// The settings that are kept across visits: reading the stored text with
// safe defaults, and leaving the text of a newer version alone.

import assert from 'node:assert/strict';
import { test } from 'node:test';

import {
  DEFAULT_PLAY_SETTINGS,
  readStoredSettings,
  SETTINGS_KEY,
  SETTINGS_VERSION,
  writeStoredSettings,
  type PlaySettings,
} from '../../src/app/play-settings.ts';

const CHOSEN: PlaySettings = {
  preset: 'a500',
  secondDrive: true,
  thirdDrive: true,
  fourthDrive: false,
  kickstart: 'kickstart-1.2-a500-33.180',
  chipMemory: 1024 * 1024,
  slowMemory: 0,
  video: 'ntsc',
  joystickLayout: 'custom',
  joystickCustom: { up: 'KeyQ', down: 'KeyA', left: 'KeyO', right: 'KeyP', fire: 'Space' },
  joystickUpKey: 'KeyX',
  joystickFire2Key: 'KeyC',
  port1: 'keys',
  port2: 'gamepad',
  padActions: ['fire', 'up', 'none', 'none', 'fire2', 'none', 'none', 'none'],
  padMouse: false,
  fastLoading: true,
  showBorder: true,
  keyStrip: true,
  volume: 0.25,
  muted: true,
  joystickKeys: false,
  scaling: 'whole',
  pauseWhenHidden: false,
};

test('the defaults are the safe ones', () => {
  assert.deepEqual(DEFAULT_PLAY_SETTINGS, {
    preset: 'a500',
    secondDrive: false,
    thirdDrive: false,
    fourthDrive: false,
    kickstart: null,
    chipMemory: null,
    slowMemory: null,
    video: 'pal',
    volume: 0.8,
    muted: false,
    joystickKeys: true,
    joystickLayout: 'arrows-space',
    joystickCustom: { up: 'ArrowUp', down: 'ArrowDown', left: 'ArrowLeft', right: 'ArrowRight', fire: 'Space' },
    joystickUpKey: null,
    joystickFire2Key: 'End',
    port1: 'mouse',
    port2: 'joystick',
    padActions: ['fire', 'fire', 'fire', 'fire', 'fire2', 'fire2', 'mouse-left', 'mouse-right'],
    padMouse: true,
    fastLoading: false,
    showBorder: false,
    keyStrip: false,
    scaling: 'sharp',
    pauseWhenHidden: true,
  });
  assert.equal(SETTINGS_VERSION, 1);
  assert.equal(SETTINGS_KEY, 'ramona.play-settings');
});

test('settings are read back as they were written', () => {
  const text = writeStoredSettings(CHOSEN);
  assert.deepEqual(JSON.parse(text), { version: 1, values: CHOSEN });
  assert.deepEqual(readStoredSettings(text), { settings: CHOSEN, status: 'read' });
});

test('nothing stored, or something that cannot be understood, gives the defaults', () => {
  assert.deepEqual(readStoredSettings(null), { settings: DEFAULT_PLAY_SETTINGS, status: 'missing' });
  for (const text of ['', 'not json', '[]', 'null', '7', '{}', '{"values":{"muted":true}}', '{"version":"1"}', '{"version":0}', '{"version":1.5}']) {
    assert.deepEqual(readStoredSettings(text), { settings: DEFAULT_PLAY_SETTINGS, status: 'unreadable' }, text);
  }
  // The result is the caller's own: changing it does not change the defaults.
  readStoredSettings(null).settings.muted = true;
  assert.equal(DEFAULT_PLAY_SETTINGS.muted, false);
});

test('each value is checked by itself: a bad one falls back, the others are kept', () => {
  const read = (values: unknown): PlaySettings => readStoredSettings(JSON.stringify({ version: 1, values })).settings;
  assert.deepEqual(read({ muted: true }), { ...DEFAULT_PLAY_SETTINGS, muted: true });
  assert.deepEqual(read({ ...CHOSEN, volume: 'loud', scaling: 'huge', secondDrive: 1 }), {
    ...CHOSEN,
    volume: 0.8,
    scaling: 'sharp',
    secondDrive: false,
  });
  assert.deepEqual(read({ ...CHOSEN, video: 'secam', chipMemory: -1, slowMemory: '512', kickstart: 13, joystickLayout: 'feet', joystickCustom: { up: 'KeyQ' } }), {
    ...CHOSEN,
    video: 'pal',
    chipMemory: null,
    slowMemory: null,
    kickstart: null,
    joystickLayout: 'arrows-space',
    joystickCustom: DEFAULT_PLAY_SETTINGS.joystickCustom,
  });
  assert.equal(read({ volume: 7 }).volume, 1);
  assert.equal(read({ volume: -1 }).volume, 0);
  assert.equal(read({ volume: null }).volume, 0.8);
  assert.equal(read({ preset: 'a1200' }).preset, 'a1200', 'whether a preset can be started is decided where it is used');
  assert.equal(read({ preset: '../x' }).preset, 'a500');
  assert.equal(read({ preset: 5 }).preset, 'a500');
  assert.deepEqual(read('text'), DEFAULT_PLAY_SETTINGS);
  assert.deepEqual(read(undefined), DEFAULT_PLAY_SETTINGS);
  // Values this version does not know are ignored, not kept.
  assert.deepEqual(Object.keys(read({ ...CHOSEN, turbo: true })).sort(), Object.keys(CHOSEN).sort());
});

test('settings of the version before the second fire button keep what was chosen, and get the new button where nothing was', () => {
  const { joystickFire2Key: _key, fastLoading: _fast, padMouse: _mouse, ...rest } = CHOSEN;
  const read = (values: unknown): PlaySettings => readStoredSettings(JSON.stringify({ version: 1, values })).settings;
  const own = ['up', 'fire', 'none', 'none', 'none', 'none', 'none', 'fire'];
  const chosen = read({ ...rest, padActions: own });
  // The trigger that did nothing is now the mouse's, as in a new setup.
  assert.deepEqual(chosen, { ...CHOSEN, padActions: ['up', 'fire', 'none', 'none', 'none', 'none', 'mouse-left', 'fire'], joystickFire2Key: 'End', fastLoading: false, padMouse: true });
  const before = ['fire', 'fire', 'fire', 'fire', 'none', 'none', 'none', 'none'];
  assert.deepEqual(read({ ...rest, padActions: before }).padActions, DEFAULT_PLAY_SETTINGS.padActions);
  // Settings of this version that say the same were chosen, and a key that was taken away stays away.
  const taken = read({ ...CHOSEN, padActions: before, joystickFire2Key: null });
  assert.deepEqual(taken.padActions, before);
  assert.equal(taken.joystickFire2Key, null);
  assert.equal(read({ ...CHOSEN, joystickFire2Key: 'Escape' }).joystickFire2Key, 'End');
});

test('settings of the version before the mouse was on the gamepad get its buttons on the triggers that did nothing (requirement IN-10)', () => {
  const { padMouse: _mouse, ...rest } = CHOSEN;
  const read = (values: unknown): PlaySettings => readStoredSettings(JSON.stringify({ version: 1, values })).settings;
  const before = read(rest);
  assert.deepEqual(before.padActions, ['fire', 'up', 'none', 'none', 'fire2', 'none', 'mouse-left', 'mouse-right']);
  assert.equal(before.padMouse, true);
  // A trigger the user had given something to keeps it.
  assert.deepEqual(read({ ...rest, padActions: ['fire', 'fire', 'fire', 'fire', 'none', 'none', 'fire2', 'none'] }).padActions, [
    'fire',
    'fire',
    'fire',
    'fire',
    'none',
    'none',
    'fire2',
    'mouse-right',
  ]);
  // Settings of this version keep triggers that do nothing.
  assert.deepEqual(read(CHOSEN).padActions, CHOSEN.padActions);
  assert.equal(read({ ...CHOSEN, padMouse: 'yes' }).padMouse, true);
});

test('the text of a newer version gives the defaults, and says that it must stay', () => {
  const newer = JSON.stringify({ version: SETTINGS_VERSION + 1, values: { ...CHOSEN, scaling: 'something new' } });
  assert.deepEqual(readStoredSettings(newer), { settings: DEFAULT_PLAY_SETTINGS, status: 'newer' });
});
