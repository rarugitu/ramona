// The loader together with the real core, as built into web/dist.

import assert from 'node:assert/strict';
import { test } from 'node:test';

import { Core, CoreError, unpack } from '../../src/core/core.ts';
import { parseKnownRoms, parseMachines, parseRomInfo } from '../../src/core/rom-json.ts';
import { builtCore, encodedRomBytes, madeUpBytes } from './helpers.ts';

test('packed results split into address and length', () => {
  assert.deepEqual(unpack(0n), { ptr: 0, len: 0 });
  assert.deepEqual(unpack(0x0000_0001_0000_0002n), { ptr: 1, len: 2 });
  assert.deepEqual(unpack(0x0011_0000_0000_0400n), { ptr: 0x110000, len: 0x400 });
  // WebAssembly hands a result with the top bit set over as a negative number.
  assert.deepEqual(unpack(-1n), { ptr: 0xffff_ffff, len: 0xffff_ffff });
  assert.deepEqual(unpack(BigInt.asIntN(64, 0x8000_0000_0000_0010n)), { ptr: 0x8000_0000, len: 16 });
});

test('the core module imports nothing and exports the documented interface', () => {
  const module = new WebAssembly.Module(builtCore());
  assert.deepEqual(WebAssembly.Module.imports(module), []);
  const exports = WebAssembly.Module.exports(module)
    .map((entry) => `${entry.kind} ${entry.name}`)
    .sort();
  assert.deepEqual(exports, [
    'function ramona_alloc',
    'function ramona_disk_eject',
    'function ramona_disk_export',
    'function ramona_disk_export_data',
    'function ramona_disk_export_release',
    'function ramona_disk_insert',
    'function ramona_disk_write_protect',
    'function ramona_free',
    'function ramona_identify_rom',
    'function ramona_init',
    'function ramona_key_map',
    'function ramona_known_roms',
    'function ramona_last_panic',
    'function ramona_machine_audio',
    'function ramona_machine_audio_clear',
    'function ramona_machine_frame',
    'function ramona_machine_joystick',
    'function ramona_machine_key',
    'function ramona_machine_key_code',
    'function ramona_machine_mouse_buttons',
    'function ramona_machine_mouse_move',
    'function ramona_machine_power_cycle',
    'function ramona_machine_reset',
    'function ramona_machine_run_frame',
    'function ramona_machine_start',
    'function ramona_machine_status',
    'function ramona_machine_stop',
    'function ramona_machines',
    'function ramona_version',
    'memory memory',
  ]);
});

test('the core tells its version, its table and its machines', async () => {
  const core = await Core.load(builtCore());
  assert.match(await core.version(), /^\d+\.\d+\.\d+/);

  const table = parseKnownRoms(await core.knownRoms());
  const ids = new Set(table.map((rom) => rom.id));
  assert.equal(ids.size, table.length, 'identifiers are unique');
  assert.equal(new Set(table.map((rom) => rom.sha1)).size, table.length, 'checksums are unique');

  const list = parseMachines(await core.machines());
  assert.ok(list.amigaForeverFolder.length > 0);
  for (const machine of list.machines) {
    assert.ok(machine.preferred.length > 0, `${machine.id} has a default Kickstart`);
    assert.ok(machine.amigaForeverFile.endsWith('.rom'));
    for (const id of [...machine.preferred, ...machine.substitutes, ...machine.optional]) {
      assert.ok(ids.has(id), `${machine.id} names ${id}, which is in the table`);
      assert.ok(table.find((rom) => rom.id === id)?.machines.includes(machine.id), `${id} serves ${machine.id}`);
    }
  }
});

test('files are identified by their content', async () => {
  const core = await Core.load(builtCore());

  const encoded = parseRomInfo(await core.identifyRom(encodedRomBytes()));
  assert.equal(encoded.kind, 'encoded');
  assert.equal(encoded.size, 262_155);
  assert.equal(encoded.rom, null);

  const wrongSize = parseRomInfo(await core.identifyRom(madeUpBytes(1000)));
  assert.equal(wrongSize.kind, 'not-a-rom');
  assert.equal(wrongSize.size, 1000);

  const unknown = parseRomInfo(await core.identifyRom(madeUpBytes(262_144)));
  assert.equal(unknown.kind, 'unrecognised');
  assert.equal(unknown.size, 262_144);
  assert.equal(unknown.fault, null);
  // The checksum is the SHA-1 of the content, which Node can confirm.
  const digest = await crypto.subtle.digest('SHA-1', madeUpBytes(262_144));
  assert.equal(unknown.sha1, Buffer.from(digest).toString('hex'));

  const empty = parseRomInfo(await core.identifyRom(new Uint8Array()));
  assert.equal(empty.kind, 'not-a-rom');
  assert.equal(empty.sha1, 'da39a3ee5e6b4b0d3255bfef95601890afd80709');
});

test('many calls do not exhaust the core', async () => {
  const core = await Core.load(builtCore());
  const data = madeUpBytes(524_288, 3);
  for (let round = 0; round < 200; round += 1) {
    assert.equal(parseRomInfo(await core.identifyRom(data)).kind, 'unrecognised');
  }
  assert.equal(core.stops, 0);
});

test('a view into a larger buffer is read correctly', async () => {
  const core = await Core.load(builtCore());
  const large = new Uint8Array(4096);
  large.set(madeUpBytes(1000), 100);
  const view = large.subarray(100, 1100);
  const direct = parseRomInfo(await core.identifyRom(madeUpBytes(1000)));
  assert.equal(parseRomInfo(await core.identifyRom(view)).sha1, direct.sha1);
});

test('a core that stops is reported and replaced', async () => {
  const core = await Core.load(builtCore());
  await assert.rejects(core.provokeStop(), (error: unknown) => {
    assert.ok(error instanceof CoreError);
    assert.equal(error.kind, 'stopped');
    // The message is the panic message from Rust.
    assert.match(error.message, /The core stopped: panicked at .*ramona_identify_rom: null address/);
    return true;
  });
  assert.equal(core.stops, 1);
  // The next call runs on a fresh instance.
  assert.match(await core.version(), /^\d+\.\d+\.\d+/);
  assert.equal(parseRomInfo(await core.identifyRom(madeUpBytes(1000))).kind, 'not-a-rom');
  assert.equal(core.stops, 1);
});

test('something that is not the core is refused', async () => {
  await assert.rejects(Core.load(new Uint8Array([1, 2, 3, 4])), (error: unknown) => {
    assert.ok(error instanceof CoreError);
    assert.equal(error.kind, 'not-a-core');
    return true;
  });
  // A valid, empty module: the 8-byte header of WebAssembly and nothing else.
  const emptyModule = new Uint8Array([0x00, 0x61, 0x73, 0x6d, 0x01, 0x00, 0x00, 0x00]);
  await assert.rejects(Core.load(emptyModule), /exports no memory/);
});
