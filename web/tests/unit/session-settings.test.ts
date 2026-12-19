// What a session is started with (requirement ADV-1) and the joystick
// layouts (IN-4).

import assert from 'node:assert/strict';
import { test } from 'node:test';

import {
  assignable,
  assignKey,
  DEFAULT_CUSTOM_KEYS,
  JOYSTICK,
  JOYSTICK_KEYS,
  JOYSTICK_LAYOUTS,
  JOYSTICK_SWITCHES,
  layoutKeys,
  readCustomKeys,
} from '../../src/app/joystick-layouts.ts';
import { kickstartChoices, kickstartFor, machineStatus, otherMachines, type RomFacts } from '../../src/app/machines.ts';
import { changedSession, controlsPart, DEFAULT_SESSION_SETTINGS, driveCount, drivesOf, machineChoice, sameSession, sessionPart } from '../../src/app/session-settings.ts';
import { Core } from '../../src/core/core.ts';
import { parseKnownRoms, parseMachines, type MachineOptions } from '../../src/core/rom-json.ts';
import { builtCore } from './helpers.ts';

const OPTIONS: MachineOptions = {
  chipMemory: [512 * 1024, 1024 * 1024],
  defaultChipMemory: 512 * 1024,
  slowMemory: [0, 512 * 1024],
  defaultSlowMemory: 512 * 1024,
  maxDrives: 4,
  video: ['pal', 'ntsc'],
};

test('the drives form a chain', () => {
  const drives = (second: boolean, third: boolean, fourth: boolean): number => driveCount({ secondDrive: second, thirdDrive: third, fourthDrive: fourth });
  assert.equal(drives(false, false, false), 1);
  assert.equal(drives(false, true, true), 1);
  assert.equal(drives(true, false, true), 2);
  assert.equal(drives(true, true, false), 3);
  assert.equal(drives(true, true, true), 4);
  for (const count of [1, 2, 3, 4]) assert.equal(driveCount(drivesOf(count)), count);
});

test('only what the machine offers is asked for', () => {
  const settings = { ...DEFAULT_SESSION_SETTINGS, chipMemory: 1024 * 1024, slowMemory: 0, video: 'ntsc' as const };
  assert.deepEqual(machineChoice(settings, OPTIONS), { chipMemory: 1024 * 1024, slowMemory: 0, video: 'ntsc' });
  assert.deepEqual(machineChoice({ ...settings, chipMemory: 12345, slowMemory: 2 }, OPTIONS), { chipMemory: null, slowMemory: null, video: 'ntsc' });
  assert.deepEqual(machineChoice(settings, { ...OPTIONS, video: ['pal'] }), { chipMemory: 1024 * 1024, slowMemory: 0, video: null });
  assert.deepEqual(machineChoice(settings, null), { chipMemory: null, slowMemory: null, video: null });
});

test("a session's settings are told apart from the rest", () => {
  const all = { ...DEFAULT_SESSION_SETTINGS, volume: 1, preset: 'a500' };
  assert.deepEqual(sessionPart(all), DEFAULT_SESSION_SETTINGS);
  assert.equal(sameSession(all, DEFAULT_SESSION_SETTINGS), true);
  assert.equal(sameSession({ ...all, video: 'ntsc' }, DEFAULT_SESSION_SETTINGS), false);
});

test('a Kickstart can be chosen among the stored ones that the table names for the machine', async () => {
  const core = await Core.load(builtCore());
  const table = parseKnownRoms(await core.knownRoms());
  const a500 = parseMachines(await core.machines()).machines.find((machine) => machine.id === 'a500');
  assert.ok(a500);
  const facts = (id: string | undefined): RomFacts => {
    const rom = table.find((entry) => entry.id === id);
    assert.ok(rom, id);
    return rom as unknown as RomFacts;
  };
  const best = facts(a500.preferred[0]);
  const early = facts(a500.optional[0]);
  const stranger = facts(table.find((entry) => ![...a500.preferred, ...a500.substitutes, ...a500.optional].includes(entry.id))?.id);

  const both = machineStatus(a500, table, [stranger, early, best]);
  assert.deepEqual(kickstartChoices(both).map((choice) => [choice.rom.id, choice.role]), [
    [best.id, 'default'],
    [early.id, 'optional'],
  ]);
  assert.equal(kickstartFor(both, null)?.id, best.id);
  assert.equal(kickstartFor(both, early.id)?.id, early.id);
  assert.equal(kickstartFor(both, stranger.id)?.id, best.id, 'a ROM of another machine is not used');
  // Only the one for a few early games is stored: it starts nothing by itself, but it can be chosen.
  const only = machineStatus(a500, table, [early]);
  assert.equal(kickstartFor(only, null), null);
  assert.equal(kickstartFor(only, early.id)?.id, early.id);
});

test('every layout has the four directions and a fire button', () => {
  for (const layout of JOYSTICK_LAYOUTS) {
    const bits = Object.values(layoutKeys(layout, DEFAULT_CUSTOM_KEYS));
    for (const name of JOYSTICK_SWITCHES) assert.ok(bits.includes(JOYSTICK[name]), `${layout} has ${name}`);
  }
  assert.deepEqual(layoutKeys('arrows-space', DEFAULT_CUSTOM_KEYS), JOYSTICK_KEYS);
  // A MacBook has no right Control key.
  assert.equal(layoutKeys('arrows-ctrl', DEFAULT_CUSTOM_KEYS)['AltRight'], undefined);
  assert.deepEqual(layoutKeys('arrows-ctrl', DEFAULT_CUSTOM_KEYS, true), { ...layoutKeys('arrows-ctrl', DEFAULT_CUSTOM_KEYS), AltRight: JOYSTICK.fire });
  for (const layout of JOYSTICK_LAYOUTS) if (layout !== 'arrows-ctrl') assert.deepEqual(layoutKeys(layout, DEFAULT_CUSTOM_KEYS, true), layoutKeys(layout, DEFAULT_CUSTOM_KEYS));
  assert.deepEqual(layoutKeys('custom', { up: 'KeyQ', down: 'KeyA', left: 'KeyO', right: 'KeyP', fire: 'ShiftLeft' }), {
    KeyQ: 1,
    KeyA: 2,
    KeyO: 4,
    KeyP: 8,
    ShiftLeft: 16,
  });
});

test('a key has one meaning in a layout of the user’s own', () => {
  const first = assignKey(DEFAULT_CUSTOM_KEYS, 'fire', 'ControlLeft');
  assert.deepEqual(first, { ...DEFAULT_CUSTOM_KEYS, fire: 'ControlLeft' });
  // The key of another switch: the two change places.
  assert.deepEqual(assignKey(first, 'up', 'ArrowDown'), { ...first, up: 'ArrowDown', down: 'ArrowUp' });
  assert.deepEqual(assignKey(first, 'up', 'ArrowUp'), first);
  assert.equal(assignKey(first, 'up', 'Escape'), first);
  assert.equal(assignable(''), false);
  assert.equal(assignable('Unidentified'), false);
  assert.equal(assignable('Numpad0'), true);

  assert.deepEqual(readCustomKeys({ ...first }), first);
  for (const bad of [null, 'x', {}, { ...first, up: 5 }, { ...first, up: 'ArrowDown' }, { ...first, up: 'Escape' }, { ...first, up: '<b>' }]) {
    assert.deepEqual(readCustomKeys(bad), DEFAULT_CUSTOM_KEYS);
  }
});

test('only what changed in a session is written to its game', () => {
  const before = { ...DEFAULT_SESSION_SETTINGS };
  assert.deepEqual(changedSession(before, { ...before, joystickCustom: { ...before.joystickCustom } }), {});
  const now = { ...before, secondDrive: true, port1: 'none' as const };
  assert.deepEqual(changedSession(before, now), { secondDrive: true, port1: 'none' });
  assert.deepEqual(controlsPart({ secondDrive: true, port1: 'none', joystickUpKey: null, joystickFire2Key: 'KeyC', fastLoading: true }), {
    port1: 'none',
    joystickUpKey: null,
    joystickFire2Key: 'KeyC',
    fastLoading: true,
  });
});

test('another machine is offered only where this version has one that can start (requirement LIB-13)', async () => {
  const core = await Core.load(builtCore());
  const a500 = parseMachines(await core.machines()).machines.find((machine) => machine.id === 'a500');
  assert.ok(a500 !== undefined);
  const rom: RomFacts = { id: a500.preferred[0] ?? '', name: 'A ROM', machines: [] };
  const ready = machineStatus(a500, [], [rom]);
  const other = machineStatus({ ...a500, id: 'other' }, [], [rom]);
  assert.deepEqual(otherMachines([ready, other], 'a500').map((status) => status.machine.id), ['other']);
  assert.deepEqual(otherMachines([ready], 'a500'), []);
  assert.deepEqual(otherMachines([ready, machineStatus({ ...a500, id: 'other', available: false }, [], [rom])], 'a500'), []);
  assert.deepEqual(otherMachines([ready, machineStatus({ ...a500, id: 'other' }, [], [])], 'a500'), []);
});
