// Playing (PRD section 6.4 to 6.7): the overlay over the picture, quitting
// to the library, the part of the picture that is shown, the keyboard map,
// the Amiga keys below the picture, joystick layouts, gamepads, and what can
// be chosen about the machine. The machine runs the test ROM of
// `tests/test-rom.ts`; every disk is made up.

import type { Locator, Page } from '@playwright/test';

import { diskBytes } from '../disks.ts';
import { LONG_FIELD_COLOUR, SHORT_FIELD_COLOUR, testRomColour, WINDOW_COLOUR } from '../test-rom.ts';
import { expect, test } from './fixtures.ts';
import { expectBasicAccessibility, expectNoSidewaysScroll, openApp, watchErrors, watchRequests } from './helpers.ts';
import { makeProfile, screenshots } from './library-helpers.ts';
import { expectPicture, MOD, openMachineWithTestRom, pictureColour, startMachine, statusNumber } from './machine-helpers.ts';

const overlay = (page: Page): Locator => page.locator('.overlay');
const bar = (page: Page, name: string): Locator => page.getByRole('button', { name: `${name} (overlay)`, exact: true });
const screen = (page: Page): Locator => page.locator('.screen');
const status = (page: Page): Locator => page.locator('#machine-status');

/** The raw key code of a key that went up, as the test ROM shows it. */
const wentUp = (raw: number): [number, number, number] => testRomColour({ lastKey: raw | 0x80 });

async function addGames(page: Page, files: { name: string; bytes: Uint8Array }[]): Promise<void> {
  await page
    .locator('input[data-picker="game-files"]')
    .setInputFiles(files.map((file) => ({ name: file.name, mimeType: 'application/octet-stream', buffer: Buffer.from(file.bytes) })));
  await expect(page.locator('#view-library .progress')).toHaveText('');
}

/** Waits until the overlay has gone by itself. The pointer is moved away from it first. */
async function waitForOverlayToGo(page: Page): Promise<void> {
  const box = await page.locator('.screen-stage').boundingBox();
  if (box !== null) await page.mouse.move(box.x + box.width / 2, box.y + box.height / 4);
  await expect(overlay(page)).toHaveAttribute('data-visible', 'false', { timeout: 10_000 });
}

/** Enters full screen with a button. Returns whether the browser did. */
async function enterFullScreen(page: Page, control: Locator): Promise<boolean> {
  if (await control.isHidden()) return false;
  await control.click();
  return page
    .waitForFunction(() => document.fullscreenElement?.classList.contains('screen-frame') === true, undefined, { timeout: 3000 })
    .then(() => true, () => false);
}

test('the overlay shows near the pointer, hides itself during play, and takes nothing from the machine', async ({ page, installHooks, coreFacts, baseURL }) => {
  const errors = watchErrors(page);
  const requests = watchRequests(page, baseURL);
  await openMachineWithTestRom(page, installHooks, coreFacts);
  // Without a machine there is none.
  await expect(overlay(page)).toHaveAttribute('data-visible', 'false');
  await expect(bar(page, 'Pause')).toBeHidden();

  await startMachine(page);
  await expect(overlay(page)).toHaveAttribute('data-visible', 'true');
  await waitForOverlayToGo(page);
  // Gone means out of reach: nothing of it can be focused or pressed.
  await expect(bar(page, 'Pause')).toBeHidden();

  // The pointer in the upper part of the picture does not bring it; near the lower edge it does.
  const box = await page.locator('.screen-stage').boundingBox();
  if (box === null) throw new Error('the picture has no place');
  await page.mouse.move(box.x + 40, box.y + 20);
  await page.mouse.move(box.x + 60, box.y + 30);
  await expect(overlay(page)).toHaveAttribute('data-visible', 'false');
  await page.mouse.move(box.x + 60, box.y + box.height - 20);
  await expect(overlay(page)).toHaveAttribute('data-visible', 'true');
  await expectBasicAccessibility(page);
  await expectNoSidewaysScroll(page);

  // A click on a button leaves the keyboard with the machine.
  await expect(screen(page)).toBeFocused();
  await bar(page, 'Mute').click();
  await expect(page.locator('#machine-sound')).toContainText(/muted|No sound|waiting/);
  await expect(screen(page)).toBeFocused();
  await page.keyboard.press('KeyA');
  await expectPicture(page, wentUp(0x20), 'the key reached the machine while the overlay was there');

  // While the machine is paused the overlay stays.
  await bar(page, 'Pause').click();
  await expect(status(page)).toHaveAttribute('data-phase', 'paused');
  await page.mouse.move(box.x + box.width / 2, box.y + 20);
  await page.waitForTimeout(3200);
  await expect(overlay(page)).toHaveAttribute('data-visible', 'true');
  await bar(page, 'Resume').click();
  await expect(status(page)).toHaveAttribute('data-phase', 'running');
  await waitForOverlayToGo(page);

  // It goes with the machine.
  await page.keyboard.press('Control+Alt+KeyO');
  await page.getByRole('button', { name: 'Power off', exact: true }).click();
  await expect(status(page)).toHaveAttribute('data-phase', 'off');
  await expect(overlay(page)).toHaveAttribute('data-visible', 'false');
  expect(errors).toEqual([]);
  expect(requests.foreign).toEqual([]);
});

test('the overlay works from the keyboard alone, and the way back leads to the machine', async ({ page, installHooks, coreFacts }) => {
  await openMachineWithTestRom(page, installHooks, coreFacts);
  await startMachine(page);
  await waitForOverlayToGo(page);
  await page.keyboard.press('Control+Alt+KeyO');
  await expect(overlay(page)).toHaveAttribute('data-visible', 'true');
  await expect(bar(page, 'Pause')).toBeFocused();
  // As long as the focus is in it, it stays.
  await page.waitForTimeout(3000);
  await expect(overlay(page)).toHaveAttribute('data-visible', 'true');

  // Into a panel and out of it: Esc closes the panel first, then leads back.
  await bar(page, 'Settings').focus();
  await page.keyboard.press('Enter');
  await expect(bar(page, 'Settings')).toHaveAttribute('aria-expanded', 'true');
  await expect(page.getByRole('button', { name: 'Close this panel of the overlay' })).toBeFocused();
  await expectBasicAccessibility(page);
  await overlay(page).getByRole('checkbox', { name: 'Show the border around the picture' }).focus();
  await page.keyboard.press('Space');
  await expect(page.locator('canvas.screen-picture')).toHaveAttribute('data-area', '0,0,736,284');
  await page.keyboard.press('Escape');
  await expect(bar(page, 'Settings')).toBeFocused();
  await expect(bar(page, 'Settings')).toHaveAttribute('aria-expanded', 'false');
  await page.keyboard.press('Escape');
  await expect(screen(page)).toBeFocused();
  await expect(overlay(page)).toHaveAttribute('data-visible', 'false');

  // From one panel straight into another, and out again, with the mouse: the
  // focus was in the panel that went, and must not be lost with it.
  await page.keyboard.press('Control+Alt+KeyO');
  await bar(page, 'Settings').focus();
  await page.keyboard.press('Enter');
  await expect(page.getByRole('button', { name: 'Close this panel of the overlay' })).toBeFocused();
  await bar(page, 'Disks').click();
  await expect(overlay(page).getByRole('heading', { name: 'Disks' })).toBeVisible();
  await expect(page.getByRole('button', { name: 'Close this panel of the overlay' })).toBeFocused();
  await bar(page, 'Disks').click();
  await expect(bar(page, 'Disks')).toBeFocused();
  await page.keyboard.press('Escape');
  await expect(screen(page)).toBeFocused();

  // Ramona's shortcuts work in the overlay as well, and the same one leads back.
  await page.keyboard.press('Control+Alt+KeyO');
  await expect(bar(page, 'Pause')).toBeFocused();
  await page.keyboard.press('Control+Alt+KeyP');
  await expect(status(page)).toHaveAttribute('data-phase', 'paused');
  await page.keyboard.press('Control+Alt+KeyP');
  await expect(status(page)).toHaveAttribute('data-phase', 'running');
  await page.keyboard.press('Control+Alt+KeyO');
  await expect(screen(page)).toBeFocused();
  await page.keyboard.press('KeyA');
  await expectPicture(page, wentUp(0x20));
});

test('saves and disks from the overlay, and quitting to the library writes the resume point and gives the game its picture', async ({ page, installHooks, coreFacts }) => {
  const errors = watchErrors(page);
  await openMachineWithTestRom(page, installHooks, coreFacts);
  await page.goto(page.url().replace(/#.*/, '#/library'));
  await addGames(page, [
    { name: 'Pair (Disk 1 of 2).adf', bytes: diskBytes(31) },
    { name: 'Pair (Disk 2 of 2).adf', bytes: diskBytes(32) },
  ]);
  const card = page.locator('#library-games li.game[data-game="Pair"]');
  await expect(card.locator('.game-picture span')).toHaveCount(1);
  await page.getByRole('button', { name: 'Play Pair', exact: true }).click();
  await expect(status(page)).toHaveAttribute('data-phase', 'running');
  await expectPicture(page, testRomColour());
  await screen(page).focus();
  await page.keyboard.press('KeyA');
  await expectPicture(page, wentUp(0x20));

  // The running game's disks, one click each.
  await page.keyboard.press('Control+Alt+KeyO');
  await bar(page, 'Disks').click();
  await expect(bar(page, 'Put disk 1, Pair (Disk 1 of 2).adf, into DF0')).toHaveAttribute('aria-current', 'true');
  await bar(page, 'Put disk 2, Pair (Disk 2 of 2).adf, into DF0').click();
  await expect(page.locator('.drive[data-drive="0"] .drive-disk')).toHaveText('Disk: Pair (Disk 2 of 2).adf');
  await expect(bar(page, 'Put disk 2, Pair (Disk 2 of 2).adf, into DF0')).toHaveAttribute('aria-current', 'true');

  // Quick save, something else, quick load. The last thing the machine heard
  // before is Alt ($64) going up, from the shortcut that led into the overlay.
  await bar(page, 'Quick save').click();
  await expect(page.locator('#save-status')).toHaveAttribute('data-saves', '1');
  await page.keyboard.press('Control+Alt+KeyO');
  await screen(page).focus();
  await page.keyboard.press('KeyB');
  await expectPicture(page, wentUp(0x35));
  await page.keyboard.press('Control+Alt+KeyO');
  await bar(page, 'Quick load').click();
  await expectPicture(page, wentUp(0x64), 'the quick save is back');

  // The states with their pictures.
  await bar(page, 'Saves').click();
  await bar(page, 'Save to a new slot').click();
  await expect(overlay(page).locator('.overlay-slots li')).toHaveCount(2);
  await screen(page).focus();
  await page.keyboard.press('KeyB');
  await expectPicture(page, wentUp(0x35));
  await bar(page, 'Load Slot 1').click();
  await expectPicture(page, wentUp(0x64), 'the slot is back');

  // Quit: the library, with a game that can be continued and has a picture now.
  await bar(page, 'Quit to the library').click();
  await expect(page.getByRole('heading', { level: 1 })).toHaveText('Library');
  await expect(status(page)).toHaveAttribute('data-phase', 'off');
  await expect(page.getByRole('button', { name: 'Continue Pair where you left it' })).toBeVisible();
  await expect(card.locator('.game-picture')).toHaveAttribute('data-drawn', 'true');
  const middle = await card.locator('.game-picture canvas').evaluate((canvas: HTMLCanvasElement) =>
    Array.from(canvas.getContext('2d')?.getImageData(Math.floor(canvas.width / 2), Math.floor(canvas.height / 2), 1, 1).data.subarray(0, 3) ?? []),
  );
  expect(middle).toEqual(wentUp(0x64));
  // The picture is there after a reload as well, and the session goes on from the same moment.
  await page.reload();
  await expect(card.locator('.game-picture')).toHaveAttribute('data-drawn', 'true');
  await page.getByRole('button', { name: 'Continue Pair where you left it' }).click();
  await expect(status(page)).toHaveAttribute('data-phase', 'running');
  await expectPicture(page, wentUp(0x64), 'continued');
  await page.getByRole('button', { name: 'Quit to the library', exact: true }).click();
  await expect(page.getByRole('heading', { level: 1 })).toHaveText('Library');
  expect(errors).toEqual([]);
});

test('in full screen the overlay and the Amiga keys are there, and the question before a load is asked there', async ({ page, installHooks, coreFacts, browserName }) => {
  await openMachineWithTestRom(page, installHooks, coreFacts, { diskWrite: true });
  await page.goto(page.url().replace(/#.*/, '#/library'));
  await addGames(page, [{ name: 'Saver.adf', bytes: diskBytes(21) }]);
  // Saved before the machine writes to the disk, so that a load will take that back. It writes as soon as
  // there is a disk, so the disk goes in and the machine is saved while it is paused.
  await page.goto(page.url().replace(/#.*/, '#/machine'));
  await startMachine(page);
  await page.getByRole('button', { name: 'Pause', exact: true }).click();
  await expect(status(page)).toHaveAttribute('data-phase', 'paused');
  const drive = page.locator('.drive[data-drive="0"]');
  await drive.locator('.drive-library select').selectOption({ index: 1 });
  await drive.locator('.drive-library button').click();
  await expect(drive.locator('.drive-disk')).toContainText('Saver.adf');
  await page.getByRole('button', { name: 'Quick save', exact: true }).click();
  await expect(page.locator('#save-status')).toHaveAttribute('data-saves', '1');
  await expect(drive).toHaveAttribute('data-changed', 'false');
  await page.getByRole('button', { name: 'Resume', exact: true }).click();
  await expect(page.locator('.drive[data-drive="0"]')).toHaveAttribute('data-changed', 'true', { timeout: 20_000 });
  await expect(page.locator('.drive[data-drive="0"]')).toHaveAttribute('data-unsaved', 'false', { timeout: 20_000 });

  await screen(page).focus();
  await page.keyboard.press('Control+Alt+KeyO');
  const full = await enterFullScreen(page, bar(page, 'Full screen'));
  test.skip(!full, `${browserName} as Playwright runs it has no full-screen mode for elements`);
  // Entering shows the overlay, and it fits the display.
  await expect(overlay(page)).toHaveAttribute('data-visible', 'true');
  await expect(screen(page)).toBeFocused();
  const place = await overlay(page).boundingBox();
  const size = page.viewportSize();
  expect((place?.y ?? 0) + (place?.height ?? 0)).toBeLessThanOrEqual((size?.height ?? 0) + 1);

  // Requirement DISK-4: the lights of the drives are in sight here too, below the picture and not over it.
  const lights = page.locator('.screen-lights');
  await expect(lights.locator('[data-light="0"]')).toHaveText(/^DF0: (idle|working, track \d+)$/);
  await expect(lights.locator('[data-light="1"]')).toBeHidden();
  await expect
    .poll(async () => {
      const row = await lights.boundingBox();
      const picture = await page.locator('canvas.screen-picture').boundingBox();
      return row !== null && picture !== null && picture.y + picture.height <= row.y + 1 && row.y + row.height <= (size?.height ?? 0) + 1;
    })
    .toBe(true);
  await screenshots(page, 'full-screen');

  // The keys take their room from the picture, not from under it.
  await page.keyboard.press('Control+Alt+KeyE');
  const strip = page.locator('.key-strip');
  await expect(strip).toBeVisible();
  await expect
    .poll(async () => {
      const keys = await strip.boundingBox();
      const picture = await page.locator('canvas.screen-picture').boundingBox();
      return keys !== null && picture !== null && picture.y + picture.height <= keys.y + 1 && keys.y + keys.height <= (size?.height ?? 0) + 1;
    })
    .toBe(true);
  await page.keyboard.press('Control+Alt+KeyE');
  await expect(strip).toBeHidden();

  // The question.
  await page.keyboard.press('Control+Alt+KeyO');
  await bar(page, 'Quick load').focus();
  await page.keyboard.press('Enter');
  const question = page.locator('.overlay-question');
  await expect(question).toBeVisible();
  await expect(question).toContainText('Saver.adf');
  await expect(question.getByRole('button').first()).toBeFocused();
  await question.getByRole('button').last().click();
  await expect(page.locator('#save-status')).toHaveAttribute('data-loads', '1', { timeout: 15_000 });
  await expect(question).toBeHidden();

  // "Give the keyboard back" leads into the overlay here: nothing else is in sight.
  await screen(page).focus();
  await page.keyboard.press('Control+Alt+KeyK');
  await expect(bar(page, 'Pause')).toBeFocused();
  await bar(page, 'Leave full screen').click();
  await page.waitForFunction(() => document.fullscreenElement === null);
});

test('the picture is cropped to the normal window, and a setting shows the border', async ({ page, installHooks, coreFacts }) => {
  await openMachineWithTestRom(page, installHooks, coreFacts);
  await startMachine(page);
  await expectPicture(page, testRomColour());
  const canvas = page.locator('canvas.screen-picture');
  const aspect = async (): Promise<number> => {
    const box = await canvas.boundingBox();
    return (box?.width ?? 0) / (box?.height ?? 1);
  };
  await expect(canvas).toHaveAttribute('data-area', '48,15,640,256');
  expect(Math.abs((await aspect()) - 1.299)).toBeLessThan(0.01);
  const border = page.locator('#view-machine').getByRole('checkbox', { name: 'Show the border around the picture' });
  await border.check();
  await expect(canvas).toHaveAttribute('data-area', '0,0,736,284');
  expect(Math.abs((await aspect()) - 1.3466)).toBeLessThan(0.01);
  await expectPicture(page, testRomColour());
  // The setting is kept.
  await page.reload();
  await expect(border).toBeChecked();
  await border.uncheck();
});

test('a picture that lies higher than usual is not cut off', async ({ page, installHooks, coreFacts }) => {
  // 240 lines from raster line $24 on: rows 7 to 246 of the frame buffer.
  await openMachineWithTestRom(page, installHooks, coreFacts, { window: { first: 0x24, lines: 240 } });
  const canvas = page.locator('canvas.screen-picture');
  await expect(canvas).toHaveAttribute('data-area', '48,15,640,256');
  await startMachine(page);
  await expectPicture(page, [...WINDOW_COLOUR]);
  await expect(canvas).toHaveAttribute('data-area', '48,0,640,256');
  // The border setting still shows everything.
  const border = page.locator('#view-machine').getByRole('checkbox', { name: 'Show the border around the picture' });
  await border.check();
  await expect(canvas).toHaveAttribute('data-area', '0,0,736,284');
  await border.uncheck();
  await expect(canvas).toHaveAttribute('data-area', '48,0,640,256');
});

test('an interlaced picture is woven from its two fields, row by row', async ({ page, installHooks, coreFacts }) => {
  await openMachineWithTestRom(page, installHooks, coreFacts, { interlace: true });
  await page.locator('#view-machine').getByLabel('Picture', { exact: true }).selectOption('whole');
  await startMachine(page);
  const canvas = page.locator('canvas.screen-picture');
  await expect(canvas).toHaveAttribute('data-woven', 'true');
  // One pixel of the display for each of the 512 rows: the long field's rows
  // are green and lie above those of the short field, which are red.
  const rows = (): Promise<{ height: number; colours: number[][] }> =>
    canvas.evaluate((element: HTMLCanvasElement) => {
      const step = element.height / 512;
      const data = element.getContext('2d')?.getImageData(Math.floor(element.width / 2), 0, 1, element.height).data;
      const colours = [0, 1, 2, 3, 255, 256, 510, 511].map((row) => Array.from(data?.subarray(row * step * 4, row * step * 4 + 3) ?? []));
      return { height: element.height, colours };
    });
  const pair = [[...LONG_FIELD_COLOUR], [...SHORT_FIELD_COLOUR]];
  await expect.poll(async () => (await rows()).colours).toEqual([pair[0], pair[1], pair[0], pair[1], pair[1], pair[0], pair[0], pair[1]]);
  expect((await rows()).height % 512).toBe(0);
});

test('keys that the browser keeps have shortcuts and buttons of their own', async ({ page, installHooks, coreFacts }) => {
  const errors = watchErrors(page);
  await openMachineWithTestRom(page, installHooks, coreFacts);
  await startMachine(page);
  await expectPicture(page, testRomColour());
  // By shortcut: the machine hears the key, and Control and Alt have gone up before it.
  await page.keyboard.press('Control+Alt+Digit3');
  await expectPicture(page, wentUp(0x52), 'F3');
  await page.keyboard.press('Control+Alt+Digit0');
  await expectPicture(page, wentUp(0x59), 'F10');
  await page.keyboard.press('Control+Alt+KeyH');
  await expectPicture(page, wentUp(0x5f), 'Help');

  await page.keyboard.press('Control+Alt+KeyE');
  const strip = page.locator('.key-strip');
  await expect(strip).toBeVisible();
  await expectBasicAccessibility(page);
  await expectNoSidewaysScroll(page);
  const key = (name: string): Locator => strip.getByRole('button', { name, exact: true });
  await key('F7').click();
  await expectPicture(page, wentUp(0x56), 'F7 from the strip');
  await expect(screen(page)).toBeFocused();

  // A sticky key is down until the next key, here one of the keyboard, has gone up.
  await key('Left Amiga').click();
  await expect(key('Left Amiga')).toHaveAttribute('aria-pressed', 'true');
  await expectPicture(page, testRomColour({ lastKey: 0x66 }), 'left Amiga down');
  await page.keyboard.press('KeyA');
  await expectPicture(page, wentUp(0x66), 'left Amiga up after A');
  await expect(key('Left Amiga')).toHaveAttribute('aria-pressed', 'false');
  // Pressed twice it goes up at once. The shortcut is the same key.
  await page.keyboard.press('Control+Alt+Period');
  await expect(key('Right Amiga')).toHaveAttribute('aria-pressed', 'true');
  await key('Right Amiga').click();
  await expectPicture(page, wentUp(0x67), 'right Amiga up');

  // The numeric pad and the international keys.
  await key('Numeric pad').click();
  await key('7 on the Amiga keyboard').click();
  await expectPicture(page, wentUp(0x3d), '7 of the pad');
  await key('Key beside left Shift on the Amiga keyboard').click();
  await expectPicture(page, wentUp(0x30), 'the key beside left Shift');

  // The keyboard reset: the machine starts over and forgets the last key.
  await key('Keyboard reset').click();
  await expectPicture(page, testRomColour(), 'the machine was reset');
  await page.keyboard.press('KeyA');
  await expectPicture(page, wentUp(0x20));
  await page.keyboard.press('Control+Alt+KeyB');
  await expectPicture(page, testRomColour(), 'reset by the shortcut');
  expect(errors).toEqual([]);
});

test('Esc gives the mouse back without reaching the game, and has another way there', async ({ page, installHooks, coreFacts, browserName }, testInfo) => {
  await openMachineWithTestRom(page, installHooks, coreFacts);
  await startMachine(page);
  await expectPicture(page, testRomColour());
  // Without the mouse it is a key of the game.
  await page.keyboard.press('Escape');
  await expectPicture(page, wentUp(0x45), 'Esc');
  await page.keyboard.press('KeyA');
  await expectPicture(page, wentUp(0x20));
  // By shortcut and by button it always is.
  await page.keyboard.press('Control+Alt+KeyX');
  await expectPicture(page, wentUp(0x45), 'Esc by shortcut');
  await page.keyboard.press('KeyA');
  await expectPicture(page, wentUp(0x20));
  await page.keyboard.press('Control+Alt+KeyE');
  await page.locator('.key-strip').getByRole('button', { name: 'Esc', exact: true }).click();
  await expectPicture(page, wentUp(0x45), 'Esc from the strip');
  await page.keyboard.press('KeyA');
  await expectPicture(page, wentUp(0x20));

  const lock = async (): Promise<boolean> => {
    await page.locator('canvas.screen-picture').click();
    return page.waitForFunction(() => document.pointerLockElement !== null, undefined, { timeout: 3000 }).then(() => true, () => false);
  };
  if (!(await lock())) {
    testInfo.annotations.push({ type: 'not tested', description: `Esc with the captured mouse: ${browserName} as Playwright runs it did not lock the pointer` });
    return;
  }
  // One press gives the mouse back, and the second does not reach the game either.
  await page.keyboard.press('Escape');
  await expect(screen(page)).toHaveAttribute('data-mouse', 'false');
  await page.keyboard.press('Escape');
  await page.waitForTimeout(300);
  expect(await pictureColour(page)).toEqual(wentUp(0x20));
  await expect(screen(page)).toBeFocused();
  // A moment later it is the game's again.
  await page.waitForTimeout(1100);
  await page.keyboard.press('Escape');
  await expectPicture(page, wentUp(0x45), 'Esc for the game');
  // Giving the keyboard back gives the mouse back too.
  expect(await lock()).toBe(true);
  await page.keyboard.press('Control+Alt+KeyK');
  await expect(screen(page)).toHaveAttribute('data-mouse', 'false');
});

test('on a Mac the keys have the names and the uses they have there', async ({ page, installHooks, coreFacts }) => {
  await page.addInitScript(() => Object.defineProperty(Navigator.prototype, 'platform', { get: () => 'MacIntel', configurable: true }));
  await openMachineWithTestRom(page, installHooks, coreFacts);
  const view = page.locator('#view-machine');
  await expect(view).toContainText('Control+Option+K gives it back to the page');
  await expect(view).not.toContainText(/Ctrl\+Alt|Control\+Alt/);
  const profile = await makeProfile(page, 'Mac');
  await profile.getByLabel('Joystick keys', { exact: true }).selectOption({ label: 'Arrow keys, right Control or right Option fires' });
  await page.goto('app/#/machine');
  await view.getByLabel('Controller port 2', { exact: true }).selectOption({ label: 'Mac' });
  await startMachine(page);
  await expectPicture(page, testRomColour());
  await page.keyboard.down('AltRight');
  await expectPicture(page, testRomColour({ fire: true }), 'right Option fires');
  await page.keyboard.up('AltRight');
  await page.keyboard.press('Control+Alt+KeyH');
  await expectPicture(page, wentUp(0x5f), 'the same shortcut');

  await page.goto(page.url().replace(/#.*/, '#/help/keyboard'));
  const help = page.locator('#view-help');
  await expect(help.getByRole('rowheader', { name: 'Control+Option+X', exact: true })).toBeVisible();
  await expect(help).not.toContainText(/Ctrl\+Alt|Control\+Alt|(left|right) Windows/i);
});

test('the joystick keys can be changed, also to keys of the user’s own, and are kept for the game', async ({ page, installHooks, coreFacts }) => {
  await openMachineWithTestRom(page, installHooks, coreFacts);
  await page.goto(page.url().replace(/#.*/, '#/library'));
  await addGames(page, [{ name: 'Lone Star.adf', bytes: diskBytes(3) }]);
  await page.getByRole('button', { name: 'Play Lone Star', exact: true }).click();
  await expect(status(page)).toHaveAttribute('data-phase', 'running');
  await expectPicture(page, testRomColour());
  const view = page.locator('#view-machine');
  const port = view.getByLabel('Controller port 2', { exact: true });
  const profile = await makeProfile(page, 'Letters');
  const layout = profile.getByLabel('Joystick keys', { exact: true });
  await layout.selectOption('wasd-space');
  await page.goto('app/#/machine');
  await port.selectOption({ label: 'Letters' });
  await expect(view.getByRole('checkbox', { name: 'W, A, S, D and space bar are the joystick in port 2' })).toBeChecked();
  await screen(page).focus();
  await page.keyboard.down('KeyD');
  await expectPicture(page, testRomColour({ right: true }), 'D steers right');
  await page.keyboard.up('KeyD');
  await page.keyboard.press('ArrowRight');
  await expectPicture(page, wentUp(0x4e), 'the arrow key is a key of the Amiga');

  // A change of the profile counts at once, in the game that is on.
  await page.goto('app/#/profiles');
  await layout.selectOption('custom');
  await profile.getByRole('button', { name: 'Right: Right arrow' }).click();
  await expect(profile.getByRole('button', { name: 'Right: press a key…' })).toBeFocused();
  await page.keyboard.press('KeyL');
  await expect(profile.getByRole('button', { name: 'Right: L', exact: true })).toBeVisible();
  // The space bar can be given away and taken back without pressing the button by itself.
  await profile.getByRole('button', { name: 'Fire: Space bar' }).click();
  await page.keyboard.press('Escape');
  await expect(profile.getByRole('button', { name: 'Fire: Space bar' })).toBeVisible();
  await profile.getByRole('button', { name: 'Up: Up arrow' }).click();
  await page.keyboard.press('Space');
  await expect(profile.getByRole('button', { name: 'Up: Space bar' })).toBeVisible();
  await expect(profile.getByRole('button', { name: 'Fire: Up arrow' })).toBeVisible();
  await page.goto('app/#/machine');
  await screen(page).focus();
  await page.keyboard.down('KeyL');
  await expectPicture(page, testRomColour({ right: true, lastKey: 0xce }), 'L steers right');
  await page.keyboard.up('KeyL');

  // The game remembers it, whatever the Machine view is set to next.
  await page.getByRole('button', { name: 'Quit to the library', exact: true }).click();
  await expect(page.getByRole('heading', { level: 1 })).toHaveText('Library');
  await page.goto(page.url().replace(/#.*/, '#/machine'));
  await port.selectOption('mouse');
  await page.goto(page.url().replace(/#.*/, '#/library'));
  await page.reload();
  await page.getByRole('button', { name: 'Details of Lone Star' }).click();
  await expect(page.locator('#library-games').getByLabel('Controller port 2', { exact: true }).locator('option:checked')).toHaveText('Letters');
});

test('a gamepad is the joystick as soon as it is connected, also during a game', async ({ page, installHooks, coreFacts }, testInfo) => {
  testInfo.annotations.push({ type: 'not tested', description: 'a real gamepad: the test puts a made-up one in place of the browser’s answer' });
  // What a browser reports is put in its place before the app starts.
  await page.addInitScript(() => {
    const pad = {
      id: 'Test Pad (STANDARD GAMEPAD Vendor: 0000 Product: 0000)',
      index: 0,
      connected: false,
      mapping: 'standard',
      timestamp: 0,
      axes: [0, 0, 0, 0],
      buttons: Array.from({ length: 17 }, () => ({ pressed: false, touched: false, value: 0 })),
    };
    (globalThis as unknown as { __pad: typeof pad }).__pad = pad;
    Object.defineProperty(Navigator.prototype, 'getGamepads', { value: () => [pad.connected ? pad : null], configurable: true });
  });
  const change = (act: string): Promise<void> =>
    page.evaluate((what) => {
      const pad = (globalThis as unknown as { __pad: { connected: boolean; axes: number[]; buttons: { pressed: boolean }[] } }).__pad;
      const [kind, index, value] = what.split(' ');
      if (kind === 'connect') pad.connected = index === 'on';
      if (kind === 'button') (pad.buttons[Number(index)] as { pressed: boolean }).pressed = value === 'on';
      if (kind === 'axis') pad.axes[Number(index)] = Number(value);
      if (kind === 'connect') window.dispatchEvent(new Event(pad.connected ? 'gamepadconnected' : 'gamepaddisconnected'));
    }, act);

  await openMachineWithTestRom(page, installHooks, coreFacts);
  await startMachine(page);
  await expectPicture(page, testRomColour());
  const note = page.locator('#view-machine .gamepad-note').first();
  await expect(note).toContainText('Connect it and press one of its buttons');
  await change('connect on');
  await expect(note).toContainText('Gamepad connected: Test Pad.');
  await change('button 12 on');
  await expectPicture(page, testRomColour({ up: true }), 'directional pad up');
  await change('button 0 on');
  await expectPicture(page, testRomColour({ up: true, fire: true }), 'fire');
  await change('button 12 off');
  await change('button 0 off');
  await change('axis 0 1');
  await expectPicture(page, testRomColour({ right: true }), 'stick right');
  // Together with the keyboard.
  await screen(page).focus();
  await page.keyboard.down('Space');
  await expectPicture(page, testRomColour({ right: true, fire: true }), 'stick and space bar');
  await page.keyboard.up('Space');
  // Pulled out while a direction is held: nothing stays closed.
  await change('connect off');
  await expectPicture(page, testRomColour(), 'disconnected');
  await expect(note).toContainText('Connect it and press one of its buttons');
});

test('memory, television standard and drives are chosen while the machine is off', async ({ page, installHooks, coreFacts }) => {
  const errors = watchErrors(page);
  await openMachineWithTestRom(page, installHooks, coreFacts);
  const view = page.locator('#view-machine');
  await expect(view).toContainText('A machine starts without a disk as well');
  const options = coreFacts.machines.machines.find((machine) => machine.id === 'a500')?.options;
  const chip = view.getByLabel('Chip memory', { exact: true });
  const slow = view.getByLabel('Slow memory', { exact: true });
  const video = view.getByLabel('Television standard', { exact: true });
  // The choices are the core's.
  expect(await chip.locator('option').evaluateAll((all) => all.map((option) => Number((option as HTMLOptionElement).value)))).toEqual(options?.chipMemory);
  expect(await slow.locator('option').evaluateAll((all) => all.map((option) => Number((option as HTMLOptionElement).value)))).toEqual(options?.slowMemory);
  await expect(chip).toHaveValue(String(options?.defaultChipMemory));
  // The drives form a chain.
  const third = view.getByRole('checkbox', { name: 'Third disk drive (DF2)' });
  const fourth = view.getByRole('checkbox', { name: 'Fourth disk drive (DF3)' });
  await expect(third).toBeDisabled();
  await view.getByRole('checkbox', { name: 'Second disk drive (DF1)' }).check();
  await third.check();
  await fourth.check();
  for (const drive of [1, 2, 3]) await expect(view.locator(`.drive[data-drive="${drive}"]`)).toBeVisible();
  await chip.selectOption(String(256 * 1024));
  await video.selectOption('ntsc');

  await startMachine(page);
  await expectPicture(page, testRomColour());
  for (const control of [chip, slow, video, third, fourth]) await expect(control).toBeDisabled();
  await expect(page.locator('.light[data-drive="3"]')).toHaveText('DF3: empty');
  // 200 rows of the NTSC picture, in its proportions.
  await expect(page.locator('canvas.screen-picture')).toHaveAttribute('data-area', '48,23,640,200');
  const box = await page.locator('canvas.screen-picture').boundingBox();
  expect(Math.abs((box?.width ?? 0) / (box?.height ?? 1) - 1.3665)).toBeLessThan(0.01);
  await page.goto(page.url().replace(/#.*/, '#/help/diagnostics'));
  await expect(page.getByRole('textbox', { name: 'Diagnostics text' })).toHaveValue(/ntsc, 256 KB chip and 512 KB slow memory/);

  // Kept across visits.
  await page.goto(page.url().replace(/#.*/, '#/machine'));
  await page.getByRole('button', { name: 'Power off', exact: true }).click();
  await page.reload();
  await expect(video).toHaveValue('ntsc');
  await expect(chip).toHaveValue(String(256 * 1024));
  await expect(fourth).toBeChecked();
  expect(errors).toEqual([]);
});

test('a Kickstart that is only for a few early games starts the machine when it is chosen', async ({ page, installHooks, coreFacts }) => {
  const machine = coreFacts.machines.machines.find((entry) => entry.id === 'a500');
  const early = machine?.optional[0];
  expect(early).toBeDefined();
  // The test ROM is stored under the identity of that Kickstart alone.
  const facts = { ...coreFacts, machines: { ...coreFacts.machines, machines: coreFacts.machines.machines.map((entry) => (entry.id === 'a500' ? { ...entry, preferred: [early as string] } : entry)) } };
  await openMachineWithTestRom(page, installHooks, facts).catch((error: unknown) => {
    // The helper waits for a machine that is ready; this one needs the choice first.
    if (!String(error).includes('toBeEnabled')) throw error;
  });
  const start = page.getByRole('button', { name: 'Start', exact: true });
  await expect(start).toBeDisabled();
  const kickstart = page.locator('#view-machine').getByLabel('Kickstart', { exact: true });
  await kickstart.selectOption(early as string);
  await expect(start).toBeEnabled();
  await expect(page.locator('.model-kickstart')).toContainText('Ready, with');
  await startMachine(page);
  await expectPicture(page, testRomColour());
  await expect(kickstart).toBeDisabled();
});

test('the keyboard map is drawn from the core’s table, in Help and in the overlay', async ({ page, installHooks, coreFacts }) => {
  await openMachineWithTestRom(page, installHooks, coreFacts);
  await page.getByRole('link', { name: 'Keyboard map and all shortcuts' }).click();
  await expect(page.getByRole('heading', { name: 'Keyboard map and shortcuts' })).toBeFocused();
  const help = page.locator('#view-help');
  await expect(help.locator('.map-key')).toHaveCount(96);
  await help.getByText('The same as a table').click();
  await expect(help.locator('.map-table tbody tr')).toHaveCount(96);
  await expect(help.locator('.map-table tr', { hasText: 'left Amiga' })).toContainText(`${MOD}+Comma`);
  await expect(help).toContainText('Keyboard reset: Ctrl and both Amiga keys together');
  await expectBasicAccessibility(page);
  await expectNoSidewaysScroll(page);

  await page.goto(page.url().replace(/#.*/, '#/machine'));
  await startMachine(page);
  await page.keyboard.press('Control+Alt+KeyO');
  await bar(page, 'Controls').click();
  await expect(overlay(page).locator('.map-key')).toHaveCount(96);
  // The overlay does not reach beyond the picture: it scrolls.
  const inside = await page.evaluate(() => {
    const stage = document.querySelector('.screen-stage')?.getBoundingClientRect();
    const box = document.querySelector('.overlay')?.getBoundingClientRect();
    return stage !== undefined && box !== undefined && box.top >= stage.top - 1 && box.bottom <= stage.bottom + 1;
  });
  expect(inside).toBe(true);
});

test('Help has its pages, the version and what is new in it, and true notices', async ({ page, baseURL }) => {
  const errors = watchErrors(page);
  const requests = watchRequests(page, baseURL);
  await openApp(page, '#/help');
  const contents = page.getByRole('navigation', { name: 'What is here' });
  for (const name of ['Getting started', 'Choosing a machine', 'Importing games', 'Disks to save on', 'Fast loading', 'Controls', 'Troubleshooting', 'Legal notes', 'Keyboard map and shortcuts', 'Saves: two kinds', 'About Ramona', 'What\'s new', 'Diagnostics', 'Licence and third-party notices']) {
    const link = contents.getByRole('link', { name, exact: true });
    await link.click();
    await expect(page.locator('#view-help').getByRole('heading', { name, exact: true })).toBeFocused();
  }
  await expect(page.locator('#view-help')).toContainText('Old games can contain flashing images');
  await expect(page.locator('#view-help')).toContainText('The Amiga 500 Plus has a battery-backed clock.');
  await screenshots(page, 'help-machines', page.getByRole('heading', { name: 'Choosing a machine', exact: true }));
  await screenshots(page, 'help-loading', page.getByRole('heading', { name: 'Fast loading', exact: true }));
  // The version in the header leads to what is new in it.
  const version = page.locator('a.brand-version');
  await expect(version).toHaveText(/^Preview \d+\.\d+\.\d+/);
  const number = (await version.textContent())?.replace('Preview ', '') ?? '';
  await version.click();
  await expect(page.getByRole('heading', { name: `Version ${number}`, exact: true })).toBeVisible();
  await expect(page.locator('#about-version')).toContainText(`Version ${number} (build `);
  // The licences are there in full.
  const licences = page.locator('details.licence');
  await expect(licences).toHaveCount(5);
  await licences.nth(1).locator('summary').click();
  await expect(licences.nth(1)).toContainText('TERMS AND CONDITIONS FOR USE, REPRODUCTION, AND DISTRIBUTION');
  await expect(page.locator('#view-help')).toContainText('It is not affiliated with, or endorsed by, the owners of the Amiga trademarks, Cloanto or Hyperion Entertainment.');
  await expectBasicAccessibility(page);
  await expectNoSidewaysScroll(page);
  expect(errors).toEqual([]);
  expect(requests.foreign).toEqual([]);
});

test('a touch on the picture brings the overlay', async ({ page, installHooks, coreFacts }) => {
  await openMachineWithTestRom(page, installHooks, coreFacts);
  await startMachine(page);
  await waitForOverlayToGo(page);
  // The event a touch makes; the test browsers run without a touch screen.
  await page.locator('canvas.screen-picture').dispatchEvent('pointerdown', { pointerType: 'touch', bubbles: true });
  await expect(overlay(page)).toHaveAttribute('data-visible', 'true');
  // The machine went on all the time. The page hears its count of fields about once a second, and on a computer that cannot keep up every two seconds.
  await expect.poll(() => statusNumber(page, 'frames')).toBeGreaterThan(0);
  expect(await pictureColour(page)).toEqual(testRomColour());
});
