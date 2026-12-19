// A ROM that the table does not list (requirement ROM-11): reported with its
// size and checksum, stored when the user wishes, and chosen for a machine by
// the user and never by the app. The file is the test ROM of
// `tests/test-rom.ts`, which really starts the machine.

import { createHash } from 'node:crypto';

import { diskBytes } from '../disks.ts';
import { testRom, testRomColour } from '../test-rom.ts';
import { expect, test } from './fixtures.ts';
import { encodedRomBytes, expectBasicAccessibility, expectNoSidewaysScroll, madeUpBytes, openApp, watchErrors } from './helpers.ts';
import { addGames, game, offerRoms, openDetails, screenshots } from './library-helpers.ts';
import { expectPicture, startMachine } from './machine-helpers.ts';

const ROM = testRom();
const SHA1 = createHash('sha1').update(ROM).digest('hex');
const NAME = `Unrecognised ROM ${SHA1.slice(0, 8)} (256 KB)`;

test('an unrecognised ROM is kept on request, chosen by hand, and starts the machine', async ({ page }) => {
  const errors = watchErrors(page);
  await openApp(page, '#/roms');
  await offerRoms(page, [
    { name: 'mine.rom', bytes: ROM },
    { name: 'encoded.rom', bytes: encodedRomBytes() },
    { name: 'half.rom', bytes: madeUpBytes(131_072) },
  ]);
  const row = (name: string) => page.locator('#import-report tbody tr', { has: page.getByRole('rowheader', { name, exact: true }) });
  await expect(row('mine.rom')).toHaveAttribute('data-status', 'unrecognised');
  await expect(row('mine.rom')).toContainText('Size: 262,144 bytes.');
  await expect(row('mine.rom')).toContainText(`SHA-1: ${SHA1}.`);
  // Encoded files and files that are no ROM are not offered for keeping.
  await expect(row('encoded.rom').getByRole('button')).toHaveCount(0);
  await expect(row('half.rom').getByRole('button')).toHaveCount(0);
  await expect(page.locator('#stored-roms')).toContainText('No ROM is stored.');
  await screenshots(page, 'rom-report', page.locator('#import-report'));

  // Kept with the keyboard.
  await page.getByRole('button', { name: 'Keep mine.rom anyway' }).focus();
  await page.keyboard.press('Enter');
  const announce = page.locator('#import-report .announce');
  await expect(announce).toHaveText(`${NAME} is stored. You can choose it for a machine on the Machine view.`);
  await expect(announce).toBeFocused();
  await expect(row('mine.rom')).toHaveAttribute('data-status', 'added');
  const stored = page.locator(`#stored-roms li[data-sha1="${SHA1}"]`);
  await expect(stored).toContainText(NAME);
  await expect(stored).toContainText('Not in the table of this version of Ramona');
  // No machine is ready because of it.
  await expect(page.locator('table.machines tr[data-ready="true"]')).toHaveCount(0);
  await expect(page.locator('table.machines')).not.toContainText(NAME);
  await expectBasicAccessibility(page);
  await expectNoSidewaysScroll(page);

  // The same file again is known.
  await offerRoms(page, [{ name: 'again.rom', bytes: ROM }]);
  await expect(row('again.rom')).toHaveAttribute('data-status', 'already-stored');

  // On the Machine view nothing has chosen it, so nothing starts.
  await page.reload();
  await openApp(page, '#/machine');
  const start = page.getByRole('button', { name: 'Start', exact: true });
  const kickstart = page.locator('#view-machine').getByLabel('Kickstart', { exact: true });
  await expect(kickstart).toHaveValue('');
  await expect(start).toBeDisabled();
  await kickstart.selectOption(`sha1:${SHA1}`);
  await expect(page.locator('.model-kickstart')).toContainText(`Starts on ${NAME}, which you chose`);
  await expect(page.locator('.model-kickstart')).toContainText('cannot say whether the machine works with it');
  await expect(page.locator('.model-kickstart')).not.toContainText('Ready');
  await screenshots(page, 'rom-chosen', page.locator('.model-kickstart'));
  await startMachine(page);
  await expectPicture(page, testRomColour());

  // The choice is kept, and is over when the ROM is deleted.
  await page.reload();
  await expect(kickstart).toHaveValue(`sha1:${SHA1}`);
  await page.goto('app/#/roms');
  await page.getByRole('button', { name: `Delete ${NAME}` }).click();
  await page.getByRole('button', { name: 'Delete it' }).click();
  await page.goto('app/#/machine');
  await expect(start).toBeDisabled();
  expect(errors).toEqual([]);
});

test('a game remembers an unrecognised ROM, and its save states come back on it', async ({ page }) => {
  await openApp(page, '#/roms');
  await offerRoms(page, [{ name: 'mine.rom', bytes: ROM }]);
  await page.getByRole('button', { name: 'Keep mine.rom anyway' }).click();
  await expect(page.locator('#import-report .announce')).toContainText('is stored');
  await page.goto('app/#/library');
  await addGames(page, [{ name: 'Lone Star.adf', bytes: diskBytes(3) }]);
  const card = await openDetails(page, 'Lone Star');
  await card.getByLabel('Kickstart', { exact: true }).selectOption(`sha1:${SHA1}`);
  await expect(card.getByLabel('Kickstart', { exact: true })).toHaveValue(`sha1:${SHA1}`);

  const status = page.locator('#save-status');
  await card.getByRole('button', { name: /^Play/ }).click();
  await expect(page.locator('#machine-status')).toHaveAttribute('data-phase', 'running');
  // The ROM has started and listens to the keyboard.
  await expectPicture(page, testRomColour());
  await page.locator('.screen').focus();
  await page.keyboard.press('KeyA');
  await expectPicture(page, testRomColour({ lastKey: 0xa0 }));
  await page.getByRole('button', { name: 'Quick save', exact: true }).click();
  await expect(status).toHaveAttribute('data-saves', '1');
  await page.locator('.screen').focus();
  await page.keyboard.press('KeyB');
  await expectPicture(page, testRomColour({ lastKey: 0xb5 }));
  await page.getByRole('button', { name: 'Quit to the library', exact: true }).click();
  await expect(game(page, 'Lone Star')).toBeVisible();

  // After a restart of the app, "Continue" builds the machine on that ROM, and the quick save goes back.
  await page.reload();
  await game(page, 'Lone Star').getByRole('button', { name: /^Continue/ }).click();
  await expect(page.locator('#machine-status')).toHaveAttribute('data-phase', 'running');
  await expectPicture(page, testRomColour({ lastKey: 0xb5 }));
  await page.getByRole('button', { name: 'Quick load', exact: true }).click();
  await expectPicture(page, testRomColour({ lastKey: 0xa0 }));
  // The game still names the ROM.
  await page.getByRole('button', { name: 'Quit to the library', exact: true }).click();
  await expect((await openDetails(page, 'Lone Star')).getByLabel('Kickstart', { exact: true })).toHaveValue(`sha1:${SHA1}`);

  // Without the ROM, the message names it.
  await page.goto('app/#/roms');
  await page.getByRole('button', { name: `Delete ${NAME}` }).click();
  await page.getByRole('button', { name: 'Delete it' }).click();
  await page.goto('app/#/library');
  await page.reload();
  await game(page, 'Lone Star').getByRole('button', { name: /^Continue/ }).click();
  await expect(page.locator('#save-problem')).toContainText(NAME);
});
