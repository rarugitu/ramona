// The emulated machine in the browser: started on the test ROM of
// `tests/test-rom.ts`, whose picture is one colour that follows the
// keyboard and the joystick. No Kickstart, no game and no real disk image
// is used anywhere: the disks are made-up bytes of the right size.

import { deflateRawSync, gzipSync } from 'node:zlib';

import { testRomColour } from '../test-rom.ts';
import { storedZip } from '../zip.ts';
import { expect, test } from './fixtures.ts';
import { downloadName, expectBasicAccessibility, expectNoSidewaysScroll, madeUpBytes, openApp, watchErrors, watchRequests } from './helpers.ts';
import { expectPicture, MOD, openMachineWithTestRom, pictureColour, startMachine, statusNumber } from './machine-helpers.ts';

const DISK_SIZE = 901_120;

test('the machine starts on the test ROM and the picture shows its colour', async ({ page, installHooks, coreFacts, baseURL }) => {
  const errors = watchErrors(page);
  const requests = watchRequests(page, baseURL);
  await openMachineWithTestRom(page, installHooks, coreFacts);
  await expect(page.locator('#machine-status')).toHaveAttribute('data-phase', 'off');
  await expect(page.locator('.screen-note')).toHaveText('The machine is off.');

  await startMachine(page);
  // The keyboard's power-up sequence ends with $FE: that is the colour then.
  await expectPicture(page, testRomColour());
  await expect(page.locator('#machine-power')).toHaveText('Power light: on');
  await expect(page.locator('.light[data-drive="0"]')).toHaveText('DF0: empty');
  await expect(page.locator('.light[data-drive="1"]')).toBeHidden();

  // Fields keep coming, at the speed of a real machine.
  await expect.poll(() => statusNumber(page, 'frames')).toBeGreaterThan(25);
  const before = await statusNumber(page, 'frames');
  await expect.poll(() => statusNumber(page, 'frames')).toBeGreaterThan(before + 25);
  await expect(page.locator('#machine-speed')).toHaveText(/^Speed: \d+ % of a real machine$/);

  // The emulation runs in a worker of its own, from the app's own address.
  expect(requests.all.filter((url) => /\/emu-worker\.[0-9a-f]+\.js$/.test(url))).toHaveLength(1);
  expect(requests.foreign, 'requests to other addresses').toEqual([]);
  await expectBasicAccessibility(page);
  await expectNoSidewaysScroll(page);
  expect(errors).toEqual([]);
});

test('without a Kickstart the Machine view says what is missing and where to add it', async ({ page, coreFacts }) => {
  const errors = watchErrors(page);
  await openApp(page, '#/machine');
  const view = page.locator('#view-machine');
  const a500 = coreFacts.machines.machines.find((machine) => machine.id === 'a500');
  expect(a500).toBeDefined();

  await expect(page.getByRole('button', { name: 'Start', exact: true })).toBeDisabled();
  for (const name of ['Pause', 'Reset', 'Power cycle', 'Power off']) {
    await expect(page.getByRole('button', { name, exact: true })).toBeDisabled();
  }
  const needs = page.locator('#machine-needs-rom');
  await expect(needs).toContainText(
    `The Amiga 500 cannot start: it needs Kickstart ${a500?.kickstart}, and none is stored in this browser. Ramona ships no Kickstart; add your own file on the ROMs view.`,
  );
  // The file to look for, as on the ROMs view (requirement ROM-5).
  await expect(needs.locator('code').first()).toHaveText(a500?.amigaForeverFile ?? '');
  await expect(view.locator('.screen-note')).toHaveText('The machine is off.');

  // Every machine the core knows is listed; only those it can start can be chosen.
  const choices = view.locator('label.choice');
  await expect(choices).toHaveCount(coreFacts.machines.machines.length);
  for (const machine of coreFacts.machines.machines) {
    const choice = view.locator(`label.choice[data-machine="${machine.id}"]`);
    await expect(choice).toContainText(machine.name);
    if (machine.available) {
      await expect(choice.locator('input')).toBeEnabled();
    } else {
      await expect(choice.locator('input')).toBeDisabled();
      await expect(choice).toContainText('Not available in this version');
    }
  }
  expect(coreFacts.machines.machines.filter((machine) => machine.available).map((machine) => machine.id)).toEqual(['a500', 'a500plus', 'a1200']);
  await expect(view.locator('label.choice[data-machine="a500"] input')).toBeChecked();

  await expectBasicAccessibility(page);
  await expectNoSidewaysScroll(page);
  await needs.getByRole('link', { name: 'Set up Kickstart ROMs' }).click();
  await expect(page.getByRole('heading', { level: 1 })).toHaveText('Kickstart ROMs');
  expect(errors).toEqual([]);
});

test('pause and resume, with the button and with the shortcut', async ({ page, installHooks, coreFacts }) => {
  await openMachineWithTestRom(page, installHooks, coreFacts);
  await startMachine(page);
  await expectPicture(page, testRomColour());
  const status = page.locator('#machine-status');
  const canvas = page.locator('canvas.screen-picture');

  await page.getByRole('button', { name: 'Pause', exact: true }).click();
  await expect(status).toHaveAttribute('data-phase', 'paused');
  await expect(page.locator('.screen-note')).toHaveText('Paused');
  await expect(page.locator('#machine-speed')).toHaveText('Paused');
  // Nothing moves: no fields, no pictures.
  await page.waitForTimeout(300);
  const frames = await statusNumber(page, 'frames');
  const drawn = await canvas.getAttribute('data-drawn');
  await page.waitForTimeout(700);
  expect(await statusNumber(page, 'frames')).toBe(frames);
  expect(await canvas.getAttribute('data-drawn')).toBe(drawn);
  // The picture stays as it was.
  expect(await pictureColour(page)).toEqual(testRomColour());

  // The button has become "Resume", and kept the focus.
  const resume = page.getByRole('button', { name: 'Resume', exact: true });
  await expect(resume).toBeFocused();
  await resume.click();
  await expect(status).toHaveAttribute('data-phase', 'running');
  await expect(page.locator('.screen-note')).toBeHidden();
  await expect.poll(() => statusNumber(page, 'frames')).toBeGreaterThan(frames + 20);

  // With the keyboard, from the machine itself: Control+Alt+P.
  await page.locator('.screen').focus();
  await page.keyboard.press('Control+Alt+KeyP');
  await expect(status).toHaveAttribute('data-phase', 'paused');
  await page.keyboard.press('Control+Alt+KeyP');
  await expect(status).toHaveAttribute('data-phase', 'running');

  // Requirement PLAY-5: a session that goes out of sight pauses, and goes on
  // when the user returns. The test tells the page that it is hidden; the
  // browser itself is not asked to hide anything.
  const setHidden = (hidden: boolean): Promise<void> =>
    page.evaluate((value) => {
      Object.defineProperty(document, 'hidden', { configurable: true, get: () => value });
      document.dispatchEvent(new Event('visibilitychange'));
    }, hidden);
  await setHidden(true);
  await expect(status).toHaveAttribute('data-phase', 'paused');
  await expect(page.locator('.screen-note')).toHaveText('Paused while this tab was out of sight');
  await setHidden(false);
  await expect(status).toHaveAttribute('data-phase', 'running');
  // A pause the user asked for is not ended by coming back.
  await page.keyboard.press('Control+Alt+KeyP');
  await setHidden(true);
  await setHidden(false);
  await expect(status).toHaveAttribute('data-phase', 'paused');
  await page.keyboard.press('Control+Alt+KeyP');
  // With the setting off, a hidden session runs on.
  await page.getByRole('checkbox', { name: 'Pause while this tab or window is out of sight' }).uncheck();
  await setHidden(true);
  await page.waitForTimeout(200);
  await expect(status).toHaveAttribute('data-phase', 'running');
  await setHidden(false);
});

test('keys reach the machine while it has the keyboard, and the way out works', async ({ page, installHooks, coreFacts }) => {
  const errors = watchErrors(page);
  await openMachineWithTestRom(page, installHooks, coreFacts);
  await startMachine(page);
  await expectPicture(page, testRomColour());
  const screen = page.locator('.screen');
  // Starting gave the keyboard to the machine, and the page says so.
  await expect(screen).toBeFocused();
  await expect(screen).toHaveAttribute('data-keyboard', 'true');
  await expect(page.locator('.capture-note')).toContainText(`The machine has the keyboard. ${MOD}+K gives it back to the page.`);
  // The way out is described where assistive technology finds it.
  const hint = await screen.getAttribute('aria-describedby');
  await expect(page.locator(`#${hint}`)).toContainText(`${MOD}+K gives it back to the page`);

  // A key goes down and up: the Amiga's A is raw key $20.
  await page.keyboard.down('KeyA');
  await expectPicture(page, testRomColour({ lastKey: 0x20 }), 'A down');
  await page.keyboard.up('KeyA');
  await expectPicture(page, testRomColour({ lastKey: 0xa0 }), 'A up');

  // Tab is a key of the machine as well: the focus stays.
  await page.keyboard.press('Tab');
  await expectPicture(page, testRomColour({ lastKey: 0xc2 }), 'Tab');
  await expect(screen).toBeFocused();

  // Arrow keys and space bar are the joystick in port 2, not keys.
  await page.keyboard.down('ArrowRight');
  await expectPicture(page, testRomColour({ right: true, lastKey: 0xc2 }), 'joystick right');
  await page.keyboard.down('ArrowUp');
  await expectPicture(page, testRomColour({ right: true, up: true, lastKey: 0xc2 }), 'joystick right and up');
  await page.keyboard.down('Space');
  await expectPicture(page, testRomColour({ right: true, up: true, fire: true, lastKey: 0xc2 }), 'fire');
  await page.keyboard.up('ArrowRight');
  await page.keyboard.up('ArrowUp');
  await page.keyboard.up('Space');
  await expectPicture(page, testRomColour({ lastKey: 0xc2 }), 'joystick let go');

  // Control+Alt+J switches the joystick keys off; the J itself is not sent.
  // The last thing the machine hears is Ctrl going up ($63 with bit 7).
  const joystickKeys = page.getByRole('checkbox', { name: 'Arrow keys and space bar are the joystick in port 2' });
  await expect(joystickKeys).toBeChecked();
  await page.keyboard.press('Control+Alt+KeyJ');
  await expect(joystickKeys).not.toBeChecked();
  await expectPicture(page, testRomColour({ lastKey: 0xe3 }), 'after the shortcut');
  // Now the arrow is the Amiga's cursor key ($4E).
  await page.keyboard.down('ArrowRight');
  await expectPicture(page, testRomColour({ lastKey: 0x4e }), 'cursor right down');
  await page.keyboard.up('ArrowRight');
  await expectPicture(page, testRomColour({ lastKey: 0xce }), 'cursor right up');

  // A key that is held is let go when the machine loses the keyboard.
  await page.keyboard.down('KeyA');
  await expectPicture(page, testRomColour({ lastKey: 0x20 }));
  await page.keyboard.press('Control+Alt+KeyK');
  await expect(screen).not.toBeFocused();
  await expect(screen).toHaveAttribute('data-keyboard', 'false');
  await expect(page.locator('.capture-note')).toHaveText('The page has the keyboard again.');
  await expect(page.getByRole('button', { name: 'Pause', exact: true })).toBeFocused();
  // A, Ctrl and Alt were down in the machine, and are let go in that
  // order: the last thing it hears is Alt going up ($64 with bit 7).
  await expectPicture(page, testRomColour({ lastKey: 0xe4 }), 'everything let go by the app');
  await page.keyboard.up('KeyA');
  // Keys no longer reach the machine.
  await page.keyboard.press('KeyB');
  await page.waitForTimeout(300);
  expect(await pictureColour(page)).toEqual(testRomColour({ lastKey: 0xe4 }));

  // A click on the picture gives the keyboard back to the machine; a click elsewhere takes it away.
  await page.locator('canvas.screen-picture').click();
  await expect(screen).toBeFocused();
  await page.keyboard.press('KeyB');
  await expectPicture(page, testRomColour({ lastKey: 0xb5 }), 'B');
  await page.keyboard.down('KeyA');
  await expectPicture(page, testRomColour({ lastKey: 0x20 }));
  if (await page.evaluate(() => document.pointerLockElement !== null)) await page.evaluate(() => document.exitPointerLock());
  await page.getByRole('heading', { level: 2, name: 'Model' }).click();
  await expect(screen).not.toBeFocused();
  await expectPicture(page, testRomColour({ lastKey: 0xa0 }), 'A let go by the click elsewhere');
  await page.keyboard.up('KeyA');
  expect(errors).toEqual([]);
});

test('a character typed with AltGr on Windows is the machine’s, and pauses nothing', async ({ page, installHooks, coreFacts }) => {
  await page.addInitScript(() => Object.defineProperty(navigator, 'platform', { value: 'Win32' }));
  await openMachineWithTestRom(page, installHooks, coreFacts);
  await startMachine(page);
  await expectPicture(page, testRomColour());
  const status = page.locator('#machine-status');
  const screen = page.locator('.screen');
  await screen.focus();

  // What Windows and the browser make of AltGr and P: Control, the right Alt, and both held for the P.
  await screen.evaluate((element) => {
    const send = (type: string, code: string, more: KeyboardEventInit = {}): boolean =>
      element.dispatchEvent(new KeyboardEvent(type, { code, bubbles: true, cancelable: true, ...more }));
    const both = { ctrlKey: true, altKey: true, modifierAltGraph: true };
    send('keydown', 'ControlLeft', { ctrlKey: true });
    send('keydown', 'AltRight', both);
    send('keydown', 'KeyP', both);
    send('keyup', 'ControlLeft', { altKey: true });
    send('keyup', 'AltRight');
    send('keyup', 'KeyP');
  });
  await expectPicture(page, testRomColour({ lastKey: 0x99 }), 'the P reached the machine');
  await expect(status).toHaveAttribute('data-phase', 'running');

  await page.keyboard.press('Control+Alt+KeyP');
  await expect(status).toHaveAttribute('data-phase', 'paused');
});

test('a sound device beyond the rates of the core does not keep the machine from starting', async ({ page, installHooks, coreFacts, browserName }) => {
  await page.addInitScript(() => {
    const asked: (number | null)[] = [];
    (window as Window & { __ratesAsked?: (number | null)[] }).__ratesAsked = asked;
    const Real = window.AudioContext;
    if (Real === undefined) return;
    // The device runs at 384,000 Hz, and so does an output that asks for no rate of its own.
    window.AudioContext = class extends Real {
      #rate: number;
      constructor(options?: AudioContextOptions) {
        super({ latencyHint: 'interactive' });
        asked.push(options?.sampleRate ?? null);
        this.#rate = options?.sampleRate ?? 384_000;
      }
      override get sampleRate(): number {
        return this.#rate;
      }
    };
  });
  await openMachineWithTestRom(page, installHooks, coreFacts, { sound: true });
  await startMachine(page);
  await expectPicture(page, testRomColour());
  const asked = await page.evaluate(() => (window as Window & { __ratesAsked?: (number | null)[] }).__ratesAsked);
  if (asked?.length === 0) test.info().annotations.push({ type: 'not tested', description: `the rate of the sound output: ${browserName} as Playwright runs it has none` });
  else expect(asked, 'the browser is asked to convert').toEqual([null, 192_000]);
});

test('reset, power cycle and power off', async ({ page, installHooks, coreFacts }) => {
  await openMachineWithTestRom(page, installHooks, coreFacts);
  await startMachine(page);
  await expectPicture(page, testRomColour());
  await page.keyboard.press('KeyA');
  await expectPicture(page, testRomColour({ lastKey: 0xa0 }));
  await expect.poll(() => statusNumber(page, 'frames')).toBeGreaterThan(60);

  // Reset: the program starts from its beginning, where it has heard of no key.
  await page.getByRole('button', { name: 'Reset', exact: true }).click();
  await expectPicture(page, [0, 0, 0], 'after the reset');
  await expect(page.locator('#machine-status')).toHaveAttribute('data-phase', 'running');
  // The machine was not switched off: its count of fields goes on.
  const frames = await statusNumber(page, 'frames');
  expect(frames).toBeGreaterThan(60);
  await page.locator('.screen').focus();
  await page.keyboard.press('KeyA');
  await expectPicture(page, testRomColour({ lastKey: 0xa0 }), 'a key after the reset');

  // Power cycle: everything starts again, the keyboard with its power-up sequence included.
  await expect.poll(() => statusNumber(page, 'frames')).toBeGreaterThan(frames + 50);
  await page.getByRole('button', { name: 'Power cycle', exact: true }).click();
  await expectPicture(page, testRomColour(), 'after the power cycle');
  await expect.poll(() => statusNumber(page, 'frames')).toBeLessThan(frames + 50);

  // Power off: nothing runs, the picture is gone, and the machine can be started again.
  await page.getByRole('button', { name: 'Power off', exact: true }).click();
  await expect(page.locator('#machine-status')).toHaveAttribute('data-phase', 'off');
  await expect(page.locator('#machine-power')).toHaveText('Power light: off');
  await expect(page.locator('.screen-note')).toHaveText('The machine is off.');
  await expect(page.locator('#machine-speed')).toHaveText('Not running');
  await expectPicture(page, [0, 0, 0]);
  await startMachine(page);
  await expectPicture(page, testRomColour(), 'started again');
});

/** Puts a file into a drive through its file picker. */
async function pick(page: import('@playwright/test').Page, drive: number, name: string, bytes: Uint8Array): Promise<void> {
  await page.locator(`input[data-picker="df${drive}"]`).setInputFiles({ name, mimeType: 'application/octet-stream', buffer: Buffer.from(bytes) });
}

test('disks go into the drive from ADF, ADZ and ZIP files, and come out again', async ({ page, installHooks, coreFacts }) => {
  const errors = watchErrors(page);
  await openMachineWithTestRom(page, installHooks, coreFacts);
  const df0 = page.locator('.drive[data-drive="0"]');
  const image = madeUpBytes(DISK_SIZE, 31);

  // The picker opens from the button, for one file of the kinds that hold disks.
  const chooser = page.waitForEvent('filechooser');
  await page.getByRole('button', { name: 'Insert disk into DF0…' }).click();
  expect((await chooser).isMultiple()).toBe(false);
  await expect(page.locator('input[data-picker="df0"]')).toHaveAttribute('accept', '.adf,.adz,.zip,.gz,.rp9');

  // A disk can be put in before the machine is switched on.
  await expect(df0.locator('.drive-disk')).toHaveText('No disk in the drive.');
  await expect(df0.getByRole('button', { name: 'Eject the disk in DF0' })).toBeDisabled();
  await pick(page, 0, 'Made up.adf', image);
  await expect(df0.locator('.drive-disk')).toHaveText('Disk: Made up.adf');
  await expect(df0.locator('.drive-report')).toHaveText('Made up.adf is in DF0.');
  await startMachine(page);
  await expect(page.locator('.light[data-drive="0"]')).toHaveText('DF0: idle');
  await expect(df0.locator('.drive-disk')).toHaveText('Disk: Made up.adf');

  // Downloaded as ADF, it is the image that went in: nothing has written to it.
  const [download] = await Promise.all([
    page.waitForEvent('download'),
    df0.getByRole('button', { name: 'Download the disk in DF0 as ADF' }).click(),
  ]);
  expect(download.suggestedFilename()).toMatch(downloadName('Made up.adf'));
  const saved = await download.createReadStream().then(async (stream) => {
    const chunks: Buffer[] = [];
    for await (const chunk of stream) chunks.push(chunk as Buffer);
    return Buffer.concat(chunks);
  });
  expect(saved.equals(Buffer.from(image))).toBe(true);
  await expect(df0).toContainText('Made up.adf was handed to the browser as a download.');
  await expect(df0).toHaveAttribute('data-unsaved', 'false');

  // Write protection is a switch on the disk.
  const protect = page.getByRole('checkbox', { name: 'DF0: write-protected' });
  await expect(protect).not.toBeChecked();
  await protect.check();
  await expect(protect).toBeChecked();
  await protect.uncheck();
  await expect(protect).not.toBeChecked();

  // A gzip-compressed image replaces it while the machine runs.
  await pick(page, 0, 'Second.adz', gzipSync(madeUpBytes(DISK_SIZE, 32)));
  await expect(df0.locator('.drive-disk')).toHaveText('Disk: Second.adf');
  await expect(df0.locator('.drive-report')).toContainText('Second.adf is in DF0, unpacked from a compressed file.');

  // A ZIP archive: the first image goes in, and what was left out is listed with the reason.
  const archive = storedZip([
    { name: 'read me.txt', data: new TextEncoder().encode('made up') },
    { name: 'Game (Disk 1).adf', data: madeUpBytes(DISK_SIZE, 33), deflate: (data) => deflateRawSync(data) },
    { name: 'Game (Disk 2).adf', data: madeUpBytes(DISK_SIZE, 34), deflate: (data) => deflateRawSync(data) },
    { name: 'short.adf', data: madeUpBytes(4096, 35) },
  ]);
  await pick(page, 0, 'Game.zip', archive);
  await expect(df0.locator('.drive-disk')).toHaveText('Disk: Game (Disk 1).adf');
  const report = df0.locator('.drive-report');
  await expect(report).toContainText('Game (Disk 1).adf is in DF0, unpacked from a ZIP archive.');
  await expect(report).toContainText('The file holds more disk images, which were added to the library with it: Game (Disk 2).adf.');
  const skipped = report.locator('table.skipped tbody tr');
  await expect(skipped).toHaveCount(2);
  await expect(skipped.nth(0).getByRole('rowheader')).toHaveText('read me.txt');
  await expect(skipped.nth(0).locator('td')).toHaveText('Not a disk image.');
  await expect(skipped.nth(1).getByRole('rowheader')).toHaveText('short.adf');
  await expect(skipped.nth(1).locator('td')).toContainText('bytes are missing');
  await expectBasicAccessibility(page);

  // A file that is no disk: the reason is shown, and the disk in the drive stays.
  await pick(page, 0, 'holiday.jpg', madeUpBytes(5000, 36));
  await expect(report).toContainText('No disk went in: the file holds no disk image that Ramona can read.');
  await expect(report.locator('table.skipped tbody tr')).toHaveCount(1);
  await expect(report.locator('table.skipped tbody th')).toHaveText('holiday.jpg');
  await expect(report.locator('table.skipped tbody td')).toHaveText('Not a disk image.');
  await expect(df0.locator('.drive-disk')).toHaveText('Disk: Game (Disk 1).adf');
  await expect(page.locator('.light[data-drive="0"]')).toHaveText('DF0: idle');

  // Eject.
  await df0.getByRole('button', { name: 'Eject the disk in DF0' }).click();
  await expect(df0.locator('.drive-disk')).toHaveText('No disk in the drive.');
  await expect(page.locator('.light[data-drive="0"]')).toHaveText('DF0: empty');
  await expect(df0.getByRole('button', { name: 'Download the disk in DF0 as ADF' })).toBeDisabled();
  await expect(protect).toBeDisabled();

  // The machine ran through all of it.
  await expect(page.locator('#machine-status')).toHaveAttribute('data-phase', 'running');
  await expect(page.locator('#machine-problem')).toBeHidden();
  expect(errors).toEqual([]);
});

test('what the machine writes to a disk is stored in the browser, and nothing has to be asked before the disk comes out', async ({ page, installHooks, coreFacts }) => {
  const errors = watchErrors(page);
  // This ROM writes one track of the disk in DF0 before it does anything else.
  await openMachineWithTestRom(page, installHooks, coreFacts, { diskWrite: true });
  const df0 = page.locator('.drive[data-drive="0"]');
  const image = madeUpBytes(DISK_SIZE, 71);
  await pick(page, 0, 'Save disk.adf', image);
  await expect(df0.locator('.drive-disk')).toHaveText('Disk: Save disk.adf');
  await expect(df0).toHaveAttribute('data-unsaved', 'false');
  await expect(df0).toHaveAttribute('data-changed', 'false');
  await expect(df0.locator('.unsaved')).toBeHidden();
  await expect(df0.getByRole('button', { name: 'Restore the original of the disk in DF0' })).toBeHidden();

  await startMachine(page);
  // The machine writes; the worker hands the track over, and the page stores it.
  await expect(df0).toHaveAttribute('data-changed', 'true', { timeout: 15_000 });
  await expect(df0).toHaveAttribute('data-unsaved', 'false');
  // What the test ROM wrote is no standard track: it is kept as it is, and the page says so.
  const stored =
    'The machine has written to this disk: 1 track differs from the image you imported. The changes are stored in this browser and come back with the disk. It is not in the standard format (a game’s own format, or copy protection): Ramona keeps such tracks as they are, and an ADF file cannot hold them.';
  await expect(df0.locator('.unsaved')).toHaveText(stored);
  await expectPicture(page, testRomColour(), 'the program went on after writing');

  // The disk comes out without a question: nothing is lost by it.
  await df0.getByRole('button', { name: 'Eject the disk in DF0' }).click();
  await expect(df0.locator('.drive-disk')).toHaveText('No disk in the drive.');
  await expect(df0.locator('.drive-confirm')).toBeHidden();
  await expect(df0.locator('.unsaved')).toBeHidden();

  // It is in the library like any import, and goes back in from there with what was written.
  await page.getByLabel('A disk from the library for DF0').selectOption({ label: 'Disk 1: Save disk.adf' });
  await df0.getByRole('button', { name: 'Insert the chosen disk into DF0' }).click();
  await expect(df0.locator('.drive-disk')).toHaveText('Disk: Save disk.adf');
  await expect(df0.locator('.drive-game')).toHaveText('The disk of Save disk.');
  await expect(df0).toHaveAttribute('data-changed', 'true');
  await expect(df0.locator('.unsaved')).toHaveText(stored);

  // The download holds what an ADF can hold, and the page says what is missing from it.
  const [download] = await Promise.all([
    page.waitForEvent('download'),
    df0.getByRole('button', { name: 'Download the disk in DF0 as ADF' }).click(),
  ]);
  expect(download.suggestedFilename()).toMatch(downloadName('Save disk.adf'));
  await expect(df0).toContainText(
    'Save disk.adf was handed to the browser as a download. 1 track that the machine wrote cannot be stored in an ADF file',
  );

  // "Restore original disk" asks first, and "keep" keeps.
  const restore = df0.getByRole('button', { name: 'Restore the original of the disk in DF0' });
  await restore.click();
  const confirm = df0.locator('.drive-confirm');
  await expect(confirm).toContainText('Restore Save disk.adf to the image you imported? Everything the machine has written to this disk is deleted.');
  await expect(confirm.getByRole('button', { name: 'Keep the changes' })).toBeFocused();
  await expectBasicAccessibility(page);
  await confirm.getByRole('button', { name: 'Keep the changes' }).click();
  await expect(confirm).toBeHidden();
  await expect(restore).toBeFocused();
  await expect(df0).toHaveAttribute('data-changed', 'true');

  await restore.click();
  await confirm.getByRole('button', { name: 'Delete the changes' }).click();
  await expect(df0).toHaveAttribute('data-changed', 'false');
  await expect(df0.locator('.unsaved')).toBeHidden();
  await expect(df0.locator('.drive-disk')).toHaveText('Disk: Save disk.adf');
  await expect(df0.locator('.drive-announce')).toHaveText('Save disk.adf is the imported image again.');
  await expect(restore).toBeHidden();
  expect(errors).toEqual([]);
});

/**
 * Takes hold of the stores that changes of disks go into, from a connection
 * of the test's own, so that the app's next write has to wait: the state in
 * which something the machine wrote is not stored yet. `__releaseStores`
 * lets go.
 */
async function holdChangeStores(page: import('@playwright/test').Page): Promise<void> {
  await page.evaluate(
    () =>
      new Promise<void>((resolve, reject) => {
        const opening = indexedDB.open('ramona');
        opening.onerror = () => reject(opening.error ?? new Error('the database did not open'));
        opening.onsuccess = () => {
          const database = opening.result;
          const transaction = database.transaction(['disk-changes', 'disk-changes-meta'], 'readwrite');
          const store = transaction.objectStore('disk-changes-meta');
          let holding = true;
          (window as Window & { __releaseStores?: () => void }).__releaseStores = () => {
            holding = false;
          };
          // A transaction lives for as long as it has a request to answer.
          const again = (): void => {
            if (holding) store.count().onsuccess = again;
          };
          again();
          transaction.oncomplete = () => database.close();
          resolve();
        };
      }),
  );
}

test('while something the machine wrote is not stored yet, the page says so, and closing asks first', async ({ page, installHooks, coreFacts, browserName }) => {
  await openMachineWithTestRom(page, installHooks, coreFacts, { diskWrite: true });
  const df0 = page.locator('.drive[data-drive="0"]');
  await pick(page, 0, 'Save disk.adf', madeUpBytes(DISK_SIZE, 73));
  await expect(df0.locator('.drive-disk')).toHaveText('Disk: Save disk.adf');
  await holdChangeStores(page);
  await startMachine(page);
  await expect(df0.locator('.unsaved')).toHaveText('Storing what the machine wrote to this disk…', { timeout: 15_000 });
  await expect(df0).toHaveAttribute('data-unsaved', 'true');
  await expect(df0).toHaveAttribute('data-changed', 'false');

  // The browser asks in its own words; the page only says that there is a reason.
  const asked = page.waitForEvent('dialog', { timeout: 5000 }).then(
    async (dialog) => {
      const type = dialog.type();
      await dialog.dismiss();
      return type;
    },
    () => null,
  );
  await page.close({ runBeforeUnload: true });
  const type = await asked;
  if (type === null) {
    test.info().annotations.push({
      type: 'not tested',
      description: `the question before closing: ${browserName} as Playwright runs it showed no dialog`,
    });
    return;
  }
  expect(type).toBe('beforeunload');

  // The user stayed. Once the write is through, the changes are stored, and nothing is left to ask about.
  await page.evaluate(() => (window as Window & { __releaseStores?: () => void }).__releaseStores?.());
  await expect(df0).toHaveAttribute('data-unsaved', 'false');
  await expect(df0).toHaveAttribute('data-changed', 'true');
  let askedAgain = false;
  page.on('dialog', (dialog) => {
    askedAgain = true;
    void dialog.accept();
  });
  await page.close({ runBeforeUnload: true });
  await expect.poll(() => page.isClosed()).toBe(true);
  expect(askedAgain, 'nothing is unsaved any more').toBe(false);
});

test('a file dropped on the Machine view goes into DF0, and a second drive can be added', async ({ page, installHooks, coreFacts }) => {
  await openMachineWithTestRom(page, installHooks, coreFacts);
  const df0 = page.locator('.drive[data-drive="0"]');
  const df1 = page.locator('.drive[data-drive="1"]');
  await expect(df1).toBeHidden();

  const transfer = await page.evaluateHandle((size) => {
    const bytes = new Uint8Array(size);
    for (let index = 0; index < size; index += 1) bytes[index] = (index * 7 + (index >> 8)) & 0xff;
    const data = new DataTransfer();
    data.items.add(new File([bytes], 'Dropped.adf'));
    return data;
  }, DISK_SIZE);
  await page.dispatchEvent('body', 'dragenter', { dataTransfer: transfer });
  await expect(page.locator('.drop-overlay')).toHaveText('Drop to put this disk into DF0');
  await page.dispatchEvent('body', 'dragover', { dataTransfer: transfer });
  await page.dispatchEvent('body', 'drop', { dataTransfer: transfer });
  await expect(page.locator('.drop-overlay')).toBeHidden();
  // The drop stays on the Machine view: it is not taken for a ROM.
  await expect(page.getByRole('heading', { level: 1 })).toHaveText('Machine');
  await expect(df0.locator('.drive-disk')).toHaveText('Disk: Dropped.adf');

  // A second drive, chosen before the start.
  const second = page.getByRole('checkbox', { name: 'Second disk drive (DF1)' });
  await second.check();
  await expect(df1).toBeVisible();
  await pick(page, 1, 'Other.adf', madeUpBytes(DISK_SIZE, 41));
  await expect(df1.locator('.drive-disk')).toHaveText('Disk: Other.adf');
  await startMachine(page);
  await expect(page.locator('.light[data-drive="0"]')).toHaveText('DF0: idle');
  await expect(page.locator('.light[data-drive="1"]')).toHaveText('DF1: idle');
  // The model cannot be changed under a running machine.
  await expect(second).toBeDisabled();
  await expect(page.locator('label.choice[data-machine="a500"] input')).toBeDisabled();
  await expect(page.locator('#view-machine')).toContainText('All of this can be changed while the machine is off.');
  await page.getByRole('button', { name: 'Eject the disk in DF1' }).click();
  await expect(page.locator('.light[data-drive="1"]')).toHaveText('DF1: empty');
  await expect(df0.locator('.drive-disk')).toHaveText('Disk: Dropped.adf');
});

test('sound: the audio worklet receives the machine’s samples', async ({ page, installHooks, coreFacts, browserName }) => {
  const errors = watchErrors(page);
  await openMachineWithTestRom(page, installHooks, coreFacts, { sound: true });
  const status = page.locator('#machine-status');
  await expect(page.locator('#machine-sound')).toHaveText('Sound: starts with the machine');
  await startMachine(page);
  await expect(status).not.toHaveAttribute('data-sound', 'idle');
  const sound = await status.getAttribute('data-sound');
  // Without a sound output the machine must run all the same.
  await expectPicture(page, testRomColour());
  test.skip(
    sound !== 'on',
    `${browserName} as Playwright runs it gives the page no running sound output (${await page.locator('#machine-sound').innerText()})`,
  );

  // The worklet reports about twice a second what it has received and played.
  await expect.poll(() => statusNumber(page, 'sound-received'), { timeout: 10_000 }).toBeGreaterThan(20_000);
  await expect.poll(() => statusNumber(page, 'sound-played'), { timeout: 10_000 }).toBeGreaterThan(10_000);
  const received = await statusNumber(page, 'sound-received');

  // The machine makes its samples at the rate of the sound output, and the
  // diagnostics text says how the sound is doing.
  const rate = await page.evaluate(() => new AudioContext().sampleRate);
  await page.getByRole('navigation', { name: 'Main' }).getByRole('link', { name: 'Help' }).click();
  await page.getByRole('button', { name: 'Refresh' }).click();
  const diagnostics = page.getByRole('textbox', { name: 'Diagnostics text' });
  await expect(diagnostics).toHaveValue(new RegExp(`^Machine: running; a500, 1 drives, sound at ${rate} Hz; \\d+ fields; \\d+ dropped; \\d+ pictures skipped`, 'm'));
  await expect(diagnostics).toHaveValue(new RegExp(`^Sound: on, ${rate} Hz; \\d+ samples received, \\d+ played, level \\d+, \\d+ underruns,`, 'm'));
  // The machine went on running while another view was shown.
  await page.getByRole('navigation', { name: 'Main' }).getByRole('link', { name: 'Machine' }).click();
  await expectPicture(page, testRomColour());

  // Mute and volume are controls of the page; the machine does not notice.
  await page.getByRole('checkbox', { name: 'Mute' }).check();
  await expect(page.locator('#machine-sound')).toHaveText('Sound: muted');
  await page.getByRole('slider', { name: 'Volume' }).fill('30');
  await page.getByRole('checkbox', { name: 'Mute' }).uncheck();
  await expect(page.locator('#machine-sound')).toHaveText('Sound: on');
  await expect.poll(() => statusNumber(page, 'sound-received')).toBeGreaterThan(received);
  expect(errors).toEqual([]);
});

test('when the core stops, the page says why and the machine can be started again', async ({ page, installHooks, coreFacts }) => {
  // The test keeps hold of the workers the page starts for the machine, to
  // be able to send one the message that makes the core stop on purpose.
  // Nothing in the interface can send it. The worker that reads imported
  // files is another one, and ends with the import.
  await page.addInitScript(() => {
    const started: Worker[] = [];
    (window as Window & { __startedWorkers?: Worker[] }).__startedWorkers = started;
    const Original = window.Worker;
    window.Worker = class extends Original {
      constructor(url: string | URL, options?: WorkerOptions) {
        super(url, options);
        if (String(url).includes('emu-worker')) started.push(this);
      }
    };
  });
  await openMachineWithTestRom(page, installHooks, coreFacts);
  await startMachine(page);
  await expectPicture(page, testRomColour());
  await pick(page, 0, 'Made up.adf', madeUpBytes(DISK_SIZE, 51));
  await expect(page.locator('.drive[data-drive="0"] .drive-disk')).toHaveText('Disk: Made up.adf');

  const workers = await page.evaluate(() => {
    const started = (window as Window & { __startedWorkers?: Worker[] }).__startedWorkers ?? [];
    started.at(-1)?.postMessage({ type: 'provoke-stop' });
    return started.length;
  });
  expect(workers, 'the machine runs in one worker').toBe(1);

  const problem = page.locator('#machine-problem');
  await expect(problem).toBeVisible();
  await expect(problem).toHaveAttribute('role', 'alert');
  await expect(problem).toContainText('The emulation stopped because of an error in Ramona, and the machine is off.');
  // The panic message of the core, as it was captured.
  await expect(problem).toContainText(/The core stopped: panicked at .*ramona_identify_rom: null address with a length of 1/);
  await expect(page.locator('#machine-status')).toHaveAttribute('data-phase', 'off');
  await expect(page.locator('.drive[data-drive="0"] .drive-disk')).toHaveText('No disk in the drive.');
  await expectBasicAccessibility(page);

  // A new start makes a new worker with a new core.
  await startMachine(page);
  await expectPicture(page, testRomColour());
  await expect(problem).toBeHidden();
  expect(await page.evaluate(() => (window as Window & { __startedWorkers?: Worker[] }).__startedWorkers?.length)).toBe(2);
});

test('full screen and the captured mouse, where the browser allows them', async ({ page, installHooks, coreFacts, browserName }, testInfo) => {
  await openMachineWithTestRom(page, installHooks, coreFacts);
  await startMachine(page);
  await expectPicture(page, testRomColour());

  // The picture keeps its proportions: 1.299 wide for 1 high without the border (see picture-area.ts).
  const box = await page.locator('canvas.screen-picture').boundingBox();
  expect(box).not.toBeNull();
  expect((box?.width ?? 0) / (box?.height ?? 1)).toBeGreaterThan(1.29);
  expect((box?.width ?? 0) / (box?.height ?? 1)).toBeLessThan(1.31);
  // Whole-number steps: every pixel of the machine is a whole number of the display's.
  await page.getByRole('combobox', { name: 'Picture' }).selectOption('whole');
  // (640 pixels by 256 rows are shown; a row is two pixels high.)
  const steps = (): Promise<number[]> =>
    page.locator('canvas.screen-picture').evaluate((canvas: HTMLCanvasElement) => [canvas.width / 640, canvas.height / 512]);
  await expect.poll(async () => Number.isInteger((await steps())[0])).toBe(true);
  const [across, down] = await steps();
  expect(across).toBeGreaterThanOrEqual(1);
  expect(down).toBe(across);
  await expectPicture(page, testRomColour());
  await page.getByRole('combobox', { name: 'Picture' }).selectOption('smooth');
  await expectPicture(page, testRomColour());
  await page.getByRole('combobox', { name: 'Picture' }).selectOption('sharp');

  const button = page.getByRole('button', { name: 'Full screen', exact: true });
  if (await button.isHidden()) {
    testInfo.annotations.push({ type: 'not tested', description: `full screen: ${browserName} as Playwright runs it has no full-screen mode for elements` });
  } else {
    await button.click();
    const full = await page
      .waitForFunction(() => document.fullscreenElement?.classList.contains('screen-frame') === true, undefined, { timeout: 3000 })
      .then(() => true, () => false);
    if (!full) {
      testInfo.annotations.push({ type: 'not tested', description: `full screen: ${browserName} as Playwright runs it did not enter full-screen mode` });
    } else {
      // Only the picture is on the display now, and it has the keyboard.
      await expect(page.locator('.screen')).toBeFocused();
      await expectPicture(page, testRomColour());
      const size = await page.locator('.screen-frame').boundingBox();
      expect(size?.width).toBeGreaterThanOrEqual(1024);
      // The way back is a shortcut (or Esc, which is the browser's own).
      await page.keyboard.press('Control+Alt+KeyF');
      await page.waitForFunction(() => document.fullscreenElement === null);
      await expect(page.getByRole('button', { name: 'Full screen', exact: true })).toBeVisible();
    }
  }

  // A click on the picture captures the mouse.
  await page.locator('canvas.screen-picture').click();
  const locked = await page
    .waitForFunction(() => document.pointerLockElement?.classList.contains('screen-picture') === true, undefined, { timeout: 3000 })
    .then(() => true, () => false);
  if (!locked) {
    testInfo.annotations.push({ type: 'not tested', description: `the captured mouse: ${browserName} as Playwright runs it did not lock the pointer` });
    return;
  }
  await expect(page.locator('.screen')).toHaveAttribute('data-mouse', 'true');
  await expect(page.locator('.capture-note')).toHaveText(`The machine has the keyboard and the mouse. Esc releases the mouse. ${MOD}+X is Esc for the game.`);
  // Movement and buttons go to the machine without disturbing it.
  await page.mouse.move(600, 400);
  await page.mouse.down();
  await page.mouse.up();
  await page.evaluate(() => document.exitPointerLock());
  await expect(page.locator('.screen')).toHaveAttribute('data-mouse', 'false');
  await expect(page.locator('#machine-status')).toHaveAttribute('data-phase', 'running');
});
