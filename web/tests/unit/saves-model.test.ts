// The decisions about saved states that need no browser: how slots are
// named and ordered, what a load does to the stored changes of a disk,
// where a state finds its disks, and how imported saves find their games.
// Every name and checksum here is made up.

import assert from 'node:assert/strict';
import { test } from 'node:test';

import { DEFAULT_GAME_SETTINGS, type GameDisk, type StoredGame } from '../../src/app/library-model.ts';
import {
  adoptOwner,
  changesStamp,
  cleanSlotName,
  demoteDuplicates,
  freeDiskName,
  gameImages,
  MACHINE_OWNER,
  matchGame,
  nextSlotName,
  keepSaveDisks,
  orderStates,
  placeGame,
  reconcileDisk,
  resolveStateDisk,
  settleWaiting,
  singleState,
  willChangeDisk,
  type IncomingDisk,
  type IncomingGame,
  type LibraryFacts,
  type StateDiskRef,
  type StateKind,
  type StateRecord,
  type WaitingSave,
} from '../../src/app/saves-model.ts';
import { TRACK_BYTES, type TrackChange } from '../../src/emu/disk-changes.ts';
import { diskBytes } from '../disks.ts';
import { madeUpBytes } from './helpers.ts';

const SHA = { a: 'a'.repeat(64), b: 'b'.repeat(64), c: 'c'.repeat(64), blank: '0'.repeat(64) };

function sectors(track: number, seed: number): TrackChange {
  return { track, form: 'sectors', bits: 0, data: madeUpBytes(TRACK_BYTES, seed) };
}

function bitCells(track: number, bits: number, seed: number): TrackChange {
  return { track, form: 'bit-cells', bits, data: madeUpBytes(Math.ceil(bits / 8), seed) };
}

function disk(id: string, sha256: string, name = `${id}.adf`, blank = false): GameDisk {
  return { id, sha256, name, number: null, writeProtected: false, ...(blank ? { blank: true } : {}) };
}

function game(id: string, title: string, disks: GameDisk[]): StoredGame {
  return { id, title, groupKey: null, machine: 'a500', settings: DEFAULT_GAME_SETTINGS, disks, addedAt: '2026-01-01T00:00:00.000Z', lastPlayedAt: null };
}

function record(id: string, owner: string, kind: StateKind, createdAt: string, name = '', more: Partial<StateRecord> = {}): StateRecord {
  return {
    id,
    owner,
    kind,
    name,
    createdAt,
    formatVersion: 1,
    appVersion: '0.0.0',
    size: 100,
    sha256: `sha-${id}`,
    preset: 'a500',
    drives: 1,
    rom: { sha1: 'r'.repeat(40), crc32: '00000000', len: 262_144, name: 'A made-up Kickstart' },
    disks: [],
    keys: [],
    picture: false,
    imported: false,
    ...more,
  };
}

function wanted(drive: number, diskId: string | null, sha256: string, blank = false): StateDiskRef {
  return { drive, diskId, sha256, crc32: '00000000', len: 901_120, name: 'A disk.adf', blank, stamp: null };
}

/** Identities that count up. */
function ids(): () => string {
  let next = 1;
  return () => `new-${next++}`;
}

function facts(games: StoredGame[], more: Partial<LibraryFacts> = {}): LibraryFacts {
  return { games, stamps: new Map(), inDrives: new Set(), states: [], ...more };
}

function incomingDisk(key: string, sha256: string | null, tracks: TrackChange[] = [], more: Partial<IncomingDisk> = {}): IncomingDisk {
  return { key, name: `${key}.adf`, kind: sha256 === null ? 'save-disk' : 'image', sha256, foreign: false, tracks, ...more };
}

// ---------------------------------------------------------------------------
// Slots (requirement SAVE-2)

test('a new slot gets the smallest number that is free', () => {
  const name = (number: number): string => `Slot ${number}`;
  assert.equal(nextSlotName([], name), 'Slot 1');
  assert.equal(nextSlotName(['Slot 1', 'Slot 2'], name), 'Slot 3');
  assert.equal(nextSlotName(['Slot 2', ' Slot 1 ', 'Before the boss'], name), 'Slot 3');
  assert.equal(nextSlotName(['Slot 1', 'Slot 3'], name), 'Slot 2', 'a gap is filled');
  assert.equal(nextSlotName(['slot 1'], name), 'Slot 1', 'another name is another name');
});

test('the name of a slot is tidied, and cannot be empty', () => {
  assert.equal(cleanSlotName('  Before   the\tboss \n'), 'Before the boss');
  assert.equal(cleanSlotName(''), null);
  assert.equal(cleanSlotName(' \n\t '), null);
  assert.equal(cleanSlotName('x'.repeat(80))?.length, 60);
  assert.equal(cleanSlotName(`${'x'.repeat(59)} y`), 'x'.repeat(59), 'no space is left at the end');
});

test('states are listed with the resume point first, then the quick save, then the slots, newest first', () => {
  const records = [
    record('s1', 'g1', 'slot', '2026-02-01T10:00:00.000Z', 'Slot 1'),
    record('q', 'g1', 'quick', '2026-01-01T10:00:00.000Z'),
    record('s3', 'g1', 'slot', '2026-02-03T10:00:00.000Z', 'Slot 3'),
    record('other', 'g2', 'slot', '2026-02-05T10:00:00.000Z', 'Elsewhere'),
    record('r', 'g1', 'resume', '2025-12-01T10:00:00.000Z'),
    record('s2b', 'g1', 'slot', '2026-02-02T10:00:00.000Z', 'B'),
    record('s2a', 'g1', 'slot', '2026-02-02T10:00:00.000Z', 'A'),
  ];
  assert.deepEqual(
    orderStates(records, 'g1').map((entry) => entry.id),
    ['r', 'q', 's3', 's2a', 's2b', 's1'],
  );
  assert.deepEqual(orderStates(records, 'g2').map((entry) => entry.id), ['other']);
  assert.deepEqual(orderStates(records, MACHINE_OWNER), []);
  assert.equal(singleState(records, 'g1', 'quick')?.id, 'q');
  assert.equal(singleState(records, 'g1', 'resume')?.id, 'r');
  assert.equal(singleState(records, 'g2', 'resume'), null);
});

test('an owner keeps one quick save and one resume point: the newest; older ones become slots', () => {
  const records = [
    record('q-old', 'g1', 'quick', '2026-01-01T10:00:00.000Z'),
    record('q-new', 'g1', 'quick', '2026-01-02T10:00:00.000Z'),
    record('r-new', 'g1', 'resume', '2026-01-05T10:00:00.000Z'),
    record('r-old', 'g1', 'resume', '2026-01-04T10:00:00.000Z'),
    record('q-other', 'g2', 'quick', '2025-01-01T10:00:00.000Z'),
    record('slot', 'g1', 'slot', '2026-01-03T10:00:00.000Z', 'Slot 1'),
  ];
  const changed = demoteDuplicates(records, (kind) => `Earlier ${kind}`);
  assert.deepEqual(
    changed.map((entry) => [entry.id, entry.kind, entry.name]).sort(),
    [
      ['q-old', 'slot', 'Earlier quick'],
      ['r-old', 'slot', 'Earlier resume'],
    ],
  );
  assert.deepEqual(demoteDuplicates([records[1]!, records[2]!, records[4]!], () => ''), []);
});

// ---------------------------------------------------------------------------
// The rule for stored disk changes after a load

test('the stamp of stored changes tells equal tracks from different ones', () => {
  assert.equal(changesStamp([]), '');
  const a = [sectors(3, 1), bitCells(9, 100_000, 2)];
  assert.match(changesStamp(a), /^2:[0-9a-f]{8}$/);
  assert.equal(changesStamp(a), changesStamp([a[1]!, a[0]!]), 'the order does not matter');
  assert.equal(changesStamp([sectors(3, 9), ...a]), changesStamp(a), 'of two changes to a track the last counts');
  assert.notEqual(changesStamp(a), changesStamp([sectors(3, 1)]));
  assert.notEqual(changesStamp(a), changesStamp([sectors(4, 1), a[1]!]), 'another track');
  assert.notEqual(changesStamp(a), changesStamp([sectors(3, 7), a[1]!]), 'other content');
  assert.notEqual(changesStamp([bitCells(9, 100_000, 2)]), changesStamp([bitCells(9, 99_999, 2)]), 'another length in bit cells');
  const asCells: TrackChange = { track: 3, form: 'bit-cells', bits: TRACK_BYTES * 8, data: madeUpBytes(TRACK_BYTES, 1) };
  assert.notEqual(changesStamp([sectors(3, 1)]), changesStamp([asCells]), 'another form');
});

test('after a load the stored changes of a disk are the tracks the state carries', () => {
  const original = diskBytes(5);
  const stored = [sectors(1, 10), sectors(2, 11), bitCells(3, 100_000, 12)];

  // The state carries the same: nothing is replaced.
  const same = reconcileDisk(original, stored, [stored[2]!, stored[0]!, stored[1]!]);
  assert.deepEqual([same.replace, same.differing, same.tracks.map((change) => change.track)], [false, 0, [1, 2, 3]]);

  // The state is older: track 2 was not written yet, track 1 held something else, and track 7 was written and later put back.
  const older = [sectors(1, 20), bitCells(3, 100_000, 12), sectors(7, 21)];
  const result = reconcileDisk(original, stored, older);
  assert.equal(result.replace, true);
  assert.deepEqual(result.tracks.map((change) => change.track), [1, 3, 7]);
  assert.equal(result.differing, 3, 'track 1 differs, track 2 goes, track 7 comes');
  assert.deepEqual(Array.from(result.tracks[0]!.data), Array.from(madeUpBytes(TRACK_BYTES, 20)));

  // The state carries nothing: the disk is the imported image again.
  assert.deepEqual(reconcileDisk(original, stored, []), { replace: true, tracks: [], differing: 3 });
  assert.deepEqual(reconcileDisk(original, [], []), { replace: false, tracks: [], differing: 0 });
  // Nothing was stored, and the state carries tracks.
  assert.equal(reconcileDisk(original, [], older).differing, 3);

  // A track of sectors that equals the imported image is no change, and is not stored.
  const asImported: TrackChange = { track: 4, form: 'sectors', bits: 0, data: original.slice(4 * TRACK_BYTES, 5 * TRACK_BYTES) };
  const back = reconcileDisk(original, [sectors(4, 30)], [asImported]);
  assert.deepEqual([back.replace, back.tracks.length, back.differing], [true, 0, 1]);
  assert.deepEqual(reconcileDisk(original, [], [asImported]), { replace: false, tracks: [], differing: 0 });
  // Without the image at hand the track is kept as it came.
  assert.equal(reconcileDisk(null, [], [asImported]).tracks.length, 1);

  // The same bytes in another form, or of another length, are another track.
  assert.equal(reconcileDisk(original, [bitCells(3, 100_000, 12)], [bitCells(3, 99_999, 12)]).differing, 1);
});

test('a load asks first exactly when it would change what is stored for a disk', () => {
  const now = changesStamp([sectors(1, 1)]);
  assert.equal(willChangeDisk(now, now), false, 'the disk is as it was when the state was saved');
  assert.equal(willChangeDisk('', ''), false);
  assert.equal(willChangeDisk('', now), true, 'the game has written since');
  assert.equal(willChangeDisk(now, ''), true, 'the disk was restored since');
  assert.equal(willChangeDisk(now, changesStamp([sectors(1, 2)])), true);
  // An imported state does not say what its disk held: any stored change counts.
  assert.equal(willChangeDisk(null, now), true);
  assert.equal(willChangeDisk(null, ''), false);
});

// ---------------------------------------------------------------------------
// The disks of a state (requirement SAVE-4)

test('a state finds its disk by identity, then by image, first in its own game', () => {
  const games = [
    game('g1', 'One', [disk('d1', SHA.a), disk('d2', SHA.b), disk('save', SHA.blank, 'Save disk.adf', true)]),
    game('g2', 'Two', [disk('d3', SHA.a), disk('d4', SHA.c)]),
  ];
  assert.equal(resolveStateDisk(games, 'g1', wanted(0, 'd1', SHA.a))?.disk.id, 'd1');
  // The very disk moved to another game: still that disk.
  assert.equal(resolveStateDisk(games, 'g1', wanted(0, 'd3', SHA.a))?.disk.id, 'd3');
  // The disk is gone (the game was removed and imported again): the same image, in the state's game first.
  assert.equal(resolveStateDisk(games, 'g1', wanted(0, 'gone', SHA.a))?.disk.id, 'd1');
  assert.equal(resolveStateDisk(games, 'g2', wanted(0, 'gone', SHA.a))?.disk.id, 'd3');
  assert.equal(resolveStateDisk(games, 'g9', wanted(0, null, SHA.c))?.game.id, 'g2');
  // An identity whose image changed is not that disk.
  assert.equal(resolveStateDisk(games, 'g1', wanted(0, 'd2', SHA.c))?.disk.id, 'd4');
  // Not in the library.
  assert.equal(resolveStateDisk(games, 'g1', wanted(0, 'd9', 'f'.repeat(64))), null);
  // A blank disk is only ever itself: another blank disk has other content.
  assert.equal(resolveStateDisk(games, 'g1', wanted(1, 'save', SHA.blank, true))?.disk.id, 'save');
  assert.equal(resolveStateDisk(games, 'g1', wanted(1, 'another', SHA.blank, true)), null);
  // And an imported image of zeroes is not a save disk.
  assert.equal(resolveStateDisk(games, 'g1', wanted(1, 'gone', SHA.blank, false)), null);
});

// ---------------------------------------------------------------------------
// Import (requirement DATA-5)

test('an incoming game is matched by the checksums of its images, never by its title alone', () => {
  const games = [
    game('g1', 'One', [disk('d1', SHA.a), disk('d2', SHA.b)]),
    game('g2', 'Two', [disk('d3', SHA.a)]),
    game('g3', 'Blank', [disk('z', SHA.blank, 'Save disk.adf', true)]),
  ];
  assert.equal(matchGame(games, [SHA.a, SHA.b], 'Whatever')?.id, 'g1', 'the game that holds every image');
  assert.equal(matchGame(games, [SHA.a], 'Whatever')?.id, 'g2', 'of several, the one with the fewest disks');
  assert.equal(matchGame(games, [SHA.a], 'One')?.id, 'g1', 'of several, the one with the title');
  assert.equal(matchGame(games, [SHA.c], 'One'), null, 'a title is not enough');
  assert.equal(matchGame(games, [SHA.a, SHA.c], 'One'), null);
  assert.equal(matchGame(games, [], 'One'), null, 'without an image nothing is matched');
  assert.equal(matchGame(games, [SHA.blank], 'Blank'), null, 'a blank disk is no image of a game');

  const incoming: IncomingGame = {
    title: 'x',
    disks: [incomingDisk('d1', SHA.a), incomingDisk('d2', null), incomingDisk('f3', SHA.c, [], { foreign: true })],
    states: [],
  };
  assert.deepEqual(gameImages(incoming), [SHA.a], 'save disks and other games’ disks do not say which game it is');
});

test('a name that is taken gets a mark, and a number if need be', () => {
  assert.equal(freeDiskName([], 'Save disk.adf', 'imported'), 'Save disk.adf');
  assert.equal(freeDiskName(['Save disk.adf'], 'Save disk.adf', 'imported'), 'Save disk (imported).adf');
  assert.equal(freeDiskName(['Save disk.adf', 'Save disk (imported).adf'], 'Save disk.adf', 'imported'), 'Save disk (imported 2).adf');
  assert.equal(freeDiskName(['Disk'], 'Disk', 'imported'), 'Disk (imported)');
  assert.equal(freeDiskName(['GAME.ADF'], 'GAME.ADF', 'imported'), 'GAME (imported).ADF');
});

test('imported saves go to the game with the same images; nothing is overwritten and nothing is stored twice', () => {
  const games = [game('g1', 'One', [disk('d1', SHA.a), disk('d2', SHA.b), disk('s1', SHA.blank, 'Save disk.adf', true)])];
  const written = [sectors(5, 1)];
  const others = [sectors(5, 2)];
  const saveTracks = [sectors(0, 3)];
  const incoming: IncomingGame = {
    title: 'Another title for the same game',
    disks: [
      incomingDisk('d1', SHA.a, written),
      incomingDisk('d2', SHA.b, written),
      incomingDisk('d3', null, saveTracks, { name: 'Save disk.adf' }),
      incomingDisk('d4', null, [sectors(0, 4)], { name: 'Scores.adf' }),
    ],
    states: [
      { kind: 'resume', name: '', sha256: 'state-1', disks: [{ drive: 0, key: 'd1' }] },
      { kind: 'quick', name: '', sha256: 'state-2', disks: [{ drive: 0, key: 'd2' }] },
      { kind: 'slot', name: 'Slot 1', sha256: 'state-3', disks: [{ drive: 0, key: 'd4' }] },
      { kind: 'slot', name: 'Slot 2', sha256: 'state-known', disks: [] },
      { kind: 'slot', name: 'Slot 2 again', sha256: 'state-3', disks: [] },
    ],
  };
  const library = facts(games, {
    // d1 has nothing stored; d2 has other changes; the save disk holds the same as the incoming one.
    stamps: new Map([
      ['d2', changesStamp(others)],
      ['s1', changesStamp(saveTracks)],
    ]),
    states: [
      { id: 'q', owner: 'g1', kind: 'quick', sha256: 'another-quick' },
      { id: 'k', owner: 'g1', kind: 'slot', sha256: 'state-known' },
      { id: 'elsewhere', owner: 'g2', kind: 'resume', sha256: 'state-1' },
    ],
  });
  const placed = placeGame(incoming, library, ids(), 'imported');
  assert.equal(placed.gameId, 'g1');
  assert.deepEqual(placed.disks, [
    // The game's disk had no changes: it takes the tracks.
    { outcome: 'attached', diskId: 'd1', sha256: SHA.a },
    // The game's disk has other changes: both are kept.
    { outcome: 'beside', diskId: 'new-1', sha256: SHA.b, name: 'd2 (imported).adf', gameId: 'g1' },
    // The same save disk is there already.
    { outcome: 'identical', diskId: 's1' },
    // A save disk the game does not have.
    { outcome: 'added', diskId: 'new-2', name: 'Scores.adf', gameId: 'g1' },
  ]);
  assert.deepEqual(placed.states, [
    { outcome: 'attached', owner: 'g1', kind: 'resume' },
    // The game has a quick save of its own: the imported one stands beside it.
    { outcome: 'beside', owner: 'g1' },
    { outcome: 'attached', owner: 'g1', kind: 'slot' },
    { outcome: 'identical' },
    // The same state twice in one file.
    { outcome: 'identical' },
  ]);
  assert.deepEqual([...placed.diskIds], [['d1', 'd1'], ['d2', 'new-1'], ['d3', 's1'], ['d4', 'new-2']]);

  // The same file once more, into the library as it is after the first import: nothing is added.
  const after = facts(
    [game('g1', 'One', [...games[0]!.disks, disk('new-1', SHA.b, 'd2 (imported).adf'), disk('new-2', SHA.blank, 'Scores.adf', true)])],
    {
      stamps: new Map([
        ['d1', changesStamp(written)],
        ['d2', changesStamp(others)],
        ['new-1', changesStamp(written)],
        ['s1', changesStamp(saveTracks)],
        ['new-2', changesStamp([sectors(0, 4)])],
      ]),
      states: [...library.states, { id: 'i1', owner: 'g1', kind: 'resume', sha256: 'state-1' }, { id: 'i2', owner: 'g1', kind: 'slot', sha256: 'state-2' }, { id: 'i3', owner: 'g1', kind: 'slot', sha256: 'state-3' }],
    },
  );
  const again = placeGame(incoming, after, ids(), 'imported');
  assert.deepEqual(again.disks.map((entry) => entry.outcome), ['identical', 'identical', 'identical', 'identical']);
  assert.deepEqual(again.states.map((entry) => entry.outcome), ['identical', 'identical', 'identical', 'identical', 'identical']);
  assert.deepEqual([...again.diskIds], [['d1', 'd1'], ['d2', 'new-1'], ['d3', 's1'], ['d4', 'new-2']]);
});

test('a disk that is in a drive is not changed under the machine: the imported tracks stand beside it', () => {
  const games = [game('g1', 'One', [disk('d1', SHA.a)])];
  const incoming: IncomingGame = { title: 'One', disks: [incomingDisk('d1', SHA.a, [sectors(5, 1)])], states: [] };
  const placed = placeGame(incoming, facts(games, { inDrives: new Set(['d1']) }), ids(), 'imported');
  assert.deepEqual(placed.disks, [{ outcome: 'beside', diskId: 'new-1', sha256: SHA.a, name: 'd1 (imported).adf', gameId: 'g1' }]);
});

test('two disks of one image never land on the same disk of the library', () => {
  const [first, second] = [[sectors(5, 1)], [sectors(5, 2)]];
  const incoming: IncomingGame = { title: 'One', disks: [incomingDisk('d1', SHA.a, first), incomingDisk('d2', SHA.a, second)], states: [] };
  // One disk in the library: it takes the first set of tracks, and the second stands beside it.
  const placed = placeGame(incoming, facts([game('g1', 'One', [disk('d1', SHA.a)])]), ids(), 'imported');
  assert.deepEqual(placed.disks, [
    { outcome: 'attached', diskId: 'd1', sha256: SHA.a },
    { outcome: 'beside', diskId: 'new-1', sha256: SHA.a, name: 'd2.adf', gameId: 'g1' },
  ]);
  // Two disks in the library: each takes one.
  const two = placeGame(incoming, facts([game('g1', 'One', [disk('d1', SHA.a), disk('d2', SHA.a)])]), ids(), 'imported');
  assert.deepEqual([...two.diskIds], [['d1', 'd1'], ['d2', 'd2']]);

  // The next game of the same file goes to the same game of the library: it is told what the disks hold now.
  assert.deepEqual([...placed.stamps], [['d1', changesStamp(first)], ['new-1', changesStamp(second)]]);
  const after = [game('g1', 'One', [disk('d1', SHA.a), disk('new-1', SHA.a, 'd2.adf')])];
  const third: IncomingGame = { title: 'One', disks: [incomingDisk('d1', SHA.a, [sectors(5, 3)]), incomingDisk('d2', SHA.a, second)], states: [] };
  const next = placeGame(third, facts(after, { stamps: placed.stamps }), ids(), 'imported');
  assert.deepEqual(next.disks.map((entry) => entry.outcome), ['beside', 'identical']);
});

test('a game disk without changes brings nothing, and a foreign disk is found where it is', () => {
  const games = [game('g1', 'One', [disk('d1', SHA.a)]), game('g2', 'Two', [disk('d9', SHA.c)])];
  const incoming: IncomingGame = {
    title: 'One',
    disks: [incomingDisk('d1', SHA.a), incomingDisk('f2', SHA.c, [], { foreign: true }), incomingDisk('f3', SHA.b, [], { foreign: true })],
    states: [{ kind: 'slot', name: 'Slot 1', sha256: 's', disks: [{ drive: 0, key: 'd1' }, { drive: 1, key: 'f2' }] }],
  };
  const placed = placeGame(incoming, facts(games), ids(), 'imported');
  assert.equal(placed.gameId, 'g1');
  assert.deepEqual(placed.disks.map((entry) => entry.outcome), ['nothing', 'nothing', 'nothing']);
  assert.deepEqual([...placed.diskIds], [['d1', 'd1'], ['f2', 'd9']]);
  assert.deepEqual(placed.states, [{ outcome: 'attached', owner: 'g1', kind: 'slot' }]);
});

test('saves of a game that is not in the library wait; states of the machine without a game need none', () => {
  const games = [game('g2', 'Two', [disk('d9', SHA.c)])];
  const incoming: IncomingGame = {
    title: 'One',
    disks: [incomingDisk('d1', SHA.a, [sectors(5, 1)]), incomingDisk('d2', SHA.b), incomingDisk('d3', null, [sectors(0, 2)])],
    states: [{ kind: 'resume', name: '', sha256: 's', disks: [{ drive: 0, key: 'd1' }] }],
  };
  const placed = placeGame(incoming, facts(games), ids(), 'imported');
  assert.equal(placed.gameId, null);
  assert.deepEqual(placed.disks, [{ outcome: 'waiting', diskId: 'new-1' }, { outcome: 'nothing' }, { outcome: 'waiting', diskId: 'new-2' }]);
  assert.deepEqual(placed.states, [{ outcome: 'waiting' }]);

  const machine: IncomingGame = {
    title: null,
    disks: [],
    states: [
      { kind: 'quick', name: '', sha256: 'm1', disks: [] },
      { kind: 'slot', name: 'Slot 1', sha256: 'm2', disks: [] },
    ],
  };
  const own = placeGame(machine, facts(games, { states: [{ id: 'x', owner: MACHINE_OWNER, kind: 'quick', sha256: 'another' }] }), ids(), 'imported');
  assert.equal(own.gameId, null);
  assert.deepEqual(own.states, [
    { outcome: 'beside', owner: MACHINE_OWNER },
    { outcome: 'attached', owner: MACHINE_OWNER, kind: 'slot' },
  ]);
});

test('the save disks of a removed game wait for it, and come back as they were', () => {
  const saver: GameDisk = { ...disk('s1', SHA.blank, 'Scores.adf', true), writeProtected: true, formatted: { name: 'Scores', at: '2026-01-01T00:00:00.000Z' } };
  const empty: GameDisk = { ...disk('s2', SHA.blank, 'Empty.adf', true), formatted: { name: 'Empty', at: '2026-01-02T00:00:00.000Z' } };
  const removed = game('g1', 'One', [disk('d1', SHA.a), disk('d2', SHA.b), saver, empty, disk('s3', SHA.blank, 'Never used.adf', true)]);
  const changes = [
    { diskId: 'd1', updatedAt: '2026-01-03T00:00:00.000Z' },
    { diskId: 's1', updatedAt: '2026-01-03T00:00:00.000Z' },
    { diskId: 's2', updatedAt: '2026-01-02T00:00:00.000Z' },
  ];
  const { kept, empty: gone } = keepSaveDisks(removed, changes, ids(), new Date('2026-01-04T00:00:00Z'));
  assert.deepEqual(gone, ['s2'], 'nothing was saved on a disk that was only formatted');
  assert.deepEqual(kept.map((entry) => [entry.kind, entry.diskId, entry.title, entry.needs]), [['save-disk', 's1', 'One', [SHA.a, SHA.b]]]);

  const back = game('g9', 'One again', [disk('d1', SHA.a), disk('new', SHA.b)]);
  assert.deepEqual(settleWaiting(kept, [back], () => [], SHA.blank, 'imported'), [{ waiting: kept[0], step: 'add-disk', gameId: 'g9', disk: saver }]);
});

test('waiting saves go to their game once the library holds it', () => {
  const waiting: WaitingSave[] = [
    { id: 'w1', importedAt: 't', title: 'One', needs: [SHA.a, SHA.b], kind: 'changes', stateId: null, diskId: 'kept-1', sha256: SHA.a, name: 'One (Disk 1).adf' },
    { id: 'w2', importedAt: 't', title: 'One', needs: [SHA.a, SHA.b], kind: 'save-disk', stateId: null, diskId: 'kept-2', sha256: null, name: 'Save disk.adf' },
    { id: 'w3', importedAt: 't', title: 'One', needs: [SHA.a, SHA.b], kind: 'state', stateId: 'state-1', diskId: null, sha256: null, name: 'Resume point' },
    { id: 'w4', importedAt: 't', title: 'Three', needs: [SHA.c], kind: 'state', stateId: 'state-2', diskId: null, sha256: null, name: 'Slot 1' },
  ];
  const stateDisks = (stateId: string): StateDiskRef[] => (stateId === 'state-1' ? [wanted(0, 'kept-1', SHA.a), wanted(1, 'kept-2', SHA.blank, true)] : [wanted(0, null, SHA.c)]);

  // The game is not there: everything goes on waiting.
  assert.deepEqual(settleWaiting(waiting, [game('g2', 'Two', [disk('x', 'f'.repeat(64))])], stateDisks, SHA.blank, 'imported'), []);
  // Half of the game is not the game.
  assert.deepEqual(
    settleWaiting(waiting, [game('g1', 'One', [disk('d2', SHA.b)])], stateDisks, SHA.blank, 'imported').map((step) => step.waiting.id),
    [],
  );

  // The game was imported. The library gave its first disk the identity of the tracks that waited.
  const games = [game('g1', 'One', [disk('kept-1', SHA.a, 'One (Disk 1).adf'), disk('d2', SHA.b, 'Save disk.adf')])];
  const steps = settleWaiting(waiting, games, stateDisks, SHA.blank, 'imported');
  assert.deepEqual(steps, [
    { waiting: waiting[0], step: 'done' },
    {
      waiting: waiting[1],
      step: 'add-disk',
      gameId: 'g1',
      // The name is taken by a disk of the game: the save disk is marked.
      disk: { id: 'kept-2', sha256: SHA.blank, name: 'Save disk (imported).adf', number: null, writeProtected: false, blank: true },
    },
    { waiting: waiting[2], step: 'attach-state', gameId: 'g1' },
  ]);

  // Tracks whose image is in a game, but under another identity, become a disk beside it.
  const beside = settleWaiting([waiting[0]!], [game('g1', 'One', [disk('d1', SHA.a, 'One (Disk 1).adf')])], stateDisks, SHA.blank, 'imported');
  assert.deepEqual(beside, [
    { waiting: waiting[0], step: 'add-disk', gameId: 'g1', disk: { id: 'kept-1', sha256: SHA.a, name: 'One (Disk 1) (imported).adf', number: null, writeProtected: false } },
  ]);

  // A state that names no image of a game goes where its save disk went.
  const only: WaitingSave[] = [
    { ...waiting[1]!, needs: [SHA.a] },
    { id: 'w5', importedAt: 't', title: 'One', needs: [], kind: 'state', stateId: 'state-3', diskId: null, sha256: null, name: 'Slot 1' },
  ];
  const followed = settleWaiting(only, [game('g1', 'One', [disk('d1', SHA.a)])], () => [wanted(0, 'kept-2', SHA.blank, true)], SHA.blank, 'imported');
  assert.deepEqual(followed.map((step) => [step.waiting.id, step.step]), [['w2', 'add-disk'], ['w5', 'attach-state']]);
});

test('states whose game is gone go to the game that holds their disks', () => {
  const games = [game('g1', 'One', [disk('d1', SHA.a), disk('d2', SHA.b)]), game('g2', 'Two', [disk('d3', SHA.c)])];
  // By the identity of a disk: two games were merged, and the disks kept theirs.
  assert.equal(adoptOwner(games, [wanted(0, 'd3', SHA.c)])?.id, 'g2');
  // By image: the game was removed and imported again.
  assert.equal(adoptOwner(games, [wanted(0, 'old', SHA.a), wanted(1, 'older', SHA.b)])?.id, 'g1');
  assert.equal(adoptOwner(games, [wanted(0, 'old', 'f'.repeat(64))]), null);
  // A state with no disk says nothing about its game.
  assert.equal(adoptOwner(games, []), null);
  assert.equal(adoptOwner(games, [wanted(0, 'gone', SHA.blank, true)]), null);
});
