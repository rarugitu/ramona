// The decisions of the game library that need no browser: titles from file
// names, which disks are one game, what an import adds and reports, and
// changing entries by hand. Every name here is made up.

import assert from 'node:assert/strict';
import { test } from 'node:test';

import {
  buildImportReport,
  cleanNote,
  cleanTitle,
  countLines,
  DEFAULT_GAME_SETTINGS,
  entryOfSetup,
  groupDisks,
  mergeGames,
  moveDisk,
  nextDiskOf,
  onlyFormatted,
  parseDiskName,
  planImport,
  readGameSettings,
  saysAga,
  searchGames,
  sortGames,
  splitDisk,
  type FoundDisk,
  type GameDisk,
  type ImportLine,
  type PlanServices,
  type StoredGame,
} from '../../src/app/library-model.ts';
import { DEFAULT_SESSION_SETTINGS } from '../../src/app/session-settings.ts';

function found(file: string, sha256: string, inner: string | null = null, volume: string | null = null): FoundDisk {
  return { file, inner, sha256, volume };
}

/** Identities that count up, and a clock that stands still. */
function services(start = 1): PlanServices & { made: string[] } {
  let next = start;
  const made: string[] = [];
  return {
    made,
    newId: () => {
      const id = `id-${next++}`;
      made.push(id);
      return id;
    },
    now: () => new Date('2026-05-04T10:00:00Z'),
  };
}

function disk(id: string, sha256: string, name: string, number: number | null = null): GameDisk {
  return { id, sha256, name, number, writeProtected: false };
}

function game(id: string, title: string, disks: GameDisk[], more: Partial<StoredGame> = {}): StoredGame {
  return {
    id,
    title,
    groupKey: null,
    machine: 'a500',
    settings: { ...DEFAULT_GAME_SETTINGS },
    disks,
    addedAt: '2026-01-01T00:00:00.000Z',
    lastPlayedAt: null,
    ...more,
  };
}

test('a title is the file name without its clutter', () => {
  const cases: [string, string, number | null, number | null][] = [
    ['Moon Rally.adf', 'Moon Rally', null, null],
    ['Moon Rally (Disk 1 of 3).adf', 'Moon Rally', 1, 3],
    ['Moon_Rally_Disk2.adf', 'Moon Rally', 2, null],
    ['Moon Rally - Disk B.adz', 'Moon Rally', 2, null],
    ['Moon Rally (1989)(Made Up Soft)[cr ABC](Disk 2 of 2)[a2].adf', 'Moon Rally', 2, 2],
    ['Moon Rally (2 of 4).ADF', 'Moon Rally', 2, 4],
    ['Moon Rally [3 of 4].adf', 'Moon Rally', 3, 4],
    ['Moon Rally disc 10.adf.gz', 'Moon Rally', 10, null],
    ['folder/sub/Moon Rally (Disk 1).adf', 'Moon Rally', 1, null],
    ['C:\\games\\Moon Rally.zip', 'Moon Rally', null, null],
    ['disk1.adf', '', 1, null],
    ['Disk 2.adf', '', 2, null],
    ['Diskette Tools.adf', 'Diskette Tools', null, null],
    ['Moon Rally v1.2 (save disk).adf', 'Moon Rally v1.2', null, null],
    ['  Moon   Rally  .adf', 'Moon Rally', null, null],
    ['Moon Rally ((nested) tag).adf', 'Moon Rally', null, null],
  ];
  for (const [name, title, number, of] of cases) {
    const parsed = parseDiskName(name);
    assert.deepEqual([parsed.title, parsed.number, parsed.of], [title, number, of], name);
  }
  // The key is for comparing: case, spaces and punctuation do not count.
  assert.equal(parseDiskName('MOON-RALLY (Disk 1).adf').key, parseDiskName('Moon Rally_Disk 2.adf').key);
  assert.equal(parseDiskName('Moon Rally.adf').key, 'moonrally');
  assert.equal(parseDiskName('Moon Rally (Disk 1).adf').stem, 'Moon Rally (Disk 1)');
});

test('the images of one archive are one game, in the order of their numbers', () => {
  const games = groupDisks([
    found('Moon Rally.zip', 'c', 'Moon Rally (Disk 10 of 10).adf'),
    found('Moon Rally.zip', 'b', 'Moon Rally (Disk 2 of 10).adf'),
    found('Moon Rally.zip', 'a', 'extras/Moon Rally (Disk 1 of 10).adf'),
  ]);
  assert.equal(games.length, 1);
  assert.equal(games[0]?.title, 'Moon Rally');
  assert.equal(games[0]?.groupKey, 'moonrally');
  assert.deepEqual(
    games[0]?.disks.map((entry) => [entry.sha256, entry.name, entry.number, entry.source]),
    [
      ['a', 'Moon Rally (Disk 1 of 10).adf', 1, 'Moon Rally.zip: extras/Moon Rally (Disk 1 of 10).adf'],
      ['b', 'Moon Rally (Disk 2 of 10).adf', 2, 'Moon Rally.zip: Moon Rally (Disk 2 of 10).adf'],
      ['c', 'Moon Rally (Disk 10 of 10).adf', 10, 'Moon Rally.zip: Moon Rally (Disk 10 of 10).adf'],
    ],
  );

  // Names with nothing in common: the archive names the game, and the disks go by name.
  const mixed = groupDisks([found('Star Pack (1990).zip', 'b', 'program.adf'), found('Star Pack (1990).zip', 'a', 'data.adf')]);
  assert.equal(mixed.length, 1);
  assert.equal(mixed[0]?.title, 'Star Pack');
  assert.deepEqual(mixed[0]?.disks.map((entry) => entry.name), ['data.adf', 'program.adf']);

  // The same image twice in one archive is one disk.
  const twice = groupDisks([found('Twice.zip', 'a', 'One.adf'), found('Twice.zip', 'a', 'copy/One.adf')]);
  assert.equal(twice[0]?.disks.length, 1);
});

test('loose files are grouped by their names only when a disk number says so', () => {
  const games = groupDisks([
    found('Moon Rally (Disk 1 of 2).adf', 'a'),
    found('River Quest.adf', 'c'),
    found('Moon Rally (Disk 2 of 2).adz', 'b'),
    found('River Quest 2.adf', 'd'),
    found('Moon Rally (Disk 1 of 2)[alt].adf', 'e'),
  ]);
  assert.deepEqual(
    games.map((entry) => [entry.title, entry.groupKey, entry.disks.map((item) => item.sha256)]),
    [
      // Two files claim to be disk 1: they stay in one entry, in the order of their names.
      ['Moon Rally', 'moonrally', ['a', 'e', 'b']],
      ['River Quest', 'riverquest', ['c']],
      ['River Quest 2', 'riverquest2', ['d']],
    ],
  );
  // A compressed image is named as the image it holds.
  assert.equal(games[0]?.disks[2]?.name, 'Moon Rally (Disk 2 of 2).adf');
});

test('a folder full of games stays a list of games, and numbered sets are kept per folder', () => {
  const games = groupDisks([
    found('Games/Alpha.adf', 'a'),
    found('Games/Beta.adf', 'b'),
    found('Games/Gamma/Disk 1.adf', 'c'),
    found('Games/Gamma/Disk 2.adf', 'd'),
    found('Games/Delta (1991)/disk1.adf', 'e'),
    found('Games/Delta (1991)/disk2.adf', 'f'),
    found('Games/save.adf', 'g', null, 'Saves'),
  ]);
  assert.deepEqual(
    games.map((entry) => [entry.title, entry.disks.length]),
    [
      ['Alpha', 1],
      ['Beta', 1],
      // A name that says nothing takes the name of its folder.
      ['Gamma', 2],
      ['Delta', 2],
      ['save', 1],
    ],
  );
  // Such a set has no name of its own to gather later disks by.
  assert.equal(games[2]?.groupKey, null);

  // Without a folder and without a title, the volume name of the disk is the title.
  assert.equal(groupDisks([found('disk1.adf', 'a', null, 'Moon Rally Boot')])[0]?.title, 'Moon Rally Boot');
  // And without that, the file name as it is.
  assert.equal(groupDisks([found('disk1.adf', 'a')])[0]?.title, 'disk1');
  assert.equal(groupDisks([found('(1990).adf', 'a')])[0]?.title, '(1990)');
  assert.deepEqual(groupDisks([]), []);
});

test('an import adds new games, and stores nothing that is there already', () => {
  const make = services();
  const first = planImport([], groupDisks([found('Moon Rally (Disk 1 of 2).adf', 'a'), found('Moon Rally (Disk 2 of 2).adf', 'b'), found('River Quest.adf', 'c')]), make);
  assert.deepEqual(first.lines, [
    { kind: 'added', title: 'Moon Rally', disks: ['Moon Rally (Disk 1 of 2).adf', 'Moon Rally (Disk 2 of 2).adf'] },
    { kind: 'added', title: 'River Quest', disks: ['River Quest.adf'] },
  ]);
  assert.equal(first.games.length, 2);
  assert.deepEqual(first.changed, first.games);
  const moon = first.games[0] as StoredGame;
  assert.deepEqual(moon, {
    id: 'id-1',
    title: 'Moon Rally',
    groupKey: 'moonrally',
    machine: 'a500',
    settings: { ...DEFAULT_SESSION_SETTINGS, spreadDisks: true },
    disks: [
      { id: 'id-2', sha256: 'a', name: 'Moon Rally (Disk 1 of 2).adf', number: 1, writeProtected: false },
      { id: 'id-3', sha256: 'b', name: 'Moon Rally (Disk 2 of 2).adf', number: 2, writeProtected: false },
    ],
    addedAt: '2026-05-04T10:00:00.000Z',
    lastPlayedAt: null,
  });

  // The same files again, under other names and in an archive: nothing is added.
  const again = planImport(first.games, groupDisks([found('Copy.zip', 'b', 'two.adf'), found('Copy.zip', 'a', 'one.adf'), found('rq.adf', 'c')]), make);
  assert.deepEqual(again.changed, []);
  assert.deepEqual(again.games, first.games);
  assert.deepEqual(again.lines, [
    { kind: 'already', title: 'Moon Rally', disks: ['Copy.zip: one.adf', 'Copy.zip: two.adf'] },
    { kind: 'already', title: 'River Quest', disks: ['rq.adf'] },
  ]);
  // Planning changes nothing in place.
  assert.equal(first.games[0], moon);
});

test('a numbered disk that arrives later joins its game, and another edition does not', () => {
  const make = services();
  const start = planImport([], groupDisks([found('Moon Rally (Disk 1 of 3).adf', 'a'), found('Moon Rally (Disk 3 of 3).adf', 'c')]), make).games;

  const later = planImport(start, groupDisks([found('Moon Rally (Disk 2 of 3).adf', 'b'), found('Moon Rally (Disk 3 of 3).adf', 'c')]), make);
  assert.deepEqual(later.lines, [
    { kind: 'extended', title: 'Moon Rally', disks: ['Moon Rally (Disk 2 of 3).adf'] },
    { kind: 'already', title: 'Moon Rally', disks: ['Moon Rally (Disk 3 of 3).adf'] },
  ]);
  assert.equal(later.games.length, 1);
  assert.equal(later.changed.length, 1);
  assert.deepEqual(later.games[0]?.disks.map((entry) => entry.sha256), ['a', 'b', 'c']);
  // The disks that were there keep their identities, and with them what was written to them.
  assert.deepEqual(later.games[0]?.disks.map((entry) => entry.id), ['id-2', 'id-4', 'id-3']);
  assert.equal(later.games[0]?.id, start[0]?.id);

  // A different disk 1 of the same name is another edition: a game of its own.
  const edition = planImport(later.games, groupDisks([found('Moon Rally (Disk 1 of 3)[other].adf', 'x')]), make);
  assert.deepEqual(edition.lines, [{ kind: 'added', title: 'Moon Rally', disks: ['Moon Rally (Disk 1 of 3)[other].adf'] }]);
  assert.equal(edition.games.length, 2);

  // A game the user renamed still gathers its disks: the key is the original name.
  const renamed = [{ ...(start[0] as StoredGame), title: 'My favourite' }];
  const joined = planImport(renamed, groupDisks([found('Moon Rally (Disk 2 of 3).adf', 'b')]), make);
  assert.deepEqual(joined.lines, [{ kind: 'extended', title: 'My favourite', disks: ['Moon Rally (Disk 2 of 3).adf'] }]);

  // A file without a number never joins by name alone.
  const plain = planImport(start, groupDisks([found('Moon Rally.adf', 'p')]), make);
  assert.equal(plain.games.length, 2);
});

test('a disk whose changes were kept gets its old identity back', () => {
  const kept = new Map([['b', 'old-disk']]);
  const plan = planImport([], groupDisks([found('Moon Rally (Disk 1).adf', 'a'), found('Moon Rally (Disk 2).adf', 'b')]), {
    ...services(),
    diskId: (sha256) => {
      const id = kept.get(sha256) ?? null;
      kept.delete(sha256);
      return id;
    },
  });
  assert.deepEqual(plan.games[0]?.disks.map((entry) => entry.id), ['id-2', 'old-disk']);
});

test('the report counts what was added, what was there and what was left out', () => {
  const lines: ImportLine[] = [
    { kind: 'added', title: 'Moon Rally', disks: ['a.adf', 'b.adf'] },
    { kind: 'extended', title: 'River Quest', disks: ['c.adf'] },
    { kind: 'already', title: 'River Quest', disks: ['d.adf', 'e.adf', 'f.adf'] },
    { kind: 'skipped', name: 'notes.txt', reason: 'not-a-disk-image', format: null, sentence: 'Not a disk image.' },
    { kind: 'skipped', name: 'old.dms', reason: 'unsupported', format: 'dms', sentence: 'Unsupported format.' },
  ];
  const report = buildImportReport(lines, 7, true);
  assert.deepEqual(
    { ...report, lines: report.lines.length },
    { lines: 5, examined: 7, gamesAdded: 1, disksAdded: 3, alreadyThere: 3, skipped: 2, truncated: true },
  );
  // The log gets counts by kind, and no names.
  const counts = countLines(report);
  assert.deepEqual(counts, { added: 1, extended: 1, already: 1, 'skipped:not-a-disk-image': 1, 'skipped:unsupported': 1 });
  assert.doesNotMatch(JSON.stringify(counts), /Moon|River|notes|adf/);
  assert.deepEqual({ ...buildImportReport([], 0), lines: 0 }, { lines: 0, examined: 0, gamesAdded: 0, disksAdded: 0, alreadyThere: 0, skipped: 0, truncated: false });
});

test('titles are tidied, and an empty one is refused', () => {
  assert.equal(cleanTitle('  Moon \n Rally  '), 'Moon Rally');
  assert.equal(cleanTitle(' \t '), null);
  assert.equal(cleanTitle('x'.repeat(200))?.length, 120);
});

test('disks are reordered, split off and merged by hand', () => {
  const a = disk('d1', 'a', 'One.adf', 1);
  const b = disk('d2', 'b', 'Two.adf', 2);
  const c = disk('d3', 'c', 'Three (Disk 3).adf', 3);
  const moon = game('g1', 'Moon Rally', [a, b, c], { groupKey: 'moonrally', machine: 'a500', lastPlayedAt: '2026-02-01T00:00:00.000Z' });

  assert.deepEqual(moveDisk(moon, 'd3', 0).disks, [c, a, b]);
  assert.deepEqual(moveDisk(moon, 'd1', 1).disks, [b, a, c]);
  assert.deepEqual(moveDisk(moon, 'd1', 99).disks, [b, c, a]);
  assert.equal(moveDisk(moon, 'nothing', 0), moon);
  assert.deepEqual(moon.disks, [a, b, c], 'the game itself is not changed');

  const parts = splitDisk(moon, 'd3', services(7));
  assert.deepEqual(parts?.rest.disks, [a, b]);
  assert.deepEqual(parts?.split, {
    id: 'id-7',
    title: 'Three',
    groupKey: null,
    machine: 'a500',
    settings: moon.settings,
    disks: [c],
    addedAt: '2026-05-04T10:00:00.000Z',
    lastPlayedAt: null,
  });
  // The disk keeps its identity, so what was written to it goes with it.
  assert.equal(parts?.split.disks[0]?.id, 'd3');
  assert.equal(splitDisk(moon, 'nothing', services()), null);
  assert.equal(splitDisk(game('g2', 'Single', [a]), 'd1', services()), null, 'the only disk cannot be split off');

  const other = game('g3', 'Extras', [disk('d4', 'x', 'Extra.adf'), disk('d5', 'a', 'One again.adf')], { lastPlayedAt: '2026-03-01T00:00:00.000Z' });
  const { merged, dropped } = mergeGames(moon, other);
  assert.deepEqual(merged.disks.map((entry) => entry.id), ['d1', 'd2', 'd3', 'd4']);
  assert.deepEqual(dropped.map((entry) => entry.id), ['d5'], 'an image the game already has is not added twice');
  assert.equal(merged.title, 'Moon Rally');
  assert.equal(merged.lastPlayedAt, '2026-03-01T00:00:00.000Z');

  // Blank disks share one image and are different disks all the same.
  const blank = (id: string): GameDisk => ({ ...disk(id, 'zero', 'Save disk.adf'), blank: true });
  const saves = mergeGames(game('g4', 'A', [blank('s1')]), game('g5', 'B', [blank('s2')]));
  assert.deepEqual(saves.merged.disks.map((entry) => entry.id), ['s1', 's2']);
  assert.deepEqual(saves.dropped, []);
  // And an imported image of zeroes is not "already there" because of a blank disk.
  const plan = planImport([game('g4', 'A', [blank('s1')])], groupDisks([found('Empty.adf', 'zero')]), services());
  assert.deepEqual(plan.lines.map((line) => line.kind), ['added']);
});

test('games are sorted by name, by last play and by arrival, and found by words', () => {
  const games = [
    game('1', 'river quest 10', [disk('d1', 'a', 'RQ10.adf')], { addedAt: '2026-01-03T00:00:00.000Z', lastPlayedAt: '2026-02-01T00:00:00.000Z' }),
    game('2', 'Moon Rally', [disk('d2', 'b', 'Lunar (Disk 1).adf')], { addedAt: '2026-01-01T00:00:00.000Z' }),
    game('3', 'River Quest 2', [disk('d3', 'c', 'RQ2.adf')], { addedAt: '2026-01-02T00:00:00.000Z', lastPlayedAt: '2026-03-01T00:00:00.000Z' }),
    game('4', 'Alpha', [disk('d4', 'd', 'Alpha.adf')], { addedAt: '2026-01-04T00:00:00.000Z' }),
  ];
  const ids = (list: StoredGame[]): string => list.map((entry) => entry.id).join('');
  assert.equal(ids(sortGames(games, 'name')), '4231', 'numbers in names count as numbers, and case does not count');
  assert.equal(ids(sortGames(games, 'played')), '3142', 'games never played come last, by name');
  assert.equal(ids(sortGames(games, 'added')), '4132');
  assert.equal(ids(games), '1234', 'sorting leaves the list as it is');

  assert.equal(ids(searchGames(games, '')), '1234');
  assert.equal(ids(searchGames(games, '  ')), '1234');
  assert.equal(ids(searchGames(games, 'RIVER')), '13');
  assert.equal(ids(searchGames(games, 'quest 2')), '3');
  assert.equal(ids(searchGames(games, 'lunar')), '2', 'the names of disk images are searched as well');
  assert.equal(ids(searchGames(games, 'nothing')), '');
});

test('the next disk of a game goes round, and passes over disks in other drives', () => {
  const set = game('g', 'Moon Rally', [disk('d1', 'a', '1.adf'), disk('d2', 'b', '2.adf'), disk('d3', 'c', '3.adf')]);
  assert.equal(nextDiskOf(set, 'd1')?.id, 'd2');
  assert.equal(nextDiskOf(set, 'd3')?.id, 'd1');
  assert.equal(nextDiskOf(set, null)?.id, 'd1');
  assert.equal(nextDiskOf(set, 'd1', ['d2'])?.id, 'd3');
  assert.equal(nextDiskOf(set, null, ['d1'])?.id, 'd2');
  assert.equal(nextDiskOf(set, 'd1', ['d2', 'd3']), null);
  assert.equal(nextDiskOf(game('g', 'Single', [disk('d1', 'a', '1.adf')]), 'd1'), null);
  assert.equal(nextDiskOf(game('g', 'Empty', []), null), null);
});

test('a game that an earlier version stored gets the settings that came later', () => {
  assert.deepEqual(readGameSettings({ secondDrive: true, joystickKeys: false, spreadDisks: false }), {
    ...DEFAULT_SESSION_SETTINGS,
    secondDrive: true,
    joystickKeys: false,
    spreadDisks: false,
  });
  assert.deepEqual(readGameSettings({}), DEFAULT_GAME_SETTINGS);
  // As the version before the second fire button stored a game whose gamepad was never changed, and one where it was.
  const pads = ['fire', 'fire', 'fire', 'fire', 'none', 'none', 'none', 'none'];
  const before = { joystickLayout: 'numpad', joystickUpKey: 'KeyX', padActions: pads, spreadDisks: true };
  const read = readGameSettings(before);
  assert.deepEqual([read.joystickLayout, read.joystickUpKey, read.joystickFire2Key, read.fastLoading], ['numpad', 'KeyX', 'End', false]);
  assert.deepEqual([read.profile1, read.profile2, read.padChanges], [null, null, {}]);
  // What the user chose stays; the triggers that did nothing then are the mouse's buttons now, as in a new setup.
  assert.deepEqual(readGameSettings({ ...before, padActions: ['up', ...pads.slice(1)] }).padChanges, { b0: 'up', b4: 'none', b5: 'none' });
});

test('the picture the user chose stays with the target of a merge, or comes from the source if the target has none', () => {
  const picture = (setAt: string) => ({ kind: 'moment' as const, setAt, state: null });
  const a = game('g1', 'A', [disk('d1', 's1', 'a.adf')], { picture: picture('1') });
  const b = game('g2', 'B', [disk('d2', 's2', 'b.adf')], { picture: picture('2') });
  const c = game('g3', 'C', [disk('d3', 's3', 'c.adf')]);
  assert.equal(mergeGames(a, b).merged.picture?.setAt, '1');
  assert.equal(mergeGames(c, b).merged.picture?.setAt, '2');
  assert.equal('picture' in mergeGames(c, game('g4', 'D', [])).merged, false);
});

test('a setup becomes an entry with disks of its own: those in the drives first, then the rest of the game', () => {
  const [one, two, three] = [disk('d1', 'a1', 'Pair 1.adf', 1), disk('d2', 'a2', 'Pair 2.adf', 2), disk('d3', 'a3', 'Pair 3.adf', 3)];
  const settings = { ...DEFAULT_SESSION_SETTINGS, secondDrive: true, kickstart: 'x' };
  const made = entryOfSetup({ title: '  My   pair ', machine: 'a500', settings, drives: [two, one, null, null], others: [one, two, three] }, services());
  assert.equal(made?.game.title, 'My pair');
  assert.equal(made?.game.groupKey, null);
  assert.deepEqual(made?.game.settings, { ...settings, spreadDisks: true });
  assert.deepEqual(made?.game.disks.map((entry) => entry.sha256), ['a2', 'a1', 'a3']);
  assert.deepEqual(made?.copies.map((copy) => copy.from), ['d2', 'd1', 'd3']);
  assert.ok(made?.game.disks.every((entry) => !['d1', 'd2', 'd3'].includes(entry.id)));
  assert.equal(entryOfSetup({ title: 'x', machine: 'a500', settings, drives: [one, null], others: [] }, services())?.game.settings.spreadDisks, false);
  assert.equal(entryOfSetup({ title: 'x', machine: 'a500', settings, drives: [null, one], others: [] }, services()), null);
  assert.equal(entryOfSetup({ title: ' ', machine: 'a500', settings, drives: [one], others: [] }, services()), null);
});

test('favourites and notes are kept when games are merged, and the search finds a note', () => {
  const a = game('g1', 'A', [disk('d1', 's1', 'a.adf')], { note: 'F1 starts' });
  const b = game('g2', 'B', [disk('d2', 's2', 'b.adf')], { favourite: true, note: 'Two players' });
  const { merged } = mergeGames(a, b);
  assert.equal(merged.favourite, true);
  assert.equal(merged.note, 'F1 starts\nTwo players');
  assert.deepEqual(searchGames([a, b], 'f1').map((entry) => entry.id), ['g1']);
  assert.equal(cleanNote('  one\r\ntwo \n'), 'one\ntwo');
  assert.equal(cleanNote('x'.repeat(5000)).length, 2000);
});

test('a file name with the AGA marker chooses the machine for it, if this version has one', () => {
  assert.equal(saysAga(['Moon Rally (AGA).adf']), true);
  assert.equal(saysAga(['moon_rally_aga_disk1.adf']), true);
  assert.equal(saysAga(['Agatha.adf', 'Saga.adf']), false);
  const plans = groupDisks([found('Moon Rally [AGA].adf', 'a1'), found('Lone Star.adf', 'b1')]);
  const machines = (agaMachine: string | null) => planImport([], plans, { ...services(), agaMachine }).changed.map((entry) => entry.machine).sort();
  assert.deepEqual(machines('a1200'), ['a1200', 'a500']);
  assert.deepEqual(machines(null), ['a500', 'a500']);
});

test('a save disk that was only formatted holds nothing that could be lost, and keeps its name when games are merged', () => {
  const at = '2026-05-04T10:00:00.000Z';
  const formatted: GameDisk = { ...disk('s1', 'zero', 'Scores.adf'), blank: true, formatted: { name: 'Scores', at } };
  assert.ok(onlyFormatted(formatted, { updatedAt: at }));
  assert.ok(!onlyFormatted(formatted, { updatedAt: '2026-05-04T10:00:01.000Z' }));
  assert.ok(!onlyFormatted(formatted, undefined));
  // A blank disk as earlier versions stored it, and one from a file of saves.
  assert.ok(!onlyFormatted({ ...disk('s2', 'zero', 'Save disk.adf'), blank: true }, { updatedAt: at }));
  const { merged } = mergeGames(game('g1', 'A', [disk('d1', 'a', 'a.adf')]), game('g2', 'B', [formatted]));
  assert.deepEqual(merged.disks[1], formatted);
});

test('a package gives its game the title, the order of the disks, the machine and the picture (requirement LIB-17)', () => {
  const picture = Uint8Array.of(1, 2, 3);
  const packages = new Map([
    ['Moon (Nobody, 1995, Amiga).rp9', { title: 'Moon:  Rally', setup: { machine: 'a1200', lacking: null, settings: { video: 'ntsc' as const } }, picture }],
    ['Plain.rp9', { title: null, setup: { machine: null, lacking: 'Amiga 600', settings: {} }, picture: null }],
  ]);
  const files = [
    found('Moon (Nobody, 1995, Amiga).rp9', 'b', 'Disk 2.adf'),
    found('Moon (Nobody, 1995, Amiga).rp9', 'a', 'Disk 1.adf'),
    found('Plain.rp9', 'c', 'c.adf'),
  ];
  const make = services();
  const plan = planImport([], groupDisks(files, packages), make);
  const [moon, plain] = plan.changed;
  assert.deepEqual([moon?.title, moon?.machine, moon?.settings.video, moon?.groupKey], ['Moon: Rally', 'a1200', 'ntsc', null]);
  assert.deepEqual(moon?.disks.map((disk) => disk.sha256), ['b', 'a'], 'the package has the say, not the names');
  assert.deepEqual(moon?.picture, { kind: 'cover', setAt: '2026-05-04T10:00:00.000Z', state: null });
  assert.deepEqual(plan.pictures, [[moon?.id, picture]]);
  // What the package does not say is as for any other file.
  assert.deepEqual([plain?.title, plain?.machine, plain?.picture], ['Plain', 'a500', undefined]);
  assert.deepEqual(plain?.settings, DEFAULT_GAME_SETTINGS);
  assert.deepEqual(plan.lines[1], { kind: 'added', title: 'Plain', disks: ['Plain.rp9: c.adf'], lacking: 'Amiga 600' });

  // The same disks again: the game stays as the user has it, with no new picture.
  const again = planImport(plan.games, groupDisks(files.slice(0, 2), packages), make);
  assert.deepEqual([again.changed, again.pictures, again.lines[0]?.kind], [[], [], 'already']);
});
