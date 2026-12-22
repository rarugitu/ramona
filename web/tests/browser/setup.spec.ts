// The Machine view and the library together: a running game is changed in
// either place (requirement ADV-4), and what is set up on the Machine view
// becomes an entry of its own (ADV-5).

import { diskBytes } from '../disks.ts';
import { testRomColour } from '../test-rom.ts';
import { expect, test } from './fixtures.ts';
import { expectBasicAccessibility, expectNoSidewaysScroll, watchErrors } from './helpers.ts';
import { makeProfile, addGames, game, openDetails, screenshots } from './library-helpers.ts';
import { expectPicture, openMachineWithTestRom } from './machine-helpers.ts';

const PAIR = [
  { name: 'Pair (Disk 1 of 2).adf', bytes: diskBytes(31) },
  { name: 'Pair (Disk 2 of 2).adf', bytes: diskBytes(32) },
];

test('a running game is changed on the Machine view and in the library, and neither undoes the other', async ({ page, installHooks, coreFacts }) => {
  const errors = watchErrors(page);
  await openMachineWithTestRom(page, installHooks, coreFacts);
  await page.goto('app/#/library');
  await addGames(page, PAIR);
  await game(page, 'Pair').getByRole('button', { name: 'Play Pair' }).click();
  await expectPicture(page, testRomColour());
  const machine = page.locator('#view-machine');
  await expect(machine.locator('.drive-playing')).toHaveText('Playing: Pair');
  // How the machine is built cannot change while it is on; the view says where it can be set for the next start.
  await expect(machine.getByLabel('Slow memory', { exact: true })).toBeDisabled();
  await expect(machine).toContainText('For Pair it can be changed in its details in the library as well');

  const profile = await makeProfile(page, 'Numbers');
  await profile.getByLabel('Joystick keys', { exact: true }).selectOption('numpad');
  await page.goto('app/#/machine');

  // Changed here: the game has it.
  await machine.getByLabel('Controller port 2', { exact: true }).selectOption('platform');
  // Changed in the library while the machine runs: the controls follow at once, the drives with the next start.
  await page.goto('app/#/library');
  const card = await openDetails(page, 'Pair');
  await expect(card.getByLabel('Controller port 2', { exact: true })).toHaveValue('platform');
  await card.getByLabel('Controller port 2', { exact: true }).selectOption({ label: 'Numbers' });
  await card.getByRole('checkbox', { name: 'Second disk drive (DF1)' }).check();
  await page.goto('app/#/machine');
  await expect(machine.getByLabel('Controller port 2', { exact: true }).locator('option:checked')).toHaveText('Numbers');
  await page.locator('.screen').focus();
  await page.keyboard.down('Numpad6');
  await expectPicture(page, testRomColour({ right: true }));
  await page.keyboard.up('Numpad6');
  // Another change here does not take the library's back.
  await machine.getByRole('checkbox', { name: 'Mute' }).check();
  await machine.getByLabel('Controller port 1', { exact: true }).selectOption('none');
  await page.goto('app/#/library');
  await expect(card.getByLabel('Controller port 1', { exact: true })).toHaveValue('none');
  await expect(card.getByRole('checkbox', { name: 'Second disk drive (DF1)' })).toBeChecked();
  await card.getByRole('button', { name: 'Play Pair' }).click();
  await expect(page.locator('#machine-status .light[data-drive="1"]')).toHaveText('DF1: idle');
  expect(errors).toEqual([]);
});

test('the setup of the Machine view becomes a library entry with disks of its own', async ({ page, installHooks, coreFacts }) => {
  const errors = watchErrors(page);
  await openMachineWithTestRom(page, installHooks, coreFacts, { diskWrite: true });
  const setup = page.locator('#machine-setup');
  const save = setup.getByRole('button', { name: 'Save as a new entry' });
  await expect(save).toBeDisabled();
  await expect(setup).toContainText('Put a disk into DF0 first');
  await page.goto('app/#/library');
  await addGames(page, PAIR);
  await page.goto('app/#/machine');

  // Set up by hand: memory, a second drive, a disk in each.
  const machine = page.locator('#view-machine');
  await machine.getByLabel('Slow memory', { exact: true }).selectOption('0');
  await machine.getByRole('checkbox', { name: 'Second disk drive (DF1)' }).check();
  await machine.getByLabel('Controller port 1', { exact: true }).selectOption('platform');
  const drive = (number: number) => page.locator(`.drive[data-drive="${number}"]`);
  const insert = async (number: number, disk: string): Promise<void> => {
    await drive(number).locator('.drive-library select').selectOption({ label: disk });
    await drive(number).locator('.drive-library button').click();
    await expect(drive(number).locator('.drive-disk')).toContainText('Pair');
  };
  await insert(0, 'Disk 2: Pair (Disk 2 of 2).adf');
  await insert(1, 'Disk 1: Pair (Disk 1 of 2).adf');
  await page.getByRole('button', { name: 'Start', exact: true }).click();
  // The machine writes to the disk in DF0: that belongs to the setup as it is now.
  await expect(drive(0)).toHaveAttribute('data-changed', 'true', { timeout: 20_000 });
  await expect(drive(0)).toHaveAttribute('data-unsaved', 'false', { timeout: 20_000 });

  const title = setup.getByLabel('Title of the new entry');
  await expect(title).toHaveValue('Pair (my setup)');
  await screenshots(page, 'machine-setup', setup);
  await title.fill('Pair, two drives');
  await title.press('Enter');
  await expect(setup.getByRole('status')).toHaveText('Pair, two drives is in the library now. The machine goes on with the disks it has.');
  await expect(drive(0).locator('.drive-game')).toContainText('of Pair.');
  await expectBasicAccessibility(page);
  await expectNoSidewaysScroll(page);

  await page.goto('app/#/library');
  await page.reload();
  await expect(game(page, 'Pair')).toHaveCount(1);
  const card = await openDetails(page, 'Pair, two drives');
  await expect(card.getByLabel('Slow memory', { exact: true })).toHaveValue('0');
  await expect(card.getByRole('checkbox', { name: 'Start with disk 2 in DF1' })).toBeChecked();
  await expect(card.getByLabel('Controller port 1', { exact: true })).toHaveValue('platform');
  await expect(card.getByLabel('Port 1 is played with', { exact: true })).toHaveValue('gamepad');
  const disks = card.locator('.game-disk');
  await expect(disks).toHaveCount(2);
  await expect(disks.nth(0).locator('.game-disk-name')).toHaveText('Disk 1: Pair (Disk 2 of 2).adf');
  await expect(disks.nth(0)).toHaveAttribute('data-changed', 'true');
  await expect(disks.nth(1)).toHaveAttribute('data-changed', 'false');

  // Its disks are its own: restoring one leaves the other entry's alone.
  await disks.nth(0).getByRole('button', { name: /^Restore the original/ }).click();
  await disks.nth(0).getByRole('button', { name: 'Delete the changes' }).click();
  await expect(disks.nth(0)).toHaveAttribute('data-changed', 'false');
  const other = await openDetails(page, 'Pair');
  await expect(other.locator('.game-disk[data-changed="true"]')).toHaveCount(1);
  expect(errors).toEqual([]);
});
