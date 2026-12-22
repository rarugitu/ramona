// The loader together with the real core, as built into web/dist.

import assert from 'node:assert/strict';
import { test } from 'node:test';

import { gzipSync } from 'node:zlib';

import { Core, CoreError, unpack } from '../../src/core/core.ts';
import { parseFormatAnswer, parseInspection } from '../../src/core/disk-json.ts';
import { parseKnownRoms, parseMachines, parseRomInfo } from '../../src/core/rom-json.ts';
import { diffImages } from '../../src/emu/disk-changes.ts';
import { builtCore, encodedRomBytes, madeUpBytes } from './helpers.ts';
import { diskBytes, DISK_SIZE, dmsLikeBytes, namedDisk } from '../disks.ts';
import { storedZip } from '../zip.ts';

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
    'function ramona_disk_all_changes',
    'function ramona_disk_changes',
    'function ramona_disk_changes_release',
    'function ramona_disk_eject',
    'function ramona_disk_export',
    'function ramona_disk_export_data',
    'function ramona_disk_export_release',
    'function ramona_disk_format',
    'function ramona_disk_format_data',
    'function ramona_disk_format_release',
    'function ramona_disk_insert',
    'function ramona_disk_insert_image',
    'function ramona_disk_inspect',
    'function ramona_disk_inspect_image',
    'function ramona_disk_inspect_picture',
    'function ramona_disk_inspect_release',
    'function ramona_disk_write_protect',
    'function ramona_free',
    'function ramona_identify_rom',
    'function ramona_init',
    'function ramona_key_map',
    'function ramona_known_roms',
    'function ramona_last_panic',
    'function ramona_machine_audio',
    'function ramona_machine_audio_clear',
    'function ramona_machine_fast_loading',
    'function ramona_machine_frame',
    'function ramona_machine_host_time',
    'function ramona_machine_joystick',
    'function ramona_machine_key',
    'function ramona_machine_key_code',
    'function ramona_machine_may_run_unthrottled',
    'function ramona_machine_mouse_buttons',
    'function ramona_machine_mouse_move',
    'function ramona_machine_power_cycle',
    'function ramona_machine_reset',
    'function ramona_machine_run_frame',
    'function ramona_machine_start',
    'function ramona_machine_status',
    'function ramona_machine_stop',
    'function ramona_machines',
    'function ramona_state_data',
    'function ramona_state_inspect',
    'function ramona_state_load',
    'function ramona_state_offer_disk',
    'function ramona_state_release',
    'function ramona_state_save',
    'function ramona_version',
    'memory memory',
  ]);
});

test('the core formats a disk with a name, and says what is wrong with one that cannot be (requirement DISK-6)', async () => {
  const core = await Core.load(builtCore());
  const made = await core.formatDisk('Highscores é', Date.UTC(2026, 4, 4, 10, 0, 0) / 1000);
  assert.equal(parseFormatAnswer(made.json), null);
  assert.equal(made.image?.length, 901_120);
  // Only the boot block's track and the root block's track hold anything: that is what is stored for the disk.
  assert.deepEqual(diffImages(new Uint8Array(901_120), made.image as Uint8Array).map((change) => [change.track, change.form]), [
    [0, 'sectors'],
    [80, 'sectors'],
  ]);
  const read = await core.inspectDisks('Highscores.adf', made.image as Uint8Array);
  assert.deepEqual(parseInspection(read.json).images.map((image) => [image.volume, image.dos, image.bootable]), [['Highscores é', true, false]]);

  for (const [name, reason] of [
    ['', /^The disk has no name\.$/],
    ['x'.repeat(31), /^The name of the disk has 31 characters, and 30 is the most\.$/],
    ['a:b', /^The name of a disk cannot contain ':'\.$/],
  ] as const) {
    const refused = await core.formatDisk(name, 0);
    assert.equal(refused.image, null);
    assert.match(parseFormatAnswer(refused.json) ?? '', reason);
  }
  assert.equal(core.stops, 0);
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

test('a file offered to the library is read: its disk images, and what is left out and why', async () => {
  const core = await Core.load(builtCore());
  const first = namedDisk('Made Up 1');
  const second = diskBytes(31);

  // A plain image: found, with its volume name, and handed back byte for byte.
  const plain = await core.inspectDisks('Moon Rally (Disk 1).adf', first);
  assert.deepEqual(parseInspection(plain.json), {
    images: [{ name: 'Moon Rally (Disk 1).adf', packing: 'plain', size: DISK_SIZE, volume: 'Made Up 1', dos: true, bootable: false }],
    skipped: [],
  });
  assert.equal(plain.images.length, 1);
  assert.ok(Buffer.from(plain.images[0] ?? []).equals(Buffer.from(first)));

  // A compressed image: unpacked, and named as the image it holds.
  const packed = await core.inspectDisks('River Quest.adz', gzipSync(second));
  const packedReport = parseInspection(packed.json);
  assert.deepEqual(packedReport.images, [{ name: 'River Quest.adf', packing: 'gzip', size: DISK_SIZE, volume: null, dos: false, bootable: false }]);
  assert.ok(Buffer.from(packed.images[0] ?? []).equals(Buffer.from(second)));

  // An archive with two disks, a text and a file that starts like a DMS archive.
  const archive = storedZip([
    { name: 'Moon Rally (Disk 1).adf', data: first },
    { name: 'notes.txt', data: new TextEncoder().encode('hello') },
    { name: 'Moon Rally (Disk 2).adf', data: second },
    { name: 'Old.dms', data: dmsLikeBytes() },
  ]);
  const found = await core.inspectDisks('Moon Rally.zip', archive);
  const report = parseInspection(found.json);
  assert.deepEqual(report.images.map((image) => [image.name, image.packing, image.volume]), [
    ['Moon Rally (Disk 1).adf', 'zip', 'Made Up 1'],
    ['Moon Rally (Disk 2).adf', 'zip', null],
  ]);
  assert.deepEqual(report.skipped, [
    { name: 'notes.txt', kind: 'not-a-disk-image', format: null, reason: 'Not a disk image.' },
    { name: 'Old.dms', kind: 'unsupported', format: 'dms', reason: 'Unsupported format: DMS files are not supported yet.' },
  ]);
  assert.equal(found.images.length, 2);
  assert.ok(Buffer.from(found.images[1] ?? []).equals(Buffer.from(second)));
  // The images are the caller's own copies, each with its own buffer.
  assert.equal(found.images[0]?.buffer.byteLength, DISK_SIZE);

  // Files that are no disk images at all.
  const cases: [string, Uint8Array, string, RegExp][] = [
    ['notes.txt', madeUpBytes(1000), 'not-a-disk-image', /^Not a disk image\.$/],
    ['empty.adf', new Uint8Array(), 'empty', /^The file is empty\.$/],
    ['short.adf', madeUpBytes(DISK_SIZE - 512, 3), 'wrong-size', /512 bytes are missing/],
    ['broken.zip', archive.subarray(0, archive.length - 40), 'damaged', /^Damaged archive: /],
    ['broken.adz', gzipSync(second).subarray(0, 5000), 'damaged', /^Damaged compressed file: /],
  ];
  for (const [name, data, kind, reason] of cases) {
    const result = await core.inspectDisks(name, data);
    const parsed = parseInspection(result.json);
    assert.deepEqual(parsed.images, [], name);
    assert.equal(result.images.length, 0, name);
    assert.deepEqual(parsed.skipped.map((item) => [item.name, item.kind]), [[name, kind]], name);
    assert.match(parsed.skipped[0]?.reason ?? '', reason, name);
  }

  // Many files in a row leave nothing behind in the core.
  for (let round = 0; round < 30; round += 1) assert.equal((await core.inspectDisks('again.zip', archive)).images.length, 2);
  assert.equal(core.stops, 0);
});

test('the answer about a file is checked before it is used', () => {
  assert.deepEqual(parseInspection('{"images":[],"skipped":[]}'), { images: [], skipped: [] });
  // A reason this version of the shell does not know keeps the core's sentence.
  assert.deepEqual(parseInspection('{"images":[],"skipped":[{"name":"x","kind":"brand-new","format":null,"reason":"A new reason."}]}').skipped, [
    { name: 'x', kind: 'other', format: null, reason: 'A new reason.' },
  ]);
  for (const json of ['[]', '{"images":[]}', '{"images":{},"skipped":[]}', '{"images":[7],"skipped":[]}', '{"images":[{"name":"x"}],"skipped":[]}', 'not json']) {
    assert.throws(() => parseInspection(json), json);
  }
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

test('an RP9 package is read: its disks, what it says about its title, and its picture (requirement LIB-17)', async () => {
  const core = await Core.load(builtCore());
  const text = (value: string): Uint8Array => new TextEncoder().encode(value);
  const picture = Uint8Array.of(0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 1, 2, 3);
  const manifest = (media: string): Uint8Array =>
    text(`<?xml version="1.0"?><rp9><application><description><title>Made &amp; Up</title></description><configuration><system>a-1200</system><rom>300</rom></configuration><media>${media}</media></application></rp9>`);
  const result = await core.inspectDisks('Made Up.rp9', storedZip([
    { name: 'b.adf', data: diskBytes(2) },
    { name: 'a.adf', data: diskBytes(1) },
    { name: 'rp9-manifest.xml', data: manifest('<floppy priority="2">a.adf</floppy><floppy priority="1">b.adf</floppy>') },
    { name: 'rp9-preview.png', data: picture },
  ]));
  const report = parseInspection(result.json);
  assert.deepEqual(report.images.map((image) => image.name), ['b.adf', 'a.adf']);
  assert.deepEqual(report.package, { title: 'Made & Up', system: 'a-1200', rom: '300', video: null });
  assert.deepEqual([report.skipped, result.picture], [[], picture]);

  const hard = await core.inspectDisks('Hard.rp9', storedZip([{ name: 'rp9-manifest.xml', data: manifest('<harddrive>x.hdf</harddrive>') }]));
  assert.deepEqual(parseInspection(hard.json).skipped.map(({ name, format }) => [name, format]), [['Hard.rp9', 'hard-disk']]);
  assert.equal(hard.picture, null, 'nothing of the package before is left');
  assert.throws(() => parseInspection('{"images":[],"skipped":[],"package":7}'));
});
