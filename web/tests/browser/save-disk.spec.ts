// Save disks made in Ramona (requirement DISK-6): blank, and formatted with a
// name. The formatting itself is the core's and tested there; here it is
// what the library makes of it.

import { Core } from '../../src/core/core.ts';
import { parseInspection } from '../../src/core/disk-json.ts';
import { readStoredZip } from '../../src/shared/stored-zip.ts';
import { diskBytes, DISK_SIZE } from '../disks.ts';
import { testRomColour, testTrackData } from '../test-rom.ts';
import { expect, test } from './fixtures.ts';
import { expectBasicAccessibility, expectNoSidewaysScroll, watchErrors } from './helpers.ts';
import { addGames, game, openDetails, screenshots } from './library-helpers.ts';
import { expectPicture, openMachineWithTestRom } from './machine-helpers.ts';
import type { Download } from '@playwright/test';
import { builtCore } from '../unit/helpers.ts';

async function bytesOf(download: Download): Promise<Buffer> {
  const chunks: Buffer[] = [];
  for await (const chunk of await download.createReadStream()) chunks.push(chunk as Buffer);
  return Buffer.concat(chunks);
}

test('a formatted save disk has the name the user gives, is written to, exported whole and emptied', async ({ page, installHooks, coreFacts }) => {
  const errors = watchErrors(page);
  const core = await Core.load(builtCore());
  const volumeOf = async (image: Uint8Array): Promise<string | null | undefined> => parseInspection((await core.inspectDisks('x.adf', image)).json).images[0]?.volume;
  // The ROM writes a standard track 0 to the disk in DF0: a game that saves.
  await openMachineWithTestRom(page, installHooks, coreFacts, { diskWrite: 'standard' });
  await page.goto('app/#/library');
  await addGames(page, [{ name: 'Lone Star.adf', bytes: diskBytes(3) }]);
  const card = await openDetails(page, 'Lone Star');
  const name = card.getByLabel('Name of the formatted disk');
  await expect(name).toHaveValue('Save disk');

  // The rules for names are the core's, and so are the reasons.
  await name.fill('Scores: 1');
  await card.getByRole('button', { name: 'Add a formatted disk' }).click();
  const problem = card.locator('[role="alert"]', { hasText: 'disk' });
  await expect(problem).toHaveText("The name of a disk cannot contain ':'.");
  await expect(name).toHaveValue('Scores: 1');
  await screenshots(page, 'library-save-disk-name', name);
  await name.fill('');
  await name.press('Enter');
  await expect(problem).toHaveText('The disk has no name.');
  await expect(card.locator('li.game-disk')).toHaveCount(1);

  await name.fill('Scores');
  await name.press('Enter');
  const item = card.locator('li.game-disk').nth(1);
  await expect(item.locator('.game-disk-name')).toHaveText('Disk 2: Scores.adf');
  await expect(item.locator('.game-disk-facts')).toHaveText('A formatted save disk with the name Scores. Nothing is saved on it yet.');
  await expect(problem).toHaveCount(0);
  await expect(card.locator('.game-note')).toHaveText('A formatted disk with the name Scores was added.');
  await expect(item.getByRole('button', { name: 'Empty Scores.adf' })).toHaveCount(0);
  await expect(card.locator('.game-saves')).toHaveText('No save state, no disk the machine has written to.');
  await screenshots(page, 'library-save-disk', item);
  await expectBasicAccessibility(page);
  await expectNoSidewaysScroll(page);

  const adf = async (): Promise<Buffer> => {
    const [download] = await Promise.all([page.waitForEvent('download'), card.getByRole('button', { name: 'Download Scores.adf as ADF' }).click()]);
    expect(download.suggestedFilename()).toBe('Scores.adf');
    return bytesOf(download);
  };
  const fresh = await adf();
  expect(fresh.length).toBe(DISK_SIZE);
  expect(await volumeOf(fresh)).toBe('Scores');

  // The machine writes to it, and the export holds the whole disk.
  await card.getByRole('button', { name: 'Play Lone Star' }).click();
  await expectPicture(page, testRomColour());
  const df0 = page.locator('.drive[data-drive="0"]');
  await df0.getByRole('button', { name: 'Put disk 2, Scores.adf, into DF0' }).click();
  await expect(df0.locator('.drive-disk')).toHaveText('Disk: Scores.adf');
  await expect(df0).toHaveAttribute('data-changed', 'false');
  await page.getByRole('button', { name: 'Power cycle' }).click();
  await expect(df0).toHaveAttribute('data-changed', 'true', { timeout: 15_000 });
  await expect(df0).toHaveAttribute('data-unsaved', 'false');
  await expect(df0).toContainText('A save disk. What is on it is stored in this browser.');
  await df0.getByRole('button', { name: 'Empty the disk in DF0' }).click();
  await expect(df0.getByRole('button', { name: 'Keep the disk as it is' })).toBeFocused();
  await screenshots(page, 'machine-save-disk-empty', df0);
  await df0.getByRole('button', { name: 'Keep the disk as it is' }).click();
  await page.getByRole('button', { name: 'Quit to the library', exact: true }).click();
  await expect(page.locator('#view-library')).toBeVisible();
  await page.reload();
  await openDetails(page, 'Lone Star');
  await expect(item.locator('.game-disk-facts')).toHaveText('A formatted save disk with the name Scores. 2 tracks have something on them.');
  const [download] = await Promise.all([page.waitForEvent('download'), card.getByRole('button', { name: 'Export the saves of Lone Star' }).click()]);
  const entry = readStoredZip(new Uint8Array(await bytesOf(download)), () => 64 * 1024 * 1024).find((file) => file.name.endsWith('Scores.adf'));
  expect(entry?.data.length).toBe(DISK_SIZE);
  expect(Buffer.from(entry?.data.subarray(0, 11 * 512) ?? []).equals(Buffer.from(testTrackData()))).toBe(true);

  // Emptied, it is formatted again with its name.
  await item.getByRole('button', { name: 'Empty Scores.adf' }).click();
  await expect(item.getByRole('alert')).toContainText('It is then formatted again, with the name it was given here.');
  await screenshots(page, 'library-save-disk-empty', item);
  await item.getByRole('button', { name: 'Delete everything on it' }).click();
  await expect(item.locator('.game-disk-facts')).toHaveText('A formatted save disk with the name Scores. Nothing is saved on it yet.');
  const again = await adf();
  expect(await volumeOf(again)).toBe('Scores');
  expect(again.subarray(0, 4).equals(fresh.subarray(0, 4))).toBe(true);

  // A second one with the same name gets a file name of its own, and an unformatted one is there as before.
  await name.fill('Scores');
  await card.getByRole('button', { name: 'Add a formatted disk' }).click();
  await expect(card.locator('li.game-disk').nth(2).locator('.game-disk-name')).toHaveText('Disk 3: Scores 2.adf');
  await card.getByRole('button', { name: 'Add a blank disk' }).click();
  await expect(card.locator('li.game-disk').nth(3).locator('.game-disk-facts')).toHaveText('A blank disk, not formatted.');
  await expect(game(page, 'Lone Star').locator('.game-facts')).toContainText('4 disks');
  expect(errors).toEqual([]);
});
