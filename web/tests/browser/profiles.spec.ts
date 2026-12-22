// Control profiles (requirement IN-12): the Profiles view, where they are
// made and changed, and the ports, where they are chosen; keys of the Amiga
// on a gamepad (IN-7), and one gamepad as two joysticks (IN-13).

import type { Locator, Page } from '@playwright/test';

import { bothPortsColour } from '../test-rom.ts';
import { diskBytes } from '../disks.ts';
import { expect, test } from './fixtures.ts';
import { expectBasicAccessibility, expectNoSidewaysScroll, watchErrors } from './helpers.ts';
import { addGames, makeProfile, openDetails, overlayButton, screenshots } from './library-helpers.ts';
import { expectPicture, openMachineWithTestRom, startMachine } from './machine-helpers.ts';
import { connectPad, installPads, MADE_UP_PADS, padId, pressPad, pushStick, tapPad } from './pad-helpers.ts';

const CROSS = 0;
const L1 = 4;
const R1 = 5;
const CREATE = 8;
const OPTIONS = 9;
const DOWN = 13;
/** Raw key codes of the Amiga keyboard. */
const F1 = 0x50;
const CURSOR_DOWN = 0x4d;
const LEFT_SHIFT = 0x60;
const UP_AGAIN = 0x80;

const port = (page: Page, number: 1 | 2): Locator => page.locator('#view-machine').getByLabel(`Controller port ${number}`, { exact: true });

test('a gamepad presses keys of the Amiga, and lets go of them when the overlay takes it (requirements IN-7 and IN-12)', async ({ page, installHooks, coreFacts }, testInfo) => {
  testInfo.annotations.push({ type: 'not tested', description: MADE_UP_PADS });
  const errors = watchErrors(page);
  await installPads(page, [padId('DualSense Wireless Controller', true)]);
  await openMachineWithTestRom(page, installHooks, coreFacts, { bothPorts: true });
  await startMachine(page);
  await connectPad(page, 0, true);
  await expectPicture(page, bothPortsColour({}));

  // One key on one button, in a profile of the user's own.
  const profile = await makeProfile(page, 'Starter');
  await profile.getByLabel('Create', { exact: true }).selectOption({ label: 'Key: F1' });
  await page.goto('app/#/machine');
  await port(page, 2).selectOption({ label: 'Starter' });
  await pressPad(page, 0, CREATE, true);
  await expectPicture(page, bothPortsColour({}, { lastKey: F1 }), 'F1 goes down');
  await tapPad(page, 0, OPTIONS);
  await expect(overlayButton(page, 'Pause')).toBeFocused();
  await expectPicture(page, bothPortsColour({}, { lastKey: F1 | UP_AGAIN }), 'the overlay has the gamepad: F1 goes up');
  await pressPad(page, 0, CREATE, false);

  // The panel says so.
  await overlayButton(page, 'Controls').click();
  const sheet = page.locator('.controls-sheet');
  await expect(sheet).toContainText('Profile: Starter.');
  await expect(sheet.locator('.controls-port[data-port="gamepad-keys"] tr', { has: page.getByRole('rowheader', { name: 'F1', exact: true }) })).toContainText('Create');
  await tapPad(page, 0, OPTIONS);

  // A profile that is all keys.
  await port(page, 2).selectOption({ label: 'Pinball on the keyboard' });
  await pressPad(page, 0, DOWN, true);
  await expectPicture(page, bothPortsColour({}, { lastKey: CURSOR_DOWN }), 'a direction is a key');
  await pressPad(page, 0, DOWN, false);
  await expectPicture(page, bothPortsColour({}, { lastKey: CURSOR_DOWN | UP_AGAIN }));
  await pressPad(page, 0, L1, true);
  await expectPicture(page, bothPortsColour({}, { lastKey: LEFT_SHIFT }), 'a Shift key');
  await pressPad(page, 0, L1, false);
  await expectPicture(page, bothPortsColour({}, { lastKey: LEFT_SHIFT | UP_AGAIN }));
  expect(errors).toEqual([]);
});

test('one gamepad is two joysticks, and the mouse comes back with another profile (requirement IN-13)', async ({ page, installHooks, coreFacts }, testInfo) => {
  testInfo.annotations.push({ type: 'not tested', description: MADE_UP_PADS });
  const errors = watchErrors(page);
  await installPads(page);
  await openMachineWithTestRom(page, installHooks, coreFacts, { bothPorts: true });
  await startMachine(page);
  await connectPad(page, 0, true);
  await expect(port(page, 1)).toHaveValue('mouse');
  await port(page, 2).selectOption({ label: 'Two joysticks in one gamepad' });
  await expect(port(page, 1).locator('option:checked')).toHaveText('Joystick, from the profile in port 2');
  await expect(port(page, 1)).toBeDisabled();
  await expect(page.locator('#view-machine .gamepad-note')).toContainText('One is the joystick in both ports.');

  await pushStick(page, 0, 0, 0, -1);
  await pushStick(page, 0, 1, 0, 1);
  await expectPicture(page, bothPortsColour({ up: true }, { down: true }), 'each stick in its port');
  await pushStick(page, 0, 0, 0, 0);
  await pushStick(page, 0, 1, 0, 0);
  await pressPad(page, 0, L1, true);
  await expectPicture(page, bothPortsColour({ fire: true }), 'L1');
  await pressPad(page, 0, L1, false);
  await pressPad(page, 0, R1, true);
  await expectPicture(page, bothPortsColour({}, { fire: true }), 'R1');
  await pressPad(page, 0, R1, false);

  await port(page, 2).selectOption('automatic');
  await expect(port(page, 1)).toHaveValue('mouse');
  await expect(port(page, 1)).toBeEnabled();
  expect(errors).toEqual([]);
});

test('the Profiles view: a profile is made, changed, used by a game, made automatic and deleted (requirement IN-12)', async ({ page, installHooks, coreFacts }, testInfo) => {
  testInfo.annotations.push({ type: 'not tested', description: MADE_UP_PADS });
  test.setTimeout(90_000);
  const errors = watchErrors(page);
  await installPads(page);
  await openMachineWithTestRom(page, installHooks, coreFacts, { bothPorts: true });
  await page.getByRole('navigation', { name: 'Main' }).getByRole('link', { name: 'Profiles' }).click();
  const view = page.locator('#view-profiles');
  const list = view.locator('.profile-list');
  const heading = view.locator('.profile-editor h2');
  const name = view.getByLabel('Name', { exact: true });
  const lower = view.getByLabel('Lower button (A or cross)', { exact: true });

  // One that comes with Ramona can be read, not changed.
  await expect(heading).toHaveText('Standard');
  await expect(list.getByRole('button', { name: 'Standard' })).toContainText('automatic for the keyboard');
  await expect(lower).toHaveValue('fire');
  await expect(lower).toBeDisabled();
  await list.getByRole('button', { name: 'Pinball on the keyboard' }).click();
  await expect(heading).toHaveText('Pinball on the keyboard');
  await expect(lower.locator('option:checked')).toHaveText('Key: space bar');

  // A new one: it asks for its name.
  await view.getByRole('button', { name: 'New profile' }).click();
  await expect(name).toBeFocused();
  await expect(name).toHaveValue('My profile');
  await name.fill('   ');
  await expect(view.getByRole('alert')).toContainText('The profile needs a name.');
  await name.fill('Jump  and run');
  await expect(heading).toHaveText('Jump and run');
  await expect(list.getByRole('button', { name: 'Jump and run' })).toHaveAttribute('aria-pressed', 'true');
  await lower.selectOption('up');
  await view.getByLabel('Left stick', { exact: true }).selectOption('each');
  await view.getByLabel('Left stick up', { exact: true }).selectOption('fire2');
  await view.getByLabel('Joystick keys', { exact: true }).selectOption('wasd-space');
  await view.getByRole('checkbox', { name: 'Other gamepads' }).check();
  await expect(list.getByRole('button', { name: 'Jump and run' })).toContainText('automatic for other gamepads');

  // A key that stands for another one. A key of the joystick cannot.
  const add = view.getByRole('button', { name: 'Add a key' });
  await add.click();
  await page.keyboard.press('KeyW');
  await expect(view).toContainText('W is a key of the joystick already.');
  await page.keyboard.press('KeyP');
  const mapped = view.getByLabel('P is the Amiga key', { exact: true });
  await expect(mapped).toBeFocused();
  await mapped.selectOption({ label: 'F1' });

  // What is pressed on the gamepad is marked.
  await connectPad(page, 0, true);
  await expect(view.locator('.gamepad-note')).toContainText('Connected: One.');
  await pressPad(page, 0, CROSS, true);
  const row = view.locator('.field[data-control="b0"]');
  await expect(row).toHaveAttribute('data-pressed', 'true');
  await screenshots(page, 'profiles');
  await screenshots(page, 'profiles-gamepad', view.locator('.pad-buttons').first());
  await screenshots(page, 'profiles-keys', add);
  await pressPad(page, 0, CROSS, false);
  await expect(row).toHaveAttribute('data-pressed', 'false');
  await expectBasicAccessibility(page);
  await expectNoSidewaysScroll(page);

  // It is there after a reload, and a game can use it.
  await page.reload();
  await list.getByRole('button', { name: 'Jump and run' }).click();
  await expect(lower).toHaveValue('up');
  await expect(mapped.locator('option:checked')).toHaveText('F1');
  await page.goto('app/#/library');
  await addGames(page, [{ name: 'Jumper.adf', bytes: diskBytes(5) }]);
  const card = await openDetails(page, 'Jumper');
  await card.getByLabel('Controller port 2', { exact: true }).selectOption({ label: 'Jump and run' });
  await expect(card.getByLabel('Controller port 2', { exact: true }).locator('option:checked')).toHaveText('Jump and run');
  await screenshots(page, 'library-ports', card.locator('.joystick-fields'));
  await card.getByRole('button', { name: 'Play Jumper' }).click();
  await connectPad(page, 0, true);
  await expectPicture(page, bothPortsColour({}));
  await pressPad(page, 0, CROSS, true);
  await expectPicture(page, bothPortsColour({}, { up: true }), 'the button of the profile');
  await pressPad(page, 0, CROSS, false);
  await page.keyboard.down('KeyS');
  await expectPicture(page, bothPortsColour({}, { down: true }), 'the joystick key of the profile');
  await page.keyboard.up('KeyS');
  await page.keyboard.down('KeyP');
  await expectPicture(page, bothPortsColour({}, { lastKey: F1 }), 'the key that stands for F1');
  await page.keyboard.up('KeyP');
  await expectPicture(page, bothPortsColour({}, { lastKey: F1 | UP_AGAIN }));
  await screenshots(page, 'machine-ports', page.locator('#view-machine .joystick-fields').first());

  // A change counts at once in the game that is on, and so does the end of the profile.
  await page.goto('app/#/profiles');
  await list.getByRole('button', { name: 'Jump and run' }).click();
  await expect(list.getByRole('button', { name: 'Jump and run' })).toContainText('in port 2 now');
  await lower.selectOption('down');
  await page.goto('app/#/machine');
  await pressPad(page, 0, CROSS, true);
  await expectPicture(page, bothPortsColour({}, { down: true, lastKey: F1 | UP_AGAIN }), 'changed while the game runs');
  await pressPad(page, 0, CROSS, false);
  await page.goto('app/#/profiles');
  await view.getByRole('button', { name: 'Delete', exact: true }).click();
  await expect(view.getByRole('alert')).toContainText('Delete the profile "Jump and run"?');
  await view.getByRole('button', { name: 'Cancel' }).click();
  await view.getByRole('button', { name: 'Delete', exact: true }).click();
  await view.getByRole('button', { name: 'Delete the profile' }).click();
  await expect(view.locator('.profile-said')).toHaveText('"Jump and run" is deleted.');
  await expect(list).toContainText('None yet.');
  await page.goto('app/#/machine');
  await expect(port(page, 2).locator('option:checked')).toHaveText('Automatic: Standard');
  expect(errors).toEqual([]);
});

test('keys and buttons from before there were profiles still count, and become a profile (requirement IN-12)', async ({ page, installHooks, coreFacts }) => {
  await page.addInitScript(() => {
    if (localStorage.getItem('ramona.play-settings') !== null) return;
    const values = { joystickLayout: 'wasd-space', joystickFire2Key: 'End', padMouse: true, padActions: ['up', 'fire', 'fire', 'fire', 'fire2', 'fire2', 'mouse-left', 'mouse-right'] };
    localStorage.setItem('ramona.play-settings', JSON.stringify({ version: 1, values }));
  });
  await openMachineWithTestRom(page, installHooks, coreFacts, { bothPorts: true });
  const view = page.locator('#view-machine');
  await expect(port(page, 2).locator('option:checked')).toHaveText('Automatic: Standard, with earlier changes');
  await expect(view.getByRole('checkbox', { name: 'W, A, S, D and space bar are the joystick in port 2' })).toBeChecked();
  await view.getByRole('button', { name: 'Make a profile of them' }).click();
  await expect(port(page, 2).locator('option:checked')).toHaveText('My controls');
  await expect(view.getByRole('button', { name: 'Make a profile of them' })).toBeHidden();
  await expect(view.getByRole('checkbox', { name: 'W, A, S, D and space bar are the joystick in port 2' })).toBeChecked();
  await view.getByRole('link', { name: 'Open the profiles' }).click();
  await expect(page.locator('#view-profiles .profile-editor h2')).toHaveText('My controls');
  await expect(page.locator('#view-profiles').getByLabel('Lower button (A or cross)', { exact: true })).toHaveValue('up');
});
