// ROM setup: the explanation, importing, the report, the machines, and the
// stored ROMs (requirements ROM-1, ROM-2, ROM-3, ROM-5, ROM-8).
//
// No real ROM is used, here or anywhere in the repository. The files that
// are imported are made up; a stored ROM is a made-up record put into the
// app's storage through a test hook.

import { createHash } from 'node:crypto';

import type { Page } from '@playwright/test';

import type { TestHooks } from './hooks/store-hooks.ts';
import { expect, test } from './fixtures.ts';
import { encodedRomBytes, madeUpBytes, openApp, watchErrors } from './helpers.ts';

const unknownRom = madeUpBytes(262_144);
const unknownRomSha1 = createHash('sha1').update(unknownRom).digest('hex');

/** The made-up files of an import, with what the app has to say about each. */
const FILES = [
  { name: 'encoded.rom', bytes: encodedRomBytes(), status: 'encoded', verdict: 'Encoded ROM' },
  { name: 'unknown.rom', bytes: unknownRom, status: 'unrecognised', verdict: 'Unrecognised ROM' },
  { name: 'wrong-size.rom', bytes: madeUpBytes(1000), status: 'not-a-rom', verdict: 'Not a ROM' },
  { name: 'notes.txt', bytes: new TextEncoder().encode('hello'), status: 'not-a-rom', verdict: 'Not a ROM' },
  { name: 'video.bin', bytes: new Uint8Array(3 * 1024 * 1024), status: 'too-large', verdict: 'Not a ROM' },
] as const;

/** What the app's storage holds, read straight from IndexedDB. */
async function storedCounts(page: Page): Promise<{ meta: number; data: number }> {
  return page.evaluate(
    () =>
      new Promise<{ meta: number; data: number }>((resolve, reject) => {
        const opening = indexedDB.open('ramona');
        opening.onerror = () => reject(new Error('the database could not be opened'));
        opening.onsuccess = () => {
          const database = opening.result;
          const transaction = database.transaction(['rom-meta', 'rom-data'], 'readonly');
          const meta = transaction.objectStore('rom-meta').count();
          const data = transaction.objectStore('rom-data').count();
          transaction.oncomplete = () => {
            database.close();
            resolve({ meta: meta.result, data: data.result });
          };
        };
      }),
  );
}

async function expectReport(page: Page, prefix = ''): Promise<void> {
  const report = page.locator('#import-report');
  await expect(report.locator('.report-summary')).toHaveText('5 files examined: 0 kept, 5 left out.');
  await expect(report.locator('table.report-kept')).toHaveCount(0);
  await expect(report.locator('table.report-left-out caption')).toHaveText('Left out (5)');

  for (const file of FILES) {
    const row = report.locator('tbody tr', { has: page.getByRole('rowheader', { name: prefix + file.name, exact: true }) });
    await expect(row).toHaveAttribute('data-status', file.status);
    await expect(row.locator('td').first()).toHaveText(file.verdict);
  }
  const detail = (name: string) =>
    report.locator('tbody tr', { has: page.getByRole('rowheader', { name: prefix + name, exact: true }) }).locator('.detail');
  await expect(detail('encoded.rom')).toContainText('Ramona does not use encoded ROMs');
  // An unrecognised file is reported with its size and its SHA-1 (requirement ROM-11).
  await expect(detail('unknown.rom')).toContainText('Size: 262,144 bytes.');
  await expect(detail('unknown.rom')).toContainText(`SHA-1: ${unknownRomSha1}.`);
  await expect(detail('wrong-size.rom')).toContainText('Wrong size or content.');
  await expect(detail('video.bin')).toContainText('3 MB: larger than any ROM. The file was not read.');

  // Nothing of it is kept.
  await expect(page.locator('#stored-roms').getByText('No ROM is stored.')).toBeVisible();
  expect(await storedCounts(page)).toEqual({ meta: 0, data: 0 });
}

test('the ROM screen explains what is needed, and links to no download', async ({ page }) => {
  await openApp(page, '#/roms');
  const view = page.locator('#view-roms');
  for (const text of [
    'A Kickstart ROM is the system software built into every Amiga.',
    'Ramona ships none',
    'Kickstart ROMs are copyrighted, so the file has to be your own. Use only files that you have the right to use.',
    'Amiga Forever, a commercial package from Cloanto.',
    'the ROM can be read out of the real machine',
    'The free AROS ROM',
    'Ramona does not judge whether your use of a ROM is covered by its licence.',
    'for example in the Amiga Forever licence agreement',
    'Your files never leave this device.',
  ]) {
    await expect(view).toContainText(text);
  }
  // Outside the guide, the screen has no link that leaves the app.
  expect(await view.locator('a:not([href^="#/"])').count()).toBe(0);
});

test('the machines are listed with the Kickstart each needs and where to find it', async ({ page, coreFacts }) => {
  await openApp(page, '#/roms');
  const rows = page.locator('table.machines tbody tr');
  await expect(rows).toHaveCount(coreFacts.machines.machines.length);
  expect(coreFacts.machines.machines.length).toBeGreaterThan(0);

  // What is expected comes from the core's own data, not from this test.
  for (const machine of coreFacts.machines.machines) {
    const row = page.locator(`table.machines tr[data-machine="${machine.id}"]`);
    await expect(row.getByRole('rowheader')).toHaveText(machine.name);
    await expect(row).toHaveAttribute('data-ready', 'false');
    await expect(row).toContainText(`Needs Kickstart ${machine.kickstart}`);
    // The exact file name and the folder, for a ROM that is missing (requirement ROM-5).
    await expect(row.locator('code').nth(0)).toHaveText(machine.amigaForeverFile);
    await expect(row.locator('code').nth(1)).toHaveText(coreFacts.machines.amigaForeverFolder);
  }
  expect(coreFacts.machines.amigaForeverFolder).toBe('Amiga Files/Shared/rom');

  // The same on the Library view, in short, and the Machine view offers
  // every machine as a choice, with what the chosen one needs.
  await expect(page.locator('#view-library .machine-list li')).toHaveCount(coreFacts.machines.machines.length);
  await page.goto('app/#/machine');
  await expect(page.locator('#view-machine label.choice')).toHaveCount(coreFacts.machines.machines.length);
  const chosen = coreFacts.machines.machines.find((machine) => machine.available);
  await expect(page.locator('#view-machine .model-kickstart')).toContainText(`Needs Kickstart ${chosen?.kickstart}`);
  await expect(page.locator('#view-machine .model-kickstart code').first()).toHaveText(chosen?.amigaForeverFile ?? '');
});

test('files chosen with the file picker are examined, reported, and not kept', async ({ page }) => {
  const errors = watchErrors(page);
  await openApp(page, '#/roms');
  await expect(page.locator('#import-report')).toContainText('Nothing has been imported in this session.');
  await expect(page.getByRole('button', { name: 'Choose files…' })).toBeEnabled();

  await page.locator('input[data-picker="files"]').setInputFiles(
    FILES.map((file) => ({ name: file.name, mimeType: 'application/octet-stream', buffer: Buffer.from(file.bytes) })),
  );
  await expectReport(page);

  // Machines are as before, and the browser was not asked to protect
  // anything: there is nothing to protect yet (requirement DATA-1).
  await expect(page.locator('table.machines tr[data-ready="true"]')).toHaveCount(0);
  expect(errors).toEqual([]);

  // The same files again give the same report: nothing was remembered.
  await page.locator('input[data-picker="files"]').setInputFiles(
    FILES.map((file) => ({ name: file.name, mimeType: 'application/octet-stream', buffer: Buffer.from(file.bytes) })),
  );
  await expectReport(page);
});

test('the file picker button opens the picker, for several files', async ({ page }) => {
  await openApp(page, '#/roms');
  const chooser = page.waitForEvent('filechooser');
  await page.getByRole('button', { name: 'Choose files…' }).click();
  expect((await chooser).isMultiple()).toBe(true);
});

test('files dropped on the page are examined, from the views that have no drop of their own', async ({ page }) => {
  const errors = watchErrors(page);
  // On the Library view a drop adds games, and on the Machine view it is a
  // disk for DF0: `library.spec.ts` and `machine.spec.ts` test those.
  await openApp(page, '#/storage');

  const transfer = await page.evaluateHandle(
    (files) => {
      const data = new DataTransfer();
      for (const file of files) data.items.add(new File([Uint8Array.from(atob(file.base64), (c) => c.charCodeAt(0))], file.name));
      return data;
    },
    FILES.map((file) => ({ name: file.name, base64: Buffer.from(file.bytes).toString('base64') })),
  );

  // While files hover over the page, the page says what a drop will do.
  await page.dispatchEvent('body', 'dragenter', { dataTransfer: transfer });
  await expect(page.locator('.drop-overlay')).toBeVisible();
  await page.dispatchEvent('body', 'dragover', { dataTransfer: transfer });
  await page.dispatchEvent('body', 'drop', { dataTransfer: transfer });
  await expect(page.locator('.drop-overlay')).toBeHidden();

  // The drop leads to the ROM screen and its report.
  await expect(page.getByRole('heading', { level: 1 })).toHaveText('Kickstart ROMs');
  await expectReport(page);
  expect(errors).toEqual([]);
});

test('ROM files are taken for ROMs on the Library view and the Machine view too (requirement ROM-2)', async ({ page }) => {
  const errors = watchErrors(page);
  const drop = async (files: { name: string; size: number }[]): Promise<void> => {
    const transfer = await page.evaluateHandle((list) => {
      const data = new DataTransfer();
      for (const { name, size } of list) {
        // Made-up bytes: no ROM and no disk.
        const bytes = new Uint8Array(size);
        for (let index = 0; index < size; index += 1) bytes[index] = (index * 13 + (index >> 8)) & 0xff;
        data.items.add(new File([bytes], name));
      }
      return data;
    }, files);
    await page.dispatchEvent('body', 'dragenter', { dataTransfer: transfer });
    await page.dispatchEvent('body', 'drop', { dataTransfer: transfer });
  };
  const summary = page.locator('#import-report .report-summary');
  for (const view of ['library', 'machine']) {
    await openApp(page, `#/${view}`);
    await drop([
      { name: 'made-up.rom', size: 262_144 },
      { name: 'rom.key', size: 100 },
    ]);
    await expect(page.getByRole('heading', { level: 1 })).toHaveText('Kickstart ROMs');
    await expect(summary).toHaveText('2 files examined: 0 kept, 2 left out.');
  }

  // Together with a game each goes to its own place, and the library stays in sight.
  await openApp(page, '#/library');
  await drop([
    { name: 'made-up.rom', size: 524_288 },
    { name: 'Both.adf', size: 901_120 },
    { name: 'Protected.ipf', size: 5_000 },
  ]);
  const report = page.locator('#library-report');
  await expect(report.locator('.report-summary')).toHaveText('2 files examined: 1 disk added (1 new game), 1 left out.');
  await expect(report).toContainText('Unsupported format: IPF files are not supported yet. Support for this format is planned for after version 1.0.');
  await expect(page.getByRole('heading', { level: 1 })).toHaveText('Library');
  await page.goto('app/#/roms');
  await expect(summary).toHaveText('1 file examined: 0 kept, 1 left out.');
  expect(errors).toEqual([]);
});

test('a folder chosen with the folder picker is reported with its paths', async ({ page, browserName }, testInfo) => {
  await openApp(page, '#/roms');
  const input = page.locator('input[data-picker="folder"]');
  test.skip((await input.count()) === 0, `${browserName} cannot choose folders, so the app offers no folder button`);

  const { mkdirSync, writeFileSync } = await import('node:fs');
  const folder = testInfo.outputPath('rom');
  mkdirSync(`${folder}/extra`, { recursive: true });
  for (const file of FILES) writeFileSync(`${folder}/${file.name === 'notes.txt' ? 'extra/' : ''}${file.name}`, file.bytes);

  let chosen = true;
  try {
    await input.setInputFiles(folder);
  } catch {
    chosen = false;
  }
  test.skip(!chosen, `Playwright cannot hand a folder to a file input in ${browserName}`);

  const report = page.locator('#import-report');
  await expect(report.locator('.report-summary')).toHaveText('5 files examined: 0 kept, 5 left out.');
  await expect(report.getByRole('rowheader', { name: 'rom/encoded.rom', exact: true })).toBeVisible();
  await expect(report.getByRole('rowheader', { name: 'rom/extra/notes.txt', exact: true })).toBeVisible();
  expect(await storedCounts(page)).toEqual({ meta: 0, data: 0 });
});

test('a stored ROM is listed, makes its machine ready, and can be deleted', async ({ page, installHooks, coreFacts }) => {
  const errors = watchErrors(page);
  await openApp(page, '#/roms');
  await installHooks(page);

  // A made-up record under the identity of a table entry: the bytes are
  // not a ROM, and nothing in the shell looks at them.
  const machine = coreFacts.machines.machines[0];
  const rom = coreFacts.table.find((entry) => entry.id === machine?.preferred[0]);
  test.skip(machine === undefined || rom === undefined, 'the core lists no machine with a Kickstart of its own');
  if (machine === undefined || rom === undefined) return;

  const results = await page.evaluate(
    async ({ entry, bytes }) => {
      const hooks = (globalThis as typeof globalThis & { __ramonaTest: TestHooks }).__ramonaTest;
      const store = await hooks.RomStore.open();
      const data = new Uint8Array(bytes);
      const first = await store.put(entry, data, entry.sha1);
      // An identical file is stored once (requirement LIB-2 applied to ROMs).
      const second = await store.put(entry, data, entry.sha1);
      const read = await store.bytes(entry.sha1);
      store.close();
      return { first, second, length: read?.length, lastByte: read?.[read.length - 1] };
    },
    { entry: rom, bytes: Array.from(madeUpBytes(2048, 9)) },
  );
  expect(results).toEqual({ first: 'added', second: 'already-stored', length: 2048, lastByte: madeUpBytes(2048, 9)[2047] });
  expect(await storedCounts(page)).toEqual({ meta: 1, data: 1 });

  // After a restart the app shows what is stored.
  await page.reload();
  await openApp(page, '#/roms');
  const stored = page.locator('#stored-roms');
  const item = stored.locator(`li[data-sha1="${rom.sha1}"]`);
  await expect(stored.locator('li')).toHaveCount(1);
  await expect(item).toContainText(rom.name);
  await expect(item).toContainText('2 KB');
  await expect(stored.getByText('No ROM is stored.')).toBeHidden();

  const row = page.locator(`table.machines tr[data-machine="${machine.id}"]`);
  await expect(row).toHaveAttribute('data-ready', 'true');
  await expect(row).toContainText(`Ready, with ${rom.name}`);
  await expect(page.locator('table.machines tr[data-ready="true"]')).toHaveCount(
    coreFacts.machines.machines.filter((other) => other.preferred.includes(rom.id) || other.substitutes.includes(rom.id)).length,
  );
  await page.goto('app/#/storage');
  await expect(page.locator('#view-storage')).toContainText('1 ROM stored, 2 KB in all.');
  await page.goto('app/#/library');
  await expect(page.locator('#view-library .machine-list')).toContainText(`Ready, with ${rom.name}`);

  // Deleting asks first, and "Keep it" keeps it.
  await page.goto('app/#/roms');
  await item.getByRole('button', { name: `Delete ${rom.name}` }).click();
  await expect(item).toContainText(`Delete ${rom.name} from this browser?`);
  await expect(item.getByRole('button', { name: 'Keep it' })).toBeFocused();
  await item.getByRole('button', { name: 'Keep it' }).click();
  await expect(stored.locator('li')).toHaveCount(1);
  await expect(item.getByRole('button', { name: `Delete ${rom.name}` })).toBeFocused();
  expect(await storedCounts(page)).toEqual({ meta: 1, data: 1 });

  // "Delete it" removes the record and the bytes, and says so.
  await item.getByRole('button', { name: `Delete ${rom.name}` }).click();
  await item.getByRole('button', { name: 'Delete it' }).click();
  await expect(stored.locator('li')).toHaveCount(0);
  await expect(stored.locator('.announce')).toHaveText(`${rom.name} was deleted.`);
  await expect(stored.locator('.announce')).toBeFocused();
  await expect(stored.getByText('No ROM is stored.')).toBeVisible();
  await expect(row).toHaveAttribute('data-ready', 'false');
  expect(await storedCounts(page)).toEqual({ meta: 0, data: 0 });

  // And it stays deleted.
  await page.reload();
  await openApp(page, '#/roms');
  await expect(page.locator('#stored-roms li')).toHaveCount(0);
  expect(errors).toEqual([]);
});

test('a stored ROM that the table no longer lists is still shown and can be deleted', async ({ page, installHooks }) => {
  await openApp(page, '#/roms');
  await installHooks(page);
  await page.evaluate(async () => {
    const hooks = (globalThis as typeof globalThis & { __ramonaTest: TestHooks }).__ramonaTest;
    const store = await hooks.RomStore.open();
    const sha1 = 'ab'.repeat(20);
    await store.put(
      {
        id: 'made-up-9.9',
        name: 'Made-up ROM 9.9',
        version: '9.9',
        revision: '99.001',
        size: 16,
        crc32: '00000000',
        sha1,
        machines: ['a500'],
        amigaForeverFile: null,
      },
      new Uint8Array(16),
      sha1,
    );
    store.close();
  });
  await page.reload();
  await openApp(page, '#/roms');
  const item = page.locator('#stored-roms li');
  await expect(item).toHaveCount(1);
  await expect(item).toContainText('Made-up ROM 9.9');
  await expect(item).toContainText('Not in the table of this version of Ramona');
  // It serves the Amiga 500 by its own record, but is not the Kickstart that machine needs.
  await expect(page.locator('table.machines tr[data-machine="a500"]')).toHaveAttribute('data-ready', 'false');
  await expect(page.locator('table.machines tr[data-machine="a500"]')).toContainText('Also stored: Made-up ROM 9.9.');

  await item.getByRole('button', { name: 'Delete Made-up ROM 9.9' }).click();
  await item.getByRole('button', { name: 'Delete it' }).click();
  await expect(page.locator('#stored-roms li')).toHaveCount(0);
  expect(await storedCounts(page)).toEqual({ meta: 0, data: 0 });
});

test('the storage screen says in plain words whether the data is protected', async ({ page }) => {
  // The browser's answer is put in by the test, so both answers can be seen.
  await page.addInitScript(() => {
    const state = { persisted: false, asked: 0, grant: false };
    (window as Window & { __storageTest?: typeof state }).__storageTest = state;
    // On the prototype, not on `navigator.storage` itself: WebKit may make
    // that object anew, and a method put on the old one would be gone.
    StorageManager.prototype.persisted = () => Promise.resolve(state.persisted);
    StorageManager.prototype.persist = () => {
      state.asked += 1;
      state.persisted = state.grant;
      return Promise.resolve(state.grant);
    };
  });
  await openApp(page, '#/storage');
  const view = page.locator('#view-storage');
  const asked = (): Promise<number> =>
    page.evaluate(() => (window as Window & { __storageTest?: { asked: number } }).__storageTest?.asked ?? -1);

  await expect(view).toContainText('Everything Ramona stores is in this browser, on this device.');
  await expect(view.locator('.protection')).toContainText('Not protected.');
  await expect(view).toContainText('Ramona asks the browser to protect its data after your first import.');
  // Opening the app does not ask by itself.
  expect(await asked()).toBe(0);

  // The browser declines.
  await view.getByRole('button', { name: 'Ask the browser to protect Ramona’s data' }).click();
  await expect(view).toContainText('Ramona asked, and the browser declined.');
  await expect(view.locator('.protection')).toContainText('Not protected.');
  expect(await asked()).toBe(1);

  // The browser agrees.
  await page.evaluate(() => {
    const state = (window as Window & { __storageTest?: { grant: boolean } }).__storageTest;
    if (state) state.grant = true;
  });
  await view.getByRole('button', { name: 'Ask the browser to protect Ramona’s data' }).click();
  await expect(view.locator('.protection')).toContainText('Protected. This browser has agreed to keep Ramona’s data');
  await expect(view.getByRole('button', { name: 'Ask the browser to protect Ramona’s data' })).toBeHidden();
  expect(await asked()).toBe(2);

  await expect(view).toContainText(/Ramona uses about .+ of the .+ that this browser offers it\.|does not say how much space/);
  await expect(view).toContainText('No ROM is stored.');
});
