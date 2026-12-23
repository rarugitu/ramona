// Save states and the file of saves in the browser (PRD sections 6.5 and
// 6.8). Every disk is made up (`tests/disks.ts`), every title is invented,
// and the machine runs the test ROM of `tests/test-rom.ts`: no game, no
// Workbench disk and no Kickstart is used.
//
// The test ROM shows the last byte of the keyboard as the colour of the
// picture, so a key press is a change of the machine that can be seen, and
// a load that brings the earlier colour back has brought the machine back.

import type { Download, Locator, Page, TestInfo } from '@playwright/test';

import { readSavesFile } from '../../src/app/saves-file.ts';
import { SECTOR_BYTES } from '../../src/emu/disk-changes.ts';
import { readStoredZip } from '../../src/shared/stored-zip.ts';
import { diskBytes, DISK_SIZE, TRACK_SIZE } from '../disks.ts';
import { testRom, testRomColour, testTrackData } from '../test-rom.ts';
import { expect, test } from './fixtures.ts';
import { expectBasicAccessibility, expectNoSidewaysScroll, watchErrors, watchRequests } from './helpers.ts';
import { expectPicture, MOD, openMachineWithTestRom, pictureColour, startMachine, statusNumber } from './machine-helpers.ts';

interface TestFile {
  name: string;
  bytes: Uint8Array;
}

const LONE: TestFile = { name: 'Lone Star.adf', bytes: diskBytes(3) };
const SAVER: TestFile = { name: 'Saver.adf', bytes: diskBytes(21) };
const PAIR_1: TestFile = { name: 'Pair (Disk 1 of 2).adf', bytes: diskBytes(31) };
/** The same disk with a first track like the one the test ROM writes, but for its third and its last sector: only those two change. */
const ALMOST_1: TestFile = { name: PAIR_1.name, bytes: almostWritten(PAIR_1.bytes) };
const PAIR_2: TestFile = { name: 'Pair (Disk 2 of 2).adf', bytes: diskBytes(32) };

function almostWritten(image: Uint8Array): Uint8Array {
  const bytes = image.slice();
  bytes.set(testTrackData());
  for (const sector of [2, 10]) bytes.set(image.subarray(sector * SECTOR_BYTES, (sector + 1) * SECTOR_BYTES), sector * SECTOR_BYTES);
  return bytes;
}

/** The colour the test ROM shows after a key was pressed and let go: the raw code with the top bit set. */
const AFTER = {
  a: testRomColour({ lastKey: 0xa0 }),
  b: testRomColour({ lastKey: 0xb5 }),
  c: testRomColour({ lastKey: 0xb3 }),
  d: testRomColour({ lastKey: 0xa2 }),
};

async function addGames(page: Page, files: readonly TestFile[]): Promise<void> {
  await page
    .locator('input[data-picker="game-files"]')
    .setInputFiles(files.map((file) => ({ name: file.name, mimeType: 'application/octet-stream', buffer: Buffer.from(file.bytes) })));
  await expect(page.locator('#view-library .progress')).toHaveText('');
}

function game(page: Page, title: string): Locator {
  return page.locator(`#library-games li.game[data-game="${title}"]`);
}

async function openDetails(page: Page, title: string): Promise<Locator> {
  const card = game(page, title);
  if ((await card.getAttribute('data-open')) !== 'true') await card.getByRole('button', { name: `Details of ${title}` }).click();
  await expect(card).toHaveAttribute('data-open', 'true');
  return card;
}

async function bytesOf(download: Download): Promise<Buffer> {
  const stream = await download.createReadStream();
  const chunks: Buffer[] = [];
  for await (const chunk of stream) chunks.push(chunk as Buffer);
  return Buffer.concat(chunks);
}

/** How many records each store of the database holds. */
function storedCounts(page: Page): Promise<Record<string, number>> {
  return page.evaluate(
    () =>
      new Promise<Record<string, number>>((resolve, reject) => {
        const opening = indexedDB.open('ramona');
        opening.onerror = () => reject(opening.error ?? new Error('the database did not open'));
        opening.onsuccess = () => {
          const database = opening.result;
          const names = Array.from(database.objectStoreNames);
          const transaction = database.transaction(names, 'readonly');
          const counts: Record<string, number> = {};
          for (const name of names) {
            const request = transaction.objectStore(name).count();
            request.onsuccess = () => {
              counts[name] = request.result;
            };
          }
          transaction.oncomplete = () => {
            database.close();
            resolve(counts);
          };
        };
      }),
  );
}

/** The records of the saved states, as the database holds them. */
function stateRecords(page: Page): Promise<{ id: string; owner: string; kind: string; name: string; createdAt: string; size: number; imported: boolean }[]> {
  return page.evaluate(
    () =>
      new Promise((resolve, reject) => {
        const opening = indexedDB.open('ramona');
        opening.onerror = () => reject(opening.error ?? new Error('the database did not open'));
        opening.onsuccess = () => {
          const database = opening.result;
          const request = database.transaction('states', 'readonly').objectStore('states').getAll();
          request.onsuccess = () => {
            database.close();
            resolve(request.result);
          };
        };
      }),
  );
}

/** Presses a key and lets it go, with the keyboard at the machine. */
async function press(page: Page, key: string, colour: readonly number[]): Promise<void> {
  await page.locator('.screen').focus();
  await page.keyboard.press(key);
  await expectPicture(page, colour, `after ${key}`);
}

const status = (page: Page): Locator => page.locator('#save-status');
const problem = (page: Page): Locator => page.locator('#save-problem');
const savesPanel = (page: Page): Locator => page.locator('#machine-saves');
const stateItem = (page: Page, name: string): Locator => page.locator(`#machine-saves li.state[data-state="${name}"]`);

/** Waits until a save has been stored, and returns how long it took. */
async function saved(page: Page, count: number): Promise<number> {
  await expect(status(page)).toHaveAttribute('data-saves', String(count));
  return Number(await status(page).getAttribute('data-save-ms'));
}

/** Waits until a load is done, with the disks in line, and returns how long both took. */
async function loaded(page: Page, count: number): Promise<{ load: number; stored: number }> {
  await expect(status(page)).toHaveAttribute('data-loads', String(count));
  await expect(status(page)).toHaveAttribute('data-activity', 'idle');
  return { load: Number(await status(page).getAttribute('data-load-ms')), stored: Number(await status(page).getAttribute('data-load-stored-ms')) };
}

/** Notes measured times in the report of the run. */
function noteTimes(testInfo: TestInfo, what: string, saves: number[], loads: number[], stored: number[]): void {
  const line = (values: number[]): string => (values.length === 0 ? 'none' : `${values.map((value) => value.toFixed(1)).join(', ')} ms (slowest ${Math.max(...values).toFixed(1)} ms)`);
  const text = `${what}: saves ${line(saves)}; loads ${line(loads)}; loads with the disks in line ${line(stored)}`;
  testInfo.annotations.push({ type: 'times', description: text });
  console.log(`[save states, ${testInfo.project.name}] ${text}`);
}

/** Makes the page look hidden, as when the tab goes to the background. */
async function hidePage(page: Page): Promise<void> {
  await page.evaluate(() => {
    Object.defineProperty(document, 'visibilityState', { value: 'hidden', configurable: true });
    Object.defineProperty(document, 'hidden', { value: true, configurable: true });
    document.dispatchEvent(new Event('visibilitychange'));
  });
}

/** The page is looked at again. */
async function showPage(page: Page): Promise<void> {
  await page.evaluate(() => {
    Object.defineProperty(document, 'visibilityState', { value: 'visible', configurable: true });
    Object.defineProperty(document, 'hidden', { value: false, configurable: true });
    document.dispatchEvent(new Event('visibilitychange'));
  });
}

/** The colour in the middle of a small picture of a state. */
function smallPicture(item: Locator): Promise<number[]> {
  return item.locator('canvas.state-picture').evaluate((canvas: HTMLCanvasElement) => {
    const context = canvas.getContext('2d');
    if (context === null) return [];
    return Array.from(context.getImageData(Math.floor(canvas.width / 2), Math.floor(canvas.height / 2), 1, 1).data.subarray(0, 3));
  });
}

test('quick save and quick load bring an earlier moment back, three states each restore their own, and a load can be undone', async ({ page, installHooks, coreFacts, baseURL }, testInfo) => {
  // Seven saves and loads: more than the usual time on a slow, shared computer.
  test.setTimeout(60_000);
  const errors = watchErrors(page);
  const requests = watchRequests(page, baseURL);
  await openMachineWithTestRom(page, installHooks, coreFacts);
  // Nothing to save or load while the machine is off and nothing is saved.
  const quickSave = page.getByRole('button', { name: 'Quick save', exact: true });
  const quickLoad = page.getByRole('button', { name: 'Quick load', exact: true });
  const undo = page.getByRole('button', { name: 'Undo load', exact: true });
  const saveNew = page.getByRole('button', { name: 'Save to a new slot' });
  for (const control of [quickSave, quickLoad, undo, saveNew]) await expect(control).toBeDisabled();
  await expect(savesPanel(page)).toContainText('Save states of the machine without a game');
  await expect(savesPanel(page)).toContainText('Nothing is saved here yet.');

  await startMachine(page);
  await expectPicture(page, testRomColour());
  const saves: number[] = [];
  const loads: number[] = [];
  const stored: number[] = [];

  // A moment to come back to.
  await press(page, 'KeyA', AFTER.a);
  await quickSave.click();
  saves.push(await saved(page, 1));
  await expect(status(page)).toHaveText('Quick save made.');
  await expect(stateItem(page, 'Quick save')).toBeVisible();

  // Two more moments, each in a slot of its own.
  await press(page, 'KeyB', AFTER.b);
  await saveNew.click();
  saves.push(await saved(page, 2));
  await expect(status(page)).toHaveText('Saved to Slot 1.');
  await press(page, 'KeyC', AFTER.c);
  await saveNew.click();
  saves.push(await saved(page, 3));
  await expect(stateItem(page, 'Slot 2')).toBeVisible();
  // The quick save first, then the slots, newest first.
  await expect(page.locator('#machine-saves li.state')).toHaveCount(3);
  expect(await page.locator('#machine-saves li.state').evaluateAll((items) => items.map((item) => (item as HTMLElement).dataset['state']))).toEqual(['Quick save', 'Slot 2', 'Slot 1']);

  // The machine goes on to something else.
  await press(page, 'KeyD', AFTER.d);

  // Quick load: the picture of the quick save is back, and the machine runs.
  await quickLoad.click();
  let times = await loaded(page, 1);
  loads.push(times.load);
  stored.push(times.stored);
  await expectPicture(page, AFTER.a, 'the quick save is back');
  await expect(status(page)).toHaveText(`Quick save is loaded. "Undo load" (${MOD}+U) brings back the machine and the disks as they were before.`);
  await expect(page.locator('#machine-status')).toHaveAttribute('data-phase', 'running');
  // The count of fields grows. Right after the load the status can still
  // show the count of the machine before it, which is higher; so two
  // readings in a row are compared.
  let frames = await statusNumber(page, 'frames');
  await expect
    .poll(async () => {
      const now = await statusNumber(page, 'frames');
      const grew = now > frames;
      frames = now;
      return grew;
    })
    .toBe(true);

  // Undo load (requirement SAVE-7): the machine as it was just before the load.
  await undo.click();
  times = await loaded(page, 2);
  loads.push(times.load);
  await expectPicture(page, AFTER.d, 'the load is undone');
  await expect(status(page)).toHaveText('The load was undone: the machine and its disks are as they were just before it.');
  // The undoing is a load itself, and can be undone in turn.
  await undo.click();
  await loaded(page, 3);
  await expectPicture(page, AFTER.a, 'the undoing is undone');

  // Each of the three states brings back its own moment, in any order and more than once.
  let count = 3;
  for (const [name, colour] of [
    ['Slot 1', AFTER.b],
    ['Slot 2', AFTER.c],
    ['Quick save', AFTER.a],
    ['Slot 1', AFTER.b],
  ] as const) {
    await page.getByRole('button', { name: `Load ${name}`, exact: true }).click();
    count += 1;
    times = await loaded(page, count);
    loads.push(times.load);
    stored.push(times.stored);
    await expectPicture(page, colour, `${name} is back`);
    await expect(status(page)).toContainText(`${name} is loaded.`);
  }
  // The button kept the focus through all of it.
  await expect(page.getByRole('button', { name: 'Load Slot 1', exact: true })).toBeFocused();

  // The same by shortcut, with the keyboard at the machine (requirement SAVE-1).
  await page.locator('.screen').focus();
  await page.keyboard.press('Control+Alt+KeyS');
  saves.push(await saved(page, 4));
  await expect(status(page)).toHaveText('Quick save made.');
  // Inside the frame of the picture too, where full screen shows it.
  await expect(page.locator('.screen-frame .screen-toast')).toHaveText('Quick save made.');
  await page.keyboard.press('Control+Alt+KeyR');
  times = await loaded(page, count + 1);
  loads.push(times.load);
  await expect(status(page)).toContainText('Quick save is loaded.');
  await page.keyboard.press('Control+Alt+KeyU');
  await loaded(page, count + 2);
  await expect(status(page)).toHaveText('The load was undone: the machine and its disks are as they were just before it.');
  await expect(page.locator('.screen')).toBeFocused();
  // A quick save by shortcut is made with Control and Alt held. Loaded with
  // the mouse, nobody holds them: the machine is told that they went up.
  await press(page, 'KeyB', AFTER.b);
  await quickLoad.click();
  await loaded(page, count + 3);
  await expect.poll(() => pictureColour(page), { message: 'Control and Alt were let go after the load' }).toEqual([...testRomColour({ lastKey: 0xe4 })]);

  // The shortcuts are named where the others are.
  await expect(page.locator('#view-machine')).toContainText(`${MOD}+S saves the machine as it is now (quick save), ${MOD}+R restores the quick save (quick load), ${MOD}+U undoes the last load`);
  await expectBasicAccessibility(page);
  await expectNoSidewaysScroll(page);

  // What the diagnostics say: counts and times, no names.
  await page.goto('app/#/help');
  await page.getByRole('button', { name: 'Refresh' }).click();
  await expect(page.getByRole('textbox', { name: 'Diagnostics text' })).toHaveValue(/Save states: 2 slots, 1 quick saves, 0 resume points \(\d+ bytes\); 0 imported saves waiting for their game; a load can be undone; saves: 4 measured, last [\d.]+ ms, median [\d.]+ ms, slowest [\d.]+ ms \(guide: 300 ms\); loads: \d+ measured/);

  noteTimes(testInfo, 'machine without a disk', saves, loads, stored);
  expect(requests.foreign, 'requests to other addresses').toEqual([]);
  expect(errors).toEqual([]);
});

test('slots survive a reload with their times and pictures, and are renamed, saved over after a question, and deleted', async ({ page, installHooks, coreFacts }) => {
  const errors = watchErrors(page);
  await openMachineWithTestRom(page, installHooks, coreFacts);
  await startMachine(page);
  // The keyboard of the machine has to be up before a key can be seen.
  await expectPicture(page, testRomColour());
  await press(page, 'KeyA', AFTER.a);
  const saveNew = page.getByRole('button', { name: 'Save to a new slot' });
  await saveNew.click();
  await saved(page, 1);
  await expect(saveNew).toBeFocused();
  await press(page, 'KeyB', AFTER.b);
  await saveNew.click();
  await saved(page, 2);

  // A name of the user's own (requirement SAVE-2).
  const name = page.getByRole('textbox', { name: 'Name of Slot 1' });
  await name.fill('  Before   the boss ');
  await name.press('Enter');
  await expect(stateItem(page, 'Before the boss')).toBeVisible();
  await expect(savesPanel(page).locator('.saves-note')).toHaveText('The name was changed.');
  await expect(page.getByRole('textbox', { name: 'Name of Before the boss' })).toBeFocused();
  // An empty name is not taken.
  await page.getByRole('textbox', { name: 'Name of Slot 2' }).fill('   ');
  await page.getByRole('button', { name: 'Rename: Slot 2' }).click();
  await expect(savesPanel(page).locator('.saves-note')).toHaveText('A name cannot be empty.');
  await expect(stateItem(page, 'Slot 2')).toBeVisible();
  const before = await stateRecords(page);
  expect(before.map((record) => [record.kind, record.name, record.owner]).sort()).toEqual([
    ['slot', 'Before the boss', 'machine'],
    ['slot', 'Slot 2', 'machine'],
  ]);

  // After a reload the machine is off, and the slots are there with time and picture.
  await page.reload();
  await expect(page.locator('html[data-app="started"]')).toBeAttached();
  await expect(page.locator('#machine-saves li.state')).toHaveCount(2);
  const first = stateItem(page, 'Before the boss');
  const second = stateItem(page, 'Slot 2');
  await expect(first.locator('time')).toHaveText(/^Saved .*\d/);
  expect(await first.locator('time').getAttribute('datetime')).toBe(before.find((record) => record.name === 'Before the boss')?.createdAt);
  await expect(first.locator('canvas.state-picture')).toHaveAttribute('data-drawn', 'true');
  await expect(second.locator('canvas.state-picture')).toHaveAttribute('data-drawn', 'true');
  await expect(first.getByRole('img', { name: 'The picture of the machine when Before the boss was saved' })).toBeVisible();
  // The pictures are the machine's picture of each moment.
  expect(await smallPicture(first)).toEqual([...AFTER.a]);
  expect(await smallPicture(second)).toEqual([...AFTER.b]);
  await expect(savesPanel(page)).toContainText('Saving needs a machine that is on.');
  await expect(saveNew).toBeDisabled();
  await expectBasicAccessibility(page);
  await expectNoSidewaysScroll(page);

  // A state loads into a machine that is off: Ramona starts the machine it was saved on.
  await page.getByRole('button', { name: 'Load Before the boss', exact: true }).click();
  await expect(page.locator('#machine-status')).toHaveAttribute('data-phase', 'running');
  await expectPicture(page, AFTER.a, 'the slot is back in a machine that was off');
  await loaded(page, 1);
  // There was no machine and no disk to bring back: nothing to undo.
  await expect(page.getByRole('button', { name: 'Undo load', exact: true })).toBeDisabled();
  await page.getByRole('button', { name: 'Load Slot 2', exact: true }).click();
  await expectPicture(page, AFTER.b);
  await expect(page.getByRole('button', { name: 'Undo load', exact: true })).toBeEnabled();

  // Saving over a slot asks first; "Keep it" keeps.
  await press(page, 'KeyC', AFTER.c);
  const savedAt = await second.getAttribute('data-saved');
  await page.getByRole('button', { name: 'Save the machine as it is now over Slot 2' }).click();
  const question = second.locator('.problem[role="alert"]');
  await expect(question).toContainText(/^Save the machine as it is now over Slot 2, saved .*\? The state that is in the slot is replaced\./);
  await expect(question.getByRole('button', { name: 'Keep it' })).toBeFocused();
  await expectBasicAccessibility(page);
  await question.getByRole('button', { name: 'Keep it' }).click();
  await expect(question).toHaveCount(0);
  await expect(page.getByRole('button', { name: 'Save the machine as it is now over Slot 2' })).toBeFocused();
  expect(await second.getAttribute('data-saved')).toBe(savedAt);
  await page.getByRole('button', { name: 'Save the machine as it is now over Slot 2' }).click();
  await question.getByRole('button', { name: 'Save over it' }).click();
  await expect(second).not.toHaveAttribute('data-saved', savedAt ?? '');
  await expect(second.locator('canvas.state-picture')).toHaveAttribute('data-drawn', 'true');
  await expect.poll(() => smallPicture(second)).toEqual([...AFTER.c]);
  expect((await stateRecords(page)).length).toBe(2);

  // The Storage view counts them.
  await page.goto('app/#/storage');
  const kind = page.locator('#view-storage [data-kind="states"]');
  await expect(kind.locator('.storage-line')).toHaveText(/^2 save states \(2 slots, 0 quick saves, 0 resume points\), [\d.]+ KB in all\. The machine as it was before the last load is kept for "Undo load": [\d.]+ KB\.$/);

  // Deleting a slot asks first.
  await page.goto('app/#/machine');
  await page.getByRole('button', { name: 'Delete Before the boss', exact: true }).click();
  const deleting = first.locator('.problem[role="alert"]');
  await expect(deleting).toContainText(/^Delete Before the boss, saved .*\? This cannot be undone\./);
  await expect(deleting.getByRole('button', { name: 'Keep it' })).toBeFocused();
  await deleting.getByRole('button', { name: 'Keep it' }).click();
  await expect(first).toBeVisible();
  await page.getByRole('button', { name: 'Delete Before the boss', exact: true }).click();
  await deleting.getByRole('button', { name: 'Delete it' }).click();
  await expect(first).toHaveCount(0);
  await expect(savesPanel(page).locator('.saves-note')).toHaveText('Before the boss was deleted.');
  expect(await storedCounts(page)).toMatchObject({ states: 1, 'state-data': 1, 'state-pictures': 1 });

  // All of them at once, from the Storage view, after a question.
  await page.goto('app/#/storage');
  await kind.getByRole('button', { name: 'Delete all save states…' }).click();
  await expect(kind.locator('.problem[role="alert"]')).toContainText('Delete every save state from this browser');
  await kind.locator('.problem[role="alert"]').getByRole('button', { name: 'Delete', exact: true }).click();
  await expect(kind.locator('.storage-line')).toHaveText('No save state is stored.');
  await expect(kind).toContainText('All save states were deleted.');
  expect(await storedCounts(page)).toMatchObject({ states: 0, 'state-data': 0, 'state-pictures': 0, 'load-undo': 0 });
  expect(errors).toEqual([]);
});

test('"Continue" brings back the resume point that was written when the page was hidden, put away, switched off or left for another game; "Start from the beginning" does not', async ({ page, installHooks, coreFacts, baseURL }) => {
  const errors = watchErrors(page);
  const requests = watchRequests(page, baseURL);
  await openMachineWithTestRom(page, installHooks, coreFacts);
  await page.goto('app/#/library');
  await addGames(page, [LONE, SAVER]);
  const card = game(page, 'Lone Star');
  // A game that was never left has one way in.
  await expect(card.getByRole('button', { name: 'Play Lone Star' })).toBeVisible();
  await expect(card.getByRole('button', { name: 'Start Lone Star from the beginning' })).toHaveCount(0);
  await card.getByRole('button', { name: 'Play Lone Star' }).click();
  await expect(page.locator('#machine-status')).toHaveAttribute('data-phase', 'running');
  await expectPicture(page, testRomColour());
  await expect(savesPanel(page)).toContainText('Save states of Lone Star.');
  await press(page, 'KeyA', AFTER.a);
  expect(await stateRecords(page)).toEqual([]);

  // The tab goes to the background: the resume point is written at once (PRD section 7.1, point 6).
  const resume = async (): Promise<string | null> => (await stateRecords(page)).find((record) => record.kind === 'resume')?.createdAt ?? null;
  await hidePage(page);
  await expect.poll(resume).not.toBeNull();
  const records = await stateRecords(page);
  expect(records.map((record) => [record.kind, record.name])).toEqual([['resume', '']]);
  // A tablet may end the tab now without another word: the page is loaded anew.
  await page.reload();
  await expect(page.locator('html[data-app="started"]')).toBeAttached();
  await expect(page.locator('#machine-status')).toHaveAttribute('data-phase', 'off');

  // The library offers both ways in (requirement SAVE-3), and says that there is a state.
  await page.goto('app/#/library');
  await expect(card).toHaveAttribute('data-states', '1');
  await expect(card.locator('.game-facts')).toContainText('1 save state');
  await expect(card.locator('.game-facts')).toContainText(/Left on .*\d/);
  const continueButton = card.getByRole('button', { name: 'Continue Lone Star where you left it' });
  const fromStart = card.getByRole('button', { name: 'Start Lone Star from the beginning' });
  await expect(continueButton).toHaveText('Continue');
  await expect(fromStart).toHaveText('Start from the beginning');
  await expect(card.getByRole('button', { name: 'Play Lone Star' })).toHaveCount(0);
  await expect(game(page, 'Saver').getByRole('button', { name: 'Play Saver' })).toBeVisible();
  await expectBasicAccessibility(page);

  // Continue: the machine is back as it was left, with its disk.
  await continueButton.click();
  await expect(page.getByRole('heading', { level: 1 })).toHaveText('Machine');
  await expect(page.locator('#machine-status')).toHaveAttribute('data-phase', 'running');
  await expectPicture(page, AFTER.a, 'the resume point is back');
  await expect(page.locator('.screen')).toBeFocused();
  await expect(page.locator('.drive[data-drive="0"] .drive-disk')).toHaveText('Disk: Lone Star.adf');
  await expect(page.locator('.drive-playing')).toHaveText('Playing: Lone Star');
  await expect(stateItem(page, 'Resume point')).toBeVisible();
  await expect(status(page)).toHaveText('Resume point is loaded.');

  // Start from the beginning: the machine starts anew.
  await page.goto('app/#/library');
  await fromStart.click();
  await expect(page.locator('#machine-status')).toHaveAttribute('data-phase', 'running');
  await expectPicture(page, testRomColour(), 'the game starts from the beginning');
  await expect(page.locator('.drive[data-drive="0"] .drive-disk')).toHaveText('Disk: Lone Star.adf');

  // Switching the machine off leaves the game: the resume point is of that moment.
  await press(page, 'KeyB', AFTER.b);
  let before = await resume();
  await page.getByRole('button', { name: 'Power off' }).click();
  await expect(page.locator('#machine-status')).toHaveAttribute('data-phase', 'off');
  expect(await resume()).not.toBe(before);
  await page.goto('app/#/library');
  await continueButton.click();
  await expectPicture(page, AFTER.b, 'the resume point of the power-off is back');

  // The page is put away (closed, or swapped out): written again.
  await press(page, 'KeyC', AFTER.c);
  before = await resume();
  await page.evaluate(() => window.dispatchEvent(new Event('pagehide')));
  await expect.poll(resume).not.toBe(before);
  await page.reload();
  await expect(page.locator('html[data-app="started"]')).toBeAttached();
  await page.goto('app/#/library');
  await continueButton.click();
  await expectPicture(page, AFTER.c, 'the resume point of the closing is back');

  // Another game is started: the one that was on gets its resume point first.
  await press(page, 'KeyD', AFTER.d);
  before = await resume();
  await page.goto('app/#/library');
  await game(page, 'Saver').getByRole('button', { name: 'Play Saver' }).click();
  await expect(page.locator('.drive[data-drive="0"] .drive-disk')).toHaveText('Disk: Saver.adf');
  await expectPicture(page, testRomColour());
  expect(await resume()).not.toBe(before);
  // And back: the other game ends the same way.
  await page.goto('app/#/library');
  await continueButton.click();
  await expectPicture(page, AFTER.d, 'the resume point of the switch is back');
  await expect(page.locator('.drive[data-drive="0"] .drive-disk')).toHaveText('Disk: Lone Star.adf');
  await page.goto('app/#/library');
  await expect(game(page, 'Saver').getByRole('button', { name: 'Continue Saver where you left it' })).toBeVisible();
  // One resume point per game, however often it was written.
  expect((await stateRecords(page)).map((record) => record.kind)).toEqual(['resume', 'resume']);

  expect(requests.foreign, 'requests to other addresses').toEqual([]);
  expect(errors).toEqual([]);
});

test('a state brings back the tracks its disk had, the library follows, the user is asked before a disk is rewound, and "Undo load" brings the newer disk back', async ({ page, installHooks, coreFacts }, testInfo) => {
  const errors = watchErrors(page);
  // This ROM waits for a disk in DF0 and writes a standard track 0 to it, as a game that saves on its disk would.
  await openMachineWithTestRom(page, installHooks, coreFacts, { diskWrite: 'standard' });
  await page.goto('app/#/library');
  await addGames(page, [SAVER]);
  await page.goto('app/#/machine');
  await startMachine(page);
  await page.getByRole('button', { name: 'Pause', exact: true }).click();
  await expect(page.locator('#machine-status')).toHaveAttribute('data-phase', 'paused');

  // The disk goes in while the machine stands still: nothing is written yet.
  const df0 = page.locator('.drive[data-drive="0"]');
  await page.getByLabel('A disk from the library for DF0').selectOption({ label: 'Disk 1: Saver.adf' });
  await df0.getByRole('button', { name: 'Insert the chosen disk into DF0' }).click();
  await expect(df0.locator('.drive-disk')).toHaveText('Disk: Saver.adf');
  await expect(savesPanel(page)).toContainText('Save states of Saver.');
  await page.getByRole('button', { name: 'Quick save', exact: true }).click();
  const saves = [await saved(page, 1)];
  await expect(df0).toHaveAttribute('data-changed', 'false');

  // The machine runs on and writes: the "game" has saved on its disk, and the library has stored that.
  await page.getByRole('button', { name: 'Resume', exact: true }).click();
  await expect(df0).toHaveAttribute('data-changed', 'true', { timeout: 15_000 });
  await expect(df0).toHaveAttribute('data-unsaved', 'false');
  await expectPicture(page, testRomColour(), 'the program went on after writing');
  expect(await storedCounts(page)).toMatchObject({ 'disk-changes': 1, 'load-undo': 0 });
  await page.getByRole('button', { name: 'Pause', exact: true }).click();
  await expect(page.locator('#machine-status')).toHaveAttribute('data-phase', 'paused');
  const adf = async (): Promise<Buffer> => {
    const [download] = await Promise.all([page.waitForEvent('download'), df0.getByRole('button', { name: 'Download the disk in DF0 as ADF' }).click()]);
    return bytesOf(download);
  };
  const written = Buffer.concat([Buffer.from(testTrackData()), Buffer.from(SAVER.bytes.subarray(TRACK_SIZE))]);
  expect((await adf()).equals(written), 'the disk holds what the machine wrote').toBe(true);

  // Loading the earlier state would rewind the disk: Ramona says so in plain words and asks.
  await page.getByRole('button', { name: 'Quick load', exact: true }).click();
  const question = problem(page);
  await expect(question).toContainText(
    'Loading Quick save rewinds the disk Saver.adf: since this state was saved, the machine has written to it, and what it wrote, saves made inside the game included, would be replaced by the disk as it was then. "Undo load" brings it back once. Load the state?',
  );
  await expect(question.getByRole('button', { name: 'Do not load' })).toBeFocused();
  await expectBasicAccessibility(page);
  await question.getByRole('button', { name: 'Do not load' }).click();
  await expect(question).toBeHidden();
  // Nothing happened.
  await expect(df0).toHaveAttribute('data-changed', 'true');
  expect(await storedCounts(page)).toMatchObject({ 'disk-changes': 1, 'load-undo': 0 });
  await expect(status(page)).toHaveAttribute('data-loads', '0');

  // By shortcut the question is shown in the picture's frame, and the same shortcut once more is the yes.
  await page.locator('.screen').focus();
  await page.keyboard.press('Control+Alt+KeyR');
  // Hidden, it still has the words of the question before.
  await expect(page.locator('.screen-toast')).toBeVisible();
  await expect(page.locator('.screen-toast')).toContainText('Loading Quick save rewinds the disk Saver.adf');
  await expect(page.locator('.screen-toast')).toContainText(`${MOD}+R once more loads it.`);
  await expect(page.locator('.screen')).toBeFocused();
  await expect(status(page)).toHaveAttribute('data-loads', '0');
  await page.keyboard.press('Control+Alt+KeyR');
  const first = await loaded(page, 1);
  await expect(status(page)).toHaveText(
    `Quick save is loaded. Saver.adf is as it was at that moment: 1 track of what was stored for it changed. "Undo load" (${MOD}+U) brings back the machine and the disks as they were before.`,
  );
  // The rule: the tracks the state carries are the truth for the disk, in the machine and in the library.
  await expect(df0).toHaveAttribute('data-changed', 'false');
  expect(await storedCounts(page)).toMatchObject({ 'disk-changes': 0, 'disk-changes-meta': 0, 'load-undo': 1 });
  expect((await adf()).equals(Buffer.from(SAVER.bytes)), 'the disk in the machine is the imported image again').toBe(true);
  await expect(page.locator('#machine-status')).toHaveAttribute('data-phase', 'paused');

  // What was replaced is not lost: "Undo load" brings the machine and the disk back.
  await page.getByRole('button', { name: 'Undo load', exact: true }).click();
  const second = await loaded(page, 2);
  await expect(status(page)).toHaveText('The load was undone: the machine and its disks are as they were just before it.');
  await expect(df0).toHaveAttribute('data-changed', 'true');
  expect(await storedCounts(page)).toMatchObject({ 'disk-changes': 1, 'disk-changes-meta': 1, 'load-undo': 1 });
  expect((await adf()).equals(written), 'the disk holds what the machine wrote again').toBe(true);
  await expectPicture(page, testRomColour());

  // The undoing can be undone, and what the machine writes after a load is stored like anything else it writes.
  await page.getByRole('button', { name: 'Undo load', exact: true }).click();
  await loaded(page, 3);
  await expect(df0).toHaveAttribute('data-changed', 'false');
  expect(await storedCounts(page)).toMatchObject({ 'disk-changes': 0 });
  await page.getByRole('button', { name: 'Resume', exact: true }).click();
  await expect(df0).toHaveAttribute('data-changed', 'true', { timeout: 15_000 });
  await expect(df0).toHaveAttribute('data-unsaved', 'false');
  expect(await storedCounts(page)).toMatchObject({ 'disk-changes': 1 });

  // A state saved now carries the written track: loading it changes nothing and asks nothing.
  await page.getByRole('button', { name: 'Save to a new slot' }).click();
  saves.push(await saved(page, 2));
  await page.getByRole('button', { name: 'Load Slot 1', exact: true }).click();
  const third = await loaded(page, 4);
  await expect(status(page)).toHaveText(`Slot 1 is loaded. "Undo load" (${MOD}+U) brings back the machine and the disks as they were before.`);
  await expect(df0).toHaveAttribute('data-changed', 'true');

  // The game's card in the library says the same.
  await page.goto('app/#/library');
  const card = await openDetails(page, 'Saver');
  await expect(card.locator('li.game-disk .game-disk-facts')).toContainText('The machine has written to this disk: 1 track differs from the imported image.');
  await expect(card.locator('.game-saves')).toHaveText('2 save states, 1 disk the machine has written to.');

  noteTimes(testInfo, 'machine with a disk whose track was written', saves, [first.load, second.load, third.load], [first.stored, second.stored, third.stored]);
  expect(errors).toEqual([]);
});

test('a state whose Kickstart or disk is not stored any more is not loaded, and the message names what is missing and how to bring it back', async ({ page, installHooks, coreFacts }) => {
  const errors = watchErrors(page);
  await openMachineWithTestRom(page, installHooks, coreFacts);
  const machine = coreFacts.machines.machines.find((entry) => entry.id === 'a500');
  const rom = coreFacts.table.find((entry) => entry.id === machine?.preferred[0]);
  if (rom === undefined) throw new Error('the core lists no Kickstart for the Amiga 500');
  const { storedZip } = await import('../zip.ts');
  const program = diskBytes(42);
  await page.goto('app/#/library');
  await addGames(page, [{ name: 'Twin Quest.zip', bytes: storedZip([{ name: 'data.adf', data: diskBytes(41) }, { name: 'program.adf', data: program }]) }]);
  const card = game(page, 'Twin Quest');
  await card.getByRole('button', { name: 'Play Twin Quest' }).click();
  await expectPicture(page, testRomColour());
  await press(page, 'KeyA', AFTER.a);
  // The second disk goes into the drive, and the game is left that way.
  const df0 = page.locator('.drive[data-drive="0"]');
  await df0.getByRole('button', { name: 'Put disk 2, program.adf, into DF0' }).click();
  await expect(df0.locator('.drive-disk')).toHaveText('Disk: program.adf');
  await page.getByRole('button', { name: 'Save to a new slot' }).click();
  await saved(page, 1);
  await page.getByRole('button', { name: 'Power off' }).click();
  await expect(page.locator('#machine-status')).toHaveAttribute('data-phase', 'off');

  // The Kickstart is deleted.
  await page.goto('app/#/storage');
  const roms = page.locator('#view-storage [data-kind="roms"]');
  await roms.getByRole('button', { name: 'Delete all ROMs…' }).click();
  await roms.locator('.problem[role="alert"]').getByRole('button', { name: 'Delete', exact: true }).click();
  await expect(roms.locator('.storage-line')).toHaveText('No ROM is stored.');

  const nothing = 'Nothing was loaded: the machine and its disks are as they were.';
  await page.goto('app/#/library');
  await card.getByRole('button', { name: 'Continue Twin Quest where you left it' }).click();
  await expect(page.getByRole('heading', { level: 1 })).toHaveText('Machine');
  await expect(problem(page).locator('p').first()).toHaveText(
    `Resume point cannot be loaded: it was saved on ${rom.name}, and that Kickstart is not stored in this browser. Add the file again on the ROMs view, then load the state. ${nothing}`,
  );
  await expect(problem(page).getByRole('link', { name: 'Open the ROMs view' })).toHaveAttribute('href', '#/roms');
  await expect(page.locator('#machine-status')).toHaveAttribute('data-phase', 'off');
  // The same from the list of states.
  await page.getByRole('button', { name: 'Load Slot 1', exact: true }).click();
  await expect(problem(page).locator('p').first()).toContainText(`Slot 1 cannot be loaded: it was saved on ${rom.name}, and that Kickstart is not stored in this browser.`);
  await expect(page.locator('#machine-status')).toHaveAttribute('data-phase', 'off');
  await expectBasicAccessibility(page);

  // The Kickstart is added again; now the disk goes: it becomes a game of its own, and that game is removed.
  await openMachineWithTestRom(page, installHooks, coreFacts);
  await page.goto('app/#/library');
  await (await openDetails(page, 'Twin Quest')).getByRole('button', { name: 'Make program.adf a game of its own' }).click();
  const split = await openDetails(page, 'program');
  await split.getByRole('button', { name: 'Remove program…' }).click();
  await split.locator('.problem[role="alert"]').last().getByRole('button', { name: 'Remove it', exact: true }).click();
  await expect(game(page, 'program')).toHaveCount(0);

  await card.getByRole('button', { name: 'Continue Twin Quest where you left it' }).click();
  await expect(problem(page).locator('p').first()).toHaveText(
    `Resume point cannot be loaded: it needs the disk program.adf in DF0, a disk of Twin Quest, and that disk image is not in the library. Import the same disk image again on the Library view, then load the state. ${nothing}`,
  );
  await expect(problem(page).getByRole('link', { name: 'Open the Library view' })).toHaveAttribute('href', '#/library');
  await expect(page.locator('#machine-status')).toHaveAttribute('data-phase', 'off');
  await expect(df0.locator('.drive-disk')).toHaveText('No disk in the drive.');

  // The same disk image is imported again, under another name: the state finds it by its checksum.
  await page.goto('app/#/library');
  await addGames(page, [{ name: 'Second disk.adf', bytes: program }]);
  await card.getByRole('button', { name: 'Continue Twin Quest where you left it' }).click();
  await expect(page.locator('#machine-status')).toHaveAttribute('data-phase', 'running');
  await expectPicture(page, AFTER.a, 'the resume point is back');
  await expect(df0.locator('.drive-disk')).toHaveText('Disk: Second disk.adf');
  await expect(problem(page)).toBeHidden();
  expect(errors).toEqual([]);
});

test('"Undo load" does not touch the game that is on when the load was in another one', async ({ page, installHooks, coreFacts }) => {
  const errors = watchErrors(page);
  await openMachineWithTestRom(page, installHooks, coreFacts);
  await page.goto('app/#/library');
  await addGames(page, [LONE, SAVER]);
  const undo = page.locator('#machine-undo-load');

  // A load in Lone Star.
  await game(page, 'Lone Star').getByRole('button', { name: 'Play Lone Star' }).click();
  await expectPicture(page, testRomColour());
  await press(page, 'KeyA', AFTER.a);
  await page.getByRole('button', { name: 'Quick save', exact: true }).click();
  await saved(page, 1);
  await press(page, 'KeyB', AFTER.b);
  await page.getByRole('button', { name: 'Quick load', exact: true }).click();
  await loaded(page, 1);
  await expectPicture(page, AFTER.a);
  await expect(undo).toBeEnabled();

  // Another game is on: neither the button nor the shortcut brings the machine of Lone Star into it.
  await page.goto('app/#/library');
  await game(page, 'Saver').getByRole('button', { name: 'Play Saver' }).click();
  await expectPicture(page, testRomColour());
  await press(page, 'KeyC', AFTER.c);
  await expect(undo).toBeDisabled();
  await page.locator('.screen').focus();
  await page.keyboard.press('Control+Alt+KeyU');
  await expect(status(page)).toHaveText('The last load was in Lone Star. Nothing was undone: to undo it, power off first.');
  // Saver goes on. (The keys of the shortcut itself reach the machine too.)
  await press(page, 'KeyD', AFTER.d);
  await expect(status(page)).toHaveAttribute('data-loads', '1');
  await expect(savesPanel(page)).toContainText('Save states of Saver.');

  // With the machine off, the load can still be undone: Lone Star is as it was before it.
  await page.getByRole('button', { name: 'Power off' }).click();
  await expect(page.locator('#machine-status')).toHaveAttribute('data-phase', 'off');
  await undo.click();
  await loaded(page, 2);
  await expectPicture(page, AFTER.b, 'Lone Star is as it was before the load');
  await expect(savesPanel(page)).toContainText('Save states of Lone Star.');
  expect(errors).toEqual([]);
});

test('a damaged state and a state of a newer format are refused in plain words, and the machine keeps running', async ({ page, installHooks, coreFacts }) => {
  const errors = watchErrors(page);
  await openMachineWithTestRom(page, installHooks, coreFacts);
  await startMachine(page);
  await expectPicture(page, testRomColour());
  await press(page, 'KeyA', AFTER.a);
  const saveNew = page.getByRole('button', { name: 'Save to a new slot' });
  await saveNew.click();
  await saved(page, 1);
  await saveNew.click();
  await saved(page, 2);
  await saveNew.click();
  await saved(page, 3);
  await press(page, 'KeyB', AFTER.b);

  // The stored bytes are changed behind the app's back: one state gets a
  // wrong byte, one gets a later version number with a checksum that fits,
  // and one loses its bytes altogether.
  await page.evaluate(
    () =>
      new Promise<void>((resolve, reject) => {
        const crc32 = (data: Uint8Array): number => {
          let crc = 0xffffffff;
          for (const byte of data) {
            crc ^= byte;
            for (let bit = 0; bit < 8; bit += 1) crc = crc & 1 ? (crc >>> 1) ^ 0xedb88320 : crc >>> 1;
          }
          return (crc ^ 0xffffffff) >>> 0;
        };
        const opening = indexedDB.open('ramona');
        opening.onerror = () => reject(opening.error ?? new Error('the database did not open'));
        opening.onsuccess = () => {
          const database = opening.result;
          const transaction = database.transaction(['states', 'state-data'], 'readwrite');
          const data = transaction.objectStore('state-data');
          const list = transaction.objectStore('states').getAll();
          list.onsuccess = () => {
            for (const record of list.result as { id: string; name: string }[]) {
              if (record.name === 'Slot 3') {
                data.delete(record.id);
                continue;
              }
              const reading = data.get(record.id);
              reading.onsuccess = () => {
                const bytes = new Uint8Array(reading.result as ArrayBuffer);
                const view = new DataView(bytes.buffer);
                if (record.name === 'Slot 1') {
                  bytes[bytes.length >> 1] = (bytes[bytes.length >> 1] ?? 0) ^ 0x01;
                } else {
                  // The version of the format is the 32-bit number at offset 8; the last four bytes are the CRC-32 of the rest.
                  view.setUint32(8, view.getUint32(8, true) + 1, true);
                  view.setUint32(bytes.length - 4, crc32(bytes.subarray(0, bytes.length - 4)), true);
                }
                data.put(bytes.buffer, record.id);
              };
            }
          };
          transaction.oncomplete = () => {
            database.close();
            resolve();
          };
          transaction.onerror = () => reject(transaction.error ?? new Error('the records were not written'));
        };
      }),
  );

  const nothing = 'Nothing was loaded: the machine and its disks are as they were.';
  const runsOn = async (): Promise<void> => {
    await expect(page.locator('#machine-status')).toHaveAttribute('data-phase', 'running');
    await expect(status(page)).toHaveAttribute('data-activity', 'idle');
    expect(await pictureColour(page)).toEqual([...AFTER.b]);
    const frames = await statusNumber(page, 'frames');
    await expect.poll(() => statusNumber(page, 'frames')).toBeGreaterThan(frames);
    expect(await pictureColour(page)).toEqual([...AFTER.b]);
  };

  await page.getByRole('button', { name: 'Load Slot 1', exact: true }).click();
  await expect(problem(page).locator('p').first()).toHaveText(`Slot 1 cannot be loaded: its data is damaged. Ramona checks a state completely before it loads any of it. ${nothing}`);
  await runsOn();
  await page.getByRole('button', { name: 'Load Slot 2', exact: true }).click();
  await expect(problem(page).locator('p').first()).toHaveText(`Slot 2 cannot be loaded: it was saved by a newer version of Ramona than this one. Update Ramona, then load it again. ${nothing}`);
  await runsOn();
  await page.getByRole('button', { name: 'Load Slot 3', exact: true }).click();
  await expect(problem(page).locator('p').first()).toHaveText(`Slot 3 cannot be loaded: it is no longer in this browser’s storage. ${nothing}`);
  await runsOn();
  // No load happened, and there is nothing to undo.
  await expect(status(page)).toHaveAttribute('data-loads', '0');
  await expect(page.getByRole('button', { name: 'Undo load', exact: true })).toBeDisabled();
  // Inside the frame as well.
  await expect(page.locator('.screen-toast')).toContainText('Slot 3 cannot be loaded');
  await expectBasicAccessibility(page);
  expect(errors).toEqual([]);
});

/** Whether `part` occurs anywhere in `whole`. */
function holds(whole: Buffer, part: Uint8Array): boolean {
  return whole.indexOf(Buffer.from(part.buffer, part.byteOffset, part.length)) !== -1;
}

/** A piece of every track of a disk image: enough to find the image, or any track of it, in a file. */
function tracePieces(image: Uint8Array): Uint8Array[] {
  const pieces: Uint8Array[] = [];
  for (let track = 0; track < DISK_SIZE / TRACK_SIZE; track += 1) pieces.push(image.subarray(track * TRACK_SIZE + 512, track * TRACK_SIZE + 512 + 48));
  return pieces;
}

async function sha256(bytes: Uint8Array): Promise<string> {
  const { createHash } = await import('node:crypto');
  return createHash('sha256').update(bytes).digest('hex');
}

async function importSavesFile(page: Page, name: string, bytes: Buffer): Promise<Locator> {
  await page.locator('input[data-picker="saves-file"]').setInputFiles({ name, mimeType: 'application/zip', buffer: bytes });
  const report = page.locator('#storage-saves .saves-report');
  await expect(report).toBeVisible();
  return report;
}

test('saves are exported to one file that holds no ROM and no game image, and imported: nothing twice, both kept where they differ, and saves wait for a game that is not there', async ({ page, installHooks, coreFacts, baseURL }) => {
  test.setTimeout(120_000);
  const errors = watchErrors(page);
  const requests = watchRequests(page, baseURL);
  // The ROM writes a standard track 0 to the disk it finds in DF0 when it starts: a game that saves on its disk.
  await openMachineWithTestRom(page, installHooks, coreFacts, { diskWrite: 'standard' });
  const rom = testRom({ diskWrite: 'standard' });
  await page.goto('app/#/library');
  await addGames(page, [LONE, ALMOST_1, PAIR_2]);
  await (await openDetails(page, 'Lone Star')).getByRole('button', { name: 'Add a blank disk' }).click();
  await expect(game(page, 'Lone Star').locator('li.game-disk')).toHaveCount(2);

  const df0 = page.locator('.drive[data-drive="0"]');
  const written = async (): Promise<void> => {
    await expect(df0).toHaveAttribute('data-changed', 'true', { timeout: 15_000 });
    await expect(df0).toHaveAttribute('data-unsaved', 'false');
    await expectPicture(page, testRomColour());
  };
  const records = async (): Promise<number> => (await stateRecords(page)).length;

  // Lone Star: a quick save with the game disk in the drive, then a slot and the resume point with the save disk there.
  await game(page, 'Lone Star').getByRole('button', { name: 'Play Lone Star' }).click();
  await written();
  await press(page, 'KeyA', AFTER.a);
  await page.getByRole('button', { name: 'Quick save', exact: true }).click();
  await expect(status(page)).toHaveText('Quick save made.');
  await df0.getByRole('button', { name: 'Put disk 2, Save disk.adf, into DF0' }).click();
  await expect(df0.locator('.drive-disk')).toHaveText('Disk: Save disk.adf');
  await expect(df0).toHaveAttribute('data-changed', 'false');
  await page.getByRole('button', { name: 'Power cycle' }).click();
  await written();
  await press(page, 'KeyB', AFTER.b);
  await page.getByRole('button', { name: 'Save to a new slot' }).click();
  await expect(status(page)).toHaveText('Saved to Slot 1.');
  await page.getByRole('button', { name: 'Power off' }).click();
  await expect(page.locator('#machine-status')).toHaveAttribute('data-phase', 'off');
  await expect.poll(records).toBe(3);

  // Pair: a slot and the resume point.
  await page.goto('app/#/library');
  await game(page, 'Pair').getByRole('button', { name: 'Play Pair' }).click();
  await expect(df0.locator('.drive-disk')).toHaveText('Disk: Pair (Disk 1 of 2).adf');
  await written();
  await press(page, 'KeyC', AFTER.c);
  await page.getByRole('button', { name: 'Save to a new slot' }).click();
  await expect(status(page)).toHaveText('Saved to Slot 1.');
  await page.getByRole('button', { name: 'Power off' }).click();
  await expect(page.locator('#machine-status')).toHaveAttribute('data-phase', 'off');
  await expect.poll(records).toBe(5);
  const before = await storedCounts(page);

  // Everything in one file (requirement DATA-4).
  await page.goto('app/#/storage');
  const panel = page.locator('#storage-saves');
  await expect(panel).toContainText('It holds no Kickstart and no disk image that you imported.');
  await expect(panel.getByRole('link', { name: 'How the file of saves is built' })).toHaveAttribute('href', '#/help/saves-format');
  await expectBasicAccessibility(page);
  await expectNoSidewaysScroll(page);
  const [download] = await Promise.all([page.waitForEvent('download'), page.locator('#export-saves').click()]);
  expect(download.suggestedFilename()).toMatch(/^ramona-saves-\d{4}-\d{2}-\d{2}\.zip$/);
  await expect(panel.locator('.saves-result')).toHaveText(`${download.suggestedFilename()} was handed to the browser as a download: 5 save states and what was written to 3 disks.`);
  const all = await bytesOf(download);

  // No ROM and no imported image is in it, in whole or in part: no piece of any track of any image, and no piece of the ROM's program.
  for (const file of [LONE, ALMOST_1, PAIR_2]) {
    // (The first track of Pair is, but for two sectors, what the machine writes. The save disk and the states hold that.)
    const found = tracePieces(file.bytes).filter((piece, track) => (file !== ALMOST_1 || track > 0) && holds(all, piece)).length;
    expect(found, `tracks of ${file.name} in the file of saves`).toBe(0);
  }
  for (const at of [0, 64, 128, 192]) {
    const piece = rom.subarray(at, at + 64);
    expect(piece.some((byte) => byte !== 0)).toBe(true);
    expect(holds(all, piece), `the ROM's bytes from ${at} in the file of saves`).toBe(false);
  }
  // It is far smaller than one disk image for each of the three disks it speaks of.
  expect(all.length).toBeLessThan(DISK_SIZE + 200 * 1024);

  // What is in it: read by the app's own strict reader, here in the test.
  const file = readSavesFile(new Uint8Array(all));
  expect(file.games.map((entry) => entry.title).sort()).toEqual(['Lone Star', 'Pair']);
  const lone = file.games.find((entry) => entry.title === 'Lone Star');
  const pair = file.games.find((entry) => entry.title === 'Pair');
  if (lone === undefined || pair === undefined) throw new Error('a game is missing in the file');
  expect(lone.states.map((state) => state.kind).sort()).toEqual(['quick', 'resume', 'slot']);
  expect(pair.states.map((state) => state.kind).sort()).toEqual(['resume', 'slot']);
  expect(lone.states.every((state) => state.picture !== null && state.data.length > 0)).toBe(true);
  // The game disk: known by the checksum of the imported image, with the one track that was written.
  const loneDisk = lone.disks.find((disk) => disk.kind === 'image');
  expect(loneDisk?.sha256).toBe(await sha256(LONE.bytes));
  expect(loneDisk?.tracks.map((track) => [track.track, track.form, track.known])).toEqual([[0, 'sectors', 0x7ff]]);
  expect(Buffer.from(loneDisk?.tracks[0]?.data ?? []).equals(Buffer.from(testTrackData()))).toBe(true);
  expect(pair.disks.filter((disk) => disk.tracks.length > 0).map((disk) => disk.sha256)).toEqual([await sha256(ALMOST_1.bytes)]);
  // Of Pair's first disk only two sectors changed, and no more of the disk is in the file (decision D58).
  const pairDisk = pair.disks.find((disk) => disk.tracks.length > 0);
  expect(pairDisk?.tracks.map((track) => [track.track, track.form, track.known])).toEqual([[0, 'sectors', (1 << 2) | (1 << 10)]]);
  const pairTracks = readStoredZip(new Uint8Array(all), () => 64 * 1024 * 1024).find((entry) => entry.name.includes('Pair') && entry.name.endsWith('.tracks'));
  expect(pairTracks?.data.length).toBe(16 + 12 + 2 * SECTOR_BYTES);
  // The save disk: a whole, ordinary disk image (requirement DATA-8).
  const entries = readStoredZip(new Uint8Array(all), () => 64 * 1024 * 1024);
  const adfs = entries.filter((entry) => entry.name.endsWith('.adf'));
  expect(adfs.length).toBe(1);
  const saveDisk = Buffer.concat([Buffer.from(testTrackData()), Buffer.alloc(DISK_SIZE - TRACK_SIZE)]);
  expect(adfs[0]?.name).toMatch(/Save disk\.adf$/);
  expect(Buffer.from(adfs[0]?.data ?? []).equals(saveDisk)).toBe(true);
  expect(entries.some((entry) => entry.name === 'ramona-saves.json')).toBe(true);
  expect(entries.filter((entry) => entry.name.endsWith('.png')).length).toBe(5);

  // One game's saves, from its details (requirement DATA-4).
  await page.goto('app/#/library');
  const pairCard = await openDetails(page, 'Pair');
  await expect(pairCard.locator('.game-saves')).toHaveText('2 save states, 1 disk the machine has written to.');
  const [pairDownload] = await Promise.all([page.waitForEvent('download'), pairCard.getByRole('button', { name: 'Export the saves of Pair' }).click()]);
  expect(pairDownload.suggestedFilename()).toMatch(/^ramona-saves-Pair-\d{4}-\d{2}-\d{2}\.zip$/);
  const onlyPair = await bytesOf(pairDownload);
  const pairFile = readSavesFile(new Uint8Array(onlyPair));
  expect(pairFile.games.map((entry) => entry.title)).toEqual(['Pair']);
  expect(pairFile.games[0]?.states.length).toBe(2);
  expect(tracePieces(ALMOST_1.bytes).some((piece, track) => track > 0 && holds(onlyPair, piece))).toBe(false);
  expect(tracePieces(LONE.bytes).some((piece) => holds(onlyPair, piece))).toBe(false);

  // Imported into the library it came from: everything is here already, and nothing is there twice (requirement DATA-5).
  await page.goto('app/#/storage');
  let report = await importSavesFile(page, 'saves.zip', all);
  await expect(report.locator('.saves-report-states')).toHaveText('0 save states added, 5 already here.');
  await expect(report.locator('.saves-report-disks')).toHaveText('What was written to 0 disks added, 3 already here.');
  await expect(report.locator('.saves-report-missing')).toHaveCount(0);
  expect(await storedCounts(page)).toEqual(before);
  await expect(panel.locator('.saves-waiting')).toBeHidden();

  // Pair is played on: its resume point is another one now. Both are kept, and the one from the file is marked.
  await page.goto('app/#/library');
  await game(page, 'Pair').getByRole('button', { name: 'Continue Pair where you left it' }).click();
  await expectPicture(page, AFTER.c, 'the resume point of Pair is back');
  await press(page, 'KeyD', AFTER.d);
  await page.getByRole('button', { name: 'Power off' }).click();
  await expect(page.locator('#machine-status')).toHaveAttribute('data-phase', 'off');
  await page.goto('app/#/storage');
  report = await importSavesFile(page, 'saves.zip', all);
  await expect(report.locator('.saves-report-states')).toHaveText('0 save states added, 1 kept beside a state that was there, marked as imported, 4 already here.');
  await expect(report.locator('.saves-report-disks')).toHaveText('What was written to 0 disks added, 3 already here.');
  let stored = await stateRecords(page);
  expect(stored.length).toBe(6);
  expect(stored.filter((record) => record.imported).map((record) => [record.kind, record.name])).toEqual([['slot', 'Resume point']]);
  // Once more: the one that was kept beside is not kept a second time.
  report = await importSavesFile(page, 'saves.zip', all);
  await expect(report.locator('.saves-report-states')).toHaveText('0 save states added, 5 already here.');
  expect((await stateRecords(page)).length).toBe(6);
  await page.goto('app/#/machine');
  await expect(savesPanel(page)).toContainText('Save states of Pair.');
  await expect(savesPanel(page).locator('li.state[data-kind="slot"]').filter({ hasText: 'Imported from a file of saves.' })).toHaveCount(1);

  // The library is emptied: states, what was written, games.
  await page.goto('app/#/storage');
  for (const [kind, label] of [
    ['states', 'Delete all save states…'],
    ['changes', 'Delete everything games wrote…'],
    ['games', 'Delete all games…'],
  ] as const) {
    const box = page.locator(`#view-storage [data-kind="${kind}"]`);
    await box.getByRole('button', { name: label }).click();
    await box.locator('.problem[role="alert"]').getByRole('button', { name: 'Delete', exact: true }).click();
    await expect(box.getByRole('button', { name: label })).toBeDisabled();
  }
  expect(await storedCounts(page)).toMatchObject({ games: 0, 'disk-data': 0, 'disk-changes': 0, 'disk-changes-meta': 0, states: 0, 'state-data': 0, 'state-pictures': 0, 'waiting-saves': 0 });

  // Imported into the empty library: nothing is lost and nothing is guessed. The saves wait for their games.
  report = await importSavesFile(page, 'saves.zip', all);
  await expect(report.locator('.saves-report-states')).toHaveText('0 save states added, 5 waiting for their game.');
  await expect(report.locator('.saves-report-disks')).toHaveText('What was written to 0 disks added, 3 waiting for their game.');
  expect((await report.locator('.saves-report-missing li').allTextContents()).sort()).toEqual(['Lone Star', 'Pair']);
  const waiting = panel.locator('.saves-waiting');
  await expect(waiting).toHaveAttribute('data-count', '8');
  await expect(waiting).toContainText('5 save states and what was written to 3 disks came from a file of saves and belong to games that are not in the library.');
  expect((await waiting.locator('li').allTextContents()).sort()).toEqual(['Lone Star: 5 items', 'Pair: 3 items']);
  await expect(page.locator('#view-storage [data-kind="states"] .storage-line')).toContainText('5 of them wait for a game that is not in the library.');
  await expectBasicAccessibility(page);
  // They are stored, not just remembered by the page.
  await page.reload();
  await expect(page.locator('html[data-app="started"]')).toBeAttached();
  await expect(waiting).toHaveAttribute('data-count', '8');
  await page.goto('app/#/library');
  await expect(page.locator('#view-library').getByRole('heading', { name: 'No games yet' })).toBeVisible();

  // The game is imported again, under another file name: its saves find it by the checksum of its image.
  await addGames(page, [{ name: 'A star alone.adf', bytes: LONE.bytes }]);
  const again = game(page, 'A star alone');
  await expect(again).toHaveAttribute('data-states', '3');
  await expect(again.getByRole('button', { name: 'Continue A star alone where you left it' })).toBeVisible();
  const details = await openDetails(page, 'A star alone');
  await expect(details.locator('li.game-disk .game-disk-name')).toHaveText(['Disk 1: A star alone.adf', 'Disk 2: Save disk.adf']);
  await expect(details.locator('li.game-disk').first().locator('.game-disk-facts')).toContainText('The machine has written to this disk: 1 track differs from the imported image.');
  const [first] = await Promise.all([page.waitForEvent('download'), details.getByRole('button', { name: 'Download A star alone.adf as ADF' }).click()]);
  expect((await bytesOf(first)).equals(Buffer.concat([Buffer.from(testTrackData()), Buffer.from(LONE.bytes.subarray(TRACK_SIZE))]))).toBe(true);
  const [second] = await Promise.all([page.waitForEvent('download'), details.getByRole('button', { name: 'Download Save disk.adf as ADF' }).click()]);
  expect((await bytesOf(second)).equals(saveDisk)).toBe(true);
  stored = await stateRecords(page);
  expect(stored.map((record) => record.kind).sort()).toEqual(['quick', 'resume', 'resume', 'slot', 'slot']);

  // And they work: the resume point comes back with the save disk in the drive, and the quick save
  // with the game disk. No question is asked: the disks are as the states knew them.
  await again.getByRole('button', { name: 'Continue A star alone where you left it' }).click();
  await expect(page.locator('#machine-status')).toHaveAttribute('data-phase', 'running');
  await expectPicture(page, AFTER.b, 'the imported resume point is back');
  await expect(df0.locator('.drive-disk')).toHaveText('Disk: Save disk.adf');
  await expect(problem(page)).toBeHidden();
  await page.getByRole('button', { name: 'Quick load', exact: true }).click();
  await expectPicture(page, AFTER.a, 'the imported quick save is back');
  await expect(df0.locator('.drive-disk')).toHaveText('Disk: A star alone.adf');
  await expect(problem(page)).toBeHidden();
  await page.getByRole('button', { name: 'Power off' }).click();
  await expect(page.locator('#machine-status')).toHaveAttribute('data-phase', 'off');

  // The other game still waits, until it comes.
  await page.goto('app/#/storage');
  await expect(waiting).toHaveAttribute('data-count', '3');
  await expect(waiting.locator('li')).toHaveText(['Pair: 3 items']);
  await page.goto('app/#/library');
  await addGames(page, [ALMOST_1, PAIR_2]);
  await expect(game(page, 'Pair')).toHaveAttribute('data-states', '2');
  const pairDetails = await openDetails(page, 'Pair');
  await expect(pairDetails.locator('.game-saves')).toHaveText('2 save states, 1 disk the machine has written to.');
  // The file had two sectors of the track; the others came from the image when the game did.
  const [whole] = await Promise.all([page.waitForEvent('download'), pairDetails.getByRole('button', { name: `Download ${ALMOST_1.name} as ADF` }).click()]);
  expect((await bytesOf(whole)).equals(Buffer.concat([Buffer.from(testTrackData()), Buffer.from(ALMOST_1.bytes.subarray(TRACK_SIZE))]))).toBe(true);
  // And its states know the disk as it is: the game goes on without a question.
  await game(page, 'Pair').getByRole('button', { name: 'Continue Pair where you left it' }).click();
  await expectPicture(page, AFTER.c, 'the imported resume point of Pair is back');
  await expect(problem(page)).toBeHidden();
  await page.getByRole('button', { name: 'Power off' }).click();
  await expect(page.locator('#machine-status')).toHaveAttribute('data-phase', 'off');
  await page.goto('app/#/storage');
  await expect(waiting).toBeHidden();
  expect(await storedCounts(page)).toMatchObject({ 'waiting-saves': 0, states: 5, 'disk-changes': 3 });

  // A file that is not a file of saves, and one that was cut short, change nothing and say so.
  const countsBefore = await storedCounts(page);
  await page.locator('input[data-picker="saves-file"]').setInputFiles({ name: 'cut.zip', mimeType: 'application/zip', buffer: all.subarray(0, all.length - 700) });
  await expect(panel.locator('.problem[role="alert"]').first()).toContainText('Nothing was imported.');
  await page.locator('input[data-picker="saves-file"]').setInputFiles({ name: 'other.zip', mimeType: 'application/zip', buffer: Buffer.from(diskBytes(5).subarray(0, 5000)) });
  await expect(panel.locator('.problem[role="alert"]').first()).toContainText('Nothing was imported. This is not a file that Ramona wrote, or it is damaged');
  expect(await storedCounts(page)).toEqual(countsBefore);

  expect(requests.foreign, 'requests to other addresses').toEqual([]);
  expect(errors).toEqual([]);
});

test('a save disk that was kept when its game was removed returns with the game, and its states work', async ({ page, installHooks, coreFacts }) => {
  test.setTimeout(120_000);
  const errors = watchErrors(page);
  await openMachineWithTestRom(page, installHooks, coreFacts, { diskWrite: 'standard' });
  await page.goto('app/#/library');
  await addGames(page, [LONE]);
  await (await openDetails(page, 'Lone Star')).getByRole('button', { name: 'Add a blank disk' }).click();
  await expect(game(page, 'Lone Star').locator('li.game-disk')).toHaveCount(2);

  // The machine writes to the save disk, and the resume point has it in the drive.
  const df0 = page.locator('.drive[data-drive="0"]');
  await game(page, 'Lone Star').getByRole('button', { name: 'Play Lone Star' }).click();
  await expect(df0).toHaveAttribute('data-changed', 'true', { timeout: 15_000 });
  await df0.getByRole('button', { name: 'Put disk 2, Save disk.adf, into DF0' }).click();
  await expect(df0.locator('.drive-disk')).toHaveText('Disk: Save disk.adf');
  await page.getByRole('button', { name: 'Power cycle' }).click();
  await expect(df0).toHaveAttribute('data-changed', 'true', { timeout: 15_000 });
  await expect(df0).toHaveAttribute('data-unsaved', 'false');
  await expectPicture(page, testRomColour());
  await press(page, 'KeyB', AFTER.b);
  await page.getByRole('button', { name: 'Power off' }).click();
  await expect(page.locator('#machine-status')).toHaveAttribute('data-phase', 'off');
  await expect.poll(async () => (await stateRecords(page)).length).toBe(1);

  const waiting = page.locator('#storage-saves .saves-waiting');
  const backWithItsDisk = async (): Promise<void> => {
    await page.goto('app/#/storage');
    await expect(waiting).toHaveAttribute('data-count', '1');
    await expect(waiting).toContainText('1 save disk was kept when its game was removed. It returns to the game when you import its disk images again.');
    await page.goto('app/#/library');
    await page.reload();
    await addGames(page, [LONE]);
    const card = await openDetails(page, 'Lone Star');
    await expect(card.locator('li.game-disk .game-disk-name')).toHaveText(['Disk 1: Lone Star.adf', 'Disk 2: Save disk.adf']);
    await expect(card.locator('li.game-disk').nth(1).locator('.game-disk-facts')).toContainText('1 track');
    await expect.poll(async () => (await storedCounts(page))['waiting-saves']).toBe(0);
    await game(page, 'Lone Star').getByRole('button', { name: 'Continue Lone Star where you left it' }).click();
    await expectPicture(page, AFTER.b, 'the resume point is back');
    await expect(df0.locator('.drive-disk')).toHaveText('Disk: Save disk.adf');
    await expect(problem(page)).toBeHidden();
    await page.getByRole('button', { name: 'Power off' }).click();
    await expect(page.locator('#machine-status')).toHaveAttribute('data-phase', 'off');
  };

  // Removed by itself, without its saves.
  await page.goto('app/#/library');
  const card = await openDetails(page, 'Lone Star');
  await card.getByRole('button', { name: 'Remove Lone Star…' }).click();
  await card.getByRole('button', { name: 'Remove it', exact: true }).click();
  await expect(game(page, 'Lone Star')).toHaveCount(0);
  // A file that is made meanwhile has the save disk with its game and its state.
  await page.goto('app/#/storage');
  const [download] = await Promise.all([page.waitForEvent('download'), page.locator('#export-saves').click()]);
  const file = readSavesFile(new Uint8Array(await bytesOf(download)));
  const kept = file.games.find((entry) => entry.title === 'Lone Star');
  expect(kept?.disks.map((disk) => [disk.kind, disk.name, disk.foreign])).toEqual([['image', 'Disk 1', false], ['save-disk', 'Save disk.adf', false]]);
  expect(kept?.states.map((state) => [state.kind, state.disks.map((disk) => disk.key)])).toEqual([['resume', ['d2']]]);
  await backWithItsDisk();

  // Removed with all the others.
  await page.goto('app/#/storage');
  const box = page.locator('#view-storage [data-kind="games"]');
  await box.getByRole('button', { name: 'Delete all games…' }).click();
  await box.locator('.problem[role="alert"]').getByRole('button', { name: 'Delete', exact: true }).click();
  await expect(box.getByRole('button', { name: 'Delete all games…' })).toBeDisabled();
  await backWithItsDisk();
  expect(errors).toEqual([]);
});

test('disks that came from a file of saves do not count as saves that no file holds, until a machine writes to them', async ({ page, installHooks, coreFacts }) => {
  await openMachineWithTestRom(page, installHooks, coreFacts, { diskWrite: 'standard' });
  await page.goto('app/#/library');
  await addGames(page, [LONE]);
  const df0 = page.locator('.drive[data-drive="0"]');
  const newer = page.locator('.saves-newer');
  await game(page, 'Lone Star').getByRole('button', { name: 'Play Lone Star' }).click();
  await expect(df0).toHaveAttribute('data-changed', 'true', { timeout: 15_000 });
  await expect(df0).toHaveAttribute('data-unsaved', 'false');
  await page.goto('app/#/storage');
  await expect(newer).toContainText('1 save is in no exported file.');
  const [download] = await Promise.all([page.waitForEvent('download'), page.locator('#export-saves').click()]);
  const file = await bytesOf(download);

  // Another browser, which has the game and has never exported anything.
  await page.locator('[data-kind="changes"]').getByRole('button', { name: 'Delete everything games wrote…' }).click();
  await page.locator('[data-kind="changes"]').getByRole('button', { name: 'Delete', exact: true }).click();
  await expect.poll(async () => (await storedCounts(page))['disk-changes-meta']).toBe(0);
  await page.evaluate(() => localStorage.removeItem('ramona.export-reminder'));
  await page.reload();
  await expect(newer).toContainText('No save is newer than its last export.');
  await page.locator('input[data-picker="saves-file"]').setInputFiles({ name: 'saves.zip', mimeType: 'application/zip', buffer: file });
  await expect(page.locator('.saves-report')).toBeVisible();
  expect(await storedCounts(page)).toMatchObject({ 'disk-changes-meta': 1 });
  await expect(newer).toContainText('No save is newer than its last export.');
  await page.reload();
  await expect(newer).toContainText('No save is newer than its last export.');

  // The machine writes to the disk: that is in no file.
  await page.goto('app/#/library');
  await game(page, 'Lone Star').getByRole('button', { name: 'Play Lone Star' }).click();
  await expect(page.locator('#machine-status')).toHaveAttribute('data-phase', 'running');
  await page.goto('app/#/storage');
  await expect(newer).toContainText('1 save is in no exported file.', { timeout: 15_000 });
});

test('storage made by the version before save states is kept: its games, disks and what was written are there, and states can be saved', async ({ page, installHooks, coreFacts }) => {
  // A page of the same address that runs no code of the app: the database is made as version 2 made it.
  await page.goto('app/build-manifest.json');
  const made = await page.evaluate(
    async ({ seed, size, trackSize }) => {
      // The bytes of `diskBytes(seed)` of `tests/disks.ts`.
      const image = new Uint8Array(size);
      let state = seed >>> 0;
      for (let index = 0; index < image.length; index += 1) {
        state = (Math.imul(state, 1664525) + 1013904223) >>> 0;
        image[index] = state >>> 24;
      }
      const digest = new Uint8Array(await crypto.subtle.digest('SHA-256', image));
      const sha256 = Array.from(digest, (byte) => byte.toString(16).padStart(2, '0')).join('');
      const track = new Uint8Array(trackSize).fill(0x5a);
      await new Promise<void>((resolve, reject) => {
        const opening = indexedDB.open('ramona', 2);
        opening.onupgradeneeded = () => {
          const database = opening.result;
          database.createObjectStore('rom-meta', { keyPath: 'sha1' });
          database.createObjectStore('rom-data');
          database.createObjectStore('settings');
          database.createObjectStore('disk-meta', { keyPath: 'sha256' });
          database.createObjectStore('disk-data');
          database.createObjectStore('games', { keyPath: 'id' });
          database.createObjectStore('disk-changes');
          database.createObjectStore('disk-changes-meta', { keyPath: 'diskId' });
        };
        opening.onerror = () => reject(opening.error ?? new Error('the database did not open'));
        opening.onsuccess = () => {
          const database = opening.result;
          const transaction = database.transaction(Array.from(database.objectStoreNames), 'readwrite');
          const at = '2026-01-01T00:00:00.000Z';
          transaction.objectStore('settings').put('kept', 'something');
          transaction.objectStore('disk-meta').put({ sha256, size, volume: null, bootable: false, addedAt: at });
          transaction.objectStore('disk-data').put(image.buffer, sha256);
          transaction.objectStore('games').put({
            id: 'game-of-version-2',
            title: 'Old Game',
            groupKey: null,
            machine: 'a500',
            settings: { secondDrive: false, joystickKeys: true, spreadDisks: true },
            disks: [{ id: 'disk-of-version-2', sha256, name: 'Old Game.adf', number: null, writeProtected: false }],
            addedAt: at,
            lastPlayedAt: null,
          });
          transaction.objectStore('disk-changes').put({ form: 'sectors', bits: 0, data: track.buffer }, ['disk-of-version-2', 3]);
          transaction.objectStore('disk-changes-meta').put({ diskId: 'disk-of-version-2', sha256, tracks: 1, bitCellTracks: 0, bytes: trackSize, updatedAt: at });
          transaction.oncomplete = () => {
            database.close();
            resolve();
          };
          transaction.onerror = () => reject(transaction.error ?? new Error('the records were not written'));
        };
      });
      return sha256;
    },
    { seed: 77, size: DISK_SIZE, trackSize: TRACK_SIZE },
  );
  const image = diskBytes(77);
  expect(made).toBe(await sha256(image));

  // From here on: the bare file above has no icon, which a browser may ask for in vain.
  const errors = watchErrors(page);
  await openMachineWithTestRom(page, installHooks, coreFacts);
  await page.goto('app/#/library');
  const card = await openDetails(page, 'Old Game');
  await expect(card.locator('li.game-disk .game-disk-facts')).toContainText('The machine has written to this disk: 1 track differs from the imported image.');
  const [download] = await Promise.all([page.waitForEvent('download'), card.getByRole('button', { name: 'Download Old Game.adf as ADF' }).click()]);
  const expected = Buffer.from(image);
  expected.fill(0x5a, 3 * TRACK_SIZE, 4 * TRACK_SIZE);
  expect((await bytesOf(download)).equals(expected)).toBe(true);

  const kept = await page.evaluate(
    () =>
      new Promise<{ version: number; stores: string[]; setting: unknown }>((resolve, reject) => {
        const opening = indexedDB.open('ramona');
        opening.onerror = () => reject(opening.error ?? new Error('the database did not open'));
        opening.onsuccess = () => {
          const database = opening.result;
          const reading = database.transaction('settings', 'readonly').objectStore('settings').get('something');
          reading.onsuccess = () => {
            const result = { version: database.version, stores: Array.from(database.objectStoreNames).sort(), setting: reading.result as unknown };
            database.close();
            resolve(result);
          };
        };
      }),
  );
  expect(kept).toEqual({
    version: 4,
    stores: ['disk-changes', 'disk-changes-meta', 'disk-data', 'disk-meta', 'game-pictures', 'games', 'load-undo', 'rom-data', 'rom-meta', 'settings', 'state-data', 'state-pictures', 'states', 'waiting-saves'],
    setting: 'kept',
  });
  expect(await storedCounts(page)).toMatchObject({ games: 1, 'disk-meta': 1, 'disk-data': 1, 'disk-changes': 1, 'disk-changes-meta': 1, states: 0 });

  // The game of the older version plays, and gets save states like any other.
  await card.getByRole('button', { name: 'Play Old Game' }).click();
  await expectPicture(page, testRomColour());
  await press(page, 'KeyA', AFTER.a);
  await page.getByRole('button', { name: 'Quick save', exact: true }).click();
  await expect(status(page)).toHaveText('Quick save made.');
  await press(page, 'KeyB', AFTER.b);
  await page.getByRole('button', { name: 'Quick load', exact: true }).click();
  await expectPicture(page, AFTER.a, 'the quick save is back');
  await expect(problem(page)).toBeHidden();
  expect(await storedCounts(page)).toMatchObject({ games: 1, 'disk-changes': 1, states: 1, 'state-data': 1 });
  expect(errors).toEqual([]);
});

test('Help explains the two kinds of saves and what a preview means for them, and shows how the file of saves is built', async ({ page, baseURL }) => {
  const errors = watchErrors(page);
  const requests = watchRequests(page, baseURL);
  await page.goto('app/#/help');
  await expect(page.locator('html[data-app="started"]')).toBeAttached();
  const help = page.locator('#view-help');
  const saves = help.locator('#help-saves');
  await expect(saves.getByRole('heading', { level: 2, name: 'Saves: two kinds' })).toBeVisible();
  // Requirement SAVE-6: the two kinds, each in plain words.
  await expect(saves).toContainText('Saves made inside the game are what the game itself writes to its disk');
  await expect(saves).toContainText('A save state is a picture of the whole machine at one moment, made by Ramona and not by the game');
  // What a preview means (PRD section 6.5).
  await expect(saves).toContainText('During the previews, before version 1.0, a save state may stop loading after an update of Ramona. Ramona then says so and does not load it; it never loads a state wrongly.');
  await expect(saves).toContainText('Ramona tells you which disk would go back and asks first.');

  // The description of the file: from Help and from the Storage view, inside the app, with no network.
  await saves.getByRole('link', { name: 'The file of saves' }).click();
  await expect(page).toHaveURL(/#\/help\/saves-format$/);
  const heading = help.getByRole('heading', { level: 2, name: 'The file of saves' });
  await expect(heading).toBeFocused();
  await expect(help.locator('.help-page')).toContainText('ramona-saves.json');
  await expect(help.locator('.help-page')).toContainText('The file never holds a Kickstart ROM, and it never holds a disk image that you imported.');
  await expect(help.locator('.help-page pre').first()).toContainText('"format": "ramona-saves"');
  await expect(help.getByRole('heading', { level: 3, name: 'Changed tracks' })).toBeVisible();
  await page.goto('app/#/storage');
  await page.locator('#storage-saves').getByRole('link', { name: 'How the file of saves is built' }).click();
  await expect(heading).toBeFocused();
  await expectBasicAccessibility(page);
  await expectNoSidewaysScroll(page);

  // With nothing stored there is nothing to export, and the app says so.
  await page.goto('app/#/storage');
  await page.locator('#export-saves').click();
  await expect(page.locator('#storage-saves .saves-result')).toHaveText('There is nothing to export: no save state is stored, and no machine has written to a disk.');
  expect(requests.foreign, 'requests to other addresses').toEqual([]);
  expect(errors).toEqual([]);
});

test('after the core has stopped, the game is continued from its resume point with one click', async ({ page, installHooks, coreFacts }) => {
  // The test keeps hold of the workers the page starts, to be able to send
  // one the message that makes the core stop on purpose. Nothing in the
  // interface can send it.
  await page.addInitScript(() => {
    const started: Worker[] = [];
    (window as Window & { __startedWorkers?: Worker[] }).__startedWorkers = started;
    const Original = window.Worker;
    window.Worker = class extends Original {
      constructor(url: string | URL, options?: WorkerOptions) {
        super(url, options);
        started.push(this);
      }
    };
  });
  await openMachineWithTestRom(page, installHooks, coreFacts);
  await page.goto('app/#/library');
  await addGames(page, [LONE]);
  await game(page, 'Lone Star').getByRole('button', { name: 'Play Lone Star' }).click();
  await expectPicture(page, testRomColour());
  await press(page, 'KeyA', AFTER.a);
  // The page was out of sight once: that is where the resume point is from.
  await hidePage(page);
  await expect.poll(async () => (await stateRecords(page)).length).toBe(1);
  await showPage(page);
  await press(page, 'KeyB', AFTER.b);

  await page.evaluate(() => {
    const started = (window as Window & { __startedWorkers?: Worker[] }).__startedWorkers ?? [];
    started.at(-1)?.postMessage({ type: 'provoke-stop' });
  });
  const stopped = page.locator('#machine-problem');
  await expect(stopped).toContainText('The emulation stopped because of an error in Ramona, and the machine is off.');
  // PRD section 7.4: the last resume point is offered.
  const offer = stopped.getByRole('button', { name: 'Continue Lone Star from its resume point' });
  await expect(offer).toBeVisible();
  await expectBasicAccessibility(page);
  await offer.click();
  await expect(page.locator('#machine-status')).toHaveAttribute('data-phase', 'running');
  await expectPicture(page, AFTER.a, 'the resume point is back after the stop');
  await expect(page.locator('.drive[data-drive="0"] .drive-disk')).toHaveText('Disk: Lone Star.adf');
  await expect(stopped).toBeHidden();
});
