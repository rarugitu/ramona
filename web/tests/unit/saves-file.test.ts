// The file of saves (requirements DATA-4, DATA-5, DATA-8): the archive
// that holds it, the layout of changed tracks, and the strict reader.
// Everything here is made up: no ROM and no real disk is involved.

import assert from 'node:assert/strict';
import { test } from 'node:test';
import { deflateRawSync } from 'node:zlib';

import {
  decodeTracks,
  encodeTracks,
  MANIFEST_NAME,
  MAX_TRACK_BIT_CELLS,
  readSavesFile,
  safeName,
  SavesFormatError,
  SAVES_VERSION,
  writeSavesFile,
  type SavesFile,
} from '../../src/app/saves-file.ts';
import { applyChanges, changedSectors, DISK_BYTES, SECTOR_BYTES, TRACK_BYTES, type TrackChange } from '../../src/emu/disk-changes.ts';
import { crc32, crc32Hex } from '../../src/shared/crc32.ts';
import { MAX_ENTRIES, readStoredZip, validEntryName, writeStoredZip, ZipFormatError, type ZipEntry } from '../../src/shared/stored-zip.ts';
import { diskBytes } from '../disks.ts';
import { plainPng } from '../png.ts';
import { crc32 as testCrc32, storedZip } from '../zip.ts';
import { madeUpBytes } from './helpers.ts';

const WHEN = new Date('2026-03-04T05:06:08Z');
const PNG = new Uint8Array(plainPng(184, 142, [1, 2, 3]));

function sectors(track: number, seed: number): TrackChange {
  return { track, form: 'sectors', bits: 0, data: madeUpBytes(TRACK_BYTES, seed) };
}

function bitCells(track: number, bits: number, seed: number): TrackChange {
  return { track, form: 'bit-cells', bits, data: madeUpBytes(Math.ceil(bits / 8), seed) };
}

/** Whether `needle` occurs anywhere in `haystack`. */
function contains(haystack: Uint8Array, needle: Uint8Array): boolean {
  outer: for (let at = haystack.indexOf(needle[0] as number); at >= 0 && at + needle.length <= haystack.length; at = haystack.indexOf(needle[0] as number, at + 1)) {
    for (let index = 1; index < needle.length; index += 1) {
      if (haystack[at + index] !== needle[index]) continue outer;
    }
    return true;
  }
  return false;
}

const anyLimit = (): number => 64 * 1024 * 1024;

/** Changes bits of one byte. */
function flip(bytes: Uint8Array, at: number, mask: number): void {
  assert.ok(at >= 0 && at < bytes.length);
  bytes[at] = (bytes[at] ?? 0) ^ mask;
}

/** A file with everything a file of saves can hold. */
function example(): SavesFile {
  const rom = { sha1: 'a'.repeat(40), crc32: '0badf00d', len: 262_144, name: 'A made-up Kickstart' };
  return {
    appVersion: '0.0.0',
    createdAt: '2026-03-04T05:06:07.000Z',
    games: [
      {
        title: 'Tarn: Miner / of the "Old" Boathouse',
        disks: [
          { key: 'd1', name: 'Tarn (Disk 1 of 2).adf', kind: 'image', sha256: '1'.repeat(64), foreign: false, tracks: [sectors(3, 30), bitCells(159, 100_003, 31)] },
          { key: 'd2', name: 'Tarn (Disk 2 of 2).adf', kind: 'image', sha256: '2'.repeat(64), foreign: false, tracks: [] },
          { key: 'd3', name: 'Save disk.adf', kind: 'save-disk', sha256: null, foreign: false, tracks: [sectors(0, 32), sectors(80, 33), bitCells(2, 99_990, 34)] },
          { key: 'f4', name: 'Other.adf', kind: 'image', sha256: '4'.repeat(64), foreign: true, tracks: [] },
        ],
        states: [
          {
            kind: 'resume',
            name: '',
            createdAt: '2026-03-04T05:00:00.000Z',
            formatVersion: 1,
            appVersion: '0.0.0',
            preset: 'a500',
            drives: 2,
            rom,
            disks: [
              { drive: 0, key: 'd1', crc32: '11111111', len: DISK_BYTES, stamp: '1:0123abcd' },
              { drive: 1, key: 'f4', crc32: '44444444', len: DISK_BYTES, stamp: null },
            ],
            keys: [0x63, 0x64],
            data: madeUpBytes(5000, 40),
            picture: PNG,
          },
          {
            kind: 'slot',
            name: 'Before the boss',
            createdAt: '2026-03-04T05:01:00.000Z',
            formatVersion: 1,
            appVersion: '0.0.0',
            preset: 'a500',
            drives: 1,
            rom,
            disks: [{ drive: 0, key: 'd3', crc32: '33333333', len: DISK_BYTES, stamp: '' }],
            keys: [],
            data: madeUpBytes(6000, 41),
            picture: null,
          },
        ],
      },
      {
        title: null,
        disks: [],
        states: [
          { kind: 'quick', name: '', createdAt: '2026-03-04T05:02:00.000Z', formatVersion: 1, appVersion: '0.0.0', preset: 'a500', drives: 1, rom, disks: [], keys: [], data: madeUpBytes(700, 42), picture: PNG },
        ],
      },
    ],
  };
}

/** The entries of a written file, to change one and write the archive again. */
function repack(file: Uint8Array, change: (entries: ZipEntry[]) => ZipEntry[] | void): Uint8Array<ArrayBuffer> {
  const entries = readStoredZip(file, anyLimit);
  return writeStoredZip(change(entries) ?? entries, WHEN);
}

function manifestOf(file: Uint8Array): Record<string, unknown> {
  const entry = readStoredZip(file, anyLimit).find((candidate) => candidate.name === MANIFEST_NAME);
  assert.ok(entry);
  return JSON.parse(new TextDecoder().decode(entry.data)) as Record<string, unknown>;
}

function withManifest(file: Uint8Array, change: (manifest: any) => void): Uint8Array<ArrayBuffer> {
  return repack(file, (entries) => {
    const entry = entries.find((candidate) => candidate.name === MANIFEST_NAME);
    assert.ok(entry);
    const manifest: unknown = JSON.parse(new TextDecoder().decode(entry.data));
    change(manifest);
    entry.data = new TextEncoder().encode(JSON.stringify(manifest));
  });
}

function refused(file: Uint8Array, kind: 'newer' | 'damaged', pattern?: RegExp): void {
  assert.throws(
    () => readSavesFile(file),
    (error: unknown) => {
      assert.ok(error instanceof SavesFormatError, `not a SavesFormatError: ${String(error)}`);
      assert.equal(error.kind, kind, error.message);
      if (pattern !== undefined) assert.match(error.message, pattern);
      return true;
    },
  );
}

// ---------------------------------------------------------------------------
// CRC-32

test('the CRC-32 is the one of ZIP files and of the core’s image ids', () => {
  const text = new TextEncoder().encode('123456789');
  // The check value of the CRC-32 of ISO 3309, as PKWARE's APPNOTE uses it.
  assert.equal(crc32(text), 0xcbf43926);
  assert.equal(crc32Hex(text), 'cbf43926');
  assert.equal(crc32(new Uint8Array()), 0);
  // In pieces it is the same as at once.
  const data = madeUpBytes(1000, 5);
  assert.equal(crc32(data.subarray(400), crc32(data.subarray(0, 400))), crc32(data));
  assert.equal(crc32(data), testCrc32(data));
});

// ---------------------------------------------------------------------------
// The archive

test('an archive of stored entries reads back as it was written, and other tools can read it', () => {
  const entries: ZipEntry[] = [
    { name: 'ramona-saves.json', data: new TextEncoder().encode('{}') },
    { name: 'games/1 Żółw/d1.tracks', data: madeUpBytes(3000, 1) },
    { name: 'empty.state', data: new Uint8Array() },
  ];
  const archive = writeStoredZip(entries, WHEN);
  const back = readStoredZip(archive, anyLimit);
  assert.deepEqual(
    back.map((entry) => [entry.name, Array.from(entry.data)]),
    entries.map((entry) => [entry.name, Array.from(entry.data)]),
  );
  // What was read is a view of the archive, as the reader says: nothing was copied.
  assert.equal(back[1]?.data.buffer, archive.buffer);

  // The layout: local headers from the start, the end record at the very end.
  const again = writeStoredZip(entries, WHEN);
  const view = new DataView(again.buffer);
  assert.equal(view.getUint32(0, true), 0x04034b50);
  assert.equal(view.getUint32(again.length - 22, true), 0x06054b50);
  assert.equal(view.getUint16(again.length - 22 + 10, true), 3, 'three entries');
  assert.equal(view.getUint16(8, true), 0, 'stored');
  assert.equal(view.getUint16(6, true), 0x0800, 'names are UTF-8');
});

test('names of entries are relative paths of plain parts', () => {
  for (const name of ['a', 'games/1 A game/d1.tracks', 'ż.adf']) assert.equal(validEntryName(name), true, name);
  for (const name of ['', '/a', 'a/', 'a//b', '../a', 'a/../b', './a', 'a\\b', 'a\u0000b', 'a\nb']) assert.equal(validEntryName(name), false, JSON.stringify(name));
  assert.throws(() => writeStoredZip([{ name: '../x', data: new Uint8Array() }], WHEN), ZipFormatError);
  assert.throws(() => writeStoredZip([{ name: 'x'.repeat(201), data: new Uint8Array() }], WHEN), ZipFormatError);
  const twice = [
    { name: 'a', data: new Uint8Array() },
    { name: 'a', data: new Uint8Array() },
  ];
  assert.throws(() => writeStoredZip(twice, WHEN), ZipFormatError);
});

test('the reader of archives refuses everything but what the writer makes', () => {
  const entries: ZipEntry[] = [
    { name: 'one.state', data: madeUpBytes(500, 1) },
    { name: 'two.png', data: madeUpBytes(300, 2) },
  ];
  const archive = writeStoredZip(entries, WHEN);
  const refuse = (bytes: Uint8Array, limit: (name: string) => number | null = anyLimit, what = ''): void => {
    assert.throws(() => readStoredZip(bytes, limit), ZipFormatError, what);
  };

  // Cut short anywhere, and with anything in front or behind.
  for (let length = 0; length < archive.length; length += 1) refuse(archive.subarray(0, length), anyLimit, `cut to ${length} bytes`);
  refuse(new Uint8Array([...archive, 0]), anyLimit, 'a byte after the end');
  refuse(new Uint8Array([0, ...archive]), anyLimit, 'a byte before the start');

  // A limit is applied to the size the directory states, before any data is taken.
  refuse(archive, (name) => (name === 'one.state' ? 499 : 1000), 'an entry over its limit');
  assert.equal(readStoredZip(archive, (name) => (name === 'one.state' ? 500 : 1000)).length, 2);
  // A name that does not belong in the archive.
  refuse(archive, (name) => (name === 'two.png' ? null : 1000), 'a name that is not wanted');

  // A wrong checksum of the data.
  const damaged = archive.slice();
  flip(damaged, 30 + 'one.state'.length + 10, 0x01);
  refuse(damaged, anyLimit, 'a changed byte of data');

  // Every single byte of the headers and of the directory matters.
  const dataStart = [30 + 9, 30 + 9 + 500 + 30 + 7];
  const isData = (at: number): boolean => (at >= dataStart[0]! && at < dataStart[0]! + 500) || (at >= dataStart[1]! && at < dataStart[1]! + 300);
  let accepted = 0;
  for (let at = 0; at < archive.length; at += 1) {
    if (isData(at)) continue;
    const changed = archive.slice();
    flip(changed, at, 0x10);
    try {
      const read = readStoredZip(changed, anyLimit);
      // Only the time, the date, and the fields of the directory that say who made the archive may differ.
      assert.deepEqual(read.map((entry) => Array.from(entry.data)), entries.map((entry) => Array.from(entry.data)));
      accepted += 1;
    } catch (error) {
      assert.ok(error instanceof ZipFormatError, `byte ${at}: ${String(error)}`);
    }
  }
  assert.ok(accepted <= 40, `${accepted} header bytes can change without the reader noticing`);

  // What other tools write: a compressed entry is refused. An archive of
  // stored entries that is laid out the same way holds nothing the reader
  // does not know, whoever wrote it.
  refuse(storedZip([{ name: 'a.adf', data: madeUpBytes(100, 3), deflate: (data) => deflateRawSync(data) }]), anyLimit, 'a compressed entry');
  assert.deepEqual(Array.from(readStoredZip(storedZip([{ name: 'a.adf', data: madeUpBytes(100, 3) }]), anyLimit)[0]!.data), Array.from(madeUpBytes(100, 3)));

  // Not an archive at all.
  refuse(new Uint8Array(), anyLimit);
  refuse(madeUpBytes(4000, 9), anyLimit);
  assert.throws(() => writeStoredZip(Array.from({ length: MAX_ENTRIES + 1 }, (_, index) => ({ name: `f${index}`, data: new Uint8Array() })), WHEN), ZipFormatError);
});

// ---------------------------------------------------------------------------
// Changed tracks

test('changed tracks keep their form in a file of tracks', () => {
  const changes = [bitCells(159, 100_003, 3), sectors(4, 1), sectors(4, 2), bitCells(7, 8, 4)];
  const file = encodeTracks(changes);
  assert.equal(new TextDecoder().decode(file.subarray(0, 8)), 'RAMONATR');
  const view = new DataView(file.buffer);
  assert.equal(view.getUint32(8, true), 2);
  assert.equal(view.getUint32(12, true), 3, 'the later change of track 4 counts');
  const back = decodeTracks(file, 'x.tracks');
  assert.deepEqual(
    back.map((change) => [change.track, change.form, change.bits, change.data.length]),
    [
      [4, 'sectors', 0, TRACK_BYTES],
      [7, 'bit-cells', 8, 1],
      [159, 'bit-cells', 100_003, 12_501],
    ],
  );
  assert.deepEqual(Array.from(back[0]!.data), Array.from(madeUpBytes(TRACK_BYTES, 2)));
  assert.deepEqual(decodeTracks(encodeTracks([]), 'x.tracks'), []);
});

/** The changed sectors `known` of a track, as `changedSectors` gives them. */
function someSectors(track: number, known: number, seed: number): TrackChange {
  const data = madeUpBytes(TRACK_BYTES, seed);
  for (let sector = 0; sector < 11; sector += 1) if ((known & (1 << sector)) === 0) data.fill(0, sector * SECTOR_BYTES, (sector + 1) * SECTOR_BYTES);
  return { track, form: 'sectors', bits: 0, data, known };
}

test('of a track with few changed sectors, a file of tracks holds only those (decision D58)', () => {
  const changes = [someSectors(2, 0b100_0000_0010, 5), bitCells(3, 17, 6), someSectors(9, 0, 7), someSectors(150, 0x7ff, 8)];
  const file = encodeTracks(changes);
  assert.equal(file.length, 16 + 4 * 12 + 2 * SECTOR_BYTES + 3 + 0 + TRACK_BYTES);
  assert.deepEqual(
    decodeTracks(file, 'x.tracks').map((change) => ({ ...change, data: Array.from(change.data) })),
    changes.map((change) => ({ ...change, data: Array.from(change.data) })),
  );
  const one = encodeTracks([someSectors(2, 0b11, 5)]);
  const refuse = (change: (view: DataView) => void, what: string): void => {
    const copy = one.slice();
    change(new DataView(copy.buffer));
    assert.throws(() => decodeTracks(copy, 'x.tracks'), (error: unknown) => error instanceof SavesFormatError && error.kind === 'damaged', what);
  };
  refuse((view) => view.setUint32(20, 0b111, true), 'more sectors named than there are');
  refuse((view) => view.setUint32(20, 0b1, true), 'fewer sectors named than there are');
  refuse((view) => view.setUint32(20, 0b1000_0000_0001, true), 'a twelfth sector');
  refuse((view) => view.setUint32(8, 1, true), 'changed sectors in version 1 of the layout');
});

test('a file of tracks of version 1, with every track whole, is still read', () => {
  // Built here byte by byte, as the version before wrote it.
  const data = madeUpBytes(TRACK_BYTES, 9);
  const old = new Uint8Array(16 + 12 + TRACK_BYTES + 12 + 2);
  const view = new DataView(old.buffer);
  old.set(new TextEncoder().encode('RAMONATR'));
  view.setUint32(8, 1, true);
  view.setUint32(12, 2, true);
  view.setUint16(16, 4, true);
  view.setUint8(18, 1);
  view.setUint32(24, TRACK_BYTES, true);
  old.set(data, 28);
  const second = 28 + TRACK_BYTES;
  view.setUint16(second, 5, true);
  view.setUint8(second + 2, 2);
  view.setUint32(second + 4, 10, true);
  view.setUint32(second + 8, 2, true);
  old.set([0xab, 0xc0], second + 12);
  const back = decodeTracks(old, 'x.tracks');
  assert.deepEqual(back.map((change) => [change.track, change.form, change.bits, change.known]), [[4, 'sectors', 0, undefined], [5, 'bit-cells', 10, undefined]]);
  assert.deepEqual(Array.from(back[0]!.data), Array.from(data));
  assert.deepEqual(Array.from(back[1]!.data), [0xab, 0xc0]);
});

test('a file of tracks is read strictly', () => {
  const file = encodeTracks([sectors(4, 1), bitCells(7, 100, 4)]);
  const refuse = (bytes: Uint8Array, what: string, kind: 'newer' | 'damaged' = 'damaged'): void => {
    assert.throws(
      () => decodeTracks(bytes, 'x.tracks'),
      (error: unknown) => error instanceof SavesFormatError && error.kind === kind,
      what,
    );
  };
  for (let length = 0; length < file.length; length += 97) refuse(file.subarray(0, length), `cut to ${length} bytes`);
  refuse(file.subarray(0, file.length - 1), 'one byte short');
  refuse(new Uint8Array([...file, 0]), 'one byte more');
  const change = (at: number, value: number, width: 1 | 2 | 4 = 1): Uint8Array => {
    const copy = file.slice();
    const view = new DataView(copy.buffer);
    if (width === 1) view.setUint8(at, value);
    else if (width === 2) view.setUint16(at, value, true);
    else view.setUint32(at, value, true);
    return copy;
  };
  refuse(change(0, 0x42), 'other letters at the start');
  refuse(change(8, 3, 4), 'a later version', 'newer');
  refuse(change(8, 0, 4), 'no version', 'newer');
  refuse(change(12, 161, 4), 'more records than a disk has tracks');
  refuse(change(12, 3, 4), 'more records than there are');
  refuse(change(16, 160, 2), 'a track no disk has');
  refuse(change(18, 4), 'an unknown form');
  refuse(change(18, 0), 'no form');
  refuse(change(19, 1), 'a byte that must be zero');
  refuse(change(20, 1, 4), 'sectors with a count of bit cells');
  refuse(change(24, TRACK_BYTES - 1, 4), 'sectors of another length');
  const second = 16 + 12 + TRACK_BYTES;
  refuse(change(second, 4, 2), 'the same track twice');
  refuse(change(second, 3, 2), 'tracks out of order');
  refuse(change(second + 4, 0, 4), 'no bit cells');
  refuse(change(second + 4, MAX_TRACK_BIT_CELLS + 1, 4), 'more bit cells than a track has');
  refuse(change(second + 4, 105, 4), 'bit cells that do not fill the bytes');
  refuse(change(second + 4, 96, 4), 'fewer bit cells than the bytes hold');
  refuse(change(second + 8, 0x7fff_ffff, 4), 'a length beyond the file');
});

// ---------------------------------------------------------------------------
// The file of saves

test('a file of saves reads back as it was written', () => {
  const written = example();
  const file = writeSavesFile(written, WHEN);
  const back = readSavesFile(file);

  assert.equal(back.appVersion, '0.0.0');
  assert.equal(back.createdAt, written.createdAt);
  assert.equal(back.games.length, 2);
  const [game, machine] = back.games;
  assert.ok(game && machine);
  assert.equal(game.title, written.games[0]?.title);
  assert.equal(machine.title, null);

  // A disk of a game: its changed tracks, in order of track.
  assert.deepEqual(
    game.disks.map((disk) => [disk.key, disk.name, disk.kind, disk.sha256, disk.foreign, disk.tracks.map((change) => [change.track, change.form, change.bits])]),
    [
      ['d1', 'Tarn (Disk 1 of 2).adf', 'image', '1'.repeat(64), false, [[3, 'sectors', 0], [159, 'bit-cells', 100_003]]],
      ['d2', 'Tarn (Disk 2 of 2).adf', 'image', '2'.repeat(64), false, []],
      ['d3', 'Save disk.adf', 'save-disk', null, false, [[0, 'sectors', 0], [80, 'sectors', 0], [2, 'bit-cells', 99_990]]],
      ['f4', 'Other.adf', 'image', '4'.repeat(64), true, []],
    ],
  );
  assert.deepEqual(Array.from(game.disks[0]!.tracks[0]!.data), Array.from(madeUpBytes(TRACK_BYTES, 30)));
  assert.deepEqual(Array.from(game.disks[0]!.tracks[1]!.data), Array.from(madeUpBytes(12_501, 31)));
  assert.deepEqual(Array.from(game.disks[2]!.tracks[1]!.data), Array.from(madeUpBytes(TRACK_BYTES, 33)));

  // The states, with everything their records need.
  assert.deepEqual(
    game.states.map((state) => ({ ...state, data: state.data.length, picture: state.picture?.length ?? null })),
    written.games[0]!.states.map((state) => ({ ...state, data: state.data.length, picture: state.picture?.length ?? null })),
  );
  assert.deepEqual(Array.from(game.states[0]!.data), Array.from(madeUpBytes(5000, 40)));
  assert.deepEqual(Array.from(game.states[0]!.picture!), Array.from(PNG));
  assert.equal(machine.states[0]?.kind, 'quick');

  // Writing what was read gives the same file.
  assert.deepEqual(Array.from(writeSavesFile(back, WHEN)), Array.from(file));
});

test('a file of saves is an archive that names everything in it', () => {
  const file = writeSavesFile(example(), WHEN);
  const entries = readStoredZip(file, anyLimit);
  assert.deepEqual(
    entries.map((entry) => entry.name),
    [
      'ramona-saves.json',
      'README.txt',
      'games/1 Tarn_ Miner _ of the _Old_ Boathouse/d1.tracks',
      'games/1 Tarn_ Miner _ of the _Old_ Boathouse/d3 Save disk.adf',
      'games/1 Tarn_ Miner _ of the _Old_ Boathouse/d3.tracks',
      'games/1 Tarn_ Miner _ of the _Old_ Boathouse/s1.state',
      'games/1 Tarn_ Miner _ of the _Old_ Boathouse/s1.png',
      'games/1 Tarn_ Miner _ of the _Old_ Boathouse/s2.state',
      'games/2/s1.state',
      'games/2/s1.png',
    ],
  );
  const manifest = manifestOf(file);
  assert.equal(manifest['format'], 'ramona-saves');
  assert.equal(manifest['version'], SAVES_VERSION);
  assert.equal(SAVES_VERSION, 1);

  // Requirement DATA-8: a save disk is an ordinary disk image.
  const adf = entries.find((entry) => entry.name.endsWith('.adf'))?.data;
  assert.ok(adf);
  assert.equal(adf.length, DISK_BYTES);
  const expected = applyChanges(new Uint8Array(DISK_BYTES), [sectors(0, 32), sectors(80, 33)]).image;
  assert.deepEqual(crc32(adf), crc32(expected));
  // Only what no disk image can hold is beside it.
  const odd = entries.find((entry) => entry.name.endsWith('d3.tracks'))?.data;
  assert.ok(odd);
  assert.deepEqual(decodeTracks(odd, 'd3.tracks').map((change) => [change.track, change.form]), [[2, 'bit-cells']]);
});

test('names inside the archive are plain whatever a title holds', () => {
  assert.equal(safeName('Tarn'), 'Tarn');
  assert.equal(safeName('  ../../etc/passwd  '), 'etc_passwd');
  assert.equal(safeName('a\u0000b\\c:d'), 'a_b_c_d');
  assert.equal(safeName('Żółw'), 'Z_o_w');
  assert.equal(safeName('...'), '');
  assert.ok(safeName('x'.repeat(100)).length <= 40);
  const odd: SavesFile = { ...example(), games: [{ title: '../..', disks: [], states: example().games[1]!.states }] };
  for (const entry of readStoredZip(writeSavesFile(odd, WHEN), anyLimit)) assert.equal(validEntryName(entry.name), true, entry.name);
});

test('a file of saves holds no disk image of a game: only the sectors that changed (DATA-4, decision D58)', () => {
  // A game disk as it was imported, and what a machine made of it: one track is another one, and of one track two sectors.
  const original = diskBytes(21);
  const changed = original.slice();
  changed.set(madeUpBytes(TRACK_BYTES, 50), 10 * TRACK_BYTES);
  changed.set(madeUpBytes(SECTOR_BYTES, 51), 100 * TRACK_BYTES);
  changed.set(madeUpBytes(SECTOR_BYTES, 52), 100 * TRACK_BYTES + 6 * SECTOR_BYTES);
  const tracks: TrackChange[] = [10, 100].map((track) =>
    changedSectors(original, { track, form: 'sectors', bits: 0, data: changed.slice(track * TRACK_BYTES, (track + 1) * TRACK_BYTES) }),
  );
  const file = writeSavesFile(
    { appVersion: '0.0.0', createdAt: '2026-03-04T05:06:07.000Z', games: [{ title: 'A game', disks: [{ key: 'd1', name: 'A game.adf', kind: 'image', sha256: '5'.repeat(64), foreign: false, tracks }], states: [] }] },
    WHEN,
  );
  assert.ok(file.length < TRACK_BYTES + 2 * SECTOR_BYTES + 4096, `the file has ${file.length} bytes`);
  // No track of the original is in the file, except nothing at all: every unchanged track is absent.
  for (let track = 0; track < 160; track += 1) {
    const bytes = original.subarray(track * TRACK_BYTES, (track + 1) * TRACK_BYTES);
    assert.equal(contains(file, bytes), false, `track ${track} of the imported image is in the file`);
    // Not even one sector that the game did not change.
    for (let sector = 0; sector < 11; sector += 1) {
      assert.equal(contains(file, bytes.subarray(sector * SECTOR_BYTES, (sector + 1) * SECTOR_BYTES)), false, `sector ${sector} of track ${track} is in the file`);
    }
  }
  // The changed tracks are, and with the image they give the disk again.
  assert.equal(contains(file, changed.subarray(10 * TRACK_BYTES, 11 * TRACK_BYTES)), true);
  const back = readSavesFile(file).games[0]!.disks[0]!;
  assert.deepEqual(crc32(applyChanges(original, back.tracks).image), crc32(changed));
});

test('a cut, padded or changed file of saves is refused as a whole', () => {
  const file = writeSavesFile(example(), WHEN);
  // Cut anywhere: a sample of lengths, and the ends.
  const lengths = new Set<number>([0, 1, 21, 22, 29, 30, file.length - 1, file.length - 22, file.length - 23]);
  for (let length = 0; length < file.length; length += 1009) lengths.add(length);
  for (const length of lengths) refused(file.subarray(0, length), 'damaged');
  refused(new Uint8Array([...file, 0x00]), 'damaged');
  // A changed byte in the data of each entry.
  const entries = readStoredZip(file, anyLimit);
  let offset = 0;
  for (const entry of entries) {
    const dataAt = offset + 30 + new TextEncoder().encode(entry.name).length;
    const changed = file.slice();
    flip(changed, dataAt + Math.floor(entry.data.length / 2), 0x40);
    refused(changed, 'damaged');
    offset = dataAt + entry.data.length;
  }
  // Not a file of saves at all.
  refused(new Uint8Array(), 'damaged');
  refused(madeUpBytes(10_000, 3), 'damaged');
  refused(writeStoredZip([{ name: 'README.txt', data: new Uint8Array(3) }], WHEN), 'damaged', /not a file of saves/);
  refused(writeStoredZip([{ name: MANIFEST_NAME, data: new TextEncoder().encode('{"format":"something-else","version":1}') }], WHEN), 'damaged', /not a file of saves/);
  refused(writeStoredZip([{ name: MANIFEST_NAME, data: new Uint8Array([0xff, 0xfe, 0x00]) }], WHEN), 'damaged');
  refused(writeStoredZip([{ name: MANIFEST_NAME, data: new TextEncoder().encode('[1, 2') }], WHEN), 'damaged');
});

test('a file of saves with random damage is read right or refused, and nothing else happens', () => {
  const file = writeSavesFile(example(), WHEN);
  const whole = readSavesFile(file);
  let state = 0x2f6e;
  const random = (below: number): number => {
    state = (Math.imul(state, 1664525) + 1013904223) >>> 0;
    return Math.floor((state / 2 ** 32) * below);
  };
  let refusals = 0;
  for (let round = 0; round < 300; round += 1) {
    let damaged = file.slice();
    // Most of the damage where the structure is: at the beginning and at the end.
    const place = (): number => [random(400), damaged.length - 1 - random(1200), random(damaged.length)][random(3)] ?? 0;
    for (let change = 0; change <= random(4); change += 1) {
      const at = Math.max(0, Math.min(damaged.length - 1, place()));
      const what = random(4);
      if (what === 0) damaged[at] = random(256);
      else if (what === 1) damaged.fill([0, 0xff][random(2)] ?? 0, at, at + 1 + random(8));
      else if (what === 2) damaged = damaged.slice(0, Math.max(1, at));
      else damaged = new Uint8Array([...damaged.subarray(0, at), ...damaged.subarray(Math.min(damaged.length, at + 1 + random(16)))]);
      if (damaged.length === 0) damaged = new Uint8Array(1);
    }
    try {
      assert.deepEqual(readSavesFile(damaged), whole, `round ${round}`);
    } catch (error) {
      if (!(error instanceof SavesFormatError)) throw error;
      refusals += 1;
    }
  }
  assert.ok(refusals > 250, String(refusals));
});

test('a file of saves of another version is refused before anything else is looked at', () => {
  const file = writeSavesFile(example(), WHEN);
  // A later version, with a layout that this version would call damaged.
  const newer = withManifest(file, (manifest) => {
    manifest.version = 2;
    manifest.games = 'laid out differently';
  });
  refused(newer, 'newer', /version 2 of the format.*Update Ramona/);
  // With files this version does not know.
  const stranger = repack(newer, (entries) => [...entries, { name: 'games/1/extra.state', data: new Uint8Array(4) }]);
  refused(stranger, 'newer');
  for (const version of [0, -1, 1.5, '1', null, undefined]) {
    refused(
      withManifest(file, (manifest) => {
        manifest.version = version;
      }),
      'damaged',
    );
  }
});

test('oversized parts of a file of saves are refused by their stated size', () => {
  const file = writeSavesFile(example(), WHEN);
  // A picture over its limit, a state over its limit, a disk image of another size.
  refused(
    repack(file, (entries) => {
      const picture = entries.find((entry) => entry.name.endsWith('s1.png'));
      assert.ok(picture);
      picture.data = new Uint8Array(512 * 1024 + 1);
      picture.data.set(PNG);
    }),
    'damaged',
  );
  refused(
    repack(file, (entries) => {
      const adf = entries.find((entry) => entry.name.endsWith('.adf'));
      assert.ok(adf);
      adf.data = new Uint8Array(DISK_BYTES + 1);
    }),
    'damaged',
  );
  refused(
    repack(file, (entries) => {
      const adf = entries.find((entry) => entry.name.endsWith('.adf'));
      assert.ok(adf);
      adf.data = new Uint8Array(DISK_BYTES - TRACK_BYTES);
    }),
    'damaged',
    /save disk without a disk image/,
  );
  // A file that is not of a kind the format knows.
  refused(repack(file, (entries) => [...entries, { name: 'games/1/kick.rom', data: new Uint8Array(8) }]), 'damaged');
  // More games, disks or states than can be.
  refused(
    withManifest(file, (manifest) => {
      manifest.games = Array.from({ length: 5001 }, () => ({ title: null, disks: [], states: [] }));
    }),
    'damaged',
  );
  refused(
    withManifest(file, (manifest) => {
      manifest.games[1].disks = Array.from({ length: 65 }, (_, index) => ({ key: `d${index}`, name: 'x', kind: 'image', sha256: '0'.repeat(64), foreign: false, adf: null, tracks: null }));
    }),
    'damaged',
  );
});

test('every value of the list of contents is checked', () => {
  const file = writeSavesFile(example(), WHEN);
  const bad = (what: string, change: (manifest: any) => void, pattern?: RegExp): void => {
    try {
      refused(withManifest(file, change), 'damaged', pattern);
    } catch (error) {
      throw new Error(`${what}: ${error instanceof Error ? error.message : String(error)}`);
    }
  };
  // The unchanged list is fine.
  assert.equal(readSavesFile(withManifest(file, () => undefined)).games.length, 2);

  bad('no games', (m) => delete m.games);
  bad('no time', (m) => (m.created = 'yesterday'));
  bad('a title that is no text', (m) => (m.games[0].title = 7));
  bad('a disk without a key', (m) => delete m.games[0].disks[0].key);
  bad('a key twice', (m) => (m.games[0].disks[1].key = 'd1'));
  bad('a key of odd letters', (m) => (m.games[0].disks[1].key = '../x'));
  bad('an unknown kind of disk', (m) => (m.games[0].disks[0].kind = 'rom'));
  bad('a checksum that is none', (m) => (m.games[0].disks[0].sha256 = 'zz'));
  bad('a save disk with a checksum', (m) => (m.games[0].disks[2].sha256 = '3'.repeat(64)));
  bad('no word on whose a disk is', (m) => delete m.games[0].disks[0].foreign);
  // A game disk never comes as an image.
  bad(
    'a game disk with a disk image',
    (m) => {
      m.games[0].disks[1].adf = m.games[0].disks[2].adf;
      m.games[0].disks[2].adf = null;
    },
  );
  bad('a save disk without its image', (m) => (m.games[0].disks[2].adf = null));
  bad('a foreign disk with content', (m) => {
    m.games[0].disks[3].tracks = m.games[0].disks[0].tracks;
    m.games[0].disks[0].tracks = null;
  });
  bad('a file named twice', (m) => (m.games[0].disks[1].tracks = m.games[0].disks[0].tracks), /used twice/);
  bad('a file that is not there', (m) => (m.games[0].disks[1].tracks = 'games/1/none.tracks'), /missing/);
  bad('a file of the wrong kind', (m) => (m.games[0].states[0].picture = m.games[0].states[0].file));
  bad('a file that nothing names', (m) => (m.games[0].states[0].picture = null), /does not name/);
  bad('an unknown kind of state', (m) => (m.games[0].states[0].kind = 'auto'));
  bad('two resume points', (m) => (m.games[0].states[1].kind = 'resume'), /more than one/);
  bad('a state without a ROM', (m) => delete m.games[0].states[0].rom);
  bad('a ROM without a checksum', (m) => (m.games[0].states[0].rom.sha1 = 'abc'));
  bad('a drive the machine does not have', (m) => (m.games[0].states[1].disks[0].drive = 1));
  bad('two disks in one drive', (m) => (m.games[0].states[0].disks[1].drive = 0));
  bad('a disk the game does not list', (m) => (m.games[0].states[0].disks[0].key = 'd9'));
  bad('no drives', (m) => (m.games[0].states[0].drives = 0));
  bad('a version that is no number', (m) => (m.games[0].states[0].stateVersion = '1'));
  bad('a time that is none', (m) => (m.games[0].states[0].created = ''));
  bad('a name that is too long', (m) => (m.games[0].states[1].name = 'x'.repeat(121)));
  bad('no word on the keys', (m) => delete m.games[0].states[0].keys);
  bad('a key code no key has', (m) => (m.games[0].states[0].keys = [0x80]));
  bad('a key twice', (m) => (m.games[0].states[0].keys = [1, 1]));
  bad('keys that are no numbers', (m) => (m.games[0].states[0].keys = ['a']));
  bad('a stamp that is none', (m) => (m.games[0].states[0].disks[0].stamp = '1:xyz'));
  bad('a stamp that is no text', (m) => (m.games[0].states[0].disks[0].stamp = 7));
  // A file without stamps is fine: nothing is known about the disks then, and a load asks.
  const without = readSavesFile(withManifest(file, (m) => delete m.games[0].states[0].disks[0].stamp));
  assert.equal(without.games[0]?.states[0]?.disks[0]?.stamp, null);

  // A picture that is no PNG file, and an empty state.
  refused(
    repack(file, (entries) => {
      const picture = entries.find((entry) => entry.name.endsWith('s1.png'));
      assert.ok(picture);
      picture.data = new TextEncoder().encode('<svg onload="x()"/>');
    }),
    'damaged',
    /not a PNG file/,
  );
  refused(
    repack(file, (entries) => {
      const state = entries.find((entry) => entry.name.endsWith('s2.state'));
      assert.ok(state);
      state.data = new Uint8Array();
    }),
    'damaged',
    /empty/,
  );
  // A small file that says it is a huge picture: a browser would make room for every pixel.
  for (const [width, height] of [[16_384, 16_384], [1025, 10], [10, 1025], [0, 10], [0xffff_ffff, 1]] as const) {
    const huge = PNG.slice();
    new DataView(huge.buffer).setUint32(16, width);
    new DataView(huge.buffer).setUint32(20, height);
    refused(
      repack(file, (entries) => {
        const picture = entries.find((entry) => entry.name.endsWith('s1.png'));
        assert.ok(picture);
        picture.data = huge;
      }),
      'damaged',
      /larger than a picture can be/,
    );
  }
  // Sectors beside the image of a save disk would say two things about one track.
  refused(
    repack(file, (entries) => {
      const tracks = entries.find((entry) => entry.name.endsWith('d3.tracks'));
      assert.ok(tracks);
      tracks.data = encodeTracks([sectors(5, 1)]);
    }),
    'damaged',
    /sectors beside its disk image/,
  );
});
