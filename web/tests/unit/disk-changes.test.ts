// What a machine changed on a disk, as plain arithmetic on bytes: the block
// that crosses to the core and back, applying changes to an image, and
// telling what has to be stored.

import assert from 'node:assert/strict';
import { test } from 'node:test';

import {
  ALL_SECTORS,
  anyPartial,
  applyChanges,
  changedSectors,
  ChangesFormatError,
  completeChanges,
  decodeChanges,
  diffImages,
  DISK_BYTES,
  encodeChanges,
  SECTOR_BYTES,
  sortChanges,
  TRACK_BYTES,
  type TrackChange,
  trackOf,
} from '../../src/emu/disk-changes.ts';
import { madeUpBytes } from './helpers.ts';

function sectors(track: number, seed: number): TrackChange {
  return { track, form: 'sectors', bits: 0, data: madeUpBytes(TRACK_BYTES, seed) };
}

function withByte(block: Uint8Array, at: number, value: number): Uint8Array {
  const copy = block.slice();
  copy[at] = value;
  return copy;
}

function bitCells(track: number, bits: number, seed: number): TrackChange {
  return { track, form: 'bit-cells', bits, data: madeUpBytes(Math.ceil(bits / 8), seed) };
}

test('a block of changes is read back as it was written', () => {
  assert.deepEqual(decodeChanges(encodeChanges([])), []);
  const changes = [sectors(0, 1), bitCells(3, 100_003, 2), sectors(159, 3), bitCells(80, 0, 4)];
  const block = encodeChanges(changes);
  assert.equal(block.length, 4 * 12 + 2 * TRACK_BYTES + 12_501);
  assert.deepEqual(decodeChanges(block), changes);

  // The layout that `crates/ramona-wasm/src/changes.rs` describes, byte by byte.
  const one = encodeChanges([bitCells(258 % 160, 20, 5)]);
  assert.deepEqual(Array.from(one.subarray(0, 12)), [98, 0, 2, 0, 20, 0, 0, 0, 3, 0, 0, 0]);
  assert.deepEqual(Array.from(encodeChanges([sectors(1, 6)]).subarray(0, 12)), [1, 0, 1, 0, 0, 0, 0, 0, 0, 0x16, 0, 0]);

  // A view into a larger buffer is read from its own start, and the data is a copy.
  const padded = new Uint8Array(block.length + 10);
  padded.set(block, 7);
  const read = decodeChanges(padded.subarray(7, 7 + block.length));
  assert.deepEqual(read, changes);
  assert.equal(read[0]?.data.byteOffset, 0);
  assert.equal(read[0]?.data.buffer.byteLength, TRACK_BYTES);
});

test('a block that is not in the agreed form is refused, never half read', () => {
  const good = encodeChanges([sectors(2, 1)]);
  const cases: [string, (block: Uint8Array) => Uint8Array, RegExp][] = [
    ['cut inside a header', (block) => block.subarray(0, 7), /a record is cut short/],
    ['cut inside the data', (block) => block.subarray(0, 100), /the data of a record is cut short/],
    ['a track that does not exist', (block) => withByte(block, 0, 160), /there is no track 160/],
    ['an unknown form', (block) => withByte(block, 2, 9), /the form 9 is unknown/],
    ['bytes behind the last record', (block) => Uint8Array.from([...block, 1, 2, 3]), /a record is cut short/],
  ];
  for (const [name, spoil, message] of cases) {
    assert.throws(() => decodeChanges(spoil(good)), (error: unknown) => error instanceof ChangesFormatError && message.test(error.message), name);
  }
  // Sectors of the wrong length, and bit cells that do not fill their bytes.
  const short = encodeChanges([{ track: 0, form: 'sectors', bits: 0, data: new Uint8Array(100) }]);
  assert.throws(() => decodeChanges(short), /a track of sectors has 100 bytes/);
  const loose = encodeChanges([{ track: 0, form: 'bit-cells', bits: 9, data: new Uint8Array(1) }]);
  assert.throws(() => decodeChanges(loose), /9 bit cells do not fill 1 bytes/);
});

test('changes are applied to a copy of the image, and the original stays as it is', () => {
  const original = madeUpBytes(DISK_BYTES, 10);
  const before = original.slice();
  const first = sectors(0, 11);
  const last = sectors(159, 12);
  const { image, missing } = applyChanges(original, [first, last]);
  assert.deepEqual(missing, []);
  assert.ok(Buffer.from(original).equals(Buffer.from(before)), 'the original is untouched');
  assert.ok(Buffer.from(trackOf(image, 0)).equals(Buffer.from(first.data)));
  assert.ok(Buffer.from(trackOf(image, 159)).equals(Buffer.from(last.data)));
  assert.ok(Buffer.from(image.subarray(TRACK_BYTES, 159 * TRACK_BYTES)).equals(Buffer.from(original.subarray(TRACK_BYTES, 159 * TRACK_BYTES))));

  // No changes: an equal copy with a buffer of its own.
  const same = applyChanges(original, []);
  assert.ok(Buffer.from(same.image).equals(Buffer.from(original)));
  assert.notEqual(same.image.buffer, original.buffer);
});

test('a track kept as bit cells cannot be part of an image, and is named', () => {
  const original = madeUpBytes(DISK_BYTES, 13);
  const { image, missing } = applyChanges(original, [bitCells(5, 100_000, 1), sectors(2, 2), bitCells(1, 99_000, 3)]);
  assert.deepEqual(missing, [1, 5]);
  assert.ok(Buffer.from(trackOf(image, 5)).equals(Buffer.from(trackOf(original, 5))), 'the image shows the imported track');

  // The later change of a track counts, whatever the forms.
  const rewritten = applyChanges(original, [bitCells(5, 100_000, 1), sectors(5, 4)]);
  assert.deepEqual(rewritten.missing, []);
  assert.ok(Buffer.from(trackOf(rewritten.image, 5)).equals(Buffer.from(madeUpBytes(TRACK_BYTES, 4))));
  const spoiled = applyChanges(original, [sectors(5, 4), bitCells(5, 100_000, 1)]);
  assert.deepEqual(spoiled.missing, [5]);
  assert.ok(Buffer.from(spoiled.image).equals(Buffer.from(original)));

  assert.throws(() => applyChanges(new Uint8Array(100), []), /a disk image has 901120 bytes, not 100/);
  assert.throws(() => applyChanges(original, [{ track: 160, form: 'sectors', bits: 0, data: new Uint8Array(TRACK_BYTES) }]), /no track 160/);
  assert.throws(() => applyChanges(original, [{ track: 1, form: 'sectors', bits: 0, data: new Uint8Array(5) }]), /has 5 bytes/);
});

test('the difference of two images is the changed tracks, and applying it gives the second image', () => {
  const original = madeUpBytes(DISK_BYTES, 14);
  assert.deepEqual(diffImages(original, original.slice()), []);
  const changed = original.slice();
  changed[0] = (changed[0] as number) ^ 1;
  changed[77 * TRACK_BYTES + 5000] = (changed[77 * TRACK_BYTES + 5000] as number) ^ 0x80;
  changed[DISK_BYTES - 1] = (changed[DISK_BYTES - 1] as number) ^ 0xff;
  const difference = diffImages(original, changed);
  assert.deepEqual(difference.map((change) => [change.track, change.form, change.data.length]), [
    [0, 'sectors', TRACK_BYTES],
    [77, 'sectors', TRACK_BYTES],
    [159, 'sectors', TRACK_BYTES],
  ]);
  assert.ok(Buffer.from(applyChanges(original, difference).image).equals(Buffer.from(changed)));
  // And through the block, as it would travel to the core.
  assert.ok(Buffer.from(applyChanges(original, decodeChanges(encodeChanges(difference))).image).equals(Buffer.from(changed)));
  assert.throws(() => diffImages(original, new Uint8Array(3)), /a disk image has 901120 bytes/);
});

test('a track that is the same as in the original again is forgotten, not stored', () => {
  const original = madeUpBytes(DISK_BYTES, 15);
  const back: TrackChange = { track: 4, form: 'sectors', bits: 0, data: trackOf(original, 4).slice() };
  const sorted = sortChanges(original, [sectors(9, 1), back, bitCells(2, 100_000, 2)]);
  assert.deepEqual(sorted.forget, [4]);
  assert.deepEqual(sorted.store.map((change) => [change.track, change.form]), [
    [2, 'bit-cells'],
    [9, 'sectors'],
  ]);

  // Of several changes to one track the last one counts.
  const twice = sortChanges(original, [sectors(4, 1), back, sectors(7, 2), sectors(7, 3)]);
  assert.deepEqual(twice.forget, [4]);
  assert.deepEqual(twice.store, [sectors(7, 3)]);
  const again = sortChanges(original, [back, sectors(4, 1)]);
  assert.deepEqual(again, { store: [sectors(4, 1)], forget: [] });

  // Without the original nothing can be told apart: everything is stored.
  assert.deepEqual(sortChanges(null, [back]), { store: [back], forget: [] });
  // Bit cells are never compared with the image.
  assert.deepEqual(sortChanges(original, [bitCells(4, 8, 1)]).forget, []);
});

test('a changed track is cut down to the sectors that differ, and the image makes it whole again (decision D58)', () => {
  const image = new Uint8Array(DISK_BYTES).map((_, index) => (index * 31 + (index >> 9)) & 0xff);
  const track = 7;
  const at = track * TRACK_BYTES;
  const data = image.slice(at, at + TRACK_BYTES);
  // One byte in the first sector, the last byte of the fifth, and all of the last.
  data[3] = (data[3] as number) ^ 1;
  data[5 * SECTOR_BYTES - 1] = (data[5 * SECTOR_BYTES - 1] as number) ^ 0x80;
  data.fill(0xee, 10 * SECTOR_BYTES);
  const whole: TrackChange = { track, form: 'sectors', bits: 0, data };
  const part = changedSectors(image, whole);
  assert.equal(part.known, 0b100_0001_0001);
  assert.equal(part.data.length, TRACK_BYTES);
  // Nothing of the sectors that did not change is left.
  for (const sector of [1, 2, 3, 5, 6, 7, 8, 9]) {
    assert.ok(part.data.subarray(sector * SECTOR_BYTES, (sector + 1) * SECTOR_BYTES).every((byte) => byte === 0), `sector ${sector}`);
  }
  assert.equal(anyPartial([whole]), false);
  assert.equal(anyPartial([whole, part]), true);
  assert.deepEqual(completeChanges(image, [part]), [whole]);
  assert.deepEqual(applyChanges(image, [part]), applyChanges(image, [whole]));
  // Twice is the same as once, and what has no sectors stays as it is.
  assert.equal(changedSectors(image, part), part);
  const cells: TrackChange = { track, form: 'bit-cells', bits: 9, data: new Uint8Array(2) };
  assert.equal(changedSectors(image, cells), cells);
  // A track with nothing changed, and one with everything changed.
  const same: TrackChange = { ...whole, data: image.slice(at, at + TRACK_BYTES) };
  assert.equal(changedSectors(image, same).known, 0);
  assert.deepEqual(completeChanges(image, [changedSectors(image, same)]), [same]);
  assert.equal(changedSectors(image, { ...whole, data: image.slice(at, at + TRACK_BYTES).map((byte) => byte ^ 0xff) }).known, ALL_SECTORS);
  // The core is never given a track in part, and such a track never counts as unchanged.
  assert.throws(() => encodeChanges([part]), /known only in part/);
  assert.deepEqual(sortChanges(new Uint8Array(DISK_BYTES), [{ ...whole, data: new Uint8Array(TRACK_BYTES), known: 0 }]).forget, []);
});
