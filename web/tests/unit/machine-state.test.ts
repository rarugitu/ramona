// Saved states through the built core, driven from Node the way the
// emulation worker drives it (requirements SAVE-1, SAVE-4, SAVE-5). The
// machine runs the test ROM of `tests/test-rom.ts`: no Kickstart is used.

import assert from 'node:assert/strict';
import { test } from 'node:test';

import { Core } from '../../src/core/core.ts';
import { MachineCore } from '../../src/core/machine-core.ts';
import { parseStatus } from '../../src/core/machine-json.ts';
import { parseStateInfo } from '../../src/core/state-json.ts';
import { decodeChanges, TRACK_BYTES } from '../../src/emu/disk-changes.ts';
import { crc32, crc32Hex } from '../../src/shared/crc32.ts';
import { testRom, testRomColour, testTrackData } from '../test-rom.ts';
import { builtCore, madeUpBytes } from './helpers.ts';

const WIDTH = 736;
const DISK_SIZE = 901_120;

function status(core: MachineCore): ReturnType<typeof parseStatus> {
  const bytes = core.status();
  return parseStatus(new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength));
}

/** The pixel in the middle of the picture. */
function middle(core: MachineCore): number[] {
  const at = (140 * WIDTH + 368) * 4;
  return Array.from(core.frame().subarray(at, at + 3));
}

function runUntilColour(core: MachineCore, colour: number[], frames = 100): void {
  for (let frame = 0; frame < frames; frame += 1) {
    core.runFrame();
    if (middle(core).join() === colour.join()) return;
  }
  assert.deepEqual(middle(core), colour);
}

/** Presses and releases a key, and waits for the colour the test ROM shows for it. */
function press(core: MachineCore, raw: number): number[] {
  assert.ok(core.key(raw, true));
  const colour = testRomColour({ lastKey: raw });
  runUntilColour(core, colour, 200);
  return colour;
}

function saved(core: MachineCore): Uint8Array<ArrayBuffer> {
  const { answer, data } = core.saveState();
  assert.ok(answer.ok, JSON.stringify(answer));
  assert.ok(data !== null);
  assert.equal(data.length, answer.size);
  return data;
}

test('a state brings back the machine of the moment it was saved, as often as it is loaded', async () => {
  const core = await MachineCore.load(builtCore());
  const rom = testRom();
  assert.ok(core.start('a500', rom, 48_000, 1).ok);
  runUntilColour(core, testRomColour());

  // Three states at three moments (PRD section 11.1, point 6).
  const colours = [testRomColour() as number[]];
  const states = [saved(core)];
  for (const raw of [0x20, 0x35]) {
    colours.push(press(core, raw));
    states.push(saved(core));
  }
  assert.equal(new Set(colours.map((colour) => colour.join())).size, 3, 'three different pictures');
  press(core, 0x10);

  for (const index of [1, 0, 2, 0]) {
    const answer = core.loadState(states[index]!, null, 48_000, []);
    assert.ok(answer.ok, JSON.stringify(answer));
    assert.equal(answer.built, false, 'the state went into the machine that was on');
    assert.deepEqual(answer.disks, [null, null, null, null]);
    // The picture is part of the state: it is there before the machine runs on.
    assert.deepEqual(middle(core), colours[index], `state ${index}, at once`);
    for (let frame = 0; frame < 10; frame += 1) core.runFrame();
    assert.deepEqual(middle(core), colours[index], `state ${index}, ten fields later`);
  }

  // What a state says about itself: the ROM by length and CRC-32, which TypeScript computes the same way.
  const info = saved(core);
  const page = await Core.load(builtCore());
  const said = parseStateInfo(await page.inspectState(info));
  assert.ok(said.ok);
  assert.deepEqual(said.info.rom, { crc32: crc32Hex(rom), len: rom.length });
  assert.equal(said.info.preset, 'a500');
  assert.equal(said.info.drives, 1);
  assert.equal(said.info.version, 1);
  assert.deepEqual(said.info.disks, [null, null, null, null]);
  // The state holds neither the ROM nor a megabyte of zeroes more than the machine has memory.
  assert.ok(info.length < 4 * 1024 * 1024, `a state has ${info.length} bytes`);
  console.log(`A state of the Amiga 500 with the test ROM: ${info.length} bytes.`);
});

test('a state that is damaged or of another version is refused, and the machine goes on', async () => {
  const core = await MachineCore.load(builtCore());
  const page = await Core.load(builtCore());
  assert.ok(core.start('a500', testRom(), 48_000, 1).ok);
  runUntilColour(core, testRomColour());
  const state = saved(core);
  const colour = press(core, 0x20);

  const refuse = async (bytes: Uint8Array<ArrayBuffer>, error: string): Promise<void> => {
    const answer = core.loadState(bytes, null, 48_000, []);
    assert.equal(answer.ok, false);
    assert.equal(!answer.ok && answer.error, error);
    // Nothing of it was loaded: the machine shows what it showed, and runs.
    assert.deepEqual(middle(core), colour);
    const clock = status(core).clock;
    core.runFrame();
    assert.ok(status(core).clock > clock);
    assert.deepEqual(middle(core), colour);
    const said = parseStateInfo(await page.inspectState(bytes));
    assert.equal(said.ok, false);
    assert.equal(!said.ok && said.error, error);
  };

  // A byte in the middle: the checksum of the state does not fit.
  const damaged = state.slice();
  const middleByte = Math.floor(damaged.length / 2);
  damaged[middleByte] = (damaged[middleByte] ?? 0) ^ 0x01;
  await refuse(damaged, 'damaged');
  await refuse(state.slice(0, state.length - 100), 'damaged');
  await refuse(new Uint8Array(64), 'not-a-state');
  await refuse(new Uint8Array(0), 'not-a-state');

  // A later version of the format, with a checksum that fits: refused by its version.
  const newer = state.slice();
  const view = new DataView(newer.buffer);
  view.setUint32(8, view.getUint32(8, true) + 1, true);
  view.setUint32(newer.length - 4, crc32(newer.subarray(0, newer.length - 4)), true);
  await refuse(newer, 'unsupported-version');
  const answer = core.loadState(newer, null, 48_000, []);
  assert.equal(!answer.ok && answer.found, 2);

  // The state itself still loads.
  assert.ok(core.loadState(state, null, 48_000, []).ok);
  assert.deepEqual(middle(core), testRomColour());
});

test('a state names its disk and carries the tracks the machine wrote; a load brings them back', async () => {
  const core = await MachineCore.load(builtCore());
  const image = madeUpBytes(DISK_SIZE, 44);
  const rom = testRom({ diskWrite: 'standard' });
  assert.equal(core.insertImage(0, 'Save.adf', image, new Uint8Array(), false).error, null);
  assert.ok(core.start('a500', rom, 48_000, 1).ok);

  // Before the program has written: the disk is the image.
  const early = saved(core);
  for (let frame = 0; frame < 200 && status(core).drives[0]?.unsaved !== true; frame += 1) core.runFrame();
  for (let frame = 0; frame < 20; frame += 1) core.runFrame();
  assert.equal(decodeChanges(core.collectChanges(0) ?? new Uint8Array()).length, 1, 'the program wrote track 0');
  runUntilColour(core, testRomColour());
  const late = saved(core);

  const page = await Core.load(builtCore());
  for (const state of [early, late]) {
    const said = parseStateInfo(await page.inspectState(state));
    assert.ok(said.ok);
    assert.deepEqual(said.info.disks, [{ kind: 'image', crc32: crc32Hex(image), len: DISK_SIZE }, null, null, null]);
  }
  // The state holds the changed track, as the bit cells on the disk, and not the disk.
  assert.ok(late.length - early.length < 8 * TRACK_BYTES, `the later state is ${late.length - early.length} bytes longer`);
  assert.ok(late.length < DISK_SIZE / 10, `a state with a disk in the drive has ${late.length} bytes`);

  const offer = [{ drive: 0, name: 'Save.adf', image, writeProtected: false }];
  // Without the image, or with another one, nothing is loaded, and the answer names the disk.
  const missing = core.loadState(early, null, 48_000, []);
  assert.deepEqual(
    missing.ok ? null : [missing.error, missing.drive, missing.needed],
    ['missing-disk', 0, { crc32: crc32Hex(image), len: DISK_SIZE }],
  );
  const other = madeUpBytes(DISK_SIZE, 45);
  const wrong = core.loadState(early, null, 48_000, [{ ...offer[0]!, image: other }]);
  assert.deepEqual(
    wrong.ok ? null : [wrong.error, wrong.drive, wrong.needed, wrong.given],
    ['wrong-disk', 0, { crc32: crc32Hex(image), len: DISK_SIZE }, { crc32: crc32Hex(other), len: DISK_SIZE }],
  );
  assert.equal(status(core).drives[0]?.modified, true, 'the disk in the drive is as it was');

  // The early state: the disk is the image again, and every track counts as collected.
  const rewound = core.loadState(early, null, 48_000, offer);
  assert.ok(rewound.ok, JSON.stringify(rewound));
  assert.deepEqual(rewound.disks[0], { name: 'Save.adf', changedTracks: 0, writeProtected: false });
  assert.equal(core.collectAllChanges(0), null);
  assert.equal(status(core).drives[0]?.modified, false);
  assert.ok(Buffer.from(core.exportDisk(0)?.data ?? []).equals(Buffer.from(image)));

  // The late state: the written track is back, and the core hands it over as a whole.
  const forward = core.loadState(late, null, 48_000, offer);
  assert.ok(forward.ok, JSON.stringify(forward));
  assert.deepEqual(forward.disks[0], { name: 'Save.adf', changedTracks: 1, writeProtected: false });
  const carried = decodeChanges(core.collectAllChanges(0) ?? new Uint8Array());
  assert.deepEqual(carried.map((change) => [change.track, change.form]), [[0, 'sectors']]);
  assert.ok(Buffer.from(carried[0]!.data).equals(Buffer.from(testTrackData())));
  assert.equal(core.collectChanges(0), null, 'nothing counts as written afterwards');

  // A machine that is off needs the ROM, and gets a machine built for the state.
  core.stop();
  const off = core.loadState(late, null, 48_000, offer);
  assert.equal(!off.ok && off.error, 'no-machine');
  const wrongRom = core.loadState(late, testRom(), 48_000, offer);
  assert.deepEqual(wrongRom.ok ? null : [wrongRom.error, wrongRom.needed], ['wrong-rom', { crc32: crc32Hex(rom), len: rom.length }]);
  const built = core.loadState(late, rom, 44_100, offer);
  assert.ok(built.ok, JSON.stringify(built));
  assert.equal(built.built, true);
  assert.equal(built.facts.audioRate, 44_100, 'the new machine has the sound rate that was asked for');
  assert.deepEqual(middle(core), testRomColour());
  assert.equal(core.runFrame(), 1);
});
