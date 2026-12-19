import assert from 'node:assert/strict';
import { test } from 'node:test';

import { CoreFormatError, parseKnownRoms, parseMachines, parseRomInfo } from '../../src/core/rom-json.ts';

const SHA1 = '0001020f107f80ffdeadbeef123456789abcdef0';
const ROM = {
  id: 'test-1.0',
  name: 'Test ROM 1.0',
  version: '1.0',
  revision: '1.002',
  size: 262144,
  crc32: '0000beef',
  sha1: SHA1,
  machines: ['a500', 'a500plus'],
  amiga_forever_file: 'test-os-100.rom',
};
const info = (extra: Record<string, unknown>): string =>
  JSON.stringify({ kind: 'not-a-rom', size: 11, crc32: '12345678', sha1: SHA1, rom: null, fault: null, ...extra });

test('a known ROM carries its table entry', () => {
  const parsed = parseRomInfo(info({ kind: 'known', size: 262144, rom: ROM }));
  assert.equal(parsed.kind, 'known');
  assert.equal(parsed.size, 262144);
  assert.deepEqual(parsed.rom, {
    id: 'test-1.0',
    name: 'Test ROM 1.0',
    version: '1.0',
    revision: '1.002',
    size: 262144,
    crc32: '0000beef',
    sha1: SHA1,
    machines: ['a500', 'a500plus'],
    amigaForeverFile: 'test-os-100.rom',
  });
  assert.equal(parsed.fault, null);
});

test('the other kinds have no entry', () => {
  for (const kind of ['encoded', 'unrecognised', 'not-a-rom'] as const) {
    const parsed = parseRomInfo(info({ kind }));
    assert.equal(parsed.kind, kind);
    assert.equal(parsed.rom, null);
    assert.equal(parsed.sha1, SHA1);
    assert.equal(parsed.crc32, '12345678');
  }
});

test('a kind from a newer core is "other"', () => {
  assert.equal(parseRomInfo(info({ kind: 'aros' })).kind, 'other');
});

test('faults are read, and an unknown one is "other"', () => {
  const fault = { kind: 'repeated', rom_name: 'Test ROM', copies: 2, extra_bytes: null, description: 'Twice.' };
  assert.deepEqual(parseRomInfo(info({ kind: 'unrecognised', fault })).fault, {
    kind: 'repeated',
    romName: 'Test ROM',
    copies: 2,
    extraBytes: null,
    description: 'Twice.',
  });
  assert.equal(parseRomInfo(info({ fault: { ...fault, kind: 'new-fault' } })).fault?.kind, 'other');
  // A document without the field at all is accepted.
  const { fault: _, ...older } = JSON.parse(info({})) as Record<string, unknown>;
  assert.equal(parseRomInfo(JSON.stringify(older)).fault, null);
});

test('a ROM without a file name or machines', () => {
  const [rom] = parseKnownRoms(JSON.stringify({ roms: [{ ...ROM, machines: [], amiga_forever_file: null }] }));
  assert.deepEqual(rom?.machines, []);
  assert.equal(rom?.amigaForeverFile, null);
  assert.deepEqual(parseKnownRoms('{"roms":[]}'), []);
});

test('machines are read', () => {
  const list = parseMachines(
    JSON.stringify({
      amiga_forever_folder: 'Some/Folder',
      rom_sizes: [262144, 524288],
      machines: [
        {
          id: 'a500',
          name: 'Amiga 500',
          kickstart: '1.3',
          preferred: ['rom-a', 'rom-b'],
          substitutes: [],
          optional: ['rom-c'],
          amiga_forever_file: 'amiga-os-130.rom',
          available: true,
          options: {
            chip_memory: [524288, 1048576],
            slow_memory: [0, 524288],
            default_chip_memory: 524288,
            default_slow_memory: 524288,
            max_drives: 4,
            video: ['pal', 'ntsc'],
          },
        },
        {
          // As a core from before machines could be started wrote it.
          id: 'a1200',
          name: 'Amiga 1200',
          kickstart: '3.1',
          preferred: ['rom-d'],
          substitutes: ['rom-e'],
          optional: [],
          amiga_forever_file: 'amiga-os-310-a1200.rom',
        },
      ],
    }),
  );
  assert.equal(list.amigaForeverFolder, 'Some/Folder');
  assert.deepEqual(list.romSizes, [262144, 524288]);
  assert.deepEqual(list.machines, [
    {
      id: 'a500',
      name: 'Amiga 500',
      kickstart: '1.3',
      preferred: ['rom-a', 'rom-b'],
      substitutes: [],
      optional: ['rom-c'],
      amigaForeverFile: 'amiga-os-130.rom',
      available: true,
      options: {
        chipMemory: [524288, 1048576],
        defaultChipMemory: 524288,
        slowMemory: [0, 524288],
        defaultSlowMemory: 524288,
        maxDrives: 4,
        video: ['pal', 'ntsc'],
      },
    },
    {
      id: 'a1200',
      name: 'Amiga 1200',
      kickstart: '3.1',
      preferred: ['rom-d'],
      substitutes: ['rom-e'],
      optional: [],
      amigaForeverFile: 'amiga-os-310-a1200.rom',
      available: false,
      options: null,
    },
  ]);
});

test('anything else is refused with a reason', () => {
  const bad: string[] = [
    'not json',
    '[]',
    'null',
    info({ size: -1 }),
    info({ size: 1.5 }),
    info({ size: '11' }),
    info({ sha1: 'abc' }),
    info({ sha1: SHA1.toUpperCase() }),
    info({ crc32: '1234567' }),
    info({ kind: 7 }),
    info({ kind: 'known', rom: null }),
    info({ kind: 'known', rom: { ...ROM, machines: 'a500' } }),
    info({ kind: 'known', rom: { ...ROM, machines: [1] } }),
    info({ kind: 'known', rom: { ...ROM, amiga_forever_file: 5 } }),
    info({ kind: 'known', rom: { ...ROM, name: undefined } }),
    info({ fault: 'broken' }),
    info({ fault: { kind: 'repeated' } }),
  ];
  for (const json of bad) {
    assert.throws(() => parseRomInfo(json), CoreFormatError, json);
  }
  assert.throws(() => parseKnownRoms('{"roms":{}}'), CoreFormatError);
  assert.throws(() => parseKnownRoms('{}'), CoreFormatError);
  assert.throws(() => parseMachines('{"machines":[]}'), CoreFormatError);
  assert.throws(() => parseMachines('{"amiga_forever_folder":"x","rom_sizes":[],"machines":[{}]}'), CoreFormatError);
});
