// The game library in the browser: importing, grouping, changing entries,
// playing, swapping disks, and keeping what a machine writes. Every disk is
// made up (`tests/disks.ts`), every title is invented, and the machine runs
// the test ROM of `tests/test-rom.ts`: no game, no Workbench disk and no
// Kickstart is used.

import { deflateRawSync, gzipSync } from 'node:zlib';

import type { Download, Locator, Page } from '@playwright/test';

import { DEFAULT_PLAY_SETTINGS } from '../../src/app/play-settings.ts';
import { diskBytes, DISK_SIZE, dmsLikeBytes, namedDisk, TRACK_SIZE } from '../disks.ts';
import { testRomColour, testTrackData } from '../test-rom.ts';
import { storedZip } from '../zip.ts';
import { expect, test } from './fixtures.ts';
import { downloadName, expectBasicAccessibility, expectNoSidewaysScroll, openApp, watchErrors, watchRequests } from './helpers.ts';
import { screenshots } from './library-helpers.ts';
import { expectPicture, openMachineWithTestRom } from './machine-helpers.ts';

interface TestFile {
  name: string;
  bytes: Uint8Array;
}

/** Hands files to the Library view through its file picker. */
async function addGames(page: Page, files: readonly TestFile[]): Promise<void> {
  await page
    .locator('input[data-picker="game-files"]')
    .setInputFiles(files.map((file) => ({ name: file.name, mimeType: 'application/octet-stream', buffer: Buffer.from(file.bytes) })));
  // The report of this import, not of one before it.
  await expect(page.locator('#view-library .progress')).toHaveText('');
}

function game(page: Page, title: string): Locator {
  return page.locator(`#library-games li.game[data-game="${title}"]`);
}

function titles(page: Page): Promise<string[]> {
  return page.locator('#library-games li.game h3').allTextContents();
}

async function openDetails(page: Page, title: string): Promise<Locator> {
  const card = game(page, title);
  if ((await card.getAttribute('data-open')) !== 'true') await card.getByRole('button', { name: `Details of ${title}` }).click();
  await expect(card).toHaveAttribute('data-open', 'true');
  return card;
}

async function bytesOf(download: Download): Promise<Buffer> {
  const stream = await download.createReadStream();
  const chunks: Buffer[] = [];
  for await (const chunk of stream) chunks.push(chunk as Buffer);
  return Buffer.concat(chunks);
}

/** How many records each store of the library holds. */
function storedCounts(page: Page): Promise<Record<string, number>> {
  return page.evaluate(
    () =>
      new Promise<Record<string, number>>((resolve, reject) => {
        const opening = indexedDB.open('ramona');
        opening.onerror = () => reject(opening.error ?? new Error('the database did not open'));
        opening.onsuccess = () => {
          const database = opening.result;
          const names = ['disk-meta', 'disk-data', 'games', 'disk-changes', 'disk-changes-meta'];
          const transaction = database.transaction(names, 'readonly');
          const counts: Record<string, number> = {};
          for (const name of names) {
            const request = transaction.objectStore(name).count();
            request.onsuccess = () => {
              counts[name] = request.result;
            };
          }
          transaction.oncomplete = () => {
            database.close();
            resolve(counts);
          };
        };
      }),
  );
}

const MOON_1: TestFile = { name: 'Moon Rally (Disk 1 of 2).adf', bytes: namedDisk('MoonRally1', 1) };
const MOON_2: TestFile = { name: 'Moon Rally (Disk 2 of 2).adz', bytes: gzipSync(diskBytes(2)) };
const LONE: TestFile = { name: 'Lone Star (1990)(Made Up)[a].adf', bytes: diskBytes(3) };
const RIVER: TestFile = {
  name: 'River Quest.zip',
  bytes: storedZip([
    { name: 'read me.txt', data: new TextEncoder().encode('made up') },
    { name: 'program.adf', data: diskBytes(4), deflate: (data) => deflateRawSync(data) },
    { name: 'data.adf', data: diskBytes(5), deflate: (data) => deflateRawSync(data) },
    { name: 'extras/scores.adf', data: diskBytes(6), deflate: (data) => deflateRawSync(data) },
  ]),
};

test('the empty library says how to add games', async ({ page, baseURL }) => {
  const errors = watchErrors(page);
  const requests = watchRequests(page, baseURL);
  await openApp(page, '#/library');
  const view = page.locator('#view-library');
  await expect(view.getByRole('heading', { name: 'No games yet' })).toBeVisible();
  await expect(view).toContainText('Ramona ships no games: add disk images of your own, with "Choose files…" above or by dropping files or a folder on this page.');
  await expect(view).toContainText('Ramona reads ADF and ADZ files, ZIP archives with ADF files in them, and RP9 packages of games on floppy disks.');
  await expect(view.locator('#library-report')).toBeHidden();
  await expect(view.locator('.library-tools')).toBeHidden();

  // The picker opens from the button, for several files of the kinds that hold disks.
  const chooser = page.waitForEvent('filechooser');
  await view.getByRole('button', { name: 'Choose files…' }).click();
  expect((await chooser).isMultiple()).toBe(true);
  await expect(page.locator('input[data-picker="game-files"]')).toHaveAttribute('accept', '.adf,.adz,.zip,.gz,.rp9');

  await expectBasicAccessibility(page);
  await expectNoSidewaysScroll(page);
  expect(await storedCounts(page)).toEqual({ 'disk-meta': 0, 'disk-data': 0, games: 0, 'disk-changes': 0, 'disk-changes-meta': 0 });
  expect(requests.foreign, 'requests to other addresses').toEqual([]);
  expect(errors).toEqual([]);
});

test('ADF, ADZ and ZIP files become games, grouped by their names, and the report says what was left out and why', async ({ page, coreFacts, baseURL }) => {
  const errors = watchErrors(page);
  const requests = watchRequests(page, baseURL);
  await page.setViewportSize({ width: 1024, height: 768 });
  await openApp(page, '#/library');
  const machine = coreFacts.machines.machines.find((entry) => entry.id === 'a500')?.name ?? '';

  await addGames(page, [
    MOON_2,
    { name: 'notes.txt', bytes: new TextEncoder().encode('not a disk') },
    RIVER,
    MOON_1,
    { name: 'Old.dms', bytes: dmsLikeBytes() },
    LONE,
    { name: 'broken.zip', bytes: RIVER.bytes.subarray(0, RIVER.bytes.length - 40) },
  ]);

  const report = page.locator('#library-report');
  await expect(report.locator('.report-summary')).toHaveText('7 files examined: 6 disks added (3 new games), 4 left out.');
  const added = report.locator('table.added tbody tr');
  await expect(added).toHaveCount(3);
  await expect(added.nth(0)).toHaveText(/^Moon Rally\s*New game\s*Moon Rally \(Disk 1 of 2\)\.adf, Moon Rally \(Disk 2 of 2\)\.adz$/);
  await expect(added.nth(1)).toHaveText(/^River Quest\s*New game\s*River Quest\.zip: data\.adf, River Quest\.zip: program\.adf, River Quest\.zip: extras\/scores\.adf$/);
  await expect(added.nth(2)).toHaveText(/^Lone Star\s*New game\s*Lone Star \(1990\)\(Made Up\)\[a\]\.adf$/);
  await expect(report.locator('table.already')).toHaveCount(0);

  // What was left out, each with its reason.
  const skipped = report.locator('table.skipped tbody tr');
  await expect(skipped).toHaveCount(4);
  const reasons = new Map<string, string>();
  for (const row of await skipped.all()) reasons.set(await row.getByRole('rowheader').innerText(), await row.locator('td').innerText());
  expect(reasons.get('notes.txt')).toBe('Not a disk image.');
  expect(reasons.get('River Quest.zip: read me.txt')).toBe('Not a disk image.');
  expect(reasons.get('Old.dms')).toBe('Unsupported format: DMS files are not supported yet. Support for this format is planned for after version 1.0.');
  expect(reasons.get('broken.zip')).toMatch(/^Damaged archive: /);

  // The games, by name; every one starts on the Amiga 500 and has not been played.
  expect(await titles(page)).toEqual(['Lone Star', 'Moon Rally', 'River Quest']);
  await expect(page.locator('#library-games .library-count')).toHaveText('3 games');
  await expect(game(page, 'Moon Rally').locator('.game-facts')).toHaveText(`2 disks · ${machine} · Not played yet`);
  await expect(game(page, 'River Quest').locator('.game-facts')).toHaveText(`3 disks · ${machine} · Not played yet`);
  await expect(game(page, 'Lone Star').locator('.game-facts')).toHaveText(`1 disk · ${machine} · Not played yet`);
  await expect(page.locator('#view-library .library-empty')).toBeHidden();

  // The disks of a game, in the order of their numbers, with the volume name where a disk has one.
  const moon = await openDetails(page, 'Moon Rally');
  const disks = moon.locator('li.game-disk');
  await expect(disks).toHaveCount(2);
  await expect(disks.nth(0).locator('.game-disk-name')).toHaveText('Disk 1: Moon Rally (Disk 1 of 2).adf');
  await expect(disks.nth(0).locator('.game-disk-facts')).toHaveText('Volume name: MoonRally1 As imported.');
  await expect(disks.nth(1).locator('.game-disk-name')).toHaveText('Disk 2: Moon Rally (Disk 2 of 2).adf');
  await expect(disks.nth(1).locator('.game-disk-facts')).toHaveText('As imported.');
  await expectBasicAccessibility(page);
  await expectNoSidewaysScroll(page);
  expect(await storedCounts(page)).toMatchObject({ 'disk-meta': 6, 'disk-data': 6, games: 3 });

  // The same disks again, under other names and packed differently: nothing is stored twice.
  await addGames(page, [
    { name: 'copy of disk one.adf', bytes: MOON_1.bytes },
    { name: 'again.zip', bytes: storedZip([{ name: 'b.adf', data: diskBytes(5) }, { name: 'a.adf', data: diskBytes(4) }, { name: 'c.adf', data: diskBytes(6) }]) },
  ]);
  await expect(report.locator('.report-summary')).toHaveText('2 files examined: 0 disks added, 4 already in the library, 0 left out.');
  const already = report.locator('table.already tbody tr');
  await expect(already).toHaveCount(2);
  await expect(already.nth(0)).toHaveText(/^Moon Rally\s*copy of disk one\.adf$/);
  await expect(already.nth(1)).toHaveText(/^River Quest\s*again\.zip: a\.adf, again\.zip: b\.adf, again\.zip: c\.adf$/);
  await expect(report.locator('table.added')).toHaveCount(0);
  expect(await titles(page)).toEqual(['Lone Star', 'Moon Rally', 'River Quest']);
  expect(await storedCounts(page)).toMatchObject({ 'disk-meta': 6, 'disk-data': 6, games: 3 });

  // The report can be put away.
  await report.getByRole('button', { name: 'Close the report' }).click();
  await expect(report).toBeHidden();

  // The library is in the browser's storage: it is there after a reload.
  await page.reload();
  await expect(page.locator('html[data-app="started"]')).toBeAttached();
  await expect.poll(() => titles(page)).toEqual(['Lone Star', 'Moon Rally', 'River Quest']);
  await expect(game(page, 'River Quest').locator('.game-facts')).toHaveText(`3 disks · ${machine} · Not played yet`);
  await expect(page.locator('#library-report')).toBeHidden();

  expect(requests.foreign, 'requests to other addresses').toEqual([]);
  expect(errors).toEqual([]);
});

test('files dropped on the Library view are games, and a numbered disk that arrives later joins its game', async ({ page }) => {
  const errors = watchErrors(page);
  await openApp(page, '#/library');

  const drop = async (files: { name: string; seed: number }[]): Promise<void> => {
    const transfer = await page.evaluateHandle(
      ({ files, size }) => {
        const data = new DataTransfer();
        for (const file of files) {
          // The formula of `diskBytes`, run in the page: a megabyte need not travel there.
          const bytes = new Uint8Array(size);
          let state = file.seed >>> 0;
          for (let index = 0; index < size; index += 1) {
            state = (Math.imul(state, 1664525) + 1013904223) >>> 0;
            bytes[index] = state >>> 24;
          }
          data.items.add(new File([bytes], file.name));
        }
        return data;
      },
      { files, size: DISK_SIZE },
    );
    await page.dispatchEvent('body', 'dragenter', { dataTransfer: transfer });
    await expect(page.locator('.drop-overlay')).toHaveText('Drop to add these games');
    await page.dispatchEvent('body', 'dragover', { dataTransfer: transfer });
    await page.dispatchEvent('body', 'drop', { dataTransfer: transfer });
    await expect(page.locator('.drop-overlay')).toBeHidden();
  };

  await drop([
    { name: 'Moon Rally (Disk 1 of 3).adf', seed: 11 },
    { name: 'Moon Rally (Disk 3 of 3).adf', seed: 13 },
    { name: 'Lone Star.adf', seed: 14 },
  ]);
  // The drop stays on the Library view, and its report is there.
  await expect(page.getByRole('heading', { level: 1 })).toHaveText('Library');
  const report = page.locator('#library-report');
  await expect(report.locator('.report-summary')).toHaveText('3 files examined: 3 disks added (2 new games), 0 left out.');
  expect(await titles(page)).toEqual(['Lone Star', 'Moon Rally']);

  // Disk 2 arrives by itself, together with a disk that is there already.
  await drop([
    { name: 'Moon Rally (Disk 2 of 3).adf', seed: 12 },
    { name: 'Moon Rally (Disk 3 of 3).adf', seed: 13 },
  ]);
  await expect(report.locator('.report-summary')).toHaveText('2 files examined: 1 disk added, 1 already in the library, 0 left out.');
  await expect(report.locator('table.added tbody tr')).toHaveText(/^Moon Rally\s*Disks added to this game\s*Moon Rally \(Disk 2 of 3\)\.adf$/);
  expect(await titles(page)).toEqual(['Lone Star', 'Moon Rally']);
  const moon = await openDetails(page, 'Moon Rally');
  await expect(moon.locator('li.game-disk .game-disk-name')).toHaveText([
    'Disk 1: Moon Rally (Disk 1 of 3).adf',
    'Disk 2: Moon Rally (Disk 2 of 3).adf',
    'Disk 3: Moon Rally (Disk 3 of 3).adf',
  ]);
  expect(await storedCounts(page)).toMatchObject({ 'disk-meta': 4, games: 2 });
  expect(errors).toEqual([]);
});

test('a game is renamed, found by search, sorted, and removed after a question', async ({ page }) => {
  const errors = watchErrors(page);
  await openApp(page, '#/library');
  await addGames(page, [MOON_1, MOON_2, LONE, RIVER]);
  expect(await titles(page)).toEqual(['Lone Star', 'Moon Rally', 'River Quest']);

  // Rename, with the Enter key; the focus stays in the field.
  let card = await openDetails(page, 'Lone Star');
  const title = card.getByLabel('Title', { exact: true });
  await expect(title).toHaveValue('Lone Star');
  await title.fill('  Zenith   Run ');
  await title.press('Enter');
  await expect(game(page, 'Zenith Run')).toHaveAttribute('data-open', 'true');
  expect(await titles(page)).toEqual(['Moon Rally', 'River Quest', 'Zenith Run']);
  card = game(page, 'Zenith Run');
  await expect(card.locator('.game-note')).toHaveText('The title was changed.');
  await expect(card.getByLabel('Title', { exact: true })).toBeFocused();
  await expect(card.getByLabel('Title', { exact: true })).toHaveValue('Zenith Run');
  // An empty title is refused.
  await card.getByLabel('Title', { exact: true }).fill('   ');
  await card.getByRole('button', { name: 'Rename' }).click();
  await expect(card.locator('.game-note')).toHaveText('A title cannot be empty.');
  await expect(game(page, 'Zenith Run')).toBeVisible();

  // Search looks at titles and at the names of the disk images.
  const search = page.getByLabel('Search', { exact: true });
  await search.fill('quest');
  expect(await titles(page)).toEqual(['River Quest']);
  await expect(page.locator('#library-games .library-count')).toHaveText('1 of 3 games');
  await search.fill('lone star');
  expect(await titles(page)).toEqual(['Zenith Run']);
  await search.fill('nothing like it');
  await expect(page.locator('#library-games .library-count')).toHaveText('No game matches the search.');
  expect(await titles(page)).toEqual([]);
  await search.fill('');
  expect(await titles(page)).toEqual(['Moon Rally', 'River Quest', 'Zenith Run']);

  // Sorting: the game added last comes first; all were added in one import, so the name decides.
  await page.getByLabel('Sort by').selectOption({ label: 'Last played' });
  expect(await titles(page)).toEqual(['Moon Rally', 'River Quest', 'Zenith Run']);
  await page.getByLabel('Sort by').selectOption({ label: 'Name' });

  // Removing asks first, and "Keep it" keeps it.
  card = await openDetails(page, 'River Quest');
  await card.getByRole('button', { name: 'Remove River Quest…' }).click();
  const confirm = card.locator('.problem[role="alert"]');
  await expect(confirm).toContainText('Remove River Quest from the library? Its disk images are deleted from this browser, unless another game uses them.');
  await expect(confirm.getByRole('button', { name: 'Keep it' })).toBeFocused();
  // Nothing was written to its disks: there is no choice about that to make.
  await expect(confirm.getByRole('checkbox')).toHaveCount(0);
  await expectBasicAccessibility(page);
  await confirm.getByRole('button', { name: 'Keep it' }).click();
  await expect(confirm).toBeHidden();
  await expect(card.getByRole('button', { name: 'Remove River Quest…' })).toBeFocused();
  expect(await storedCounts(page)).toMatchObject({ 'disk-meta': 6, games: 3 });

  await card.getByRole('button', { name: 'Remove River Quest…' }).click();
  await confirm.getByRole('button', { name: 'Remove it', exact: true }).click();
  await expect(game(page, 'River Quest')).toHaveCount(0);
  expect(await titles(page)).toEqual(['Moon Rally', 'Zenith Run']);
  await expect(page.locator('#library-games')).toContainText('River Quest was removed.');
  // Its three disk images went with it; the others are untouched.
  expect(await storedCounts(page)).toMatchObject({ 'disk-meta': 3, 'disk-data': 3, games: 2 });

  // All of it holds after a reload.
  await page.reload();
  await expect(page.locator('html[data-app="started"]')).toBeAttached();
  await expect.poll(() => titles(page)).toEqual(['Moon Rally', 'Zenith Run']);
  expect(errors).toEqual([]);
});

test('disks are reordered, split off into a game of their own and merged back, by hand', async ({ page }) => {
  const errors = watchErrors(page);
  await openApp(page, '#/library');
  await addGames(page, [RIVER, LONE]);
  let card = await openDetails(page, 'River Quest');
  const names = (): Promise<string[]> => card.locator('li.game-disk .game-disk-name').allTextContents();
  expect(await names()).toEqual(['Disk 1: data.adf', 'Disk 2: program.adf', 'Disk 3: scores.adf']);

  // The program disk goes first. The first disk cannot go further up.
  await expect(card.getByRole('button', { name: 'Move data.adf up' })).toBeDisabled();
  await expect(card.getByRole('button', { name: 'Move scores.adf down' })).toBeDisabled();
  await card.getByRole('button', { name: 'Move program.adf up' }).click();
  await expect.poll(names).toEqual(['Disk 1: program.adf', 'Disk 2: data.adf', 'Disk 3: scores.adf']);
  // The focus stayed with the disk that moved, on a button that can still be used.
  await expect(card.getByRole('button', { name: 'Move program.adf down' })).toBeFocused();
  await card.getByRole('button', { name: 'Move program.adf down' }).click();
  await card.getByRole('button', { name: 'Move program.adf down' }).click();
  await expect.poll(names).toEqual(['Disk 1: data.adf', 'Disk 2: scores.adf', 'Disk 3: program.adf']);
  await expect(card.getByRole('button', { name: 'Move program.adf up' })).toBeFocused();

  // One disk becomes a game of its own, named after its file.
  await card.getByRole('button', { name: 'Make scores.adf a game of its own' }).click();
  await expect.poll(() => titles(page)).toEqual(['Lone Star', 'River Quest', 'scores']);
  await expect.poll(names).toEqual(['Disk 1: data.adf', 'Disk 2: program.adf']);
  await expect(game(page, 'scores').locator('.game-facts')).toContainText('1 disk');

  // Merged back, its disk goes behind the others, and the entry is gone.
  card = await openDetails(page, 'scores');
  await card.getByLabel('Move these disks into another game').selectOption({ label: 'River Quest' });
  await card.getByRole('button', { name: 'Merge' }).click();
  await expect.poll(() => titles(page)).toEqual(['Lone Star', 'River Quest']);
  card = game(page, 'River Quest');
  await expect(card).toHaveAttribute('data-open', 'true');
  await expect.poll(names).toEqual(['Disk 1: data.adf', 'Disk 2: program.adf', 'Disk 3: scores.adf']);
  expect(await storedCounts(page)).toMatchObject({ 'disk-meta': 4, games: 2 });

  // A blank disk for a game to save on: a disk like the others, all zeroes.
  await card.getByRole('button', { name: 'Add a blank disk' }).click();
  await expect.poll(names).toEqual(['Disk 1: data.adf', 'Disk 2: program.adf', 'Disk 3: scores.adf', 'Disk 4: Save disk.adf']);
  await expect(card.locator('li.game-disk').nth(3).locator('.game-disk-facts')).toHaveText('A blank disk, not formatted.');
  const [download] = await Promise.all([page.waitForEvent('download'), card.getByRole('button', { name: 'Download Save disk.adf as ADF' }).click()]);
  expect(download.suggestedFilename()).toMatch(downloadName('Save disk.adf'));
  const blank = await bytesOf(download);
  expect(blank.length).toBe(DISK_SIZE);
  expect(blank.every((byte) => byte === 0)).toBe(true);
  await expectBasicAccessibility(page);
  await expectNoSidewaysScroll(page);
  expect(errors).toEqual([]);
});

test('"Play" starts the game on its machine with its first disk in DF0, and the other disks are one click away', async ({ page, installHooks, coreFacts, baseURL }) => {
  const errors = watchErrors(page);
  const requests = watchRequests(page, baseURL);
  await openMachineWithTestRom(page, installHooks, coreFacts);
  await page.goto('app/#/library');
  await addGames(page, [MOON_2, MOON_1, LONE]);

  await game(page, 'Moon Rally').getByRole('button', { name: 'Play Moon Rally' }).click();
  // The Machine view, with the machine running on the tests' own ROM.
  await expect(page.getByRole('heading', { level: 1 })).toHaveText('Machine');
  await expect(page.locator('#machine-status')).toHaveAttribute('data-phase', 'running');
  await expectPicture(page, testRomColour());
  // It has the keyboard: the user can play without clicking the picture.
  await expect(page.locator('.screen')).toBeFocused();
  const df0 = page.locator('.drive[data-drive="0"]');
  await expect(df0.locator('.drive-disk')).toHaveText('Disk: Moon Rally (Disk 1 of 2).adf');
  await expect(df0.locator('.drive-game')).toHaveText('Disk 1 of 2 of Moon Rally.');
  await expect(page.locator('.drive-playing')).toHaveText('Playing: Moon Rally');
  await expect(page.locator('.light[data-drive="0"]')).toHaveText('DF0: idle');
  await expect(page.locator('.drive[data-drive="1"]')).toBeHidden();
  // The disk is named below the picture as well, without a shortcut or a click.
  const note = page.locator('.swap-note');
  await expect(note).toHaveText('Moon Rally (Disk 1 of 2).adf is in DF0.');

  // Quick swap: the other disk of the game, by name, with one click.
  const toSecond = df0.getByRole('button', { name: 'Put disk 2, Moon Rally (Disk 2 of 2).adf, into DF0' });
  await expect(df0.locator('.drive-swap')).toContainText('Other disks of Moon Rally:');
  await expect(toSecond).toHaveText('Disk 2: Moon Rally (Disk 2 of 2).adf');
  await toSecond.click();
  await expect(df0.locator('.drive-disk')).toHaveText('Disk: Moon Rally (Disk 2 of 2).adf');
  await expect(df0.locator('.drive-game')).toHaveText('Disk 2 of 2 of Moon Rally.');
  await expect(df0.locator('.drive-announce')).toHaveText('Moon Rally (Disk 2 of 2).adf is in DF0.');
  await expect(note).toHaveText('Moon Rally (Disk 2 of 2).adf is in DF0.');
  // Now disk 1 is the one on offer, and the focus is still on the swap.
  const toFirst = df0.getByRole('button', { name: 'Put disk 1, Moon Rally (Disk 1 of 2).adf, into DF0' });
  await expect(toFirst).toBeFocused();
  await expect(toSecond).toHaveCount(0);
  await expect(page.locator('#machine-status')).toHaveAttribute('data-phase', 'running');
  await expectBasicAccessibility(page);

  // The same with one shortcut, while the machine has the keyboard.
  await page.locator('.screen').focus();
  await page.keyboard.press('Control+Alt+KeyD');
  await expect(df0.locator('.drive-disk')).toHaveText('Disk: Moon Rally (Disk 1 of 2).adf');
  await expect(note).toHaveText('Moon Rally (Disk 1 of 2).adf is in DF0.');
  await page.keyboard.press('Control+Alt+KeyK');

  // The library knows that the game was played, and where its disk is.
  await page.goto('app/#/library');
  await expect(game(page, 'Moon Rally').locator('.game-facts')).toHaveText(/^2 disks · .+ · Last played .+ · In DF0 now$/);
  await expect(game(page, 'Lone Star').locator('.game-facts')).toContainText('Not played yet');
  await page.getByLabel('Sort by').selectOption({ label: 'Last played' });
  expect(await titles(page)).toEqual(['Moon Rally', 'Lone Star']);

  // Another game: the machine starts anew with its disk, and the first game's disk is out.
  await game(page, 'Lone Star').getByRole('button', { name: 'Play Lone Star' }).click();
  await expect(page.getByRole('heading', { level: 1 })).toHaveText('Machine');
  await expect(df0.locator('.drive-disk')).toHaveText('Disk: Lone Star (1990)(Made Up)[a].adf');
  await expect(df0.locator('.drive-game')).toHaveText('The disk of Lone Star.');
  await expect(page.locator('#machine-status')).toHaveAttribute('data-phase', 'running');
  await expect(df0.locator('.drive-swap')).toBeHidden();
  await expect(page.locator('.drive-playing')).toHaveText('Playing: Lone Star');

  // The shortcut says so when there is nothing to put in.
  await expect(note).toHaveText('Lone Star (1990)(Made Up)[a].adf is in DF0.');
  await page.locator('.screen').focus();
  await page.keyboard.press('Control+Alt+KeyD');
  await expect(note).toHaveText('Lone Star (1990)(Made Up)[a].adf is in DF0. The game has no other disk to put in.');
  // After a reload the drives are empty, and the line says how to go on.
  await page.goto('app/#/machine');
  await page.reload();
  await expect(note).toHaveText('No disk is in DF0. To play a game, press Play in the Library.');

  expect(requests.foreign, 'requests to other addresses').toEqual([]);
  expect(errors).toEqual([]);
});

test('a game set up for two drives starts with its second disk in DF1, and remembers how it is set up', async ({ page, installHooks, coreFacts }) => {
  const errors = watchErrors(page);
  await openMachineWithTestRom(page, installHooks, coreFacts);
  await page.goto('app/#/library');
  await addGames(page, [MOON_1, MOON_2]);

  let card = await openDetails(page, 'Moon Rally');
  const spread = card.getByRole('checkbox', { name: 'Start with disk 2 in DF1' });
  await expect(spread).toBeDisabled();
  await card.getByRole('checkbox', { name: 'Second disk drive (DF1)' }).check();
  await expect(card.getByRole('checkbox', { name: 'Start with disk 2 in DF1' })).toBeEnabled();
  await expect(card.getByRole('checkbox', { name: 'Start with disk 2 in DF1' })).toBeChecked();
  await card.getByRole('checkbox', { name: 'Arrow keys and space bar are the joystick in port 2' }).uncheck();
  // The Amiga 500 is the machine; those this version does not have are named and cannot be chosen.
  const machine = card.getByLabel('Machine', { exact: true });
  await expect(machine).toHaveValue('a500');
  for (const entry of coreFacts.machines.machines.filter((candidate) => !candidate.available)) {
    await expect(machine.locator(`option[value="${entry.id}"]`)).toHaveText(`${entry.name} (not available in this version)`);
    await expect(machine.locator(`option[value="${entry.id}"]`)).toBeDisabled();
  }

  // Remembered with the game, across a reload.
  await page.reload();
  await expect(page.locator('html[data-app="started"]')).toBeAttached();
  card = await openDetails(page, 'Moon Rally');
  await expect(card.getByRole('checkbox', { name: 'Second disk drive (DF1)' })).toBeChecked();
  await expect(card.getByRole('checkbox', { name: 'Arrow keys and space bar are the joystick in port 2' })).not.toBeChecked();

  await card.getByRole('button', { name: 'Play Moon Rally' }).click();
  await expect(page.locator('#machine-status')).toHaveAttribute('data-phase', 'running');
  const df0 = page.locator('.drive[data-drive="0"]');
  const df1 = page.locator('.drive[data-drive="1"]');
  await expect(df0.locator('.drive-disk')).toHaveText('Disk: Moon Rally (Disk 1 of 2).adf');
  await expect(df1.locator('.drive-disk')).toHaveText('Disk: Moon Rally (Disk 2 of 2).adf');
  await expect(page.locator('.light[data-drive="1"]')).toHaveText('DF1: idle');
  // The machine was started with the game's settings.
  await expect(page.locator('#view-machine').getByRole('checkbox', { name: 'Second disk drive (DF1)' })).toBeChecked();
  await expect(page.locator('#view-machine').getByRole('checkbox', { name: 'Arrow keys and space bar are the joystick in port 2' })).not.toBeChecked();
  // A disk is in one drive at a time: put into DF0, disk 2 leaves DF1.
  await df0.getByRole('button', { name: 'Put disk 2, Moon Rally (Disk 2 of 2).adf, into DF0' }).click();
  await expect(df0.locator('.drive-disk')).toHaveText('Disk: Moon Rally (Disk 2 of 2).adf');
  await expect(df1.locator('.drive-disk')).toHaveText('No disk in the drive.');
  expect(errors).toEqual([]);
});

test('without a Kickstart, "Play" leads to the ROMs view with the missing one marked (requirement ROM-7)', async ({ page, installHooks, coreFacts }) => {
  const errors = watchErrors(page);
  await openApp(page, '#/library');
  await addGames(page, [LONE]);
  await game(page, 'Lone Star').getByRole('button', { name: 'Play Lone Star' }).click();
  await expect(page.getByRole('heading', { level: 1 })).toHaveText('Kickstart ROMs');
  const a500 = coreFacts.machines.machines.find((machine) => machine.id === 'a500');
  const row = page.locator('tr[data-machine="a500"]');
  await expect(row).toHaveAttribute('data-wanted', 'true');
  await expect(row).toContainText(a500?.amigaForeverFile ?? 'no file');
  await expect(row).toBeFocused();
  await expect(row).toBeInViewport();
  await expect(page.locator('tr[data-wanted="true"]')).toHaveCount(1);
  await expect(page.locator('#view-roms')).toContainText('The game cannot start yet: the Amiga 500 needs Kickstart');
  await screenshots(page, 'roms-wanted', row);
  await expectBasicAccessibility(page);

  // The Machine view says it too, and has the disk.
  await page.goto('app/#/machine');
  await expect(page.locator('#machine-needs-rom')).toContainText('cannot start: it needs');
  await expect(page.locator('#machine-needs-rom')).toContainText('Ramona ships no Kickstart; add your own file on the ROMs view.');
  await expect(page.locator('#machine-status')).toHaveAttribute('data-phase', 'off');
  // The disk is in the drive all the same, ready for the start.
  await expect(page.locator('.drive[data-drive="0"] .drive-disk')).toHaveText('Disk: Lone Star (1990)(Made Up)[a].adf');

  // With its Kickstart there, nothing is marked and "Play" starts the game.
  await openMachineWithTestRom(page, installHooks, coreFacts);
  await page.goto('app/#/roms/a500');
  await expect(row).toHaveAttribute('data-wanted', 'false');
  await expect(page.locator('#view-roms')).toContainText('The Amiga 500 has its Kickstart now.');
  await page.goto('app/#/library');
  await game(page, 'Lone Star').getByRole('button', { name: 'Play Lone Star' }).click();
  await expect(page.getByRole('heading', { level: 1 })).toHaveText('Machine');
  await expect(page.locator('#machine-status')).toHaveAttribute('data-phase', 'running');
  expect(errors).toEqual([]);
});

test('what a game writes to its disk is kept across eject, reload and download, and "Restore original disk" brings the import back', async ({ page, installHooks, coreFacts, baseURL }) => {
  const errors = watchErrors(page);
  const requests = watchRequests(page, baseURL);
  // This ROM writes a standard track 0 to the disk in DF0, as a game that saves through the operating system would.
  await openMachineWithTestRom(page, installHooks, coreFacts, { diskWrite: 'standard' });
  const original = diskBytes(21);
  const written = Buffer.from(testTrackData());
  const changed = Buffer.concat([written, Buffer.from(original.subarray(TRACK_SIZE))]);
  await page.goto('app/#/library');
  await addGames(page, [{ name: 'Saver.adf', bytes: original }, LONE]);

  await game(page, 'Saver').getByRole('button', { name: 'Play Saver' }).click();
  const df0 = page.locator('.drive[data-drive="0"]');
  await expect(df0.locator('.drive-disk')).toHaveText('Disk: Saver.adf');
  // The machine writes, the worker hands the track over, the page stores it.
  await expect(df0).toHaveAttribute('data-changed', 'true', { timeout: 15_000 });
  await expect(df0).toHaveAttribute('data-unsaved', 'false');
  const stored = 'The machine has written to this disk: 1 track differs from the image you imported. The changes are stored in this browser and come back with the disk.';
  await expect(df0.locator('.unsaved')).toHaveText(stored);
  await expectPicture(page, testRomColour(), 'the program went on after writing');
  expect(await storedCounts(page)).toMatchObject({ 'disk-changes': 1, 'disk-changes-meta': 1, 'disk-data': 2 });

  // Out and in again: the change is on the disk.
  await df0.getByRole('button', { name: 'Eject the disk in DF0' }).click();
  await expect(df0.locator('.drive-disk')).toHaveText('No disk in the drive.');
  await page.getByLabel('A disk from the library for DF0').selectOption({ label: 'Disk 1: Saver.adf' });
  await df0.getByRole('button', { name: 'Insert the chosen disk into DF0' }).click();
  await expect(df0.locator('.drive-disk')).toHaveText('Disk: Saver.adf');
  await expect(df0.locator('.unsaved')).toHaveText(stored);
  let [download] = await Promise.all([page.waitForEvent('download'), df0.getByRole('button', { name: 'Download the disk in DF0 as ADF' }).click()]);
  expect(download.suggestedFilename()).toBe('Saver.adf');
  expect((await bytesOf(download)).equals(changed), 'the ADF from the drive holds the change').toBe(true);
  await expect(df0.locator('.drive-announce')).toHaveText('Saver.adf was handed to the browser as a download.');

  // The page is closed and opened again: the change is still there.
  await page.goto('app/#/library');
  await page.reload();
  await expect(page.locator('html[data-app="started"]')).toBeAttached();
  let card = await openDetails(page, 'Saver');
  const facts = card.locator('li.game-disk .game-disk-facts');
  await expect(facts).toHaveText('The machine has written to this disk: 1 track differs from the imported image.');
  // From the library, with the machine off: the stored image with the stored changes.
  [download] = await Promise.all([page.waitForEvent('download'), card.getByRole('button', { name: 'Download Saver.adf as ADF' }).click()]);
  expect((await bytesOf(download)).equals(changed), 'the ADF from the library holds the change').toBe(true);
  await expect(card.locator('.game-note')).toHaveText('Saver.adf was handed to the browser as a download.');
  // And in a drive of a machine that is off: the machine would see the changed disk.
  await page.goto('app/#/machine');
  await page.getByLabel('A disk from the library for DF0').selectOption({ label: 'Disk 1: Saver.adf' });
  await df0.getByRole('button', { name: 'Insert the chosen disk into DF0' }).click();
  await expect(df0.locator('.unsaved')).toHaveText(stored);
  [download] = await Promise.all([page.waitForEvent('download'), df0.getByRole('button', { name: 'Download the disk in DF0 as ADF' }).click()]);
  expect((await bytesOf(download)).equals(changed), 'the disk in the drive holds the change after a reload').toBe(true);

  // The Storage view counts it.
  await page.goto('app/#/storage');
  const storage = page.locator('#view-storage');
  await expect(storage.locator('[data-kind="changes"] .storage-line')).toHaveText('Changes of 1 disk, 5.5 KB in all.');
  await expect(storage.locator('[data-kind="games"] .storage-line')).toHaveText('2 games with 2 disk images, 1.7 MB in all.');

  // "Restore original disk" asks, and then the disk is the import again, in the drive as well.
  await page.goto('app/#/library');
  card = await openDetails(page, 'Saver');
  await card.getByRole('button', { name: 'Restore the original of Saver.adf' }).click();
  const confirm = card.locator('li.game-disk .problem[role="alert"]');
  await expect(confirm).toContainText('Restore Saver.adf to the image you imported? Everything the machine has written to this disk is deleted.');
  await expect(confirm.getByRole('button', { name: 'Keep the changes' })).toBeFocused();
  await expectBasicAccessibility(page);
  await confirm.getByRole('button', { name: 'Delete the changes' }).click();
  await expect(facts).toHaveText('As imported. In DF0 now');
  await expect(card.locator('.game-note')).toHaveText('Saver.adf is the imported image again.');
  await expect(card.getByRole('button', { name: 'Restore the original of Saver.adf' })).toHaveCount(0);
  [download] = await Promise.all([page.waitForEvent('download'), card.getByRole('button', { name: 'Download Saver.adf as ADF' }).click()]);
  expect((await bytesOf(download)).equals(Buffer.from(original)), 'the disk is the imported image again').toBe(true);
  expect(await storedCounts(page)).toMatchObject({ 'disk-changes': 0, 'disk-changes-meta': 0, 'disk-data': 2 });
  await page.goto('app/#/storage');
  await expect(storage.locator('[data-kind="changes"] .storage-line')).toHaveText('Nothing is stored: no machine has written to a disk.');

  expect(requests.foreign, 'requests to other addresses').toEqual([]);
  expect(errors).toEqual([]);
});

test('a track in a game’s own format is kept as it is, survives a reload, and stays when its game is removed without its saves', async ({ page, installHooks, coreFacts }) => {
  const errors = watchErrors(page);
  // This ROM writes a track that is in no standard format.
  await openMachineWithTestRom(page, installHooks, coreFacts, { diskWrite: true });
  const original = diskBytes(22);
  await page.goto('app/#/library');
  await addGames(page, [{ name: 'Own Format.adf', bytes: original }]);
  await game(page, 'Own Format').getByRole('button', { name: 'Play Own Format' }).click();
  const df0 = page.locator('.drive[data-drive="0"]');
  await expect(df0).toHaveAttribute('data-changed', 'true', { timeout: 15_000 });
  await expect(df0.locator('.unsaved')).toContainText('It is not in the standard format');

  await page.goto('app/#/library');
  await page.reload();
  await expect(page.locator('html[data-app="started"]')).toBeAttached();
  let card = await openDetails(page, 'Own Format');
  await expect(card.locator('li.game-disk .game-disk-facts')).toHaveText(
    'The machine has written to this disk: 1 track differs from the imported image. It is not in the standard format and cannot be part of an ADF file.',
  );
  // An ADF cannot hold the track, and the page says so with the download.
  const [download] = await Promise.all([page.waitForEvent('download'), card.getByRole('button', { name: 'Download Own Format.adf as ADF' }).click()]);
  expect((await bytesOf(download)).equals(Buffer.from(original))).toBe(true);
  await expect(card.locator('.game-note')).toContainText('1 track that the machine wrote cannot be stored in an ADF file');
  // In a drive, the machine has the track as it was written: the core says the same about it.
  await page.goto('app/#/machine');
  await page.getByLabel('A disk from the library for DF0').selectOption({ label: 'Disk 1: Own Format.adf' });
  await df0.getByRole('button', { name: 'Insert the chosen disk into DF0' }).click();
  await expect(df0).toHaveAttribute('data-changed', 'true');
  await df0.getByRole('button', { name: 'Download the disk in DF0 as ADF' }).click();
  await expect(df0.locator('.drive-announce')).toContainText('1 track that the machine wrote cannot be stored in an ADF file');

  // The game is removed, and the user keeps what was written to its disk.
  await page.goto('app/#/library');
  card = await openDetails(page, 'Own Format');
  await card.getByRole('button', { name: 'Remove Own Format…' }).click();
  const confirm = card.locator('.problem[role="alert"]').last();
  const savesToo = confirm.getByRole('checkbox', { name: 'Also delete what the machine wrote to its disk' });
  await expect(savesToo).not.toBeChecked();
  await confirm.getByRole('button', { name: 'Remove it', exact: true }).click();
  await expect(game(page, 'Own Format')).toHaveCount(0);
  expect(await storedCounts(page)).toEqual({ 'disk-meta': 0, 'disk-data': 0, games: 0, 'disk-changes': 1, 'disk-changes-meta': 1 });
  // The drive is empty: the disk went with its game.
  await page.goto('app/#/machine');
  await expect(df0.locator('.drive-disk')).toHaveText('No disk in the drive.');
  await page.goto('app/#/storage');
  const storage = page.locator('#view-storage');
  await expect(storage.locator('[data-kind="changes"] .storage-line')).toHaveText(
    /^Changes of 1 disk, 12\.\d KB in all\. 1 of these disks belongs to a game that was removed from the library; the changes return when the same disk image is imported again\.$/,
  );

  // The same disk image is imported again, under another name: what was written is back on it.
  await page.goto('app/#/library');
  await addGames(page, [{ name: 'Renamed.adf', bytes: original }]);
  card = await openDetails(page, 'Renamed');
  await expect(card.locator('li.game-disk .game-disk-facts')).toContainText('The machine has written to this disk: 1 track differs');

  // Removed with its saves this time, nothing is left.
  await card.getByRole('button', { name: 'Remove Renamed…' }).click();
  await card.locator('.problem[role="alert"]').last().getByRole('checkbox', { name: 'Also delete what the machine wrote to its disk' }).check();
  await card.locator('.problem[role="alert"]').last().getByRole('button', { name: 'Remove it', exact: true }).click();
  await expect(game(page, 'Renamed')).toHaveCount(0);
  expect(await storedCounts(page)).toEqual({ 'disk-meta': 0, 'disk-data': 0, games: 0, 'disk-changes': 0, 'disk-changes-meta': 0 });
  expect(errors).toEqual([]);
});

test('the Storage view counts ROMs, games and what was written, and deletes each kind after a question', async ({ page, installHooks, coreFacts }) => {
  const errors = watchErrors(page);
  await openMachineWithTestRom(page, installHooks, coreFacts, { diskWrite: true });
  await page.goto('app/#/storage');
  const view = page.locator('#view-storage');
  const roms = view.locator('[data-kind="roms"]');
  const games = view.locator('[data-kind="games"]');
  const changes = view.locator('[data-kind="changes"]');
  await expect(roms.locator('.storage-line')).toHaveText('1 ROM stored, 256 KB in all.');
  await expect(games.locator('.storage-line')).toHaveText('No game is stored.');
  await expect(changes.locator('.storage-line')).toHaveText('Nothing is stored: no machine has written to a disk.');
  await expect(games.getByRole('button', { name: 'Delete all games…' })).toBeDisabled();
  await expect(changes.getByRole('button', { name: 'Delete everything games wrote…' })).toBeDisabled();
  await expectBasicAccessibility(page);

  // After an import the numbers are different.
  await page.goto('app/#/library');
  await addGames(page, [MOON_1, MOON_2, LONE]);
  await page.goto('app/#/storage');
  await expect(games.locator('.storage-line')).toHaveText('2 games with 3 disk images, 2.6 MB in all.');
  // The diagnostics count the library and name nothing in it.
  await page.goto('app/#/help');
  await page.getByRole('button', { name: 'Refresh' }).click();
  const diagnostics = page.getByRole('textbox', { name: 'Diagnostics text' });
  await expect(diagnostics).toHaveValue(/Library: 2 games; 3 disk images \(2703360 bytes\); changes for 0 disks/);
  expect(await diagnostics.inputValue()).not.toMatch(/Moon|Lone|Rally|\.adf|\.adz/);

  // A game is played and writes to its disk.
  await page.goto('app/#/library');
  await game(page, 'Lone Star').getByRole('button', { name: 'Play Lone Star' }).click();
  await expect(page.locator('.drive[data-drive="0"]')).toHaveAttribute('data-changed', 'true', { timeout: 15_000 });
  await page.goto('app/#/storage');
  await expect(changes.locator('.storage-line')).toHaveText(/^Changes of 1 disk, 12\.\d KB in all\.$/);

  // Deleting what was written asks first; "Keep" keeps.
  await changes.getByRole('button', { name: 'Delete everything games wrote…' }).click();
  const confirm = changes.locator('.problem[role="alert"]');
  await expect(confirm).toContainText('Delete everything that machines wrote to disks?');
  await expect(confirm.getByRole('button', { name: 'Keep' })).toBeFocused();
  await expectBasicAccessibility(page);
  await confirm.getByRole('button', { name: 'Keep' }).click();
  await expect(confirm).toBeHidden();
  await expect(changes.locator('.storage-line')).toHaveText(/^Changes of 1 disk/);
  await changes.getByRole('button', { name: 'Delete everything games wrote…' }).click();
  await confirm.getByRole('button', { name: 'Delete', exact: true }).click();
  await expect(changes.locator('.storage-line')).toHaveText('Nothing is stored: no machine has written to a disk.');
  await expect(changes).toContainText('Everything machines wrote to disks was deleted.');
  expect(await storedCounts(page)).toMatchObject({ 'disk-changes': 0, 'disk-changes-meta': 0, games: 2 });
  // The disk left its drive: the machine must not go on with what was deleted.
  await page.goto('app/#/machine');
  await expect(page.locator('.drive[data-drive="0"] .drive-disk')).toHaveText('No disk in the drive.');

  // All games.
  await page.goto('app/#/storage');
  await games.getByRole('button', { name: 'Delete all games…' }).click();
  await expect(games.locator('.problem[role="alert"]')).toContainText('Delete every game and every disk image from this browser?');
  await games.locator('.problem[role="alert"]').getByRole('button', { name: 'Delete', exact: true }).click();
  await expect(games.locator('.storage-line')).toHaveText('No game is stored.');
  await expect(games).toContainText('All games were deleted.');
  expect(await storedCounts(page)).toEqual({ 'disk-meta': 0, 'disk-data': 0, games: 0, 'disk-changes': 0, 'disk-changes-meta': 0 });
  await page.goto('app/#/library');
  await expect(page.locator('#view-library').getByRole('heading', { name: 'No games yet' })).toBeVisible();

  // All ROMs.
  await page.goto('app/#/storage');
  await roms.getByRole('button', { name: 'Delete all ROMs…' }).click();
  await roms.locator('.problem[role="alert"]').getByRole('button', { name: 'Delete', exact: true }).click();
  await expect(roms.locator('.storage-line')).toHaveText('No ROM is stored.');
  await expect(roms.getByRole('button', { name: 'Delete all ROMs…' })).toBeDisabled();
  await expectNoSidewaysScroll(page);
  expect(errors).toEqual([]);
});

test('the browser is asked to protect the storage after the first import of a game', async ({ page }) => {
  await page.addInitScript(() => {
    const state = { persisted: false, asked: 0 };
    (window as Window & { __persist?: typeof state }).__persist = state;
    StorageManager.prototype.persisted = () => Promise.resolve(state.persisted);
    StorageManager.prototype.persist = () => {
      state.asked += 1;
      state.persisted = true;
      return Promise.resolve(true);
    };
  });
  const asked = (): Promise<number> => page.evaluate(() => (window as Window & { __persist?: { asked: number } }).__persist?.asked ?? -1);
  await openApp(page, '#/library');
  expect(await asked()).toBe(0);
  // A file that holds no disk is no import to protect.
  await addGames(page, [{ name: 'notes.txt', bytes: new TextEncoder().encode('nothing') }]);
  await expect(page.locator('#library-report .report-summary')).toHaveText('1 file examined: 0 disks added, 1 left out.');
  expect(await asked()).toBe(0);
  await addGames(page, [LONE]);
  await expect(game(page, 'Lone Star')).toBeVisible();
  await expect.poll(asked).toBe(1);
  await page.goto('app/#/storage');
  await expect(page.locator('#view-storage .protection')).toContainText('Protected. This browser has agreed to keep Ramona’s data');
  // Asked once, not with every import.
  await page.goto('app/#/library');
  await addGames(page, [MOON_1]);
  await expect(game(page, 'Moon Rally')).toBeVisible();
  expect(await asked()).toBe(1);
});

test('settings are kept across visits, and the settings of a newer version are left alone', async ({ page, installHooks, coreFacts }) => {
  const errors = watchErrors(page);
  await openMachineWithTestRom(page, installHooks, coreFacts);
  const view = page.locator('#view-machine');
  const volume = view.getByLabel('Volume', { exact: true });
  const mute = view.getByRole('checkbox', { name: 'Mute' });
  const joystick = view.getByRole('checkbox', { name: 'Arrow keys and space bar are the joystick in port 2' });
  const hidden = view.getByRole('checkbox', { name: 'Pause while this tab or window is out of sight' });
  const second = view.getByRole('checkbox', { name: 'Second disk drive (DF1)' });
  const picture = view.getByLabel('Picture', { exact: true });
  // What a first visit starts with.
  await expect(volume).toHaveValue('80');
  await expect(mute).not.toBeChecked();
  await expect(joystick).toBeChecked();
  await expect(hidden).toBeChecked();
  await expect(second).not.toBeChecked();
  await expect(picture).toHaveValue('sharp');

  await volume.fill('30');
  await mute.check();
  await joystick.uncheck();
  await hidden.uncheck();
  await second.check();
  await picture.selectOption('whole');
  const storedText = (): Promise<string | null> => page.evaluate(() => localStorage.getItem('ramona.play-settings'));
  expect(JSON.parse((await storedText()) ?? '{}')).toEqual({
    version: 1,
    values: { ...DEFAULT_PLAY_SETTINGS, secondDrive: true, volume: 0.3, muted: true, joystickKeys: false, scaling: 'whole', pauseWhenHidden: false },
  });

  await page.reload();
  await expect(page.locator('html[data-app="started"]')).toBeAttached();
  await expect(volume).toHaveValue('30');
  await expect(mute).toBeChecked();
  await expect(joystick).not.toBeChecked();
  await expect(hidden).not.toBeChecked();
  await expect(second).toBeChecked();
  await expect(picture).toHaveValue('whole');
  await expect(page.locator('.drive[data-drive="1"]')).toBeVisible();

  // Something that cannot be understood gives the defaults, and is replaced by the next change.
  await page.evaluate(() => localStorage.setItem('ramona.play-settings', '{"version":1,"values":{"volume":"loud","muted":true}}'));
  await page.reload();
  await expect(page.locator('html[data-app="started"]')).toBeAttached();
  await expect(volume).toHaveValue('80');
  await expect(mute).toBeChecked();
  await expect(picture).toHaveValue('sharp');

  // What a newer version of Ramona stored is not understood and not overwritten.
  const newer = '{"version":99,"values":{"volume":0.1,"somethingNew":true}}';
  await page.evaluate((text) => localStorage.setItem('ramona.play-settings', text), newer);
  await page.reload();
  await expect(page.locator('html[data-app="started"]')).toBeAttached();
  await expect(volume).toHaveValue('80');
  await expect(mute).not.toBeChecked();
  await mute.check();
  await expect(mute).toBeChecked();
  expect(await storedText()).toBe(newer);
  await page.goto('app/#/help');
  await page.getByRole('button', { name: 'Refresh' }).click();
  await expect(page.getByRole('textbox', { name: 'Diagnostics text' })).toHaveValue(/Play settings kept: no \(found at the start: newer\)/);
  expect(errors).toEqual([]);
});

test('if the core stops, what the machine had written before is in the library', async ({ page, installHooks, coreFacts }) => {
  // The test keeps hold of the worker, to make its core stop on purpose.
  await page.addInitScript(() => {
    const started: Worker[] = [];
    (window as Window & { __startedWorkers?: Worker[] }).__startedWorkers = started;
    const Original = window.Worker;
    window.Worker = class extends Original {
      constructor(url: string | URL, options?: WorkerOptions) {
        super(url, options);
        started.push(this);
      }
    };
  });
  await openMachineWithTestRom(page, installHooks, coreFacts, { diskWrite: 'standard' });
  const original = diskBytes(23);
  await page.goto('app/#/library');
  await addGames(page, [{ name: 'Saver.adf', bytes: original }]);
  await game(page, 'Saver').getByRole('button', { name: 'Play Saver' }).click();
  const df0 = page.locator('.drive[data-drive="0"]');
  await expect(df0).toHaveAttribute('data-changed', 'true', { timeout: 15_000 });

  await page.evaluate(() => {
    const started = (window as Window & { __startedWorkers?: Worker[] }).__startedWorkers ?? [];
    started.at(-1)?.postMessage({ type: 'provoke-stop' });
  });
  const problem = page.locator('#machine-problem');
  await expect(problem).toContainText('The emulation stopped because of an error in Ramona, and the machine is off. The drives are empty now.');
  await expect(problem).toContainText('What the machine had written to its disks is stored, except for what it wrote in the last second before it stopped.');
  await expect(df0.locator('.drive-disk')).toHaveText('No disk in the drive.');

  // The disk in the library has the track that was written.
  await page.goto('app/#/library');
  const card = await openDetails(page, 'Saver');
  await expect(card.locator('li.game-disk .game-disk-facts')).toHaveText('The machine has written to this disk: 1 track differs from the imported image.');
  const [download] = await Promise.all([page.waitForEvent('download'), card.getByRole('button', { name: 'Download Saver.adf as ADF' }).click()]);
  const saved = await bytesOf(download);
  expect(saved.subarray(0, TRACK_SIZE).equals(Buffer.from(testTrackData()))).toBe(true);
  expect(saved.subarray(TRACK_SIZE).equals(Buffer.from(original.subarray(TRACK_SIZE)))).toBe(true);
});

test('storage made by the version before the library is kept: its ROMs are there, and games can be added', async ({ page, coreFacts }) => {
  const machine = coreFacts.machines.machines.find((entry) => entry.id === 'a500');
  const entry = coreFacts.table.find((rom) => rom.id === machine?.preferred[0]);
  if (entry === undefined) throw new Error('the core lists no Kickstart for the Amiga 500');

  // A page of the same address that runs no code of the app: the database is made as version 1 made it.
  await page.goto('app/build-manifest.json');
  await page.evaluate(
    (rom) =>
      new Promise<void>((resolve, reject) => {
        const opening = indexedDB.open('ramona', 1);
        opening.onupgradeneeded = () => {
          const database = opening.result;
          database.createObjectStore('rom-meta', { keyPath: 'sha1' });
          database.createObjectStore('rom-data');
          database.createObjectStore('settings');
        };
        opening.onerror = () => reject(opening.error ?? new Error('the database did not open'));
        opening.onsuccess = () => {
          const database = opening.result;
          const transaction = database.transaction(['rom-meta', 'rom-data', 'settings'], 'readwrite');
          transaction.objectStore('rom-meta').put({ sha1: rom.sha1, rom, size: 2048, addedAt: '2026-01-01T00:00:00.000Z' });
          // Made-up bytes: no Kickstart is involved.
          transaction.objectStore('rom-data').put(new Uint8Array(2048).buffer, rom.sha1);
          transaction.objectStore('settings').put('kept', 'something');
          transaction.oncomplete = () => {
            database.close();
            resolve();
          };
          transaction.onerror = () => reject(transaction.error ?? new Error('the records were not written'));
        };
      }),
    entry,
  );

  // From here on: the bare file above has no icon, which a browser may ask for in vain.
  const errors = watchErrors(page);
  await openApp(page, '#/roms');
  await expect(page.locator('#stored-roms')).toContainText(entry.name);
  await page.goto('app/#/storage');
  await expect(page.locator('#view-storage [data-kind="roms"] .storage-line')).toHaveText('1 ROM stored, 2 KB in all.');
  await expect(page.locator('#view-storage [data-kind="games"] .storage-line')).toHaveText('No game is stored.');
  await page.goto('app/#/library');
  await addGames(page, [LONE]);
  await expect(game(page, 'Lone Star')).toBeVisible();

  const kept = await page.evaluate(
    () =>
      new Promise<{ version: number; stores: string[]; setting: unknown }>((resolve, reject) => {
        const opening = indexedDB.open('ramona');
        opening.onerror = () => reject(opening.error ?? new Error('the database did not open'));
        opening.onsuccess = () => {
          const database = opening.result;
          const request = database.transaction('settings', 'readonly').objectStore('settings').get('something');
          request.onsuccess = () => {
            resolve({ version: database.version, stores: Array.from(database.objectStoreNames), setting: request.result });
            database.close();
          };
        };
      }),
  );
  expect(kept).toEqual({
    version: 4,
    stores: [
      'disk-changes',
      'disk-changes-meta',
      'disk-data',
      'disk-meta',
      'game-pictures',
      'games',
      'load-undo',
      'rom-data',
      'rom-meta',
      'settings',
      'state-data',
      'state-pictures',
      'states',
      'waiting-saves',
    ],
    setting: 'kept',
  });
  expect(errors).toEqual([]);
});
