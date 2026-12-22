// Control profiles (requirement IN-12): what decides what a gamepad does,
// changing the user's own profiles, and what is stored.

import assert from 'node:assert/strict';
import { test } from 'node:test';

import {
  bindingsIn,
  cleanProfileName,
  copyOf,
  DEFAULT_PROFILES,
  findProfile,
  freeName,
  hasOwnControls,
  isReady,
  MAX_PROFILE_NAME,
  nameTaken,
  newProfileId,
  ownControlsAsProfile,
  readProfiles,
  resolveControls,
  withDefault,
  withoutProfile,
  withProfile,
  writeProfiles,
  type ControlProfile,
  type ProfileSet,
} from '../../src/app/control-profiles.ts';
import { automaticName, describeKeyMap, describePadKeys, describePorts, keysAreJoystick, profileName } from '../../src/app/controls.ts';
import type { PadSummary } from '../../src/app/gamepad.ts';
import { canDo, namedPorts, PAD_CONTROLS, READY_PROFILE_IDS, READY_PROFILES, STANDARD, usesOwnPort, type PadBindings } from '../../src/app/pad-bindings.ts';
import { mappable, mappedCodes, readKeyMap } from '../../src/app/key-map.ts';
import { KeyboardInput } from '../../src/app/input-map.ts';
import { DEFAULT_KEYS } from '../../src/app/ports.ts';
import { DEFAULT_SESSION_SETTINGS, type SessionSettings } from '../../src/app/session-settings.ts';
import { texts } from '../../src/app/texts.ts';
import { pl as polish } from '../../src/app/texts-pl.ts';

const KEYS = { ...DEFAULT_KEYS, joystickLayout: 'wasd-space' as const };
const MINE: ControlProfile = { id: 'own-1', name: 'Mine', bindings: { ...STANDARD, b0: 'up', b8: 'key-80' }, keys: DEFAULT_KEYS, keyMap: {} };
const WITH_KEYS: ControlProfile = { id: 'own-2', name: 'With keys', bindings: STANDARD, keys: KEYS, keyMap: { KeyP: 80, F12: null } };
const SET: ProfileSet = { own: [MINE, WITH_KEYS], defaults: { keyboard: 'standard', playstation: 'own-1', other: 'standard' } };
const settings = (change: Partial<SessionSettings> = {}): SessionSettings => ({ ...DEFAULT_SESSION_SETTINGS, ...change });
const PAD: PadSummary = { usable: ['Pad'], ports: [1], families: ['other'], unknown: [], playstation: false };

test('the profiles that come with Ramona are complete, make sense and have a name in both languages', () => {
  for (const id of READY_PROFILE_IDS) {
    const bindings: PadBindings = READY_PROFILES[id];
    assert.deepEqual(Object.keys(bindings).sort(), [...PAD_CONTROLS].sort(), id);
    for (const control of PAD_CONTROLS) assert.ok(canDo(control, bindings[control]), `${id}: ${control}`);
    assert.ok(texts.setup.readyProfile[id].name !== '' && polish.setup.readyProfile[id].name !== '');
    assert.equal(profileName({ id, name: '' }), texts.setup.readyProfile[id].name);
  }
  // Only the split one names ports, and it leaves none to the gamepad.
  assert.deepEqual(READY_PROFILE_IDS.filter((id) => namedPorts(READY_PROFILES[id]).length > 0), ['split']);
  assert.deepEqual(namedPorts(READY_PROFILES.split), [0, 1]);
  assert.equal(usesOwnPort(READY_PROFILES.split), false);
});

const resolve = (change: Partial<SessionSettings> = {}, set = SET, families: Parameters<typeof resolveControls>[2] = []) => resolveControls(settings(change), set, families);

test('each port has the profile that is chosen for it, or the default for the kind of gamepad', () => {
  const both = resolve({ profile1: 'mouse', profile2: 'own-1' });
  assert.equal(both.bindings[0].other.left, 'mouse');
  assert.equal(both.bindings[1].other.b0, 'up');
  assert.equal(bindingsIn(settings(), SET, 1, 'playstation').b0, 'up');
  assert.equal(bindingsIn(settings(), SET, 1, 'other').b0, 'fire');
  // One that was deleted is as if none were chosen, and a gamepad in no port has the default.
  assert.equal(bindingsIn(settings({ profile2: 'own-gone' }), SET, 1, 'playstation').b0, 'up');
  assert.equal(resolve({ profile2: 'mouse' }).loose.other.left, 'joystick');
  assert.equal(findProfile(SET, null), null);
});

test('the keyboard is as the profile of the joystick that has the keys says', () => {
  assert.equal(resolve({ profile2: 'own-2' }).keys.joystickLayout, 'wasd-space');
  assert.deepEqual(resolve({ profile2: 'own-2' }).keyMap, { KeyP: 80, F12: null });
  assert.equal(resolve({ profile1: 'own-2', port1: 'gamepad' }).keys.joystickLayout, 'arrows-space', 'port 2 has the keys');
  // Without a joystick that has the keys, the other keys are those of the one that is there.
  assert.deepEqual(resolve({ profile2: 'own-2', port2: 'gamepad' }).keyMap, { KeyP: 80, F12: null });
  assert.equal(resolve({}, withDefault(SET, 'keyboard', 'own-2')).keys.joystickLayout, 'wasd-space');
  assert.equal(resolve({}, withDefault(SET, 'other', 'own-2'), ['other']).keys.joystickLayout, 'arrows-space', 'a gamepad that is plugged in never changes the keys');
});

test('keys and buttons that were changed before there were profiles count until a profile is chosen, and can become one', () => {
  const earlier: Partial<SessionSettings> = { joystickLayout: 'numpad', padChanges: { b1: 'fire2' } };
  assert.ok(hasOwnControls(settings(earlier)) && !hasOwnControls(settings()));
  assert.equal(resolve(earlier).keys.joystickLayout, 'numpad');
  assert.equal(resolve(earlier).bindings[1].other.b1, 'fire2');
  assert.equal(resolve({ ...earlier, profile2: 'own-1' }).keys.joystickLayout, 'arrows-space');
  assert.equal(resolve({ ...earlier, profile2: 'own-1' }).bindings[1].other.b1, 'fire');
  const made = ownControlsAsProfile(settings(earlier), SET, 'playstation', 'Old');
  assert.deepEqual([made.name, made.keys.joystickLayout, made.bindings.b0, made.bindings.b1], ['Old', 'numpad', 'up', 'fire2']);
  assert.match(automaticName(settings(earlier), SET, PAD), /^Standard, with earlier changes$/);
});

test('a profile that names a port puts a joystick there (requirement IN-13)', () => {
  const split = resolve({ profile2: 'split' });
  assert.deepEqual([split.ports, split.forced, split.takers], [{ port1: 'gamepad', port2: 'joystick' }, 0, [1, 0]]);
  // The gamepad goes to the port whose profile it is, whichever that is.
  const first = resolve({ profile1: 'split', port1: 'gamepad', port2: 'none' });
  assert.deepEqual([first.ports, first.forced, first.takers], [{ port1: 'gamepad', port2: 'gamepad' }, 1, [0, 1]]);
  assert.deepEqual(resolve({ profile2: 'split', port1: 'keys', port2: 'gamepad' }).ports, { port1: 'joystick', port2: 'gamepad' });
  assert.equal(resolve({ profile2: 'split', port2: 'keys' }).forced, null, 'no gamepad plays there');
  assert.equal(resolve().forced, null);
  // As a default it counts only while such a gamepad is there.
  const byDefault = withDefault(DEFAULT_PROFILES, 'playstation', 'split');
  assert.deepEqual([[], ['other'], ['playstation']].map((families) => resolve({}, byDefault, families as never).ports.port1), ['mouse', 'mouse', 'gamepad']);
  assert.equal(keysAreJoystick(settings({ profile2: 'split' }), SET), true);
});

test('keys that stand for other keys of the Amiga (requirement IN-12)', () => {
  assert.deepEqual(readKeyMap({ KeyP: 80, F12: null, Escape: 1, CapsLock: 2, KeyQ: 104, KeyW: 'x' }), { KeyP: 80, F12: null });
  assert.deepEqual(readKeyMap('all'), {});
  assert.ok(mappable('End') && !mappable('Escape') && !mappable('CapsLock'));
  const table = new Map([['KeyP', 25], ['KeyQ', 16], ['F12', 90]]);
  const keyboard = new KeyboardInput(mappedCodes(table, { KeyP: 80, F12: null, End: 95 }));
  const key = (code: string) => ({ code, ctrlKey: false, altKey: false });
  assert.deepEqual(keyboard.down(key('KeyP')).effects, [{ type: 'key', raw: 80, down: true }]);
  assert.deepEqual(keyboard.down(key('End')).effects, [{ type: 'key', raw: 95, down: true }]);
  assert.deepEqual(keyboard.down(key('KeyQ')).effects, [{ type: 'key', raw: 16, down: true }]);
  assert.deepEqual(keyboard.down(key('F12')), { handled: true, effects: [] }, 'nothing, neither for the Amiga nor for the browser');
  // A change lets go of the keys that stand for others now, and of no more.
  assert.deepEqual(keyboard.setCodes(mappedCodes(table, { End: 95 })), [{ type: 'key', raw: 80, down: false }]);
  assert.deepEqual(keyboard.up(key('KeyP')).effects, []);
  assert.deepEqual(keyboard.up(key('End')).effects, [{ type: 'key', raw: 95, down: false }]);
});

test('the user’s profiles are added, changed, renamed and deleted', () => {
  assert.equal(cleanProfileName('  My \n  games '), 'My games');
  assert.equal(cleanProfileName('x'.repeat(99)).length, MAX_PROFILE_NAME);
  assert.ok(nameTaken(SET, 'mine'));
  assert.ok(!nameTaken(SET, 'Mine', 'own-1'));
  const id = newProfileId();
  assert.match(id, /^own-/);
  assert.ok(!isReady(id));
  assert.equal(withProfile(SET, { ...MINE, id }).own.length, 3);
  assert.deepEqual(withProfile(SET, { ...MINE, name: 'Other' }).own.map((profile) => profile.name), ['Other', 'With keys']);
  assert.deepEqual(withoutProfile(SET, 'own-1'), { own: [WITH_KEYS], defaults: { keyboard: 'standard', playstation: 'standard', other: 'standard' } });
  assert.equal(freeName(SET, 'New'), 'New');
  assert.equal(freeName(SET, 'mine'), 'mine 2');
  assert.equal([...freeName({ ...SET, own: [{ ...MINE, name: 'x'.repeat(MAX_PROFILE_NAME) }] }, 'x'.repeat(60))].length, MAX_PROFILE_NAME);
  const copy = copyOf(WITH_KEYS, 'Copy');
  assert.deepEqual({ ...copy, id: '', name: '' }, { ...WITH_KEYS, id: '', name: '' });
  assert.notEqual(copy.id, WITH_KEYS.id);
});

test('profiles are read back as they were written, and what cannot be understood is left out', () => {
  assert.deepEqual(readProfiles(writeProfiles(SET)), { set: SET, newer: false });
  for (const text of [null, '', 'no', '[]', '{"version":0}']) assert.deepEqual(readProfiles(text), { set: DEFAULT_PROFILES, newer: false });
  assert.deepEqual(readProfiles('{"version":2}'), { set: DEFAULT_PROFILES, newer: true });
  const { set } = readProfiles(
    JSON.stringify({
      version: 1,
      profiles: [{ id: 'standard', name: 'Not mine' }, { id: 'own-1', name: ' ' }, { id: 'own-3', name: 'Half', bindings: { b0: 'up', b1: 'dance' } }, { id: 'own-3', name: 'Twice' }, 7],
      defaults: { playstation: 'own-gone', other: 'own-3' },
    }),
  );
  assert.deepEqual(set, { own: [{ id: 'own-3', name: 'Half', bindings: { ...STANDARD, b0: 'up' }, keys: DEFAULT_KEYS, keyMap: {} }], defaults: { keyboard: 'standard', playstation: 'standard', other: 'own-3' } });
});

test('the controls panel names the profile, the keys on the gamepad and both halves of a split one', () => {
  const keys = [{ raw: 80, legend: 'F1', codes: ['F1'] }, { raw: 64, legend: 'Space bar', codes: ['Space'] }];
  assert.equal(describePadKeys(settings(), PAD, SET, keys), null);
  assert.deepEqual(describePadKeys(settings({ profile2: 'own-1' }), PAD, SET, keys), [{ does: 'F1', with: 'View, Share or Create button' }]);
  assert.equal(describePadKeys(settings({ profile2: 'own-1' }), { ...PAD, usable: [] }, SET, keys), null);
  assert.match(describePorts(settings({ profile2: 'own-1' }), PAD, false, SET)[1]?.note ?? '', /^Profile: Mine\. /);
  assert.deepEqual(describeKeyMap(settings({ profile2: 'own-2' }), PAD, SET, keys, false), [{ does: 'F1', with: 'P' }, { does: 'Nothing', with: 'F12' }]);
  const [first, second] = describePorts(settings({ profile2: 'split' }), { ...PAD, ports: ['both'] }, false, SET);
  const row = (rows: readonly { does: string; with: string }[] | undefined, does: string): string | undefined => rows?.find((entry) => entry.does === does)?.with;
  assert.equal(row(first?.rows, 'Directions'), 'directional pad or left stick of the gamepad');
  assert.equal(row(first?.rows, 'Fire'), 'left shoulder button');
  assert.equal(row(second?.rows, 'Directions'), 'right stick of the gamepad');
  assert.match(first?.note ?? '', /Connected here: Pad/);
  assert.match(second?.note ?? '', /Connected here: Pad/);
  // Single directions go by the name of what they are part of.
  const apart = describePorts(settings({ padChanges: { left: 'each', 'left-up': 'fire2' } }), PAD, false, SET)[1];
  assert.match(row(apart?.rows, 'Second fire') ?? '', /left stick up$/);
});
