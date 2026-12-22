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
  profile1: 'split',
  profile2: 'platform',
  padChanges: { right: 'none', b0: 'key-64', b4: 'port1-fire' },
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
    profile1: null,
    profile2: null,
    padChanges: {},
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

/** What versions before the control profiles stored: no profile, but a list for the first eight buttons, and later a switch for the right stick. */
function earlier(change: Record<string, unknown>): PlaySettings {
  const { profile1: _first, profile2: _second, padChanges: _changes, ...rest } = CHOSEN;
  return readStoredSettings(JSON.stringify({ version: 1, values: { ...rest, ...change } })).settings;
}

test('what was changed about a gamepad before the control profiles becomes changes of the standard profile (requirement IN-12)', () => {
  const usual = ['fire', 'fire', 'fire', 'fire', 'fire2', 'fire2', 'mouse-left', 'mouse-right'];
  const untouched = earlier({ padActions: usual, padMouse: true });
  assert.deepEqual([untouched.profile1, untouched.profile2, untouched.padChanges], [null, null, {}]);
  assert.deepEqual(earlier({ padActions: ['up', ...usual.slice(1)], padMouse: false }).padChanges, { right: 'none', b0: 'up' });
  assert.deepEqual(earlier({ padActions: usual.slice(1), padMouse: true }).padChanges, {});
  assert.equal(earlier({ padActions: usual }).joystickFire2Key, 'KeyC', 'the keys stay as they were');
});

test('settings of the version before the second fire button keep what was chosen, and get the new button where nothing was', () => {
  const first = ['fire', 'fire', 'fire', 'fire', 'none', 'none', 'none', 'none'];
  assert.deepEqual(earlier({ joystickFire2Key: undefined, padActions: first }).padChanges, {});
  assert.equal(earlier({ joystickFire2Key: undefined, padActions: first }).joystickFire2Key, 'End');
  // The trigger that did nothing is now the mouse's, as in a new setup.
  assert.deepEqual(earlier({ joystickFire2Key: undefined, padActions: ['up', 'fire', 'none', 'none', 'none', 'none', 'none', 'fire'] }).padChanges, {
    b0: 'up',
    b2: 'none',
    b3: 'none',
    b4: 'none',
    b5: 'none',
    b7: 'fire',
  });
  // Settings of a later version that say the same were chosen, and a key that was taken away stays away.
  const taken = earlier({ joystickFire2Key: null, padActions: first, padMouse: true });
  assert.deepEqual(taken.padChanges, { b4: 'none', b5: 'none', b6: 'none', b7: 'none' });
  assert.equal(taken.joystickFire2Key, null);
  assert.equal(earlier({ joystickFire2Key: 'Escape' }).joystickFire2Key, 'End');
});

test('settings of the version before the mouse was on the gamepad get its buttons on the triggers that did nothing (requirement IN-10)', () => {
  assert.deepEqual(earlier({ padActions: ['fire', 'up', 'none', 'none', 'fire2', 'none', 'none', 'none'] }).padChanges, { b1: 'up', b2: 'none', b3: 'none', b5: 'none' });
  // A trigger the user had given something to keeps it.
  assert.deepEqual(earlier({ padActions: ['fire', 'fire', 'fire', 'fire', 'fire2', 'fire2', 'fire2', 'none'] }).padChanges, { b6: 'fire2' });
});

test('assignments of a gamepad that make no sense are left out, and a profile is only a name here', () => {
  const read = (values: unknown): PlaySettings => readStoredSettings(JSON.stringify({ version: 1, values })).settings;
  assert.deepEqual(read(CHOSEN).padChanges, CHOSEN.padChanges);
  assert.deepEqual(read({ ...CHOSEN, padChanges: { b0: 'jump', b9: 'fire', b1: 'key-104', left: 'fire', dpad: 'each', b2: 'key-69' } }).padChanges, { dpad: 'each', b2: 'key-69' });
  assert.deepEqual(read({ ...CHOSEN, padChanges: 'all' }).padChanges, {});
  assert.equal(read({ ...CHOSEN, profile2: 'own-gone' }).profile2, 'own-gone', 'whether there is such a profile is decided where it is used');
  assert.equal(read({ ...CHOSEN, profile1: 7 }).profile1, null);
});

test('the text of a newer version gives the defaults, and says that it must stay', () => {
  const newer = JSON.stringify({ version: SETTINGS_VERSION + 1, values: { ...CHOSEN, scaling: 'something new' } });
  assert.deepEqual(readStoredSettings(newer), { settings: DEFAULT_PLAY_SETTINGS, status: 'newer' });
});
