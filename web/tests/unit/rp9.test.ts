// What a package asks for, in Ramona's terms (requirement LIB-17), with the
// machines and the table of ROMs that the core really has.

import assert from 'node:assert/strict';
import { test } from 'node:test';

import { Core } from '../../src/core/core.ts';
import { parseKnownRoms, parseMachines } from '../../src/core/rom-json.ts';
import { allMachineStatuses, type RomFacts } from '../../src/app/machines.ts';
import { packageSetup, packedVersion } from '../../src/app/rp9.ts';
import { builtCore } from './helpers.ts';

test('a package chooses the machine and the Kickstart that Ramona has', async () => {
  const core = await Core.load(builtCore());
  const table = parseKnownRoms(await core.knownRoms());
  const { machines } = parseMachines(await core.machines());
  const about = (system: string | null, rom: string | null = null, video: string | null = null) => ({ title: null, system, rom, video });
  const setup = (asked: ReturnType<typeof about>, stored: RomFacts[] = []) => packageSetup(asked, allMachineStatuses(machines, table, stored), table);

  assert.deepEqual(['1.3', '1.2', '2.04', '3.1', '3.0'].map(packedVersion), ['130', '120', '204', '310', '300']);
  assert.deepEqual(setup(about('a-1200', '310')), { machine: 'a1200', lacking: null, settings: {} });
  assert.deepEqual(setup(about('a-500', '130', 'PAL')), { machine: 'a500', lacking: null, settings: {} });
  assert.deepEqual(setup(about('A-500', null, 'ntsc')), { machine: 'a500', lacking: null, settings: { video: 'ntsc' } });
  for (const system of ['a-500plus', 'a-500-plus', 'a-500+']) assert.equal(setup(about(system)).machine, 'a500plus');

  // Another Kickstart than the usual one, if the table has it for this machine; the stored one of several.
  const early = setup(about('a-500', '120')).settings.kickstart;
  assert.equal(table.find((rom) => rom.id === early)?.version, '1.2');
  const old = table.filter((rom) => rom.version === '3.0' && rom.machines.includes('a1200'));
  for (const rom of old) assert.equal(setup(about('a-1200', '300'), [rom]).settings.kickstart, rom.id);
  assert.deepEqual(setup(about('a-500', '310')).settings, {});
  assert.deepEqual(setup(about('a-500', 'any')).settings, {});

  // A machine that Ramona does not have, or none.
  assert.deepEqual(setup(about('a-600', '205')), { machine: null, lacking: 'Amiga 600', settings: {} });
  assert.deepEqual(setup(about('cd32')), { machine: null, lacking: 'cd32', settings: {} });
  assert.deepEqual(setup(about(null)), { machine: null, lacking: null, settings: {} });
});
