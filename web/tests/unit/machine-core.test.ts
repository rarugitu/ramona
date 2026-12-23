// The machine's side of the core, as built into web/dist, driven from Node
// the way the emulation worker drives it. The machine runs the test ROM of
// `tests/test-rom.ts`: no Kickstart is used.

import assert from 'node:assert/strict';
import { test } from 'node:test';
import { deflateRawSync, gzipSync } from 'node:zlib';

import { CoreError } from '../../src/core/core.ts';
import { AUDIO_RATES, audioRateFor, MachineCore } from '../../src/core/machine-core.ts';
import { parseStatus, STATUS_LEN, statusClock, statusDriveWork, statusLooksDifferent } from '../../src/core/machine-json.ts';
import { applyChanges, decodeChanges, encodeChanges, TRACK_BYTES } from '../../src/emu/disk-changes.ts';
import { builtCore, madeUpBytes } from './helpers.ts';
import { standardTrackWords } from '../mfm.ts';
import { keyboardByte, loadedColour, LOADING_COLOUR, secondFireColour, testRom, testRomColour, testTrackData } from '../test-rom.ts';
import { storedZip } from '../zip.ts';

const WIDTH = 736;
const HEIGHT = 284;
const DISK_SIZE = 901_120;

async function started(options: { sound?: boolean; audioRate?: number; drives?: number } = {}): Promise<MachineCore> {
  const core = await MachineCore.load(builtCore());
  const result = core.start('a500', testRom(options), options.audioRate ?? 48_000, options.drives ?? 1);
  assert.ok(result.ok, JSON.stringify(result));
  return core;
}

function status(core: MachineCore): ReturnType<typeof parseStatus> {
  const bytes = core.status();
  return parseStatus(new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength));
}

/** The pixel in the middle of the picture. */
function middle(core: MachineCore): number[] {
  const at = (140 * WIDTH + 368) * 4;
  return Array.from(core.frame().subarray(at, at + 3));
}

function run(core: MachineCore, frames: number): void {
  for (let frame = 0; frame < frames; frame += 1) assert.equal(core.runFrame(), 1);
}

/** Runs until the picture has the colour, at most `frames` fields. */
function runUntilColour(core: MachineCore, colour: number[], frames = 100): void {
  for (let frame = 0; frame < frames; frame += 1) {
    core.runFrame();
    if (middle(core).join() === colour.join()) return;
  }
  assert.deepEqual(middle(core), colour);
}

test('a machine starts at the rate made of the one any sound device has', async () => {
  const core = await MachineCore.load(builtCore());
  for (const device of [3_000, 8_000, 44_100, 192_000, 352_800, 384_000, 768_000]) {
    const rate = audioRateFor(device);
    const result = core.start('a500', testRom(), rate, 1);
    assert.ok(result.ok, `${device}: ${JSON.stringify(result)}`);
    assert.equal(result.facts.audioRate, rate);
  }
  assert.equal(audioRateFor(44_100), 44_100);
  // The limits here are the ones of the core.
  for (const rate of [AUDIO_RATES.lowest - 1, AUDIO_RATES.highest + 1]) assert.equal(core.start('a500', testRom(), rate, 1).ok, false);
});

test('the test ROM is what its description says', () => {
  const rom = testRom();
  assert.equal(rom.length, 262_144);
  const view = new DataView(rom.buffer);
  assert.equal(view.getUint32(0), 0x00c1_0000);
  assert.equal(view.getUint32(4), 0x00f8_0008);
  assert.equal(view.getUint16(8), 0x41f9);
  // The loop closes with a short branch back, and nothing follows it.
  const words = Array.from({ length: 64 }, (_, index) => view.getUint16(8 + 2 * index));
  const end = words.findIndex((word) => word >> 8 === 0x60);
  assert.ok(end > 20, 'BRA.S ends the program');
  assert.ok(words.slice(end + 1).every((word) => word === 0));
  assert.ok(testRom({ sound: true }).length === rom.length);
  // The variants differ from the plain ROM, and the numbers in their comments are the ones they use.
  assert.ok(!Buffer.from(testRom({ sound: true })).equals(Buffer.from(rom)));
  const writing = new DataView(testRom({ diskWrite: true }).buffer);
  const writingWords = Array.from({ length: 120 }, (_, index) => writing.getUint16(8 + 2 * index));
  assert.equal(0xc000 | 6500, 0xd964);
  assert.equal(writingWords.filter((word) => word === 0xd964).length, 2, 'DSKLEN is written twice');
  assert.equal(7600, 0x1db0);

  assert.equal(keyboardByte(0xfe), 0x02);
  assert.equal(keyboardByte(0x20), 0xbf);
  assert.equal(keyboardByte(0xa0), 0xbe);
  assert.deepEqual(testRomColour(), [0, 0, 34]);
  assert.deepEqual(testRomColour({ right: true }), [51, 0, 34]);
  assert.deepEqual(testRomColour({ fire: true, lastKey: 0x20 }), [255, 187, 255]);
});

test('memory, television standard and drives can be chosen, as far as the machine offers them', async () => {
  const core = await MachineCore.load(builtCore());
  const chosen = core.start('a500', testRom(), 48_000, 4, { chipMemory: 256 * 1024, slowMemory: 0, video: 'ntsc' });
  assert.ok(chosen.ok);
  assert.equal(chosen.facts.video, 'ntsc');
  assert.equal(chosen.facts.chipMemory, 256 * 1024);
  assert.equal(chosen.facts.slowMemory, 0);
  assert.equal(chosen.facts.drives, 4);
  assert.equal(chosen.facts.clockHz, 7_159_090);
  // `null` leaves a choice to the preset.
  const preset = core.start('a500', testRom(), 48_000, 1, { chipMemory: null, slowMemory: null, video: null });
  assert.ok(preset.ok);
  assert.deepEqual([preset.facts.video, preset.facts.chipMemory, preset.facts.slowMemory], ['pal', 512 * 1024, 512 * 1024]);
  // A size the machine does not offer is refused with a reason.
  const refused = core.start('a500', testRom(), 48_000, 1, { chipMemory: 3 * 1024 * 1024 });
  assert.equal(refused.ok, false);
});

test('the machine starts on the test ROM and shows its colour', async () => {
  const core = await MachineCore.load(builtCore());
  assert.match(core.version(), /^\d+\.\d+\.\d+/);
  assert.equal(status(core).on, false);
  assert.equal(core.runFrame(), -1);
  assert.equal(core.frame().length, 0);

  const result = core.start('a500', testRom(), 48_000, 1);
  assert.deepEqual(result, {
    ok: true,
    facts: { preset: 'a500', frameWidth: WIDTH, frameHeight: HEIGHT, audioRate: 48_000, drives: 1, clockHz: 7_093_790, video: 'pal', chipMemory: 512 * 1024, slowMemory: 512 * 1024 },
  });
  assert.equal(core.frame().length, WIDTH * HEIGHT * 4);
  assert.equal(core.status().length, STATUS_LEN);

  // The keyboard's power-up sequence ends with $FE; that is the colour then.
  runUntilColour(core, testRomColour());
  const now = status(core);
  assert.equal(now.on, true);
  assert.equal(now.powerLed, true, 'the ROM turns the power light on');
  assert.equal(now.fieldEnded, true);
  assert.equal(now.interlace, false);
  assert.equal(now.clockHz, 7_093_790);
  assert.equal(now.audioRate, 48_000);
  assert.equal(now.driveCount, 1);
  assert.deepEqual(now.drives.map((drive) => drive.connected), [true, false, false, false]);
  // A PAL field is 141,648 clock periods.
  const before = now.clock;
  run(core, 10);
  const after = status(core);
  assert.equal(after.frames, now.frames + 10);
  assert.ok(Math.abs(after.clock - before - 10 * 141_648) < 500);
  // The whole picture has the colour, down to the last line of a short field.
  const frame = core.frame();
  for (const [x, y] of [[0, 0], [735, 0], [0, 282], [735, 282], [100, 200]] as const) {
    const at = (y * WIDTH + x) * 4;
    assert.deepEqual(Array.from(frame.subarray(at, at + 4)), [...testRomColour(), 255], `${x}, ${y}`);
  }
});

test('keys and the joystick change the picture as the test ROM defines', async () => {
  const core = await started();
  runUntilColour(core, testRomColour());

  // A key by its raw code: A is $20.
  assert.equal(core.key(0x20, true), true);
  runUntilColour(core, testRomColour({ lastKey: 0x20 }), 20);
  assert.equal(core.key(0x20, false), true);
  runUntilColour(core, testRomColour({ lastKey: 0xa0 }), 20);
  // A key by the name a browser gives it: Escape is $45.
  assert.equal(core.keyCode('Escape', true), 0x45);
  runUntilColour(core, testRomColour({ lastKey: 0x45 }), 20);
  assert.equal(core.keyCode('Escape', false), 0x45);
  runUntilColour(core, testRomColour({ lastKey: 0xc5 }), 20);
  assert.equal(core.keyCode('F12', true), -1, 'F12 is no Amiga key');
  assert.equal(core.key(0x68, true), false);

  const key = { lastKey: 0xc5 };
  for (const [bits, input] of [
    [1, { up: true }],
    [2, { down: true }],
    [4, { left: true }],
    [8, { right: true }],
    [1 | 8, { up: true, right: true }],
    [16, { fire: true }],
    [2 | 4 | 16, { down: true, left: true, fire: true }],
    [0, {}],
  ] as const) {
    assert.equal(core.joystick(1, bits), true);
    run(core, 2);
    assert.deepEqual(middle(core), testRomColour({ ...input, ...key }), JSON.stringify(input));
  }
  // The other port is the mouse's; the ROM does not look at it.
  assert.equal(core.joystick(0, 8), true);
  assert.equal(core.mouseMove(0, 300, -300), true);
  assert.equal(core.mouseButtons(0, 3), true);
  run(core, 2);
  assert.deepEqual(middle(core), testRomColour(key));
  assert.equal(core.joystick(2, 1), false, 'there is no third port');
});

test('reset and power cycle', async () => {
  const core = await started();
  runUntilColour(core, testRomColour());
  core.key(0x20, true);
  runUntilColour(core, testRomColour({ lastKey: 0x20 }), 20);
  const frames = status(core).frames;

  assert.equal(core.reset(), true);
  run(core, 3);
  assert.equal(status(core).frames, frames + 3, 'a reset does not turn time back');

  assert.equal(core.powerCycle(), true);
  // The processor starts 220 clock periods after the chips.
  assert.ok(status(core).frames === 0 && status(core).clock < 320);
  // The program starts from the beginning, and has heard nothing from the keyboard yet.
  run(core, 2);
  assert.deepEqual(middle(core), [0, 0, 0]);
  // The keyboard starts again as well: its power-up sequence comes once more.
  runUntilColour(core, testRomColour(), 150);

  core.stop();
  assert.equal(status(core).on, false);
  assert.equal(core.reset(), false);
  assert.equal(core.powerCycle(), false);
  assert.equal(core.key(0x20, true), false);
});

test('every machine starts, and a wrong ROM is refused in words', async () => {
  const core = await MachineCore.load(builtCore());
  for (const preset of ['a500plus', 'a1200']) {
    const started = core.start(preset, testRom(), 48_000, 1);
    assert.ok(started.ok);
    assert.deepEqual([started.facts.preset, started.facts.frameWidth, started.facts.frameHeight], [preset, WIDTH, HEIGHT]);
    run(core, 3);
    runUntilColour(core, testRomColour());
  }
  const unknown = core.start('a4000', testRom(), 48_000, 1);
  assert.ok(!unknown.ok && unknown.error === 'unknown-preset');
  const short = core.start('a500', madeUpBytes(2048), 48_000, 1);
  assert.ok(!short.ok && short.error === 'rom-size');
  assert.match(short.ok ? '' : short.message, /2048 bytes/);
  const rate = core.start('a500', testRom(), 1_000_000, 1);
  assert.ok(!rate.ok && rate.error === 'config');
  assert.equal(status(core).on, false);
  // Made-up bytes of the right size are no program, and still no reason to stop.
  assert.ok(core.start('a500', madeUpBytes(262_144), 48_000, 1).ok);
  run(core, 5);
  assert.equal(core.stopped, false);
});

test('the sound of the test ROM comes out as samples at the rate asked for', async () => {
  for (const rate of [44_100, 48_000]) {
    const core = await started({ sound: true, audioRate: rate });
    run(core, 3);
    core.clearAudio();
    let total = 0;
    let loudest = 0;
    let leftLoudest = 0;
    for (let frame = 0; frame < 50; frame += 1) {
      core.runFrame();
      const samples = core.audio();
      assert.equal(samples.length % 2, 0);
      total += samples.length / 2;
      for (let index = 0; index < samples.length; index += 2) {
        leftLoudest = Math.max(leftLoudest, Math.abs(samples[index] as number));
        loudest = Math.max(loudest, Math.abs(samples[index + 1] as number));
      }
      core.clearAudio();
      assert.equal(core.audio().length, 0);
    }
    // Fifty PAL fields are 0.9984 seconds.
    assert.ok(Math.abs(total - rate * 0.9984) < 3, `${total} samples at ${rate} Hz`);
    // Channel 0 is on the right side (HRM chapter 5), at full volume.
    assert.ok(loudest > 12_000, `the right side reaches ${loudest}`);
    assert.equal(leftLoudest, 0);
    assert.equal(status(core).audioDropped, 0);
  }
  // Without the sound variant there is silence.
  const quiet = await started();
  run(quiet, 5);
  assert.ok(quiet.audio().every((sample) => sample === 0));
});

test('disks: ADF, ADZ and ZIP go in, anything else is refused with the reason', async () => {
  const core = await started();
  const image = madeUpBytes(DISK_SIZE, 21);

  const plain = core.insertDisk(0, 'Game.adf', image, false);
  assert.deepEqual(plain, {
    drive: 0,
    inserted: 'Game.adf',
    packing: 'plain',
    images: ['Game.adf'],
    skipped: [],
    replaced: false,
    error: null,
  });
  assert.deepEqual(status(core).drives[0], {
    connected: true,
    hasDisk: true,
    motor: false,
    writeProtected: false,
    unsaved: false,
    modified: false,
    cylinder: 0,
    side: 0,
  });
  const exported = core.exportDisk(0);
  assert.deepEqual(exported?.report, { drive: 0, name: 'Game.adf', size: DISK_SIZE, saved: [], nonStandard: [] });
  assert.ok(Buffer.from(exported?.data ?? []).equals(Buffer.from(image)));

  const gzip = core.insertDisk(0, 'Other.adz', gzipSync(madeUpBytes(DISK_SIZE, 22)), true);
  assert.equal(gzip.inserted, 'Other.adf');
  assert.equal(gzip.packing, 'gzip');
  assert.equal(gzip.replaced, true);
  assert.equal(status(core).drives[0]?.writeProtected, true);
  assert.ok(Buffer.from(core.exportDisk(0)?.data ?? []).equals(Buffer.from(madeUpBytes(DISK_SIZE, 22))));

  // A ZIP archive with deflated files, as archive tools make them.
  const second = madeUpBytes(DISK_SIZE, 23);
  const zip = storedZip([
    { name: 'readme.txt', data: new TextEncoder().encode('hello') },
    { name: 'Disk 1.adf', data: second, deflate: (data) => deflateRawSync(data) },
    { name: 'Disk 2.adf', data: madeUpBytes(DISK_SIZE, 24) },
  ]);
  const archive = core.insertDisk(0, 'Game.zip', zip, false);
  assert.equal(archive.inserted, 'Disk 1.adf');
  assert.equal(archive.packing, 'zip');
  assert.deepEqual(archive.images, ['Disk 1.adf', 'Disk 2.adf']);
  assert.deepEqual(archive.skipped, [{ name: 'readme.txt', reason: 'Not a disk image.' }]);
  assert.ok(Buffer.from(core.exportDisk(0)?.data ?? []).equals(Buffer.from(second)));

  const text = core.insertDisk(0, 'notes.txt', new TextEncoder().encode('hello'), false);
  assert.equal(text.inserted, null);
  assert.equal(text.error, 'no-image');
  assert.deepEqual(text.skipped, [{ name: 'notes.txt', reason: 'Not a disk image.' }]);
  assert.equal(status(core).drives[0]?.hasDisk, true, 'the disk that was in the drive stays');
  const short = core.insertDisk(0, 'short.adf', image.subarray(0, 4096), false);
  assert.match(short.skipped[0]?.reason ?? '', /897024 bytes are missing/);
  assert.equal(core.insertDisk(1, 'Game.adf', image, false).error, 'no-drive');

  assert.equal(core.writeProtect(0, true), true);
  assert.equal(status(core).drives[0]?.writeProtected, true);
  assert.equal(core.ejectDisk(0), true);
  assert.equal(status(core).drives[0]?.hasDisk, false);
  assert.equal(core.ejectDisk(0), false);
  assert.equal(core.writeProtect(0, true), false);
  assert.equal(core.exportDisk(0), null);

  // A disk put in while the machine is off is there when it is turned on.
  core.stop();
  assert.equal(core.insertDisk(1, 'Second.adf', image, false).error, null);
  assert.ok(core.start('a500', testRom(), 48_000, 2).ok);
  assert.deepEqual(status(core).drives.map((drive) => [drive.connected, drive.hasDisk]), [
    [true, false],
    [true, true],
    [false, false],
    [false, false],
  ]);
  run(core, 3);
});

test('what the machine writes to a disk is told apart from the file it came from', async () => {
  const core = await MachineCore.load(builtCore());
  const image = madeUpBytes(DISK_SIZE, 27);
  assert.equal(core.insertDisk(0, 'Save.adf', image, false).error, null);
  assert.ok(core.start('a500', testRom({ diskWrite: true }), 48_000, 1).ok);
  assert.equal(status(core).drives[0]?.unsaved, false);

  // The program turns the motor on, waits, and writes track 0 by DMA.
  let sawMotor = false;
  for (let frame = 0; frame < 200 && status(core).drives[0]?.unsaved !== true; frame += 1) {
    core.runFrame();
    sawMotor = sawMotor || status(core).drives[0]?.motor === true;
  }
  assert.ok(sawMotor, 'the drive light came on');
  const drive = status(core).drives[0];
  assert.equal(drive?.unsaved, true);
  assert.equal(drive?.cylinder, 0);
  // Afterwards the program is in its loop and shows the colour.
  runUntilColour(core, testRomColour());

  // What was written is no standard track: the image cannot hold it, and says so.
  const exported = core.exportDisk(0);
  assert.deepEqual(exported?.report, { drive: 0, name: 'Save.adf', size: DISK_SIZE, saved: [], nonStandard: [0] });
  assert.ok(Buffer.from(exported?.data ?? []).equals(Buffer.from(image)));
  assert.equal(status(core).drives[0]?.unsaved, true, 'the change is still in memory only');

  // A write-protected disk is not written to: the same program changes nothing.
  const other = await MachineCore.load(builtCore());
  other.insertDisk(0, 'Save.adf', image, true);
  assert.ok(other.start('a500', testRom({ diskWrite: true }), 48_000, 1).ok);
  runUntilColour(other, testRomColour(), 300);
  assert.equal(status(other).drives[0]?.unsaved, false);
  assert.deepEqual(other.exportDisk(0)?.report.nonStandard, []);
});

/** Runs until the disk in DF0 holds written tracks, at most 200 fields. */
function runUntilWritten(core: MachineCore): void {
  for (let frame = 0; frame < 200 && status(core).drives[0]?.unsaved !== true; frame += 1) core.runFrame();
  assert.equal(status(core).drives[0]?.unsaved, true, 'the program wrote to the disk');
}

test('the test encoder makes a standard track of the right size', () => {
  const words = standardTrackWords(testTrackData(), 0, 250);
  assert.equal(words.length, 250 + 11 * 544 + 250);
  // Null bytes are the clock pattern, and every sector starts with two sync words.
  assert.deepEqual(words.slice(0, 3), [0xaaaa, 0xaaaa, 0xaaaa]);
  const syncs = words.flatMap((word, index) => (word === 0x4489 ? [index] : []));
  assert.equal(syncs.length, 22);
  assert.deepEqual(syncs.slice(0, 4), [252, 253, 252 + 544, 253 + 544]);
  // No cell pattern breaks the rule: never two ones side by side, never more than three zeros (the sync words have their own).
  const cells = words.map((word) => word.toString(2).padStart(16, '0')).join('');
  assert.doesNotMatch(cells, /11/);
  assert.equal((cells.match(/0000/g) ?? []).length, 0);
  // The variant of the ROM carries these words, and is as long as any.
  const rom = testRom({ diskWrite: 'standard' });
  assert.equal(rom.length, 262_144);
  assert.equal(new DataView(rom.buffer).getUint16(0x2000 + 2 * 252), 0x4489);
  assert.throws(() => standardTrackWords(new Uint8Array(100), 0, 250), /a track holds 5632 bytes/);
});

test('a library disk goes in with its changes, and what the machine writes is collected track by track', async () => {
  const core = await MachineCore.load(builtCore());
  const image = madeUpBytes(DISK_SIZE, 40);
  const written = testTrackData();
  assert.equal(core.collectChanges(0), null, 'an empty drive has nothing');

  const report = core.insertImage(0, 'Save.adf', image, new Uint8Array(), false);
  assert.deepEqual(report, { drive: 0, inserted: 'Save.adf', packing: 'plain', images: ['Save.adf'], skipped: [], replaced: false, error: null });
  assert.equal(status(core).drives[0]?.modified, false);
  assert.equal(core.collectChanges(0), null, 'nothing was written yet');

  // The program writes a standard track 0, as the operating system's disk code would.
  assert.ok(core.start('a500', testRom({ diskWrite: 'standard' }), 48_000, 1).ok);
  runUntilWritten(core);
  const work = statusDriveWork(core.status(), 0);
  assert.deepEqual(work, { unsaved: true, motor: true });
  assert.deepEqual(statusDriveWork(core.status(), 1), { unsaved: false, motor: false });
  // The transfer may still be running: a few fields more, and the track is complete.
  for (let frame = 0; frame < 20; frame += 1) core.runFrame();

  const block = core.collectChanges(0);
  assert.ok(block !== null);
  const changes = decodeChanges(block);
  assert.deepEqual(changes.map((change) => [change.track, change.form, change.bits, change.data.length]), [[0, 'sectors', 0, TRACK_BYTES]]);
  assert.ok(Buffer.from(changes[0]?.data ?? []).equals(Buffer.from(written)), 'the sectors hold what the program wrote');
  // Collected is saved: the flag is down, and a second collection has nothing.
  assert.equal(status(core).drives[0]?.unsaved, false);
  assert.equal(status(core).drives[0]?.modified, true);
  assert.equal(core.collectChanges(0), null);

  // The page's own arithmetic and the core agree on the changed image.
  const expected = applyChanges(image, changes);
  assert.deepEqual(expected.missing, []);
  const exported = core.exportDisk(0);
  assert.deepEqual(exported?.report.nonStandard, []);
  assert.ok(Buffer.from(exported?.data ?? []).equals(Buffer.from(expected.image)));
  assert.ok(Buffer.from(expected.image.subarray(0, TRACK_BYTES)).equals(Buffer.from(written)));

  // Another machine, as after the page was closed: the original and the stored block make the changed disk.
  const later = await MachineCore.load(builtCore());
  const again = later.insertImage(1, 'Save.adf', image, encodeChanges(changes), true);
  assert.equal(again.error, null);
  assert.equal(later.collectChanges(1), null, 'stored changes are not new ones');
  const drive = statusOf(later, 1);
  assert.deepEqual([drive?.hasDisk, drive?.writeProtected, drive?.unsaved, drive?.modified], [true, true, false, true]);
  assert.ok(Buffer.from(later.exportDisk(1)?.data ?? []).equals(Buffer.from(expected.image)));
});

function statusOf(core: MachineCore, drive: number): ReturnType<typeof parseStatus>['drives'][number] | undefined {
  return status(core).drives[drive];
}

test('a track that is no standard track is collected as its bit cells, and comes back as it was', async () => {
  const core = await MachineCore.load(builtCore());
  const image = madeUpBytes(DISK_SIZE, 41);
  assert.equal(core.insertImage(0, 'Save.adf', image, new Uint8Array(), false).error, null);
  assert.ok(core.start('a500', testRom({ diskWrite: true }), 48_000, 1).ok);
  runUntilWritten(core);
  for (let frame = 0; frame < 20; frame += 1) core.runFrame();

  const block = core.collectChanges(0);
  assert.ok(block !== null);
  const changes = decodeChanges(block);
  assert.deepEqual(changes.map((change) => [change.track, change.form]), [[0, 'bit-cells']]);
  const cells = changes[0];
  assert.ok(cells !== undefined && cells.bits > 90_000 && cells.data.length === Math.ceil(cells.bits / 8));
  // The program wrote the pattern 1010…: that is what the cells are.
  assert.ok(cells.data.subarray(0, cells.data.length - 1).every((byte) => byte === 0xaa));
  assert.equal(core.collectChanges(0), null);

  // An image cannot hold the track, and the export goes on saying so after the collection.
  const exported = core.exportDisk(0);
  assert.deepEqual(exported?.report.nonStandard, [0]);
  assert.ok(Buffer.from(exported?.data ?? []).equals(Buffer.from(image)));
  assert.deepEqual(applyChanges(image, changes).missing, [0]);

  // Put in again with the stored cells, the disk has the track as the program wrote it.
  const later = await MachineCore.load(builtCore());
  assert.equal(later.insertImage(0, 'Save.adf', image, encodeChanges(changes), false).error, null);
  assert.deepEqual(later.exportDisk(0)?.report.nonStandard, [0]);
  assert.equal(later.collectChanges(0), null);
});

test('an image of the wrong size, or changes that are not in the agreed form, put nothing into the drive', async () => {
  const core = await MachineCore.load(builtCore());
  const image = madeUpBytes(DISK_SIZE, 42);
  assert.equal(core.insertImage(0, 'Short.adf', image.subarray(0, 1000), new Uint8Array(), false).error, 'no-image');
  assert.equal(core.insertImage(0, 'Game.adf', image, new Uint8Array([1, 2, 3]), false).error, 'bad-changes');
  assert.equal(status(core).drives[0]?.hasDisk, false);
  assert.equal(core.insertImage(4, 'Game.adf', image, new Uint8Array(), false).error, 'no-drive');
  // A disk that is in the drive stays when the next one is refused.
  assert.equal(core.insertImage(0, 'Game.adf', image, new Uint8Array(), false).error, null);
  const refused = core.insertImage(0, 'Other.adf', image, new Uint8Array([9]), false);
  assert.equal(refused.error, 'bad-changes');
  assert.ok(Buffer.from(core.exportDisk(0)?.data ?? []).equals(Buffer.from(image)));
  assert.equal(core.exportDisk(0)?.report.name, 'Game.adf');
});

test('the status block tells lights from counters', async () => {
  const core = await started();
  run(core, 2);
  const first = core.status().slice();
  run(core, 2);
  const second = core.status().slice();
  const view = (bytes: Uint8Array): DataView => new DataView(bytes.buffer);
  assert.ok(statusClock(view(second)) > statusClock(view(first)));
  assert.equal(statusLooksDifferent(view(first), 0, view(second), 0), false, 'only counters moved');
  core.insertDisk(0, 'Game.adf', madeUpBytes(DISK_SIZE, 25), false);
  assert.equal(statusLooksDifferent(view(first), 0, view(core.status().slice()), 0), true);
  assert.throws(() => parseStatus(new DataView(new ArrayBuffer(10))), /too short/);
  const wrong = second.slice();
  wrong[0] = 99;
  assert.throws(() => parseStatus(view(wrong)), /unknown layout 99/);
});

test('a core that stops says why, and is of no more use', async () => {
  const core = await started();
  run(core, 2);
  assert.throws(
    () => core.provokeStop(),
    (error: unknown) => {
      assert.ok(error instanceof CoreError);
      assert.equal(error.kind, 'stopped');
      assert.match(error.message, /The core stopped: panicked at .*ramona_identify_rom: null address/);
      return true;
    },
  );
  assert.equal(core.stopped, true);
  assert.throws(() => core.runFrame(), /The core stopped: panicked at/);
});

test('the second fire button of each port is a line of its own (requirement IN-8)', async () => {
  const core = await MachineCore.load(builtCore());
  assert.ok(core.start('a500', testRom({ secondFire: true }), 48_000, 1).ok);
  runUntilColour(core, secondFireColour(false, false));
  core.joystick(1, 32);
  runUntilColour(core, secondFireColour(false, true));
  core.joystick(0, 32);
  runUntilColour(core, secondFireColour(true, true));
  core.joystick(1, 16);
  runUntilColour(core, secondFireColour(true, false));
  core.joystick(0, 0);
  runUntilColour(core, secondFireColour(false, false));
});

test('a machine whose picture never ends gives the host its turn all the same', async () => {
  const core = await MachineCore.load(builtCore());
  assert.ok(core.start('a500plus', testRom({ resets: true }), 48_000, 1).ok);
  const clockHz = 3_546_895;
  for (let call = 0; call < 5; call += 1) {
    const before = statusClock(new DataView(core.status().slice().buffer));
    assert.equal(core.runFrame(), 0);
    const ms = ((statusClock(new DataView(core.status().slice().buffer)) - before) * 1000) / clockHz;
    assert.ok(ms > 20 && ms < 100, `${ms} ms of machine time`);
  }
  assert.equal(status(core).on, true);
});

test('a program loads the same data with fast loading, and only what the host is told differs (requirement DISK-5)', async () => {
  const image = madeUpBytes(DISK_SIZE, 60);
  const cylinders = 4;
  const load = async (fast: boolean): Promise<{ fields: number; ahead: number; state: ReturnType<typeof status>; picture: string }> => {
    const core = await MachineCore.load(builtCore());
    assert.equal(core.fastLoading(true), false, 'there is no machine yet');
    assert.equal(core.insertDisk(0, 'Game.adf', image, false).error, null);
    assert.ok(core.start('a500', testRom({ diskLoad: cylinders }), 48_000, 1).ok);
    assert.equal(status(core).fastLoading, false, 'off to begin with');
    assert.equal(core.fastLoading(fast), true);
    let fields = 0;
    let ahead = 0;
    let blue = false;
    for (; fields < 400 && middle(core).join() !== loadedColour(image, cylinders).join(); fields += 1) {
      core.runFrame();
      blue = blue || middle(core).join() === LOADING_COLOUR.join();
      if (core.mayRunUnthrottled()) {
        ahead += 1;
        assert.ok(status(core).loading && fast);
      }
    }
    assert.ok(blue, 'it was seen loading');
    assert.deepEqual(middle(core), loadedColour(image, cylinders));
    for (let more = 0; more < 60; more += 1) core.runFrame();
    assert.equal(core.mayRunUnthrottled(), false, 'loading is over');
    assert.equal(status(core).loading, false);
    return { fields, ahead, state: status(core), picture: Buffer.from(core.frame()).toString('base64') };
  };
  const plain = await load(false);
  const fast = await load(true);
  assert.equal(plain.ahead, 0);
  assert.ok(fast.ahead > plain.fields * 0.8, `${fast.ahead} of ${fast.fields} fields may run at once`);
  assert.equal(fast.fields, plain.fields);
  assert.equal(fast.picture, plain.picture);
  assert.deepEqual({ ...fast.state, fastLoading: false }, plain.state);
});
