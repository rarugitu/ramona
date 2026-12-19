import assert from 'node:assert/strict';
import { test } from 'node:test';

import type { KnownRom, RomFault, RomInfo } from '../../src/core/rom-json.ts';
import { walkEntries, type DirectoryEntryLike, type EntryLike, type FileEntryLike } from '../../src/app/file-drop.ts';
import { allMachineStatuses, kickstartChoices, kickstartFor, machineStatus, type RomFacts } from '../../src/app/machines.ts';
import { readSessionSettings } from '../../src/app/session-settings.ts';
import {
  countByStatus,
  decide,
  importRoms,
  keepUnrecognised,
  MAX_IMPORT_FILES,
  MAX_ROM_FILE_BYTES,
  whyUnusable,
  type CandidateFile,
  type ImportServices,
} from '../../src/app/rom-import.ts';

// Everything here is made up: no table entry below describes a real ROM.

function rom(id: string, machines: string[] = ['a500'], version = '1.0'): KnownRom {
  return {
    id,
    name: `Test ROM ${id}`,
    version,
    revision: '1.000',
    size: 16,
    crc32: '00000000',
    sha1: id.padEnd(40, '0'),
    machines,
    amigaForeverFile: `${id}.rom`,
  };
}

function info(kind: RomInfo['kind'], known: KnownRom | null = null): RomInfo {
  return { kind, size: 16, crc32: '00000000', sha1: 'f'.repeat(40), rom: known, fault: null };
}

function file(name: string, content: string | number): CandidateFile & { reads: number } {
  const bytes = typeof content === 'number' ? new Uint8Array(content) : new TextEncoder().encode(content);
  const candidate = {
    name,
    size: bytes.length,
    reads: 0,
    read: () => {
      candidate.reads += 1;
      return Promise.resolve(bytes);
    },
  };
  return candidate;
}

/** A core and a storage that go by the text of the file. */
function services(): ImportServices & { kept: Map<string, KnownRom> } {
  const kept = new Map<string, KnownRom>();
  return {
    kept,
    romSizes: [16, 32],
    stored: (sha1) => kept.get(sha1) ?? null,
    identify: (data) => {
      const text = new TextDecoder().decode(data);
      if (text.startsWith('known:')) return Promise.resolve(info('known', rom(text.slice(6))));
      if (text.startsWith('elsewhere:')) return Promise.resolve(info('known', rom(text.slice(10), [])));
      if (text === 'encoded') return Promise.resolve(info('encoded'));
      if (text === 'unrecognised') return Promise.resolve(info('unrecognised'));
      if (text === 'newer') return Promise.resolve(info('other'));
      if (text === 'crash') return Promise.reject(new Error('The core stopped: test'));
      return Promise.resolve(info('not-a-rom'));
    },
    store: (known) => {
      if (kept.has(known.sha1)) return Promise.resolve('already-stored');
      kept.set(known.sha1, known);
      return Promise.resolve('added');
    },
  };
}

test('what happens to each kind of file', () => {
  const offered = file('x.rom', 'x');
  const environment = services();
  const decided = (examined: RomInfo): ReturnType<typeof decide> => decide(examined, offered, environment);
  assert.deepEqual(decided(info('known', rom('a'))), { keep: rom('a') });
  assert.deepEqual(decided(info('known', rom('a', []))), { outcome: { status: 'other-machine', rom: rom('a', []) } });
  assert.deepEqual(decided(info('encoded')), { outcome: { status: 'encoded' } });
  assert.deepEqual(decided(info('unrecognised')), {
    outcome: { status: 'unrecognised', size: 16, sha1: 'f'.repeat(40), fault: null, unusable: null, file: offered },
  });
  assert.deepEqual(decided(info('not-a-rom')), { outcome: { status: 'not-a-rom' } });
  assert.deepEqual(decided(info('other')), { outcome: { status: 'unknown-kind' } });
  assert.equal((decided(info('known')) as { outcome: { status: string } }).outcome.status, 'failed');
});

test('an unrecognised file that no machine can start on says why', () => {
  const fault = (kind: RomFault['kind']): RomFault => ({ kind, romName: 'x', copies: null, extraBytes: null, description: '' });
  assert.equal(whyUnusable({ size: 16, fault: null }, [16, 32]), null);
  assert.equal(whyUnusable({ size: 32, fault: fault('repeated') }, [16, 32]), null, 'a repeated image of the right size can be tried');
  assert.equal(whyUnusable({ size: 20, fault: fault('over-dump') }, [16, 32]), 'size');
  assert.equal(whyUnusable({ size: 16, fault: fault('byte-swapped') }, [16, 32]), 'byte-swapped');
});

test('an unrecognised ROM is stored only when that is asked for, and is then known by its checksum', async () => {
  const environment = services();
  const report = await importRoms([file('odd.rom', 'unrecognised')], environment);
  const outcome = report.entries[0]?.outcome;
  assert.ok(outcome?.status === 'unrecognised');
  assert.equal(environment.kept.size, 0);

  const kept = await keepUnrecognised(outcome, environment, (sha1, size) => `${sha1.slice(0, 4)} ${size}`);
  const entry = { id: `sha1:${'f'.repeat(40)}`, name: 'ffff 16', version: '', revision: '', size: 16, crc32: '00000000', sha1: 'f'.repeat(40), machines: [], amigaForeverFile: null };
  assert.deepEqual(kept, { status: 'added', rom: entry });
  assert.deepEqual([...environment.kept.values()], [entry]);
  // The identifier fits what the settings store as the choice of a Kickstart.
  assert.equal(readSessionSettings({ kickstart: entry.id }).kickstart, entry.id);

  // Offered again, it is stored already.
  const again = await importRoms([file('copy.rom', 'unrecognised')], environment);
  assert.deepEqual(again.entries[0]?.outcome, { status: 'already-stored', rom: entry });

  // A file that cannot start anything is not stored, and one that changed or went is not either.
  const other = services();
  const name = (): string => 'x';
  assert.deepEqual(await keepUnrecognised({ ...outcome, unusable: 'size' }, other, name), { ...outcome, unusable: 'size' });
  assert.deepEqual(await keepUnrecognised({ ...outcome, sha1: 'e'.repeat(40) }, other, name), { status: 'changed' });
  const gone: CandidateFile = { name: 'gone', size: 1, read: () => Promise.reject(new Error('gone')) };
  assert.deepEqual(await keepUnrecognised({ ...outcome, file: gone }, other, name), { status: 'unreadable' });
  assert.equal(other.kept.size, 0);
});

test('an import keeps the usable ROMs and reports the rest', async () => {
  const environment = services();
  const progress: string[] = [];
  const report = await importRoms(
    [
      file('rom/a.rom', 'known:a'),
      file('rom/copy-of-a.rom', 'known:a'),
      file('rom/cd32.rom', 'elsewhere:cd32'),
      file('rom/encoded.rom', 'encoded'),
      file('rom/odd.rom', 'unrecognised'),
      file('rom/readme.txt', 'hello'),
      file('rom/future.rom', 'newer'),
      file('rom/empty.rom', ''),
    ],
    { ...environment, progress: (done, total) => progress.push(`${done}/${total}`) },
  );

  assert.deepEqual(
    report.entries.map((entry) => [entry.name, entry.outcome.status]),
    [
      ['rom/a.rom', 'added'],
      ['rom/copy-of-a.rom', 'already-stored'],
      ['rom/cd32.rom', 'other-machine'],
      ['rom/encoded.rom', 'encoded'],
      ['rom/odd.rom', 'unrecognised'],
      ['rom/readme.txt', 'not-a-rom'],
      ['rom/future.rom', 'unknown-kind'],
      ['rom/empty.rom', 'empty'],
    ],
  );
  assert.equal(report.kept, 1);
  assert.equal(report.alreadyStored, 1);
  assert.equal(report.leftOut, 6);
  assert.equal(report.truncated, false);
  assert.deepEqual([...environment.kept.keys()], [rom('a').sha1], 'only the usable ROM is stored, once');
  assert.deepEqual(progress, ['1/8', '2/8', '3/8', '4/8', '5/8', '6/8', '7/8', '8/8']);
  assert.deepEqual(countByStatus(report), {
    added: 1,
    'already-stored': 1,
    'other-machine': 1,
    encoded: 1,
    unrecognised: 1,
    'not-a-rom': 1,
    'unknown-kind': 1,
    empty: 1,
  });
});

test('a file that is too large is not even read', async () => {
  const large = file('disk.adf', MAX_ROM_FILE_BYTES + 1);
  const atLimit = file('limit.bin', MAX_ROM_FILE_BYTES);
  const report = await importRoms([large, atLimit], services());
  assert.deepEqual(report.entries[0]?.outcome, { status: 'too-large', size: MAX_ROM_FILE_BYTES + 1 });
  assert.equal(large.reads, 0);
  assert.equal(report.entries[1]?.outcome.status, 'not-a-rom');
  assert.equal(atLimit.reads, 1);

  // A file that claims to be small and is not: the content decides.
  const liar: CandidateFile = { name: 'liar', size: 10, read: () => Promise.resolve(new Uint8Array(MAX_ROM_FILE_BYTES + 5)) };
  assert.equal((await importRoms([liar], services())).entries[0]?.outcome.status, 'too-large');
});

test('one failing file does not stop the import', async () => {
  const unreadable: CandidateFile = { name: 'folder', size: 0, read: () => Promise.reject(new Error('nope')) };
  const failingStore: ImportServices = { ...services(), store: () => Promise.reject(new Error('disk full')) };
  const report = await importRoms([unreadable, file('crash.rom', 'crash'), file('a.rom', 'known:a')], failingStore);
  assert.deepEqual(
    report.entries.map((entry) => entry.outcome),
    [
      { status: 'unreadable' },
      { status: 'failed', reason: 'The core stopped: test' },
      { status: 'failed', reason: 'disk full' },
    ],
  );
  assert.equal(report.kept, 0);
  assert.equal(report.leftOut, 3);
});

test('an import stops at the limit and says so', async () => {
  const many = Array.from({ length: MAX_IMPORT_FILES + 3 }, (_, index) => file(`f${index}`, 'x'));
  const report = await importRoms(many, services());
  assert.equal(report.entries.length, MAX_IMPORT_FILES);
  assert.equal(report.truncated, true);
});

// ---------------------------------------------------------------------------
// Dropped folders

function fileEntry(name: string, content = 'x'): FileEntryLike {
  return {
    isFile: true,
    isDirectory: false,
    name,
    file: (success) => success(new File([content], name)),
  };
}

function brokenFileEntry(name: string): FileEntryLike {
  return { isFile: true, isDirectory: false, name, file: (_success, failure) => failure?.(new Error('gone')) };
}

/** A folder whose reader hands its entries out in portions of two, as browsers do in portions of a hundred. */
function folderEntry(name: string, children: EntryLike[]): DirectoryEntryLike {
  return {
    isFile: false,
    isDirectory: true,
    name,
    createReader: () => {
      let position = 0;
      return {
        readEntries: (success) => {
          const portion = children.slice(position, position + 2);
          position += portion.length;
          success(portion);
        },
      };
    },
  };
}

test('a dropped folder is walked completely, in name order', async () => {
  const tree = folderEntry('rom', [
    fileEntry('c.rom'),
    fileEntry('a.rom', 'content of a'),
    folderEntry('sub', [fileEntry('z.rom'), fileEntry('y.rom'), fileEntry('x.rom')]),
    fileEntry('b.rom'),
    fileEntry('d.rom'),
  ]);
  const { files, truncated } = await walkEntries([tree, fileEntry('loose.rom')]);
  assert.deepEqual(
    files.map((candidate) => candidate.name),
    ['rom/a.rom', 'rom/b.rom', 'rom/c.rom', 'rom/d.rom', 'rom/sub/x.rom', 'rom/sub/y.rom', 'rom/sub/z.rom', 'loose.rom'],
  );
  assert.equal(truncated, false);
  assert.equal(new TextDecoder().decode(await files[0]?.read()), 'content of a');
  assert.equal(files[0]?.size, 12);
});

test('a walk stops at its limits', async () => {
  const tree = folderEntry('many', [fileEntry('1'), fileEntry('2'), fileEntry('3'), fileEntry('4')]);
  const limited = await walkEntries([tree], 3);
  assert.equal(limited.files.length, 3);
  assert.equal(limited.truncated, true);

  const deep = folderEntry('a', [folderEntry('b', [folderEntry('c', [fileEntry('deep.rom')]), fileEntry('mid.rom')])]);
  const shallow = await walkEntries([deep], 100, 2);
  assert.deepEqual(
    shallow.files.map((candidate) => candidate.name),
    ['a/b/mid.rom'],
  );
});

test('an entry that cannot be read still appears, and fails when read', async () => {
  const unreadableFolder: DirectoryEntryLike = {
    isFile: false,
    isDirectory: true,
    name: 'locked',
    createReader: () => ({ readEntries: (_success, failure) => failure?.(new Error('denied')) }),
  };
  const { files } = await walkEntries([brokenFileEntry('gone.rom'), unreadableFolder, fileEntry('ok.rom')]);
  assert.deepEqual(
    files.map((candidate) => candidate.name),
    ['gone.rom', 'locked', 'ok.rom'],
  );
  await assert.rejects(files[0]?.read() ?? Promise.resolve());
  const report = await importRoms(files, services());
  assert.deepEqual(
    report.entries.map((entry) => entry.outcome.status),
    ['unreadable', 'unreadable', 'not-a-rom'],
  );
});

// ---------------------------------------------------------------------------
// Machines

const MACHINE = {
  id: 'm1',
  name: 'Machine One',
  kickstart: '3.1',
  preferred: ['good', 'good-variant'],
  substitutes: ['older'],
  optional: ['extra'],
  amigaForeverFile: 'machine-one.rom',
  available: true,
  options: null,
};
const TABLE = [rom('good', ['m1'], '3.1'), rom('good-variant', ['m1'], '3.1'), rom('older', ['m1'], '3.0'), rom('extra', ['m1'], '1.2')];
const facts = (...ids: string[]): RomFacts[] => ids.map((id) => ({ id, name: `Test ROM ${id}`, machines: ['m1'] }));

test('a machine is ready with a preferred image or a substitute, and not with an extra alone', () => {
  const none = machineStatus(MACHINE, TABLE, []);
  assert.equal(none.ready, false);
  assert.equal(none.using, null);
  assert.deepEqual(none.substituteVersions, ['3.0']);

  assert.equal(machineStatus(MACHINE, TABLE, facts('extra')).ready, false);
  assert.deepEqual(machineStatus(MACHINE, TABLE, facts('extra')).extras, facts('extra'));

  const substitute = machineStatus(MACHINE, TABLE, facts('older'));
  assert.equal(substitute.ready, true);
  assert.equal(substitute.using?.id, 'older');

  // The best choice wins, whatever the order of the stored ROMs.
  const all = machineStatus(MACHINE, TABLE, facts('extra', 'older', 'good-variant', 'good'));
  assert.equal(all.using?.id, 'good');
  assert.deepEqual(
    all.extras.map((extra) => extra.id),
    ['extra', 'older', 'good-variant'],
  );
});

test('ROMs of other machines do not count', () => {
  const foreign: RomFacts[] = [{ id: 'foreign', name: 'Foreign', machines: ['m2'] }];
  const status = machineStatus(MACHINE, TABLE, foreign);
  assert.equal(status.ready, false);
  assert.deepEqual(status.extras, []);
  assert.equal(allMachineStatuses([MACHINE], TABLE, foreign).length, 1);
  assert.deepEqual(allMachineStatuses([], TABLE, foreign), []);
});

test('a ROM that the table does not list can be chosen for a machine, and is never taken by itself', () => {
  const sha1 = 'a'.repeat(40);
  const odd: RomFacts = { id: `sha1:${sha1}`, sha1, name: 'Odd', machines: [], inTable: false };
  const alone = machineStatus(MACHINE, TABLE, [odd]);
  assert.equal(alone.ready, false);
  assert.equal(alone.using, null);
  assert.deepEqual(alone.extras, []);
  assert.deepEqual(kickstartChoices(alone), [{ rom: odd, role: 'unrecognised' }]);
  assert.equal(kickstartFor(alone, null), null);
  assert.equal(kickstartFor(alone, 'something-else'), null);
  assert.equal(kickstartFor(alone, odd.id), odd);

  const both = machineStatus(MACHINE, TABLE, [odd, ...facts('good')]);
  assert.equal(kickstartFor(both, null)?.id, 'good');
  assert.deepEqual(kickstartChoices(both).map((choice) => choice.role), ['default', 'unrecognised']);

  // The table of a later version lists it: the choice by its checksum still finds it.
  const named: RomFacts = { id: 'older', sha1, name: 'Older', machines: ['m1'], inTable: true };
  assert.equal(kickstartFor(machineStatus(MACHINE, TABLE, [named, ...facts('good')]), odd.id), named);
  // Also when the table knows it as a ROM of no machine of Ramona's.
  const elsewhere: RomFacts = { ...named, id: 'elsewhere', machines: [] };
  assert.equal(kickstartFor(machineStatus(MACHINE, TABLE, [elsewhere]), odd.id), elsewhere);
});
