// The reminder to export saves (requirement DATA-9) and noticing that stored
// data has gone (DATA-10).

import assert from 'node:assert/strict';
import { test } from 'node:test';

import {
  afterExport,
  newerSaves,
  NO_EXPORT,
  readExportMemory,
  readInventory,
  REMIND_AFTER,
  shouldRemind,
  takeInventory,
  whatIsGone,
  writeText,
} from '../../src/app/data-care.ts';

const state = (owner: string, createdAt: string, imported = false) => ({ owner, createdAt, imported });

test('saves count as newer than an export of everything or of their own game, and imported ones never', () => {
  const states = [state('a', '2026-01-02'), state('a', '2026-01-05'), state('b', '2026-01-05'), state('b', '2026-01-09', true)];
  const changes = [
    { diskId: 'disk-b', updatedAt: '2026-01-06' },
    { diskId: 'disk-b2', updatedAt: '2026-01-09', imported: true },
  ];
  const gameOf = (disk: string) => (disk.startsWith('disk-b') ? 'b' : null);
  assert.equal(newerSaves(NO_EXPORT, states, changes, gameOf), 4);
  const all = afterExport(NO_EXPORT, null, '2026-01-03');
  assert.equal(newerSaves(all, states, changes, gameOf), 3);
  const one = afterExport(all, 'b', '2026-01-07');
  assert.equal(newerSaves(one, states, changes, gameOf), 1);
  // An older export of one game does not hide a newer one of everything.
  assert.equal(newerSaves({ ...one, exportedAt: '2026-01-08' }, states, changes, gameOf), 0);
});

test('the reminder waits until saves have built up, comes back after "Later", and can be switched off', () => {
  assert.equal(shouldRemind(NO_EXPORT, REMIND_AFTER - 1), false);
  assert.equal(shouldRemind(NO_EXPORT, REMIND_AFTER), true);
  const later = { ...NO_EXPORT, later: REMIND_AFTER };
  assert.equal(shouldRemind(later, 2 * REMIND_AFTER - 1), false);
  assert.equal(shouldRemind(later, 2 * REMIND_AFTER), true);
  assert.equal(shouldRemind({ ...NO_EXPORT, remind: false }, 100), false);
});

test('what was there and is not any more is named', () => {
  const games = [{ id: 'g1', title: 'One', disks: [] }, { id: 'g2', title: 'Two', disks: [{ id: 'd', sha256: 's1', name: 'x', number: null, writeProtected: false }] }];
  const roms = [{ sha1: 'r1', rom: { name: 'Some ROM' } }] as never;
  const before = takeInventory('2026-01-01', games, roms, [{ id: 's1' }, { id: 's2' }]);
  assert.equal(whatIsGone(before, before, games, new Set(['s1'])), null);
  const now = takeInventory('2026-02-01', [games[1]!], [], [{ id: 's2' }, { id: 's3' }]);
  assert.deepEqual(whatIsGone(before, now, [games[1]!], new Set()), { at: '2026-01-01', games: ['One'], roms: ['Some ROM'], states: 1, withoutDisk: ['Two'] });
  // A first visit has nothing to compare with.
  assert.equal(whatIsGone(null, now, [], new Set()), null);
});

test('the stored texts are read back, and unusable ones give the defaults', () => {
  const memory = { remind: false, exportedAt: '2026-01-01', games: { a: '2026-01-02' }, later: 7 };
  assert.deepEqual(readExportMemory(writeText(memory)), memory);
  for (const text of [null, '', '[]', '{"version":2}', '{']) {
    assert.deepEqual(readExportMemory(text), NO_EXPORT);
    assert.equal(readInventory(text), null);
  }
  assert.deepEqual(readExportMemory('{"version":1,"remind":"x","later":-1,"games":{"a":1}}'), NO_EXPORT);
  const list = { at: '2026-01-01', games: [{ id: 'g', title: 'T' }], roms: [{ id: 'r', name: 'N' }], states: ['s'] };
  assert.deepEqual(readInventory(writeText(list)), list);
  assert.deepEqual(readInventory('{"version":1,"at":"x","games":[{"id":1}],"roms":"no","states":[1,"s"]}'), { at: 'x', games: [], roms: [], states: ['s'] });
});
