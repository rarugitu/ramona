// Favourites and notes (requirement LIB-15), covers (LIB-16), screenshots
// (PLAY-9), the reminder to export saves (DATA-9), and what is said when
// stored data has gone (DATA-10). "Try another machine" (LIB-13) shows
// nothing while there is one machine only; its rule has unit tests.

import { deflateSync } from 'node:zlib';

import type { Page } from '@playwright/test';

import { diskBytes } from '../disks.ts';
import { testRomColour } from '../test-rom.ts';
import { expect, test } from './fixtures.ts';
import { expectBasicAccessibility, expectNoSidewaysScroll, openApp, watchErrors } from './helpers.ts';
import { addGames, game, openDetails, overlayButton, screenshots } from './library-helpers.ts';
import { expectPicture, openMachineWithTestRom } from './machine-helpers.ts';

const LONE = { name: 'Lone Star.adf', bytes: diskBytes(3) };
const MOON = { name: 'Moon Rally.adf', bytes: diskBytes(5) };

async function quit(page: Page): Promise<void> {
  await page.getByRole('button', { name: 'Quit to the library', exact: true }).click();
  await expect(page.locator('#view-library')).toBeVisible();
}

/** The colour in the middle of a PNG file, and its size, as the browser reads it. */
function readPicture(page: Page, file: Buffer): Promise<{ width: number; height: number; colour: number[] }> {
  return page.evaluate(async (bytes) => {
    const bitmap = await createImageBitmap(new Blob([new Uint8Array(bytes)], { type: 'image/png' }));
    const canvas = document.createElement('canvas');
    canvas.width = bitmap.width;
    canvas.height = bitmap.height;
    const context = canvas.getContext('2d');
    context?.drawImage(bitmap, 0, 0);
    return { width: bitmap.width, height: bitmap.height, colour: Array.from(context?.getImageData(bitmap.width >> 1, bitmap.height >> 1, 1, 1).data.subarray(0, 3) ?? []) };
  }, Array.from(file));
}

/** A PNG file of one colour, made here: 8 bits each for red, green and blue (PNG specification, W3C). */
function plainPng(width: number, height: number, colour: readonly [number, number, number]): Buffer {
  const crc = (data: Buffer): number => {
    let value = 0xffff_ffff;
    for (const byte of data) {
      value ^= byte;
      for (let bit = 0; bit < 8; bit += 1) value = (value >>> 1) ^ (value & 1 ? 0xedb8_8320 : 0);
    }
    return ~value >>> 0;
  };
  const chunk = (type: string, data: Buffer): Buffer => {
    const body = Buffer.concat([Buffer.from(type, 'latin1'), data]);
    const frame = Buffer.alloc(body.length + 8);
    frame.writeUInt32BE(data.length, 0);
    body.copy(frame, 4);
    frame.writeUInt32BE(crc(body), body.length + 4);
    return frame;
  };
  const header = Buffer.alloc(13);
  header.writeUInt32BE(width, 0);
  header.writeUInt32BE(height, 4);
  header.set([8, 2, 0, 0, 0], 8);
  const row = Buffer.concat([Buffer.from([0]), Buffer.concat(Array.from({ length: width }, () => Buffer.from(colour)))]);
  return Buffer.concat([
    Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]),
    chunk('IHDR', header),
    chunk('IDAT', deflateSync(Buffer.concat(Array.from({ length: height }, () => row)))),
    chunk('IEND', Buffer.alloc(0)),
  ]);
}

test('favourites and notes are kept, the search finds a note, and the overlay shows it', async ({ page, installHooks, coreFacts }) => {
  const errors = watchErrors(page);
  await openMachineWithTestRom(page, installHooks, coreFacts);
  await page.goto('app/#/library');
  await addGames(page, [LONE, MOON]);
  const only = page.getByRole('checkbox', { name: 'Show favourites only' });
  await expect(only).toBeHidden();
  const star = game(page, 'Moon Rally').getByRole('button', { name: 'Favourite: Moon Rally' });
  await star.focus();
  await page.keyboard.press('Enter');
  await expect(star).toHaveAttribute('aria-pressed', 'true');
  await expect(star).toBeFocused();

  const card = await openDetails(page, 'Moon Rally');
  const note = card.getByLabel('Your note');
  await note.fill('F1 starts a one-player game.\nP pauses.');
  // A note that is not stored yet survives a change of something else.
  await card.getByRole('checkbox', { name: 'Second disk drive (DF1)' }).check();
  await expect(note).toHaveValue('F1 starts a one-player game.\nP pauses.');
  await card.getByRole('button', { name: 'Store the note' }).click();
  await expect(card.locator('.game-note')).toHaveText('The note was stored.');
  await screenshots(page, 'library-note', note);
  await expectBasicAccessibility(page);
  await expectNoSidewaysScroll(page);

  await page.reload();
  await expect(game(page, 'Moon Rally').locator('.game-own-note')).toContainText('F1 starts a one-player game.');
  await screenshots(page, 'library-favourites', page.locator('#library-games'));
  await page.getByRole('searchbox', { name: 'Search' }).fill('one-player');
  await expect(page.locator('#library-games li.game')).toHaveCount(1);
  await page.getByRole('searchbox', { name: 'Search' }).fill('');
  await expect(page.locator('#library-games li.game')).toHaveCount(2);
  await only.check();
  await expect(page.locator('#library-games li.game')).toHaveCount(1);
  await expect(game(page, 'Moon Rally')).toBeVisible();

  await game(page, 'Moon Rally').getByRole('button', { name: 'Play Moon Rally' }).click();
  await expectPicture(page, testRomColour());
  // The other machine has no Kickstart here, so there is none to try (`plus.spec.ts` has both).
  await expect(page.locator('#machine-try-other')).toBeHidden();
  await page.keyboard.press('Control+Alt+KeyO');
  await overlayButton(page, 'Controls').click();
  await expect(page.locator('.controls-sheet .game-own-note')).toContainText('P pauses.');
  await quit(page);
  // The last favourite goes: all games are shown again.
  await star.click();
  await expect(page.locator('#library-games li.game')).toHaveCount(2);
  await expect(only).toBeHidden();
  expect(errors).toEqual([]);
});

test('a cover from a file is made small, kept, and refused when it is no picture', async ({ page }) => {
  const errors = watchErrors(page);
  await openApp(page, '#/library');
  await addGames(page, [LONE]);
  const card = await openDetails(page, 'Lone Star');
  const picker = card.locator('input[data-picker="cover"]');
  await picker.setInputFiles({ name: 'cover.png', mimeType: 'image/png', buffer: Buffer.from('this is no picture') });
  await expect(card.locator('.game-note')).toHaveText('The picture was not changed: the browser cannot read this file as a picture.');
  await expect(game(page, 'Lone Star')).toHaveAttribute('data-picture', 'none');
  await picker.setInputFiles({ name: 'cover.png', mimeType: 'image/png', buffer: plainPng(1200, 1600, [200, 40, 40]) });
  await expect(card.locator('.game-note')).toHaveText('The picture was changed.');
  await expect(card.getByRole('button', { name: 'Your cover' })).toHaveAttribute('aria-pressed', 'true');
  await page.reload();
  const canvas = game(page, 'Lone Star').locator('.game-picture canvas');
  const look = () =>
    canvas.evaluate((element) => {
      const picture = element as HTMLCanvasElement;
      return { width: picture.width, height: picture.height, red: picture.getContext('2d')?.getImageData(picture.width >> 1, picture.height >> 1, 1, 1).data[0] ?? 0 };
    });
  // In its own proportions, 3 to 4, inside the box of 368 by 284.
  await expect.poll(async () => (await look()).width).toBe(213);
  const seen = await look();
  expect(seen.height).toBe(284);
  expect(Math.abs(seen.red - 200)).toBeLessThan(6);
  await screenshots(page, 'library-cover', page.locator('#library-games'));
  const size = await page.evaluate(
    () =>
      new Promise<number>((resolve) => {
        const opening = indexedDB.open('ramona');
        opening.onsuccess = () => {
          const all = opening.result.transaction('game-pictures', 'readonly').objectStore('game-pictures').getAll();
          all.onsuccess = () => {
            opening.result.close();
            resolve((all.result[0] as ArrayBuffer).byteLength);
          };
        };
      }),
  );
  expect(size).toBeLessThanOrEqual(96 * 1024);
  expect(errors).toEqual([]);
});

test('a screenshot is saved to a file, from the page and from the overlay', async ({ page, installHooks, coreFacts }) => {
  const errors = watchErrors(page);
  await openMachineWithTestRom(page, installHooks, coreFacts);
  const shot = page.getByRole('button', { name: 'Save a screenshot', exact: true });
  await expect(shot).toBeDisabled();
  await page.goto('app/#/library');
  await addGames(page, [LONE]);
  await game(page, 'Lone Star').getByRole('button', { name: 'Play Lone Star' }).click();
  await expectPicture(page, testRomColour());
  const [download] = await Promise.all([page.waitForEvent('download'), shot.click()]);
  expect(download.suggestedFilename()).toMatch(/^ramona-Lone-Star-\d{4}-\d\d-\d\d-\d{6}\.png$/);
  const chunks: Buffer[] = [];
  for await (const chunk of await download.createReadStream()) chunks.push(chunk as Buffer);
  // The normal display window of a PAL machine: 640 by 256 lines, each twice as high.
  expect(await readPicture(page, Buffer.concat(chunks))).toEqual({ width: 640, height: 512, colour: testRomColour() });
  await expect(page.locator('.shot-note')).toContainText('was handed to the browser as a download');

  await page.locator('.screen').focus();
  await page.keyboard.press('Control+Alt+KeyO');
  await overlayButton(page, 'Saves').click();
  const [second] = await Promise.all([page.waitForEvent('download'), overlayButton(page, 'Save a screenshot').click()]);
  expect(second.suggestedFilename()).toMatch(/\.png$/);
  await screenshots(page, 'machine-screenshot');
  expect(errors).toEqual([]);
});

test('a reminder to export appears when saves have built up, and can be put off and switched off', async ({ page, installHooks, coreFacts }) => {
  const errors = watchErrors(page);
  await openMachineWithTestRom(page, installHooks, coreFacts);
  await page.goto('app/#/library');
  await addGames(page, [LONE]);
  const reminder = page.locator('#export-reminder');
  await expect(reminder).toBeHidden();
  await game(page, 'Lone Star').getByRole('button', { name: 'Play Lone Star' }).click();
  await expectPicture(page, testRomColour());
  const save = async (times: number): Promise<void> => {
    for (let count = 0; count < times; count += 1) {
      const before = await page.locator('#machine-saves li.state').count();
      await page.getByRole('button', { name: 'Save to a new slot', exact: true }).click();
      await expect(page.locator('#machine-saves li.state')).toHaveCount(before + 1);
    }
  };
  await save(4);
  // With the resume point there are five.
  await quit(page);
  await expect(reminder).toContainText('5 saves are only in this browser.');
  await screenshots(page, 'library-reminder');
  await expectBasicAccessibility(page);
  const [download] = await Promise.all([page.waitForEvent('download'), reminder.getByRole('button', { name: 'Export all saves' }).click()]);
  expect(download.suggestedFilename()).toMatch(/^ramona-saves-.*\.zip$/);
  await expect(reminder).toBeHidden();
  await page.reload();
  await expect(game(page, 'Lone Star')).toBeVisible();
  await expect(reminder).toBeHidden();
  await page.goto('app/#/storage');
  await expect(page.locator('.saves-newer')).toContainText('No save is newer than its last export.');

  // New ones build up again: "Later", and then "Do not remind me again".
  await page.goto('app/#/library');
  await game(page, 'Lone Star').getByRole('button', { name: 'Continue Lone Star where you left it' }).click();
  await expectPicture(page, testRomColour());
  await save(4);
  await quit(page);
  await expect(reminder).toContainText('newer than your last export');
  await reminder.getByRole('button', { name: 'Later' }).click();
  await expect(reminder).toBeHidden();
  await page.goto('app/#/storage');
  const remind = page.getByRole('checkbox', { name: 'Remind me to export when saves have built up' });
  await expect(remind).toBeChecked();
  await remind.uncheck();
  await remind.check();
  await page.goto('app/#/library');
  await reminder.getByRole('button', { name: 'Do not remind me again' }).click();
  await expect(page.locator('#view-library')).toContainText('Ramona will not remind you again.');
  await page.reload();
  await expect(game(page, 'Lone Star')).toBeVisible();
  await expect(reminder).toBeHidden();
  await page.goto('app/#/storage');
  await expect(remind).not.toBeChecked();
  expect(errors).toEqual([]);
});

test('when stored data has gone, the app says what is missing and how to bring it back', async ({ page, installHooks, coreFacts }) => {
  const errors = watchErrors(page);
  await openMachineWithTestRom(page, installHooks, coreFacts);
  await page.goto('app/#/library');
  await addGames(page, [LONE, MOON]);
  await game(page, 'Lone Star').getByRole('button', { name: 'Play Lone Star' }).click();
  await expectPicture(page, testRomColour());
  await quit(page);
  const notice = page.locator('#gone-notice');
  // What the user deletes is not missing.
  const moon = await openDetails(page, 'Moon Rally');
  await moon.getByRole('button', { name: /^Remove Moon Rally/ }).click();
  await moon.getByRole('button', { name: 'Remove it', exact: true }).click();
  await expect(game(page, 'Moon Rally')).toHaveCount(0);
  await page.reload();
  await expect(game(page, 'Lone Star')).toBeVisible();
  await expect(notice).toBeHidden();

  // The disk image of a game goes.
  const clear = (stores: string[]) =>
    page.evaluate(
      (names) =>
        new Promise<void>((resolve, reject) => {
          const opening = indexedDB.open('ramona');
          opening.onerror = () => reject(opening.error ?? new Error('the database did not open'));
          opening.onsuccess = () => {
            const transaction = opening.result.transaction(names, 'readwrite');
            for (const name of names) transaction.objectStore(name).clear();
            transaction.oncomplete = () => {
              opening.result.close();
              resolve();
            };
          };
        }),
      stores,
    );
  await clear(['disk-meta', 'disk-data']);
  await page.reload();
  await expect(notice).toContainText('Disk images of these games: Lone Star.');
  // Importing the same image again mends it.
  await addGames(page, [LONE]);
  await page.reload();
  await expect(game(page, 'Lone Star')).toBeVisible();
  await expect(notice).toBeHidden();

  // Everything in the database goes.
  await clear(['games', 'disk-meta', 'disk-data', 'rom-meta', 'rom-data', 'states', 'state-data', 'state-pictures']);
  await page.reload();
  await expect(notice).toContainText('Some of Ramona’s stored data has gone.');
  await expect(notice).toBeInViewport({ ratio: 0.9 });
  await expect(notice).toContainText('A game: Lone Star. Import the same disk images again');
  await expect(notice).toContainText('A Kickstart ROM: ');
  await expect(notice).toContainText('A save state. If you have an exported file of saves, import it.');
  await screenshots(page, 'gone-notice', notice);
  await expectBasicAccessibility(page);
  await expectNoSidewaysScroll(page);
  // It is there until it was read.
  await page.reload();
  await expect(notice).toBeVisible();
  await notice.getByRole('button', { name: 'I have read this' }).click();
  await expect(notice).toBeHidden();
  await expect(page.locator('.library-empty')).toContainText('the browser may have cleared its storage');
  await page.reload();
  await expect(page.locator('.library-empty')).toBeVisible();
  await expect(notice).toBeHidden();
  expect(errors).toEqual([]);
});
