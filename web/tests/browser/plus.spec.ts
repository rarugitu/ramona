// The Amiga 500 Plus (requirement MACH-3) beside the Amiga 500. Both run the
// test ROM of `tests/test-rom.ts`: what is shown is that the app offers,
// builds, saves and restores the right machine, not that any Kickstart runs.

import type { Page } from '@playwright/test';

import { diskBytes } from '../disks.ts';
import { testRomColour } from '../test-rom.ts';
import { expect, test } from './fixtures.ts';
import { expectBasicAccessibility, expectNoSidewaysScroll, watchErrors } from './helpers.ts';
import { addGames, game, openDetails, screenshots } from './library-helpers.ts';
import { expectPicture, openMachineWithTestRom, startMachine, statusNumber } from './machine-helpers.ts';

const BOTH = ['a500', 'a500plus'] as const;
const LONE = { name: 'Lone Star.adf', bytes: diskBytes(3) };

/** What the diagnostics say the machine is. */
async function runningPreset(page: Page): Promise<string> {
  await page.getByRole('navigation', { name: 'Main' }).getByRole('link', { name: 'Help' }).click();
  await page.getByRole('button', { name: 'Refresh' }).click();
  const text = await page.getByRole('textbox', { name: 'Diagnostics text' }).inputValue();
  await page.getByRole('navigation', { name: 'Main' }).getByRole('link', { name: 'Machine' }).click();
  // The heading gets the focus when a view opens: what a test does next comes after that.
  await expect(page.locator('#view-machine h1')).toBeFocused();
  return /^Machine: \w+; (\w+),/m.exec(text)?.[1] ?? text;
}

test('the Amiga 500 Plus needs its own Kickstart, is chosen on the Machine view, and runs', async ({ page, installHooks, coreFacts }) => {
  const errors = watchErrors(page);
  await openMachineWithTestRom(page, installHooks, coreFacts);
  const view = page.locator('#view-machine');
  const plus = coreFacts.machines.machines.find((machine) => machine.id === 'a500plus');
  // A Kickstart of the Amiga 500 is none of this machine.
  await view.locator('label.choice[data-machine="a500plus"] input').check();
  await expect(view.getByRole('button', { name: 'Start', exact: true })).toBeDisabled();
  await expect(page.locator('#machine-needs-rom')).toContainText(plus?.amigaForeverFile ?? 'no file');
  await screenshots(page, 'machine-plus-needs', page.locator('#machine-needs-rom'));

  await openMachineWithTestRom(page, installHooks, coreFacts, { presets: BOTH });
  await expect(view.locator('label.choice[data-machine="a500plus"] input')).toBeChecked();
  await screenshots(page, 'machine-plus', view.locator('label.choice[data-machine="a500plus"]'));
  await expectBasicAccessibility(page);
  await expectNoSidewaysScroll(page);
  await startMachine(page);
  await expectPicture(page, testRomColour());
  await page.locator('.screen').focus();
  await page.keyboard.down('ArrowRight');
  await expectPicture(page, testRomColour({ right: true }));
  await page.keyboard.up('ArrowRight');
  expect(await runningPreset(page)).toBe('a500plus');
  expect(errors).toEqual([]);
});

test('the Amiga 1200 needs its own Kickstart, has no slow memory to choose, and runs with keyboard, joystick and saves', async ({ page, installHooks, coreFacts }) => {
  const errors = watchErrors(page);
  await openMachineWithTestRom(page, installHooks, coreFacts);
  const view = page.locator('#view-machine');
  const a1200 = coreFacts.machines.machines.find((machine) => machine.id === 'a1200');
  await view.locator('label.choice[data-machine="a1200"] input').check();
  await expect(view.getByRole('button', { name: 'Start', exact: true })).toBeDisabled();
  await expect(page.locator('#machine-needs-rom')).toContainText(a1200?.amigaForeverFile ?? 'no file');

  await openMachineWithTestRom(page, installHooks, coreFacts, { presets: ['a500', 'a1200'] });
  await expect(view.locator('label.choice[data-machine="a1200"] input')).toBeChecked();
  await screenshots(page, 'machine-a1200', view.locator('label.choice[data-machine="a1200"]'));
  await expectBasicAccessibility(page);
  await expectNoSidewaysScroll(page);
  await startMachine(page);
  await expectPicture(page, testRomColour());
  await page.locator('.screen').focus();
  await page.keyboard.down('ArrowRight');
  await expectPicture(page, testRomColour({ right: true }));
  await page.keyboard.up('ArrowRight');
  // An Amiga 1200 can run below real time in WebKit on the computers of continuous integration: it takes longer to get there.
  await expect.poll(() => statusNumber(page, 'frames'), { timeout: 15_000 }).toBeGreaterThan(100);
  await page.keyboard.press('KeyA');
  await expectPicture(page, testRomColour({ lastKey: 0xa0 }));
  await page.getByRole('button', { name: 'Quick save', exact: true }).click();
  await expect(page.locator('#save-status')).toHaveText('Quick save made.');
  await page.locator('.screen').focus();
  await page.keyboard.press('KeyS');
  await expectPicture(page, testRomColour({ lastKey: 0xa1 }));
  await page.getByRole('button', { name: 'Quick load', exact: true }).click();
  await expectPicture(page, testRomColour({ lastKey: 0xa0 }));
  expect(await runningPreset(page)).toBe('a1200');
  expect(errors).toEqual([]);
});

test('a game can be tried on the other machine, which the library remembers, and its saves come back on it (requirement LIB-13)', async ({ page, installHooks, coreFacts }) => {
  const errors = watchErrors(page);
  await openMachineWithTestRom(page, installHooks, coreFacts, { presets: BOTH });
  await page.goto('app/#/library');
  await addGames(page, [LONE]);
  await game(page, 'Lone Star').getByRole('button', { name: 'Play Lone Star' }).click();
  await expectPicture(page, testRomColour());
  const offer = page.locator('#machine-try-other');
  await expect(offer).toContainText('Does Lone Star not start, or not look right?');
  await screenshots(page, 'machine-try-other', offer);
  await offer.getByRole('button', { name: 'Try it on the Amiga 500 Plus' }).click();
  await expect(offer.getByRole('button', { name: 'Try it on the Amiga 500', exact: true })).toBeVisible();
  // The offer changes while the machine before still runs, with the same picture. The new one takes the keyboard when it runs.
  await expect(page.locator('.screen')).toBeFocused();
  await expectPicture(page, testRomColour());
  await expect(page.locator('#machine-status')).toHaveAttribute('data-phase', 'running');
  expect(await runningPreset(page)).toBe('a500plus');

  // The picture of the machine before had the same colour: the new one is past the self-test of its keyboard, which takes no keys, when it has run for a while.
  await expect.poll(() => statusNumber(page, 'frames')).toBeGreaterThan(100);

  // A quick save of this machine, and a resume point, across a reload.
  await page.locator('.screen').focus();
  await page.keyboard.press('KeyA');
  await expectPicture(page, testRomColour({ lastKey: 0xa0 }));
  await page.getByRole('button', { name: 'Quick save', exact: true }).click();
  await expect(page.locator('#save-status')).toHaveText('Quick save made.');
  await page.getByRole('button', { name: 'Quit to the library', exact: true }).click();
  await expect(page.locator('#view-library')).toBeVisible();

  // The file of the game's saves goes out and comes in again.
  const card = await openDetails(page, 'Lone Star');
  await expect(card.getByLabel('Machine', { exact: true })).toHaveValue('a500plus');
  await screenshots(page, 'library-plus', card.getByLabel('Machine', { exact: true }));
  const [download] = await Promise.all([page.waitForEvent('download'), card.getByRole('button', { name: 'Export the saves of Lone Star' }).click()]);
  const file = await download.path();
  await card.getByRole('button', { name: 'Remove Lone Star…' }).click();
  await card.getByRole('checkbox', { name: /^Also delete/ }).check();
  await card.getByRole('button', { name: 'Remove it', exact: true }).click();
  await expect(game(page, 'Lone Star')).toHaveCount(0);
  await addGames(page, [LONE]);
  await page.goto('app/#/storage');
  await page.locator('input[data-picker="saves-file"]').setInputFiles(file);
  await expect(page.locator('#storage-saves .saves-report')).toBeVisible();

  await page.reload();
  await page.goto('app/#/library');
  // The game is new, with the Amiga 500; the state says which machine it is of.
  await game(page, 'Lone Star').getByRole('button', { name: 'Start Lone Star from the beginning' }).click();
  await expectPicture(page, testRomColour());
  await page.locator('#machine-saves li.state').first().getByRole('button', { name: /^Load/ }).click();
  await expectPicture(page, testRomColour({ lastKey: 0xa0 }));
  expect(await runningPreset(page)).toBe('a500plus');
  expect(errors).toEqual([]);
});

test('a machine whose picture never ends is paced by its clock, and can be paused and turned off', async ({ page, installHooks, coreFacts }) => {
  const errors = watchErrors(page);
  await openMachineWithTestRom(page, installHooks, coreFacts, { presets: BOTH, resets: true });
  await page.locator('label.choice[data-machine="a500plus"] input').check();
  await startMachine(page);
  const status = page.locator('#machine-status');
  await expect.poll(() => statusNumber(page, 'speed')).toBeGreaterThan(50);
  expect(await statusNumber(page, 'speed')).toBeLessThan(110);
  await page.getByRole('button', { name: 'Pause', exact: true }).click();
  await expect(status).toHaveAttribute('data-phase', 'paused');
  await page.getByRole('button', { name: 'Resume', exact: true }).click();
  await expect(status).toHaveAttribute('data-phase', 'running');
  await page.getByRole('button', { name: 'Power off' }).click();
  await expect(status).toHaveAttribute('data-phase', 'off');
  expect(errors).toEqual([]);
});
