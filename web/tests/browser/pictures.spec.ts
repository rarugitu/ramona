// The picture of a game in the library (requirement LIB-12): the latest
// save state's, or a moment the user chose, during play or from a save
// state. The test ROM shows the last key as the colour of the whole
// picture, so the pictures can be told apart by their colour.

import type { Locator, Page } from '@playwright/test';

import { diskBytes, DISK_SIZE } from '../disks.ts';
import { testRomColour } from '../test-rom.ts';
import { expect, test } from './fixtures.ts';
import { expectBasicAccessibility, expectNoSidewaysScroll, openApp, watchErrors } from './helpers.ts';
import { addGames, game, openDetails, overlayButton, screenshots } from './library-helpers.ts';
import { expectPicture, openMachineWithTestRom } from './machine-helpers.ts';

const A = testRomColour({ lastKey: 0xa0 });
const B = testRomColour({ lastKey: 0xb5 });
const C = testRomColour({ lastKey: 0xb3 });
const PLAIN = testRomColour();

/** The colour in the middle of a small picture. */
function colourOf(canvas: Locator): Promise<number[]> {
  return canvas.evaluate((element) => {
    const picture = element as HTMLCanvasElement;
    return Array.from(picture.getContext('2d')?.getImageData(picture.width >> 1, picture.height >> 1, 1, 1).data.subarray(0, 3) ?? []);
  });
}

async function expectGamePicture(page: Page, title: string, colour: readonly number[]): Promise<void> {
  await expect.poll(() => colourOf(game(page, title).locator('.game-picture canvas'))).toEqual([...colour]);
}

async function press(page: Page, key: string, colour: readonly number[]): Promise<void> {
  await page.locator('.screen').focus();
  await page.keyboard.press(key);
  await expectPicture(page, colour);
}

/** Quits, and waits for the library: the resume point is written first. */
async function quit(page: Page): Promise<void> {
  await page.getByRole('button', { name: 'Quit to the library', exact: true }).click();
  await expect(page.locator('#view-library')).toBeVisible();
}

test('a picture chosen during play or from a save state stays, and "automatic" goes back to the latest state', async ({ page, installHooks, coreFacts }) => {
  const errors = watchErrors(page);
  await openMachineWithTestRom(page, installHooks, coreFacts);
  // Without a game there is no entry that could get a picture.
  await expect(page.locator('#machine-saves').getByRole('button', { name: /^Use the picture/ })).toBeHidden();
  await page.goto('app/#/library');
  await addGames(page, [{ name: 'Lone Star.adf', bytes: diskBytes(3) }]);
  await expect(game(page, 'Lone Star')).toHaveAttribute('data-picture', 'none');
  await game(page, 'Lone Star').getByRole('button', { name: 'Play Lone Star' }).click();
  await expectPicture(page, PLAIN);

  // The moment during play.
  const panel = page.locator('#machine-saves');
  await press(page, 'KeyA', A);
  await panel.getByRole('button', { name: /^Use the picture on the screen/ }).click();
  await expect(panel.locator('.saves-note')).toContainText('now stands for the game');
  await press(page, 'KeyB', B);
  await panel.getByRole('button', { name: 'Save to a new slot' }).click();
  await expect(panel.locator('li.state')).toHaveCount(1);
  await press(page, 'KeyC', C);
  await quit(page);
  await expect(game(page, 'Lone Star')).toHaveAttribute('data-picture', 'moment');
  await expectGamePicture(page, 'Lone Star', A);
  await page.reload();
  await expectGamePicture(page, 'Lone Star', A);

  // Every state can give its picture, in the details of the game, by keyboard.
  const card = await openDetails(page, 'Lone Star');
  const choices = card.locator('.picture-choices button');
  await expect(choices).toHaveCount(4);
  await expect(card.getByRole('button', { name: 'The picture you chose' })).toHaveAttribute('aria-pressed', 'true');
  await screenshots(page, 'library-pictures', card.locator('.picture-choices'));
  await card.getByRole('button', { name: 'Slot 1', exact: true }).focus();
  await page.keyboard.press('Enter');
  const slot = card.getByRole('button', { name: 'Slot 1', exact: true });
  await expect(slot).toHaveAttribute('aria-pressed', 'true');
  await expect(slot).toBeFocused();
  await expect(card.locator('.game-note')).toHaveText('The picture was changed.');
  await expectBasicAccessibility(page);
  await expectNoSidewaysScroll(page);
  await expectGamePicture(page, 'Lone Star', B);

  // It is a copy: the state can be deleted, and the resume point can move on.
  await card.getByRole('button', { name: /^Continue/ }).click();
  await expectPicture(page, C);
  await expect(panel.locator('li.state[data-state="Slot 1"]')).toContainText('stands for the game');
  await screenshots(page, 'machine-pictures', panel);
  await panel.getByRole('button', { name: 'Delete Slot 1' }).click();
  await panel.getByRole('button', { name: 'Delete it' }).click();
  await expect(panel.locator('li.state')).toHaveCount(1);
  await press(page, 'KeyA', A);
  await quit(page);
  await page.reload();
  await expectGamePicture(page, 'Lone Star', B);

  // Back to automatic: the latest state, which is the resume point.
  await (await openDetails(page, 'Lone Star')).getByRole('button', { name: 'Automatic', exact: true }).click();
  await expect(game(page, 'Lone Star')).toHaveAttribute('data-picture', 'automatic');
  await expectGamePicture(page, 'Lone Star', A);
  await page.reload();
  await expectGamePicture(page, 'Lone Star', A);
  expect(errors).toEqual([]);
});

test('the overlay chooses the picture too, and the picture goes along when games are merged and away with its game', async ({ page, installHooks, coreFacts }) => {
  await openMachineWithTestRom(page, installHooks, coreFacts);
  await page.goto('app/#/library');
  await addGames(page, [
    { name: 'Lone Star.adf', bytes: diskBytes(3) },
    { name: 'Saver.adf', bytes: diskBytes(21) },
  ]);
  await game(page, 'Lone Star').getByRole('button', { name: 'Play Lone Star' }).click();
  await expectPicture(page, PLAIN);
  await press(page, 'KeyA', A);
  await page.keyboard.press('Control+Alt+KeyO');
  await overlayButton(page, 'Saves').click();
  await overlayButton(page, 'Use the picture on the screen for this game in the library').click();
  const sheet = page.locator('.overlay-panel');
  await expect(sheet.getByRole('status')).toContainText('now stands for the game');
  await overlayButton(page, 'Save to a new slot').click();
  await expect(sheet.locator('li')).toHaveCount(1);
  await screenshots(page, 'overlay-pictures', sheet);
  await overlayButton(page, 'Automatic picture: show the latest save state in the library').click();
  await expect(sheet.getByRole('status')).toContainText('latest save state again');
  await overlayButton(page, 'Use this picture for the game: Slot 1').click();
  await expect(sheet.locator('li')).toContainText('stands for the game');
  await quit(page);

  // Merged into a game that has no chosen picture, it comes along.
  const card = await openDetails(page, 'Lone Star');
  await card.getByLabel('Move these disks into another game').selectOption({ label: 'Saver' });
  await card.getByRole('button', { name: 'Merge', exact: true }).click();
  await expect(game(page, 'Lone Star')).toHaveCount(0);
  await expect(game(page, 'Saver')).toHaveAttribute('data-picture', 'moment');
  const pictures = () =>
    page.evaluate(
      () =>
        new Promise<number>((resolve, reject) => {
          const opening = indexedDB.open('ramona');
          opening.onerror = () => reject(opening.error ?? new Error('the database did not open'));
          opening.onsuccess = () => {
            const count = opening.result.transaction('game-pictures', 'readonly').objectStore('game-pictures').count();
            count.onsuccess = () => {
              opening.result.close();
              resolve(count.result);
            };
          };
        }),
    );
  expect(await pictures()).toBe(1);
  const merged = await openDetails(page, 'Saver');
  await merged.getByRole('button', { name: /^Remove Saver/ }).click();
  await merged.getByRole('button', { name: 'Remove it', exact: true }).click();
  await expect(game(page, 'Saver')).toHaveCount(0);
  expect(await pictures()).toBe(0);
});

test('storage made by version 3 of the database is kept: its game, state and picture are there, and a picture can be chosen', async ({ page }) => {
  await page.goto('app/build-manifest.json');
  await page.evaluate(
    async ({ size }) => {
      const at = '2026-01-01T00:00:00.000Z';
      const image = new Uint8Array(size).fill(7);
      const sha256 = Array.from(new Uint8Array(await crypto.subtle.digest('SHA-256', image)), (byte) => byte.toString(16).padStart(2, '0')).join('');
      const canvas = document.createElement('canvas');
      canvas.width = 184;
      canvas.height = 142;
      const context = canvas.getContext('2d');
      if (context === null) throw new Error('no canvas');
      context.fillStyle = 'rgb(255 0 0)';
      context.fillRect(0, 0, 184, 142);
      const blob = await new Promise<Blob | null>((resolve) => canvas.toBlob(resolve, 'image/png'));
      if (blob === null) throw new Error('no picture');
      const picture = await blob.arrayBuffer();
      await new Promise<void>((resolve, reject) => {
        const opening = indexedDB.open('ramona', 3);
        opening.onupgradeneeded = () => {
          const database = opening.result;
          const keys: Record<string, string | null> = {
            'rom-meta': 'sha1', 'rom-data': null, settings: null,
            'disk-meta': 'sha256', 'disk-data': null, games: 'id', 'disk-changes': null, 'disk-changes-meta': 'diskId',
            states: 'id', 'state-data': null, 'state-pictures': null, 'load-undo': null, 'waiting-saves': 'id',
          };
          for (const [name, keyPath] of Object.entries(keys)) database.createObjectStore(name, keyPath === null ? undefined : { keyPath });
        };
        opening.onerror = () => reject(opening.error ?? new Error('the database did not open'));
        opening.onsuccess = () => {
          const database = opening.result;
          const transaction = database.transaction(Array.from(database.objectStoreNames), 'readwrite');
          const put = (store: string, value: unknown, key?: IDBValidKey): void => void transaction.objectStore(store).put(value, key);
          put('settings', 'kept', 'something');
          put('disk-meta', { sha256, size, volume: null, bootable: false, addedAt: at });
          put('disk-data', image.buffer, sha256);
          put('games', {
            id: 'g3', title: 'Old Game', groupKey: null, machine: 'a500',
            settings: { secondDrive: true, joystickKeys: false, joystickLayout: 'wasd-space', spreadDisks: false },
            disks: [{ id: 'd3', sha256, name: 'Old Game.adf', number: null, writeProtected: true }],
            addedAt: at, lastPlayedAt: at,
          });
          put('disk-changes', { form: 'sectors', bits: 0, data: new Uint8Array(5632).buffer }, ['d3', 4]);
          put('disk-changes-meta', { diskId: 'd3', sha256, tracks: 1, bitCellTracks: 0, bytes: 5632, updatedAt: at });
          put('states', {
            id: 's3', owner: 'g3', kind: 'slot', name: 'Before the bridge', createdAt: at, formatVersion: 1, appVersion: '0.0.0', size: 4, sha256: 'ab',
            preset: 'a500', drives: 1, rom: { sha1: 'c0', crc32: 1, len: 262144, name: 'Some Kickstart' }, disks: [], keys: [], picture: true, imported: false,
          });
          put('state-data', new Uint8Array([1, 2, 3, 4]).buffer, 's3');
          put('state-pictures', picture, 's3');
          transaction.oncomplete = () => {
            database.close();
            resolve();
          };
          transaction.onerror = () => reject(transaction.error ?? new Error('the records were not written'));
        };
      });
    },
    { size: DISK_SIZE },
  );

  const errors = watchErrors(page);
  await openApp(page, '#/library');
  await expect(game(page, 'Old Game')).toHaveAttribute('data-picture', 'automatic');
  await expectGamePicture(page, 'Old Game', [255, 0, 0]);
  const card = await openDetails(page, 'Old Game');
  await expect(card).toContainText('1 track differs');
  await expect(card.getByRole('checkbox', { name: 'Old Game.adf: write-protected' })).toBeChecked();
  await expect(card.getByRole('checkbox', { name: /Second disk drive/ })).toBeChecked();
  await card.getByRole('button', { name: 'Before the bridge', exact: true }).click();
  await expect(game(page, 'Old Game')).toHaveAttribute('data-picture', 'moment');
  await page.reload();
  await expectGamePicture(page, 'Old Game', [255, 0, 0]);
  const counts = await page.evaluate(
    () =>
      new Promise<Record<string, number>>((resolve) => {
        const opening = indexedDB.open('ramona');
        opening.onsuccess = () => {
          const database = opening.result;
          const names = Array.from(database.objectStoreNames);
          const found: Record<string, number> = { version: database.version };
          const transaction = database.transaction(names, 'readonly');
          for (const name of names) {
            const request = transaction.objectStore(name).count();
            request.onsuccess = () => void (found[name] = request.result);
          }
          transaction.oncomplete = () => {
            database.close();
            resolve(found);
          };
        };
      }),
  );
  expect(counts).toMatchObject({
    version: 4, games: 1, 'disk-meta': 1, 'disk-data': 1, 'disk-changes': 1, 'disk-changes-meta': 1,
    states: 1, 'state-data': 1, 'state-pictures': 1, 'game-pictures': 1,
  });
  expect(counts['settings']).toBeGreaterThanOrEqual(1);
  expect(errors).toEqual([]);
});
