// A gamepad beyond the joystick: it works the overlay (requirement IN-9),
// moves the mouse with its right stick and presses its buttons with the
// triggers (IN-10), and a PlayStation controller's buttons go by its own
// names (IN-11). The test ROM shows the joystick in port 2 as red and the one
// in port 1 as green; the mouse in port 1 moves the same bits.

import type { Locator, Page } from '@playwright/test';

import { bothPortsColour, secondFireColour } from '../test-rom.ts';
import { expect, test } from './fixtures.ts';
import { expectBasicAccessibility, expectNoSidewaysScroll, watchErrors } from './helpers.ts';
import { makeProfile, overlayButton, screenshots } from './library-helpers.ts';
import { expectPicture, openMachineWithTestRom, pictureColour, startMachine } from './machine-helpers.ts';
import { connectPad, flickStick, installPads, MADE_UP_PADS, nextPictures, padId, pressPad, pushStick, tapPad } from './pad-helpers.ts';

const overlay = (page: Page): Locator => page.locator('.overlay');
const status = (page: Page): Locator => page.locator('#machine-status');

/** Buttons of the standard layout. */
const CROSS = 0;
const CIRCLE = 1;
const R1 = 5;
const L2 = 6;
const R2 = 7;
const OPTIONS = 9;
const UP = 12;
const RIGHT = 15;

/** The picture stays as it is while the page draws a number of pictures. */
async function expectStill(page: Page, colour: readonly number[], message: string): Promise<void> {
  await nextPictures(page, 10);
  expect(await pictureColour(page), message).toEqual([...colour]);
}

test('the start button opens the overlay, the gamepad works it and leads back, and the game sees none of it (requirement IN-9)', async ({ page, installHooks, coreFacts }, testInfo) => {
  testInfo.annotations.push({ type: 'not tested', description: MADE_UP_PADS });
  const errors = watchErrors(page);
  await installPads(page);
  await openMachineWithTestRom(page, installHooks, coreFacts, { bothPorts: true });
  await startMachine(page);
  await connectPad(page, 0, true);
  await pressPad(page, 0, CROSS, true);
  await expectPicture(page, bothPortsColour({}, { fire: true }), 'the game has the gamepad');
  await pressPad(page, 0, CROSS, false);
  await expectPicture(page, bothPortsColour({}));

  // Into the overlay, with a ring where the gamepad is.
  await tapPad(page, 0, OPTIONS);
  await expect(overlay(page)).toHaveAttribute('data-visible', 'true');
  await expect(overlay(page)).toHaveAttribute('data-pad', 'true');
  const pause = overlayButton(page, 'Pause');
  await expect(pause).toBeFocused();
  expect(await pause.evaluate((element) => getComputedStyle(element).outlineStyle)).toBe('solid');

  // The directional pad and the left stick move; the game sees neither.
  await tapPad(page, 0, RIGHT);
  await expect(overlayButton(page, 'Speed 1×')).toBeFocused();
  await flickStick(page, 0, 0, -0.9, 0.1);
  await expect(pause).toBeFocused();
  await expectStill(page, bothPortsColour({}), 'the game saw nothing');

  // Cross presses the button: the machine pauses, and goes on.
  await tapPad(page, 0, CROSS);
  await expect(status(page)).toHaveAttribute('data-phase', 'paused');
  await expect(overlayButton(page, 'Resume')).toBeFocused();
  await tapPad(page, 0, CROSS);
  await expect(status(page)).toHaveAttribute('data-phase', 'running');
  await expectStill(page, bothPortsColour({}), 'the presses stayed in the overlay');

  // Circle leads back to the game.
  await tapPad(page, 0, CIRCLE);
  await expect(page.locator('.screen')).toBeFocused();
  await expect(overlay(page)).not.toHaveAttribute('data-pad', 'true');

  // A press that began in the overlay stays out of the game until it is let go.
  await tapPad(page, 0, OPTIONS);
  await expect(pause).toBeFocused();
  await pressPad(page, 0, UP, true);
  await nextPictures(page);
  await tapPad(page, 0, OPTIONS);
  await expect(page.locator('.screen')).toBeFocused();
  await expectStill(page, bothPortsColour({}), 'held from the overlay');
  await pressPad(page, 0, UP, false);
  await nextPictures(page);
  await pressPad(page, 0, UP, true);
  await expectPicture(page, bothPortsColour({}, { up: true }), 'pressed again in the game');
  await pressPad(page, 0, UP, false);
  await expectPicture(page, bothPortsColour({}));

  // A key leaves no ring behind.
  await page.keyboard.press('Control+Alt+KeyO');
  await expect(pause).toBeFocused();
  await expect(overlay(page)).not.toHaveAttribute('data-pad', 'true');
  expect(errors).toEqual([]);
});

test('the right stick moves the mouse and the left trigger is its left button, not while the overlay has the gamepad (requirement IN-10)', async ({ page, installHooks, coreFacts }, testInfo) => {
  testInfo.annotations.push({ type: 'not tested', description: MADE_UP_PADS });
  const errors = watchErrors(page);
  await installPads(page);
  await openMachineWithTestRom(page, installHooks, coreFacts, { bothPorts: true });
  const view = page.locator('#view-machine');
  await expect(view.getByLabel('Controller port 1', { exact: true })).toHaveValue('mouse');
  await startMachine(page);
  await connectPad(page, 0, true);
  await expectPicture(page, bothPortsColour({}));

  // The left trigger is the left mouse button: the fire line of port 1.
  await pressPad(page, 0, L2, true);
  await expectPicture(page, bothPortsColour({ fire: true }), 'the left button');
  await pressPad(page, 0, L2, false);
  await expectPicture(page, bothPortsColour({}));

  // The stick moves the mouse, and the mouse stops with it.
  const moved = async (message: string): Promise<number[]> => {
    const before = await pictureColour(page);
    await pushStick(page, 0, 1, 1, 0.6);
    await expect.poll(() => pictureColour(page), { message, timeout: 10_000 }).not.toEqual(before);
    await pushStick(page, 0, 1, 0, 0);
    await nextPictures(page);
    return pictureColour(page);
  };
  const stopped = await moved('the stick moves the mouse');
  await expectStill(page, stopped, 'the mouse stops with the stick');

  // In the overlay, the stick is not the mouse's.
  await tapPad(page, 0, OPTIONS);
  await expect(overlayButton(page, 'Pause')).toBeFocused();
  await pushStick(page, 0, 1, 1, 0.6);
  await expectStill(page, stopped, 'the overlay has the gamepad');
  await pushStick(page, 0, 1, 0, 0);
  await tapPad(page, 0, OPTIONS);
  await expect(page.locator('.screen')).toBeFocused();
  const again = await moved('the game has the stick again');

  // Without the stick as the mouse.
  const pads = await makeProfile(page, 'No mouse');
  const stick = pads.getByLabel('Right stick', { exact: true });
  await expect(stick).toHaveValue('mouse');
  await stick.selectOption('none');
  await expect(pads.getByLabel('Left trigger', { exact: true })).toHaveValue('mouse-left');
  await page.goto('app/#/machine');
  await view.getByLabel('Controller port 2', { exact: true }).selectOption({ label: 'No mouse' });
  await pushStick(page, 0, 1, 1, 0.6);
  await expectStill(page, again, 'the stick is not the mouse');
  await pushStick(page, 0, 1, 0, 0);
  await expectBasicAccessibility(page);
  await expectNoSidewaysScroll(page);
  expect(errors).toEqual([]);
});

test('a PlayStation controller: its buttons go by its own names, and R2 is the right mouse button (requirements IN-10 and IN-11)', async ({ page, installHooks, coreFacts }, testInfo) => {
  testInfo.annotations.push({ type: 'not tested', description: MADE_UP_PADS });
  const errors = watchErrors(page);
  await installPads(page, [padId('DualSense Wireless Controller', true)]);
  await openMachineWithTestRom(page, installHooks, coreFacts, { secondFire: true });
  await startMachine(page);
  await connectPad(page, 0, true);
  const view = page.locator('#view-machine');
  await expect(view.locator('.gamepad-note')).toContainText('Gamepad connected: DualSense Wireless Controller.');
  await expectPicture(page, secondFireColour(false, false));

  // R2 is the right mouse button, in port 1; R1 the second fire button of the joystick in port 2.
  await pressPad(page, 0, R2, true);
  await expectPicture(page, secondFireColour(true, false), 'R2');
  await pressPad(page, 0, R2, false);
  await pressPad(page, 0, R1, true);
  await expectPicture(page, secondFireColour(false, true), 'R1');
  await pressPad(page, 0, R1, false);
  await expectPicture(page, secondFireColour(false, false));

  // The settings name the buttons as the controller does.
  await page.goto('app/#/profiles');
  const pads = page.locator('#view-profiles .profile-editor');
  await expect(pads.getByLabel('Cross ✕', { exact: true })).toHaveValue('fire');
  await expect(pads.getByLabel('L1', { exact: true })).toHaveValue('fire2');
  await expect(pads.getByLabel('R2', { exact: true })).toHaveValue('mouse-right');
  await screenshots(page, 'profiles-playstation-buttons', pads);
  await page.goto('app/#/machine');

  // So does the panel of the controls, which says how the overlay is worked.
  await tapPad(page, 0, OPTIONS);
  await expect(overlayButton(page, 'Pause')).toBeFocused();
  await overlayButton(page, 'Controls').click();
  const sheet = page.locator('.controls-sheet');
  const row = (port: string, name: string): Locator => sheet.locator(`.controls-port[data-port="${port}"] tr`, { has: page.getByRole('rowheader', { name, exact: true }) });
  await expect(row('2', 'Second fire')).toContainText('End or L1 or R1');
  await expect(row('1', 'Right mouse button')).toContainText('right button or R2');
  await expect(row('1', 'Pointer')).toContainText('your mouse or right stick of the gamepad');
  await expect(row('gamepad', 'Overlay over the picture')).toContainText('Options, also to go back to the game');
  await expect(row('gamepad', 'Choosing')).toContainText('cross ✕');
  await screenshots(page, 'overlay-playstation', sheet);
  await expectBasicAccessibility(page);

  // Circle closes the panel and leads back to its button, then out.
  await overlayButton(page, 'Controls').focus();
  await tapPad(page, 0, CIRCLE);
  await expect(sheet).toBeHidden();
  await expect(overlayButton(page, 'Controls')).toBeFocused();
  expect(errors).toEqual([]);
});
