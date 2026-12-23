// Two tabs of Ramona on one storage: what one tab changes is never undone
// by what the other had read before, and both show the same. The titles are
// invented and the disks made up (`tests/disks.ts`).

import type { Page } from '@playwright/test';

import { writeSavesFile } from '../../src/app/saves-file.ts';
import { TRACK_BYTES } from '../../src/emu/disk-changes.ts';
import { diskBytes } from '../disks.ts';
import { expect, test } from './fixtures.ts';
import { openApp, watchErrors } from './helpers.ts';
import { addGames, game, openDetails } from './library-helpers.ts';

const LONE = { name: 'Lone Star.adf', bytes: diskBytes(3) };
const MOON_1 = { name: 'Moon Rally (Disk 1 of 2).adf', bytes: diskBytes(4) };
const MOON_2 = { name: 'Moon Rally (Disk 2 of 2).adf', bytes: diskBytes(5) };

/** Cuts the line between the tabs, as when a tab was asleep or its message comes late: only the storage is shared then. */
async function deafen(page: Page): Promise<void> {
  await page.addInitScript(() => {
    Object.defineProperty(globalThis, 'BroadcastChannel', { value: undefined });
  });
}

interface Stored {
  games: { title: string; disks: string[]; favourite: boolean }[];
  images: number;
}

function stored(page: Page): Promise<Stored> {
  return page.evaluate(
    () =>
      new Promise<Stored>((resolve, reject) => {
        const opening = indexedDB.open('ramona');
        opening.onerror = () => reject(opening.error ?? new Error('the database did not open'));
        opening.onsuccess = () => {
          const transaction = opening.result.transaction(['games', 'disk-data'], 'readonly');
          const games = transaction.objectStore('games').getAll();
          const images = transaction.objectStore('disk-data').count();
          transaction.oncomplete = () => {
            opening.result.close();
            const records = games.result as { title: string; disks: { name: string }[]; favourite?: boolean }[];
            resolve({
              games: records.map((record) => ({ title: record.title, disks: record.disks.map((disk) => disk.name), favourite: record.favourite === true })).sort((a, b) => a.title.localeCompare(b.title)),
              images: images.result,
            });
          };
        };
      }),
  );
}

test('a tab that has not heard of the changes of another one does not undo them', async ({ page, context }) => {
  const errors = watchErrors(page);
  await deafen(page);
  await openApp(page, '#/library');
  await addGames(page, [LONE, MOON_1]);
  const other = await context.newPage();
  await deafen(other);
  await openApp(other, '#/library');
  await expect(game(other, 'Moon Rally')).toBeVisible();

  // One tab gives the game its second disk. The other one, which knows of one disk only, changes the same game.
  await addGames(page, [MOON_2]);
  await expect.poll(async () => (await stored(page)).images).toBe(3);
  const card = await openDetails(other, 'Moon Rally');
  await expect(card.locator('li.game-disk')).toHaveCount(1);
  await card.getByLabel('Title', { exact: true }).fill('Moon Rally Two');
  await card.getByRole('button', { name: 'Rename' }).click();
  await expect(game(other, 'Moon Rally Two').locator('li.game-disk')).toHaveCount(2);
  await openDetails(page, 'Moon Rally');
  await game(page, 'Moon Rally').getByRole('button', { name: 'Add a blank disk' }).click();
  await expect(game(page, 'Moon Rally Two').locator('li.game-disk')).toHaveCount(3);
  expect(await stored(page)).toEqual({
    games: [
      { title: 'Lone Star', disks: ['Lone Star.adf'], favourite: false },
      { title: 'Moon Rally Two', disks: ['Moon Rally (Disk 1 of 2).adf', 'Moon Rally (Disk 2 of 2).adf', 'Save disk.adf'], favourite: false },
    ],
    images: 4,
  });

  // A game that one tab removed does not come back because the other still shows it.
  const lone = await openDetails(page, 'Lone Star');
  await lone.getByRole('button', { name: 'Remove Lone Star…' }).click();
  await lone.getByRole('button', { name: 'Remove it', exact: true }).click();
  await expect(game(page, 'Lone Star')).toHaveCount(0);
  await openDetails(other, 'Lone Star');
  await game(other, 'Lone Star').getByRole('button', { name: 'Add a blank disk' }).click();
  await expect(game(other, 'Lone Star')).toHaveCount(0);
  expect((await stored(page)).games.map((entry) => entry.title)).toEqual(['Moon Rally Two']);
  expect(errors).toEqual([]);
});

test('what one tab changes is seen in the other, and games removed there are not reported as gone', async ({ page, context }) => {
  const errors = watchErrors(page);
  await openApp(page, '#/library');
  await addGames(page, [LONE, MOON_1]);
  const other = await context.newPage();
  await openApp(other, '#/library');
  await expect(game(other, 'Lone Star')).toBeVisible();

  const lone = await openDetails(page, 'Lone Star');
  await lone.getByRole('button', { name: 'Remove Lone Star…' }).click();
  await lone.getByRole('button', { name: 'Remove it', exact: true }).click();
  await expect(game(other, 'Lone Star')).toHaveCount(0);

  // The other tab goes on, and with it the list of what is stored (requirement DATA-10).
  const moon = await openDetails(other, 'Moon Rally');
  await moon.getByRole('button', { name: 'Add a blank disk' }).click();
  await expect(moon.locator('li.game-disk')).toHaveCount(2);
  await page.close();
  await other.reload();
  await expect(other.locator('html[data-app="started"]')).toBeAttached();
  await expect(game(other, 'Moon Rally')).toBeVisible();
  await expect(other.locator('#gone-notice')).toBeHidden();
  expect(errors).toEqual([]);
});

test('two games of a file of saves that go to one game of the library keep both sets of tracks', async ({ page }) => {
  await openApp(page, '#/library');
  await addGames(page, [LONE]);
  const sha256 = Buffer.from(await crypto.subtle.digest('SHA-256', LONE.bytes.slice().buffer)).toString('hex');
  const track = (value: number) => ({ track: 7, form: 'sectors' as const, bits: 0, data: new Uint8Array(TRACK_BYTES).fill(value) });
  const file = writeSavesFile(
    {
      appVersion: '0.1.0',
      createdAt: '2026-03-04T05:06:07.000Z',
      games: [1, 2, 2].map((value) => ({ title: 'Lone Star', disks: [{ key: 'd1', name: 'Lone Star.adf', kind: 'image', sha256, foreign: false, tracks: [track(value)] }], states: [] })),
    },
    new Date('2026-03-04T05:06:07Z'),
  );
  await page.goto('app/#/storage');
  await page.locator('input[data-picker="saves-file"]').setInputFiles({ name: 'saves.zip', mimeType: 'application/zip', buffer: Buffer.from(file) });
  await expect(page.locator('.saves-report-disks')).toHaveText('What was written to 1 disk added, 1 kept as a disk of its own beside what was there, marked as imported, 1 already here.');
  const values = await page.evaluate(
    () =>
      new Promise<number[]>((resolve) => {
        const opening = indexedDB.open('ramona');
        opening.onsuccess = () => {
          const all = opening.result.transaction('disk-changes', 'readonly').objectStore('disk-changes').getAll();
          all.onsuccess = () => {
            opening.result.close();
            resolve((all.result as { data: ArrayBuffer }[]).map((entry) => new Uint8Array(entry.data)[0] ?? 0).sort());
          };
        };
      }),
  );
  expect(values).toEqual([1, 2]);
});
