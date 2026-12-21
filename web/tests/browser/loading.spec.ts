// Fast loading (requirement DISK-5). The test ROM loads tracks by disk DMA
// before anything else, and then shows a colour that says whether every
// sector arrived and whether the machine goes on (`tests/test-rom.ts`).

import type { Page } from '@playwright/test';

import { diskBytes } from '../disks.ts';
import { loadedColour, LOADING_COLOUR } from '../test-rom.ts';
import { expect, test } from './fixtures.ts';
import { expectBasicAccessibility, expectNoSidewaysScroll, watchErrors } from './helpers.ts';
import { addGames, game, openDetails, overlayButton, screenshots } from './library-helpers.ts';
import { expectPicture, openMachineWithTestRom, statusNumber } from './machine-helpers.ts';

const LOADER = { name: 'Loader.adf', bytes: diskBytes(44) };
const BOX = 'Fast loading from disks';
/**
 * A field lasts 20 ms, and one is run ahead when it fits beside the one that
 * is due: up to 9.5 ms each, and less because the slowest of the last few
 * counts. A computer whose fields take longer than this on average may have
 * no time to spare, and then the machine rightly does not run ahead.
 */
const NO_TIME_TO_SPARE_MS = 7;

/** A PAL field lasts about 20 ms: what each field that is run ahead saves. */
const FIELD_MS = 20;

/**
 * Two loads of the same data differ by up to half a second by themselves on
 * a busy computer. Loading sooner is measurable when the fields run ahead
 * save more than twice that.
 */
const MEASURABLE_MS = 1000;

/**
 * Follows the machine from inside the page, where nothing but the page's
 * own timers is in the way: the time from the first picture of loading to
 * the first with the colour `done`, the highest speed and the lowest cost of a field shown meanwhile, and
 * what had arrived at the sound output at either end.
 */
function followLoading(page: Page, loading: readonly number[], done: readonly number[]): Promise<{ ms: number; topSpeed: number; ahead: number; dropped: number; sound: number; fieldMs: number; texts: string[] }> {
  return page.evaluate(
    ([loading, done]) =>
      new Promise((resolve, reject) => {
        const status = document.querySelector<HTMLElement>('#machine-status');
        const canvas = document.querySelector<HTMLCanvasElement>('#view-machine canvas.screen-picture');
        const speed = document.querySelector<HTMLElement>('#machine-speed');
        let began: number | null = null;
        let soundBefore = 0;
        let topSpeed = 0;
        let fieldMs = Number.POSITIVE_INFINITY;
        const texts = new Set<string>();
        const giveUp = performance.now() + 60_000;
        const look = (): void => {
          const colour = Array.from(canvas?.getContext('2d')?.getImageData(canvas.width >> 1, canvas.height >> 1, 1, 1).data.subarray(0, 3) ?? []).join();
          const sound = Number(status?.dataset['soundReceived'] ?? 0);
          if (began === null && colour === loading) {
            began = performance.now();
            soundBefore = sound;
          }
          if (began !== null) {
            topSpeed = Math.max(topSpeed, Number(status?.dataset['speed'] ?? 0));
            const cost = status?.dataset['frameMs'] ?? '';
            if (cost !== '') fieldMs = Math.min(fieldMs, Number(cost));
            texts.add((speed?.textContent ?? '').replace(/\d+/, 'n'));
            if (colour === done) {
              resolve({ ms: performance.now() - began, topSpeed, ahead: Number(status?.dataset['ahead'] ?? 0), dropped: Number(status?.dataset['dropped'] ?? 0), sound: sound - soundBefore, fieldMs, texts: [...texts] });
              return;
            }
          }
          if (performance.now() > giveUp) reject(new Error(`not loaded; the picture is ${colour}`));
          else setTimeout(look, 5);
        };
        look();
      }),
    [loading.join(), done.join()] as const,
  );
}

test('a game loads the same data sooner, at the speed that is shown, and then runs at its own speed', async ({ page, installHooks, coreFacts }, testInfo) => {
  test.setTimeout(90_000);
  const errors = watchErrors(page);
  // Enough that loading lasts for several reports of the speed, also on a fast computer.
  const cylinders = 40;
  const done = loadedColour(LOADER.bytes, cylinders);
  await openMachineWithTestRom(page, installHooks, coreFacts, { diskLoad: cylinders });
  await page.goto('app/#/library');
  await addGames(page, [LOADER]);
  const play = async () => {
    const [times] = await Promise.all([followLoading(page, LOADING_COLOUR, done), game(page, 'Loader').getByRole('button', { name: /^(Play Loader|Start Loader from the beginning)$/ }).click()]);
    return times;
  };
  const plain = await play();
  await page.getByRole('button', { name: 'Quit to the library', exact: true }).click();
  await expect(page.locator('#view-library')).toBeVisible();

  const card = await openDetails(page, 'Loader');
  const box = card.getByRole('checkbox', { name: BOX });
  await expect(box).not.toBeChecked();
  await box.check();
  await screenshots(page, 'library-fast-loading', box);
  await expectBasicAccessibility(page);
  await expectNoSidewaysScroll(page);
  const fast = await play();
  const text = `${cylinders} tracks: ${(plain.ms / 1000).toFixed(2)} s without and ${(fast.ms / 1000).toFixed(2)} s with fast loading (${(plain.ms / fast.ms).toFixed(1)} times; top speed shown ${fast.topSpeed.toFixed(0)} %; ${fast.fieldMs.toFixed(1)} ms per field; ${fast.ahead} fields ahead)`;
  testInfo.annotations.push({ type: 'times', description: text });
  console.log(`[fast loading, ${testInfo.project.name}] ${text}`);

  expect(plain.topSpeed).toBeLessThan(115);
  expect(plain.texts).not.toContain('Speed: n % of a real machine, loading fast');
  // How much faster depends on the time the computer has to spare: alone about
  // five times, beside many other tests far less. That fields were run ahead,
  // and only with the option, does not depend on it.
  expect(plain.ahead).toBe(0);
  if (fast.ahead === 0 && fast.fieldMs > NO_TIME_TO_SPARE_MS) {
    testInfo.annotations.push({ type: 'not tested', description: `loading faster: a field took ${fast.fieldMs.toFixed(1)} ms, which leaves this computer no time to run ahead` });
  } else {
    expect(fast.ahead).toBeGreaterThan(0);
    if (fast.ahead * FIELD_MS < MEASURABLE_MS) {
      testInfo.annotations.push({ type: 'not tested', description: `loading sooner: ${fast.ahead} fields were run ahead, which save ${((fast.ahead * FIELD_MS) / 1000).toFixed(2)} s, less than two loads differ by themselves` });
    } else {
      expect(fast.ms).toBeLessThan(plain.ms);
    }
  }

  // Back at its own speed at once: no burst, no backlog, and the machine listens.
  await page.locator('.screen').focus();
  await page.keyboard.down('ArrowRight');
  await expectPicture(page, loadedColour(LOADER.bytes, cylinders, { right: true }));
  await page.keyboard.up('ArrowRight');
  await expect(page.locator('#machine-speed')).toHaveText(/^Speed: \d+ % of a real machine$/);
  // Over eight seconds: the page can show fields a moment after the worker
  // made them, and on a busy computer it reads several at once, which over a
  // short time looks like a higher speed.
  const from = { at: Date.now(), frames: await statusNumber(page, 'frames') };
  await expect.poll(async () => (await statusNumber(page, 'frames')) - from.frames, { timeout: 20_000 }).toBeGreaterThan(400);
  const rate = ((await statusNumber(page, 'frames')) - from.frames) / ((Date.now() - from.at) / 1000);
  expect(rate, 'fields per second after loading').toBeLessThan(65);
  if ((await page.locator('#machine-status').getAttribute('data-sound')) === 'on') {
    // One field's worth of sound per field of real time arrived, however many fields ran: at most 48,000 samples a second, and what one report covers.
    expect(fast.sound).toBeLessThan((fast.ms / 1000 + 1) * 50_000);
  }
  expect(errors).toEqual([]);
});

test('fast loading is switched while a game loads, from the overlay and the Machine view, with pause and a loaded state in between', async ({ page, installHooks, coreFacts }, testInfo) => {
  test.setTimeout(90_000);
  const errors = watchErrors(page);
  const cylinders = 60;
  await openMachineWithTestRom(page, installHooks, coreFacts, { diskLoad: cylinders });
  await page.goto('app/#/library');
  await addGames(page, [LOADER]);
  await game(page, 'Loader').getByRole('button', { name: 'Play Loader' }).click();
  await expectPicture(page, LOADING_COLOUR);
  const speed = (): Promise<number> => statusNumber(page, 'speed');
  /** The worker runs fields ahead from now on, however few, unless the computer has no time for any. */
  const runsAhead = async (): Promise<void> => {
    const before = await statusNumber(page, 'ahead');
    const progress = async (): Promise<string> => {
      if ((await statusNumber(page, 'ahead')) > before) return 'ahead';
      return (await statusNumber(page, 'frame-ms')) > NO_TIME_TO_SPARE_MS ? 'no time' : 'waiting';
    };
    let last = '';
    await expect.poll(async () => (last = await progress()), { timeout: 10_000 }).not.toBe('waiting');
    if (last === 'no time') testInfo.annotations.push({ type: 'not tested', description: 'running ahead after each switch: the fields take too long on this computer' });
  };
  const status = page.locator('#machine-status');
  await page.getByRole('button', { name: 'Quick save', exact: true }).click();
  await expect(page.locator('#save-status')).toHaveText('Quick save made.');

  await page.locator('.screen').focus();
  await page.keyboard.press('Control+Alt+KeyO');
  await overlayButton(page, 'Settings').click();
  const inOverlay = page.locator('.overlay').getByRole('checkbox', { name: BOX });
  await inOverlay.check();
  await runsAhead();
  await screenshots(page, 'overlay-fast-loading', inOverlay);
  await page.getByRole('button', { name: 'Pause', exact: true }).click();
  await expect(status).toHaveAttribute('data-phase', 'paused');
  // The page says "paused" as it asks for it. Fields the worker ran before
  // it heard that may still be reported, the more so while it runs ahead on
  // a busy computer; then the count stands still.
  let frames = await statusNumber(page, 'frames');
  const settled = async (): Promise<number> => {
    const before = frames;
    await page.waitForTimeout(200);
    frames = await statusNumber(page, 'frames');
    return frames - before;
  };
  await expect.poll(settled, { message: 'fields after the pause', timeout: 5_000 }).toBe(0);
  await page.waitForTimeout(300);
  expect(await statusNumber(page, 'frames')).toBe(frames);
  await page.getByRole('button', { name: 'Resume', exact: true }).click();
  await runsAhead();

  // The state was saved with the option off; the game has it on.
  await page.keyboard.press('Escape');
  await page.getByRole('button', { name: 'Quick load', exact: true }).click();
  await expect(page.locator('#save-status')).toHaveAttribute('data-loads', '1');
  await runsAhead();
  const onView = page.locator('#view-machine .fast-loading input:visible').last();
  await expect(onView).toBeChecked();
  await onView.uncheck();
  await expect.poll(speed).toBeLessThan(115);
  await onView.check();
  // The state was from the beginning of the load, which takes 18 seconds where there is no time to spare.
  await expectPicture(page, loadedColour(LOADER.bytes, cylinders), 'everything arrived', 40_000);
  expect(errors).toEqual([]);
});

test('what a game writes right after loading fast is stored, and a disk can be taken out meanwhile', async ({ page, installHooks, coreFacts }) => {
  const errors = watchErrors(page);
  const cylinders = 4;
  await openMachineWithTestRom(page, installHooks, coreFacts, { diskLoad: cylinders, diskWrite: 'standard' });
  await page.goto('app/#/library');
  await addGames(page, [LOADER, { name: 'Other.adf', bytes: diskBytes(45) }]);
  await (await openDetails(page, 'Loader')).getByRole('checkbox', { name: BOX }).check();
  await game(page, 'Loader').getByRole('button', { name: 'Play Loader' }).click();
  await expectPicture(page, loadedColour(LOADER.bytes, cylinders));
  const df0 = page.locator('.drive[data-drive="0"]');
  await expect(df0).toHaveAttribute('data-changed', 'true', { timeout: 15_000 });
  await expect(df0).toHaveAttribute('data-unsaved', 'false');

  // While it loads again, the disk is taken out: the machine waits, at its own speed and not faster.
  await page.getByRole('button', { name: 'Power cycle' }).click();
  await expectPicture(page, LOADING_COLOUR);
  await df0.getByRole('button', { name: /^Eject/ }).click();
  await expect(df0.locator('.drive-disk')).toHaveText('No disk in the drive.');
  await expect.poll(() => statusNumber(page, 'speed')).toBeLessThan(115);
  await page.getByRole('button', { name: 'Quit to the library', exact: true }).click();
  await expect(page.locator('#view-library')).toBeVisible();
  await page.reload();
  // The track is in the library: it outlived the machine and the page.
  const card = await openDetails(page, 'Loader');
  await expect(card.locator('li.game-disk .game-disk-facts')).toContainText('The machine has written to this disk: 1 track differs');
  expect(errors).toEqual([]);
});
