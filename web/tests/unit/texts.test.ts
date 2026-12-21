import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import path from 'node:path';
import { test } from 'node:test';

import { parseRoute, routeHash } from '../../src/app/router.ts';
import { isMac, shortcutModifiers } from '../../src/app/keyboard-layout.ts';
import { texts } from '../../src/app/texts.ts';
import { adfFileName, formatAge, formatBytes, formatCount } from '../../src/shared/format.ts';
import { repoDir } from './helpers.ts';

const guide = readFileSync(path.join(repoDir, 'docs', 'rom-guide.md'), 'utf8');

test('the import verdicts are the ones the ROM guide explains', () => {
  // docs/rom-guide.md, "If Ramona does not recognise a file".
  const verdicts = texts.roms.verdict;
  for (const label of [verdicts.encoded, verdicts.otherMachine, verdicts.unrecognised, verdicts.notARom]) {
    assert.ok(guide.includes(`"${label}"`), `the ROM guide does not explain "${label}"`);
  }
});

test('the product is described the way the project decided', () => {
  // Decision D27 in docs/PRD.md.
  assert.equal(texts.app.description, 'An Amiga emulator for your web browser.');
  assert.equal(texts.app.name, 'Ramona');
  // The non-affiliation statement names the same parties as README.md.
  for (const party of ['the owners of the Amiga trademarks', 'Cloanto', 'Hyperion Entertainment']) {
    assert.ok(texts.app.footer.includes(party), party);
  }
});

test('the ROM explanation says what requirement ROM-1 asks for', () => {
  const all = [...texts.roms.about, ...texts.roms.sources, texts.roms.licence, texts.roms.local].join(' ');
  for (const needed of ['copyrighted', 'your own', 'Amiga Forever', 'real machine', 'AROS', 'does not judge', 'for you to check']) {
    assert.ok(all.includes(needed), `the explanation lacks "${needed}"`);
  }
  // No address of any kind: the interface never links to a download.
  assert.ok(!/https?:|www\./.test(JSON.stringify(texts.roms)), 'the ROM texts contain a web address');
});

test('report texts carry the facts', () => {
  assert.equal(texts.roms.reportSummary(1, 0, 0, 1), '1 file examined: 0 kept, 1 left out.');
  assert.equal(texts.roms.reportSummary(40, 2, 1, 37), '40 files examined: 2 kept, 1 already stored, 37 left out.');
  const detail = texts.roms.detail.unrecognised(262144, 'ab'.repeat(20));
  assert.ok(detail.includes('262,144 bytes'));
  assert.ok(detail.includes('ab'.repeat(20)));
  assert.equal(texts.storage.roms(0, 0), 'No ROM is stored.');
  assert.equal(texts.storage.roms(1, 262144), '1 ROM stored, 256 KB in all.');
  assert.equal(texts.storage.roms(2, 786432), '2 ROMs stored, 768 KB in all.');
});

test('routes', () => {
  assert.deepEqual(parseRoute(''), { view: 'library', anchor: null });
  assert.deepEqual(parseRoute('#/roms'), { view: 'roms', anchor: null });
  assert.deepEqual(parseRoute('#/help/aros-rom'), { view: 'help', anchor: 'aros-rom' });
  assert.deepEqual(parseRoute('#/nowhere'), { view: 'library', anchor: null });
  assert.deepEqual(parseRoute('#/help/<script>'), { view: 'help', anchor: null });
  assert.equal(routeHash('storage'), '#/storage');
  assert.equal(routeHash('help', 'rom-guide'), '#/help/rom-guide');
  assert.deepEqual(parseRoute(routeHash('help', 'encoded-roms')), { view: 'help', anchor: 'encoded-roms' });
});

test('sizes, counts and ages for people', () => {
  assert.equal(formatBytes(0), '0 bytes');
  assert.equal(formatBytes(1), '1 byte');
  assert.equal(formatBytes(1023), '1023 bytes');
  assert.equal(formatBytes(1024), '1 KB');
  assert.equal(formatBytes(262144), '256 KB');
  assert.equal(formatBytes(1572864), '1.5 MB');
  assert.equal(formatBytes(5 * 1024 * 1024), '5 MB');
  assert.equal(formatBytes(300 * 1024 * 1024 * 1024), '300 GB');
  assert.equal(formatBytes(-1), '?');
  assert.equal(formatCount(262144), '262,144');
  assert.equal(formatCount(999), '999');
  assert.equal(formatCount(1234567), '1,234,567');
  assert.equal(formatAge(5_000), 'less than a minute');
  assert.equal(formatAge(60_000), '1 minute');
  assert.equal(formatAge(3 * 3_600_000), '3 hours');
  assert.equal(formatAge(3 * 3_600_000 + 60_000), '3 hours 1 minute');
  assert.equal(formatAge(7 * 86_400_000 + 2 * 3_600_000), '7 days 2 hours');
  assert.equal(formatAge(86_400_000), '1 day');
});

test('a disk is saved under the name of its image, as an ADF', () => {
  assert.equal(adfFileName('Game.adf'), 'Game.adf');
  assert.equal(adfFileName('Game.ADZ'), 'Game.adf');
  assert.equal(adfFileName('Game (Disk 1).adf.gz'), 'Game (Disk 1).adf');
  assert.equal(adfFileName('folder/inner\\Game.adf'), 'Game.adf');
  assert.equal(adfFileName('image'), 'image.adf');
  assert.equal(adfFileName('.adf'), 'disk.adf');
  assert.equal(adfFileName(''), 'disk.adf');
});

test('the Machine view’s texts carry the facts', () => {
  const t = texts.machine;
  assert.equal(t.driveLight(0, 'empty', 0), 'DF0: empty');
  assert.equal(t.driveLight(1, 'busy', 40), 'DF1: working, track 40');
  assert.equal(t.driveLight(0, 'idle', 3), 'DF0: idle');
  assert.equal(t.dropped(1), '1 frame dropped');
  assert.equal(t.dropped(1234), '1,234 frames dropped');
  assert.equal(t.speed(100, false, 1), 'Speed: 100 % of a real machine');
  assert.equal(t.speed(412, true, 1), 'Speed: 412 % of a real machine, loading fast');
  // Decision D69: the speed the user chose is named with the speed reached.
  assert.equal(t.speed(199, false, 2), 'Speed: 199 % of a real machine, set to 2×');
  assert.equal(t.speed(530, true, 4), 'Speed: 530 % of a real machine, loading fast, set to 4×');
  assert.equal(t.speedUp(4), 'Speed 4×');
  assert.ok(t.downloadedPartly('Game.adf', 2).includes('2 tracks'));
  assert.ok(t.downloadedPartly('Game.adf', 1).includes('1 track '));
  // The way out of the captured keyboard is named wherever the capture is.
  for (const text of [t.keyboardHint, t.keyboardCaptured]) assert.ok(text.includes(`${shortcutModifiers(isMac())}+K`), text);
  assert.ok(t.mouseCaptured.includes('Esc'));
  // No legal assurance, and no address of any kind.
  assert.ok(!/https?:|www\./.test(JSON.stringify(t)));
  assert.ok(t.needsRom('Amiga 500', 'Kickstart 1.3').includes('Ramona ships no Kickstart'));
});
