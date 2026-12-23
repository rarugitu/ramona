// The promise of the export of saves: whatever is in the library, the file
// reads back through the app's own import, and nothing is dropped without a
// word (requirements DATA-4 and DATA-5). The libraries here are awkward on
// purpose, and made up.

import assert from 'node:assert/strict';
import { test } from 'node:test';

import { DEFAULT_GAME_SETTINGS, type GameDisk, type StoredGame } from '../../src/app/library-model.ts';
import { everythingToExport, makeSavesFile, splitGame, type ExportContent, type ExportFacts } from '../../src/app/saves-export.ts';
import { MAX_DISKS, MAX_STATES, readSavesFile, type SavedGame, type SavesFile } from '../../src/app/saves-file.ts';
import { changesStamp, placeGame, waitingKey, type StateDiskRef, type StateKind, type StateRecord, type WaitingSave } from '../../src/app/saves-model.ts';
import { DISK_BYTES, SECTOR_BYTES, TRACK_BYTES, type TrackChange } from '../../src/emu/disk-changes.ts';
import { crc32Hex } from '../../src/shared/crc32.ts';
import { plainPng } from '../png.ts';
import { madeUpBytes } from './helpers.ts';

const NOW = new Date('2026-05-06T07:08:09.000Z');
const BLANK = 'b1a'.padEnd(64, '0');
const image = (number: number): string => number.toString(16).padStart(64, 'a');
const PNG = new Uint8Array(plainPng(20, 10, [9, 9, 9]));

const sectors = (track: number, seed: number): TrackChange => ({ track, form: 'sectors', bits: 0, data: madeUpBytes(TRACK_BYTES, seed) });

function disk(id: string, sha256: string, name = `${id}.adf`, blank = false): GameDisk {
  return { id, sha256, name, number: null, writeProtected: false, ...(blank ? { blank: true } : {}) };
}

function game(id: string, title: string, disks: GameDisk[]): StoredGame {
  return { id, title, groupKey: null, machine: 'a500', settings: DEFAULT_GAME_SETTINGS, disks, addedAt: NOW.toISOString(), lastPlayedAt: null };
}

function inDrive(drive: number, from: GameDisk): StateDiskRef {
  return { drive, diskId: from.id, sha256: from.sha256, crc32: '0badf00d', len: DISK_BYTES, name: from.name, blank: from.blank === true, stamp: '' };
}

function state(id: string, owner: string, kind: StateKind, disks: StateDiskRef[] = [], more: Partial<StateRecord> = {}): StateRecord {
  return {
    id,
    owner,
    kind,
    name: kind === 'slot' ? id : '',
    createdAt: NOW.toISOString(),
    formatVersion: 1,
    appVersion: '0.1.0',
    size: 40,
    sha256: `sha of ${id}`,
    preset: 'a500',
    drives: 4,
    rom: { sha1: 'c'.repeat(40), crc32: '01234567', len: 262_144, name: 'A made-up Kickstart' },
    disks,
    keys: [],
    picture: true,
    imported: false,
    ...more,
  };
}

/** The bytes of a state say which one it is. */
const bytesOf = (id: string): Uint8Array => new TextEncoder().encode(`the state ${id}`);

interface Library {
  games?: StoredGame[];
  states?: StateRecord[];
  waiting?: WaitingSave[];
  tracks?: Map<string, TrackChange[]>;
}

function facts({ games = [], states = [], waiting = [], tracks = new Map() }: Library, shas: ReadonlyMap<string, string> = new Map()): ExportFacts {
  const known = new Map([...shas, ...games.flatMap((entry) => entry.disks.map((own) => [own.id, own.sha256] as const))]);
  return {
    games,
    states,
    waiting,
    changes: [...tracks.keys()].map((diskId) => ({ diskId, sha256: known.get(diskId) ?? BLANK })),
    blankSha256: BLANK,
    unnamedDisk: (number) => `Disk ${number}`,
  };
}

async function exported(library: Library, shas?: ReadonlyMap<string, string>, more: Partial<ExportContent> = {}): Promise<{ file: SavesFile; states: number; disks: number; lost: number; bytes: number }> {
  const content: ExportContent = {
    tracks: async (own) => library.tracks?.get(own.id) ?? [],
    data: async (id) => bytesOf(id),
    picture: async () => PNG,
    ...more,
  };
  const made = await makeSavesFile(everythingToExport(facts(library, shas)), content, '0.1.0', NOW);
  assert.ok(made.data, 'nothing was exported');
  return { ...made, bytes: made.data.length, file: readSavesFile(made.data) };
}

/** What each state of a file has in its drives: the image, or the first byte of the save disk. */
function drivesOf(games: readonly SavedGame[]): Map<string, string[]> {
  const found = new Map<string, string[]>();
  for (const entry of games) {
    for (const saved of entry.states) {
      const key = new TextDecoder().decode(saved.data).replace('the state ', '');
      assert.ok(!found.has(key), `${key} is in the file twice`);
      found.set(
        key,
        saved.disks.map((wanted) => {
          const own = entry.disks.find((candidate) => candidate.key === wanted.key);
          assert.ok(own);
          return own.kind === 'image' ? (own.sha256 ?? '') : `save disk ${own.foreign ? 'of another game' : crc32Hex(own.tracks[0]?.data ?? new Uint8Array())}`;
        }),
      );
    }
  }
  return found;
}

test('a game with more disks and states than one entry holds is exported whole, and its import finds one game again', async () => {
  const disks = Array.from({ length: 70 }, (_, index) => disk(`d${index}`, image(index)));
  const saver = disk('saver', BLANK, 'Scores.adf', true);
  const other = game('g2', 'Moon Rally', [disk('m1', image(500))]);
  const big = game('g1', 'Lone Star', [...disks, saver]);
  const states = [
    // More slots than a game can have here: an import adds states beside those that are there.
    ...Array.from({ length: 130 }, (_, index) => state(`slot ${index}`, 'g1', 'slot', [inDrive(0, disks[index % 70]!), inDrive(1, saver)])),
    state('quick 1', 'g1', 'quick', [inDrive(0, disks[69]!)]),
    state('quick 2', 'g1', 'quick', [inDrive(0, disks[68]!), inDrive(1, other.disks[0]!)]),
    state('resume 1', 'g1', 'resume', [inDrive(0, disks[0]!)]),
    state('resume 2', 'g1', 'resume'),
    state('machine', 'machine', 'quick'),
  ];
  const tracks = new Map([
    ['d3', [sectors(4, 1)]],
    ['d66', [sectors(5, 2), { track: 6, form: 'bit-cells', bits: 0, data: new Uint8Array() } as TrackChange]],
    ['saver', [sectors(0, 3)]],
    ['m1', [sectors(9, 4)]],
  ]);
  const library = { games: [big, other], states, tracks };
  const { file, ...counts } = await exported(library);
  assert.deepEqual({ states: counts.states, disks: counts.disks, lost: counts.lost }, { states: 135, disks: 4, lost: 0 });

  // Every state once, with the disks it had.
  const drives = drivesOf(file.games);
  assert.equal(drives.size, 135);
  const save = `save disk ${crc32Hex(madeUpBytes(TRACK_BYTES, 3))}`;
  for (let index = 0; index < 130; index += 1) assert.deepEqual(drives.get(`slot ${index}`), [image(index % 70), save]);
  assert.deepEqual(drives.get('quick 2'), [image(68), image(500)]);
  for (const entry of file.games) assert.ok(entry.disks.length <= MAX_DISKS && entry.states.length <= MAX_STATES);
  // Every disk is listed, and the changed tracks of an image are there once.
  const lone = file.games.filter((entry) => entry.title === 'Lone Star');
  const listed = new Set(lone.flatMap((entry) => entry.disks.filter((own) => !own.foreign).map((own) => own.sha256)));
  assert.equal(listed.size, 71, '70 images, and the save disk');
  const changed = lone.flatMap((entry) => entry.disks.filter((own) => own.kind === 'image' && own.tracks.length > 0));
  assert.deepEqual(changed.map((own) => own.sha256).sort(), [image(3), image(66)].sort());
  // A track without a single bit cell comes back as one.
  assert.deepEqual(
    changed.find((own) => own.sha256 === image(66))?.tracks.map((track) => [track.track, track.form, track.bits]),
    [[5, 'sectors', 0], [6, 'bit-cells', 0]],
  );

  // Imported where it came from: everything is there already, entry after entry.
  const stamps = new Map([...tracks].map(([id, own]) => [id, changesStamp(own)]));
  for (const entry of file.games) {
    const shaped = { ...entry, states: entry.states.map((saved) => ({ ...saved, sha256: `sha of ${new TextDecoder().decode(saved.data).replace('the state ', '')}` })) };
    const placed = placeGame(shaped, { games: library.games, stamps, inDrives: new Set(), states }, () => assert.fail('something was added'), 'imported');
    assert.equal(placed.gameId, entry.title === 'Lone Star' ? 'g1' : entry.title === null ? null : 'g2');
    assert.ok(placed.disks.every(({ outcome }) => outcome === 'identical' || outcome === 'nothing'));
    assert.ok(placed.states.every(({ outcome }) => outcome === 'identical'));
  }

  // Imported where nothing is: the save disk that several entries repeat waits once.
  const waiting = new Map<string, string>();
  let ids = 0;
  const kept: string[] = [];
  for (const entry of lone) {
    const placed = placeGame({ ...entry, states: [] }, { games: [], stamps: new Map(), inDrives: new Set(), states: [], waiting }, () => `new ${(ids += 1)}`, 'imported');
    placed.disks.forEach((place, index) => {
      const own = entry.disks[index]!;
      if (place.outcome !== 'waiting') return;
      waiting.set(waitingKey(entry.title, own, changesStamp(own.tracks)), place.diskId);
      kept.push(own.name);
    });
  }
  assert.deepEqual(kept.sort(), ['Scores.adf', 'd3.adf', 'd66.adf']);
});

test('a game within the limits is one entry, as before', () => {
  const small: SavedGame = {
    title: 'Pair',
    disks: Array.from({ length: MAX_DISKS }, (_, index) => ({ key: `d${index + 1}`, name: 'x.adf', kind: 'image', sha256: image(index), foreign: false, tracks: [] })),
    states: [],
  };
  assert.deepEqual(splitGame(small), [small]);
});

test('every leftover of a removed game is exported: each save disk by itself, and each disk of one image', async () => {
  const saveDisks = ['left 1', 'left 2', 'left 3'].map((id) => disk(id, BLANK, id, true));
  const states = [
    // The game is gone, and its state still has the save disk.
    state('orphan', 'gone', 'slot', [inDrive(0, disk('was', image(7))), inDrive(1, saveDisks[1]!)]),
  ];
  const tracks = new Map([
    ['left 1', [sectors(0, 11)]],
    ['left 2', [sectors(0, 12)]],
    ['left 3', [sectors(0, 13)]],
    // Two games had the same image, and both were removed.
    ['image 1', [sectors(3, 14)]],
    ['image 2', [sectors(3, 15)]],
  ]);
  const shas = new Map([['image 1', image(8)], ['image 2', image(8)]]);
  const { file, disks } = await exported({ states, tracks }, shas);
  assert.equal(disks, 5);
  const all = file.games.flatMap((entry) => entry.disks.filter((own) => !own.foreign));
  const firstBytes = (kind: string): string[] => all.filter((own) => own.kind === kind && own.tracks.length > 0).map((own) => crc32Hex(own.tracks[0]!.data)).sort();
  assert.deepEqual(firstBytes('save-disk'), [11, 12, 13].map((seed) => crc32Hex(madeUpBytes(TRACK_BYTES, seed))).sort());
  assert.deepEqual(firstBytes('image'), [14, 15].map((seed) => crc32Hex(madeUpBytes(TRACK_BYTES, seed))).sort());
  assert.deepEqual(drivesOf(file.games).get('orphan'), [image(7), `save disk ${crc32Hex(madeUpBytes(TRACK_BYTES, 12))}`]);
});

test('saves that wait for their game are exported with what they need', async () => {
  const needs = [image(1), image(2)];
  const base = { importedAt: NOW.toISOString(), title: 'Pair', needs, stateId: null, diskId: null, sha256: null };
  const waiting: WaitingSave[] = [
    { ...base, id: 'w1', kind: 'changes', diskId: 'c1', sha256: image(2), name: 'Two.adf' },
    { ...base, id: 'w2', kind: 'save-disk', diskId: 'c2', name: 'Save disk.adf' },
    { ...base, id: 'w3', kind: 'state', stateId: 's1', name: 'Slot 1' },
    { ...base, id: 'w4', kind: 'state', stateId: 's2', name: 'Resume point' },
    { ...base, id: 'w5', kind: 'state', stateId: 's3', name: 'Resume point' },
  ];
  const on = [inDrive(0, disk('c1', image(2))), inDrive(1, disk('c2', BLANK, 'Save disk.adf', true))];
  const states = [state('s1', 'waiting:w3', 'slot', on), state('s2', 'waiting:w4', 'resume', on), state('s3', 'waiting:w5', 'resume')];
  const { file } = await exported({ waiting, states, tracks: new Map([['c1', [sectors(1, 21)]], ['c2', [sectors(0, 22)]]]) });
  const drives = drivesOf(file.games);
  assert.deepEqual([...drives.keys()].sort(), ['s1', 's2', 's3']);
  assert.deepEqual(drives.get('s2'), [image(2), `save disk ${crc32Hex(madeUpBytes(TRACK_BYTES, 22))}`]);
  for (const entry of file.games) assert.deepEqual(entry.disks.flatMap((own) => (own.kind === 'image' ? [own.sha256] : [])).sort(), needs);
});

test('values that the format has no room for are cut, and a state without content is counted', async () => {
  const long = 'x'.repeat(5000);
  const own = disk('d1', image(1), `${long}.adf`);
  const states = [
    state('kept', 'g1', 'slot', [{ ...inDrive(0, own), stamp: 'odd' }], { name: long, preset: long, appVersion: long, createdAt: 'long ago', rom: { sha1: '', crc32: '01234567', len: 1, name: long } }),
    state('gone', 'g1', 'slot'),
    state('empty', 'g1', 'slot'),
  ];
  const { file, lost } = await exported({ games: [game('g1', long, [own])], states }, undefined, {
    data: async (id) => (id === 'gone' ? null : id === 'empty' ? new Uint8Array() : bytesOf(id)),
    // A picture that no import takes is not worth the whole file.
    picture: async () => new Uint8Array(plainPng(3000, 1, [0, 0, 0])),
  });
  assert.equal(lost, 2);
  const kept = file.games[0]?.states[0];
  assert.equal(file.games[0]?.states.length, 1);
  assert.equal(kept?.picture, null);
  assert.equal(kept?.name.length, 120);
  assert.equal(kept?.disks[0]?.stamp, null);

  const content: ExportContent = { tracks: async () => [], data: async () => null, picture: async () => null };
  assert.deepEqual(await makeSavesFile(everythingToExport(facts({ states: [state('gone', 'machine', 'slot')] })), content, '0.1.0', NOW), { data: null, games: 0, states: 0, disks: 0, lost: 1 });
});

test('sectors of a disk of a game stay the only ones in the file', async () => {
  // The first entry of a split game holds the changed sectors, and no other entry repeats them.
  const disks = Array.from({ length: 2 }, (_, index) => disk(`d${index}`, image(index)));
  const states = Array.from({ length: MAX_STATES + 5 }, (_, index) => state(`s${index}`, 'g1', 'slot', [inDrive(0, disks[0]!)]));
  const some: TrackChange = { track: 2, form: 'sectors', bits: 0, data: new Uint8Array(TRACK_BYTES).fill(7, 0, SECTOR_BYTES), known: 1 };
  const { file } = await exported({ games: [game('g1', 'Pair', disks)], states, tracks: new Map([['d0', [some]]]) });
  assert.deepEqual(file.games.map((entry) => [entry.states.length, entry.disks.map((own) => own.tracks.length)]), [[MAX_STATES, [1, 0]], [5, [0, 0]]]);
});
