// Controls per game (requirement IN-7) and the panel that says how a game is
// controlled (PLAY-8). The test ROM shows the joystick in port 2 as red, the
// one in port 1 as green, and half of the last key as blue.

import type { Page } from '@playwright/test';

import { diskBytes } from '../disks.ts';
import { bothPortsColour, secondFireColour } from '../test-rom.ts';
import { expect, test } from './fixtures.ts';
import { expectBasicAccessibility, expectNoSidewaysScroll, watchErrors } from './helpers.ts';
import { addGames, game, openDetails, overlayButton, screenshots } from './library-helpers.ts';
import { expectPicture, MOD, openMachineWithTestRom, startMachine } from './machine-helpers.ts';

const MADE_UP_PADS = 'real gamepads: the test puts made-up ones in place of the browser’s answer';

/** Puts made-up gamepads in place of the browser's answer, before the app starts. */
async function installPads(page: Page): Promise<void> {
  await page.addInitScript(() => {
    const pads = ['One', 'Two'].map((name, index) => ({
      id: `${name} (STANDARD GAMEPAD Vendor: 0000 Product: 0000)`,
      index,
      connected: false,
      mapping: 'standard',
      timestamp: 0,
      axes: [0, 0, 0, 0],
      buttons: Array.from({ length: 17 }, () => ({ pressed: false, touched: false, value: 0 })),
    }));
    (globalThis as unknown as { __pads: typeof pads }).__pads = pads;
    Object.defineProperty(Navigator.prototype, 'getGamepads', { value: () => pads.map((pad) => (pad.connected ? pad : null)), configurable: true });
  });
}

function connectPad(page: Page, index: number, connected: boolean): Promise<void> {
  return page.evaluate(
    ([index, connected]) => {
      const pad = (globalThis as unknown as { __pads: { connected: boolean }[] }).__pads[index];
      if (pad === undefined) return;
      pad.connected = connected;
      window.dispatchEvent(new Event(connected ? 'gamepadconnected' : 'gamepaddisconnected'));
    },
    [index, connected] as const,
  );
}

function pressPad(page: Page, index: number, button: number, pressed: boolean): Promise<void> {
  return page.evaluate(
    ([index, button, pressed]) => {
      const held = (globalThis as unknown as { __pads: { buttons: { pressed: boolean }[] }[] }).__pads[index]?.buttons[button];
      if (held !== undefined) held.pressed = pressed;
    },
    [index, button, pressed] as const,
  );
}

test('two play at once: one with the keys and one with a gamepad, or with two gamepads', async ({ page, installHooks, coreFacts }, testInfo) => {
  testInfo.annotations.push({ type: 'not tested', description: MADE_UP_PADS });
  const errors = watchErrors(page);
  await installPads(page);
  await openMachineWithTestRom(page, installHooks, coreFacts, { bothPorts: true });
  const view = page.locator('#view-machine');
  const port1 = view.getByLabel('Controller port 1', { exact: true });
  const port2 = view.getByLabel('Controller port 2', { exact: true });
  await expect(port1).toHaveValue('mouse');
  await expect(port2).toHaveValue('joystick');
  await startMachine(page);
  await expectPicture(page, bothPortsColour({}));

  // The keys go to port 1 and leave port 2 to the gamepad.
  await port2.selectOption('gamepad');
  await port1.selectOption('keys');
  await expect(view.getByRole('checkbox', { name: 'Arrow keys and space bar are the joystick in port 1' })).toBeChecked();
  await connectPad(page, 0, true);
  const note = view.locator('.gamepad-note');
  await expect(note).toContainText('One is the joystick in port 2.');
  await page.locator('.screen').focus();
  await page.keyboard.down('ArrowRight');
  await pressPad(page, 0, 12, true);
  await pressPad(page, 0, 0, true);
  await expectPicture(page, bothPortsColour({ right: true }, { up: true, fire: true }), 'both at once');
  await page.keyboard.down('Space');
  await expectPicture(page, bothPortsColour({ right: true, fire: true }, { up: true, fire: true }), 'both fire');
  await page.keyboard.up('Space');
  await page.keyboard.up('ArrowRight');
  await pressPad(page, 0, 12, false);
  await pressPad(page, 0, 0, false);
  await expectPicture(page, bothPortsColour({}));

  // Two gamepads: the first in port 2, the second in port 1. The keys are the Amiga's again.
  await port1.selectOption('gamepad');
  await expect(view.getByLabel('Joystick keys', { exact: true })).toBeHidden();
  await connectPad(page, 1, true);
  await expect(note).toContainText('One is the joystick in port 2. Two is the joystick in port 1.');
  await pressPad(page, 0, 14, true);
  await pressPad(page, 1, 13, true);
  await expectPicture(page, bothPortsColour({ down: true }, { left: true }));
  // The first is pulled out: the second stays in its port.
  await connectPad(page, 0, false);
  await expectPicture(page, bothPortsColour({ down: true }, {}));
  // A port that is emptied lets go, and the gamepad goes where one is wanted.
  await port1.selectOption('none');
  await expect(note).toContainText('Two is the joystick in port 2.');
  await expectPicture(page, bothPortsColour({}, { down: true }));

  // What the other port has changes places with it.
  await port1.selectOption('mouse');
  await port2.selectOption('mouse');
  await expect(port1).toHaveValue('gamepad');
  expect(errors).toEqual([]);
});

test('"up" on a key and on a button of the gamepad, kept for the game, and the controls panel shows them', async ({ page, installHooks, coreFacts }, testInfo) => {
  testInfo.annotations.push({ type: 'not tested', description: MADE_UP_PADS });
  const errors = watchErrors(page);
  await installPads(page);
  await openMachineWithTestRom(page, installHooks, coreFacts, { bothPorts: true });
  await page.goto('app/#/library');
  await addGames(page, [
    { name: 'Jumper.adf', bytes: diskBytes(5) },
    { name: 'Lone Star.adf', bytes: diskBytes(3) },
  ]);
  // Set up in the details of the game, with the keyboard.
  const card = await openDetails(page, 'Jumper');
  await card.getByRole('button', { name: 'One more key for up: none' }).focus();
  await page.keyboard.press('Enter');
  await expect(card.getByRole('button', { name: 'One more key for up: press a key…' })).toBeFocused();
  // A key the joystick has already is refused; another one is taken.
  await page.keyboard.press('Space');
  await expect(card.locator('.joystick-fields')).toContainText('Space bar is a key of the joystick already.');
  await page.keyboard.press('KeyX');
  const upKey = card.getByRole('button', { name: 'One more key for up: X', exact: true });
  await expect(upKey).toBeFocused();
  await card.getByText('Buttons of the gamepad').click();
  await card.getByLabel('Lower button (A or cross)').selectOption('up');
  // The card was drawn anew, and the group is still open.
  await expect(card.getByLabel('Lower button (A or cross)')).toHaveValue('up');
  await expect(card.getByLabel('Lower button (A or cross)')).toBeVisible();
  await screenshots(page, 'library-controls', card.locator('.joystick-fields'));
  await expectBasicAccessibility(page);
  await expectNoSidewaysScroll(page);

  await card.getByRole('button', { name: 'Play Jumper' }).click();
  await expectPicture(page, bothPortsColour({}));
  await page.keyboard.down('KeyX');
  await expectPicture(page, bothPortsColour({}, { up: true }), 'the key');
  await page.keyboard.up('KeyX');
  await page.keyboard.down('ArrowUp');
  await expectPicture(page, bothPortsColour({}, { up: true }), 'the arrow key as before');
  await page.keyboard.up('ArrowUp');
  await connectPad(page, 0, true);
  await pressPad(page, 0, 0, true);
  await expectPicture(page, bothPortsColour({}, { up: true }), 'the button');
  await pressPad(page, 0, 0, false);
  await expectPicture(page, bothPortsColour({}));

  // The panel, opened with the keyboard.
  await page.keyboard.press('Control+Alt+KeyO');
  await overlayButton(page, 'Controls').focus();
  await page.keyboard.press('Enter');
  const sheet = page.locator('.controls-sheet');
  const row = (port: string, does: string) => sheet.locator(`.controls-port[data-port="${port}"] tr`, { has: page.getByRole('rowheader', { name: does, exact: true }) });
  await expect(row('2', 'Up')).toContainText('Up arrow or X or lower button (A or cross)');
  await expect(row('2', 'Fire')).toContainText('Space bar or right button (B or circle)');
  await expect(sheet.locator('.controls-port[data-port="1"]')).toContainText('Port 1: mouse');
  await expect(sheet).toContainText('Connected here: One.');
  await expect(row('keyboard', 'Help')).toContainText(`${MOD}+H`);
  await screenshots(page, 'overlay-controls', sheet);
  // It follows the settings.
  await page.locator('.screen').focus();
  await page.keyboard.press('Control+Alt+KeyJ');
  await expect(sheet).toContainText('The joystick keys are switched off');
  await expect(row('2', 'Up')).toHaveText('Uplower button (A or cross)');
  await page.keyboard.press('Control+Alt+KeyJ');

  // The other game has its own settings.
  await page.getByRole('button', { name: 'Quit to the library', exact: true }).click();
  await expect(page.locator('#view-library')).toBeVisible();
  await page.reload();
  await expect((await openDetails(page, 'Lone Star')).getByRole('button', { name: 'One more key for up: none' })).toBeVisible();
  const again = await openDetails(page, 'Jumper');
  await again.getByRole('button', { name: 'Remove it: the key added for up' }).click();
  await expect(again.getByRole('button', { name: 'One more key for up: none' })).toBeVisible();
  await expect(game(page, 'Jumper').locator('select').first()).toBeVisible();
  expect(errors).toEqual([]);
});

test('the second fire button: a key and the shoulder buttons, in both ports, kept for the game (requirement IN-8)', async ({ page, installHooks, coreFacts }, testInfo) => {
  testInfo.annotations.push({ type: 'not tested', description: MADE_UP_PADS });
  const errors = watchErrors(page);
  await installPads(page);
  await openMachineWithTestRom(page, installHooks, coreFacts, { secondFire: true });
  await page.goto('app/#/library');
  await addGames(page, [
    { name: 'Two Buttons.adf', bytes: diskBytes(5) },
    { name: 'Lone Star.adf', bytes: diskBytes(3) },
  ]);
  const card = await openDetails(page, 'Two Buttons');
  await expect(card.getByRole('button', { name: 'Key for the second fire button: End', exact: true })).toBeVisible();
  await card.getByRole('button', { name: 'Play Two Buttons' }).click();
  await expectPicture(page, secondFireColour(false, false));

  // The key and the shoulder buttons in port 2, where the joystick is; the first button is none of them.
  await page.keyboard.down('Space');
  await page.keyboard.down('End');
  await expectPicture(page, secondFireColour(false, true), 'the key');
  await page.keyboard.up('End');
  await expectPicture(page, secondFireColour(false, false));
  await page.keyboard.up('Space');
  await connectPad(page, 0, true);
  for (const button of [4, 5]) {
    await pressPad(page, 0, button, true);
    await expectPicture(page, secondFireColour(false, true), `button ${button}`);
    await pressPad(page, 0, button, false);
    await expectPicture(page, secondFireColour(false, false));
  }

  // The panel names both; another key is chosen on the Machine view.
  const view = page.locator('#view-machine');
  await page.keyboard.press('Control+Alt+KeyO');
  await overlayButton(page, 'Controls').click();
  const second = page.locator('.controls-sheet .controls-port[data-port="2"] tr', { has: page.getByRole('rowheader', { name: 'Second fire', exact: true }) });
  await expect(second).toContainText('End or left shoulder button');
  await screenshots(page, 'overlay-second-fire', page.locator('.controls-sheet'));
  await page.keyboard.press('Escape');
  const key = view.locator('.joystick-fields').first().getByRole('button', { name: /^Key for the second fire button/ });
  await key.click();
  await page.keyboard.press('Space');
  await expect(view.locator('.joystick-fields').first()).toContainText('Space bar is a key of the joystick already.');
  await page.keyboard.press('KeyC');
  await expect(key).toHaveText('Key for the second fire button: C');

  // Port 1, with the keys.
  await view.getByLabel('Controller port 1', { exact: true }).selectOption('keys');
  await page.locator('.screen').focus();
  await page.keyboard.down('KeyC');
  await expectPicture(page, secondFireColour(true, false), 'port 1');
  await page.keyboard.up('KeyC');
  await expectPicture(page, secondFireColour(false, false));

  // Kept for this game and for no other.
  await page.getByRole('button', { name: 'Quit to the library', exact: true }).click();
  await expect(page.locator('#view-library')).toBeVisible();
  await page.reload();
  await expect((await openDetails(page, 'Lone Star')).getByRole('button', { name: 'Key for the second fire button: End' })).toBeVisible();
  const again = await openDetails(page, 'Two Buttons');
  await expect(again.getByRole('button', { name: 'Key for the second fire button: C' })).toBeVisible();
  await screenshots(page, 'library-second-fire', again.locator('.joystick-fields'));
  await again.getByRole('button', { name: 'Remove it: the key for the second fire button' }).click();
  await expect(again.getByRole('button', { name: 'Key for the second fire button: none' })).toBeVisible();
  await expectBasicAccessibility(page);
  await expectNoSidewaysScroll(page);
  expect(errors).toEqual([]);
});
