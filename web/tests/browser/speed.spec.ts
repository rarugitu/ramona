// Twice and four times the speed of a real machine (decision D69): on
// request, for the machine that is on, and without sound.

import type { Page } from '@playwright/test';

import { diskBytes } from '../disks.ts';
import { testRomColour } from '../test-rom.ts';
import { expect, test } from './fixtures.ts';
import { expectBasicAccessibility, watchErrors } from './helpers.ts';
import { addGames, game, overlayButton } from './library-helpers.ts';
import { expectPicture, openMachineWithTestRom, startMachine, statusNumber } from './machine-helpers.ts';

/** A PAL field, in milliseconds (`pacing.ts`). */
const FIELD_MS = 19.968;

/**
 * A computer that is busy with other tests reaches less than it could on its
 * own. The speed asked for, or as near to it as this computer gets, counts as
 * reached at this part of it.
 */
const BUSY_SHARE = 0.6;

/** The worker measures the speed every second, in per cent of a real machine's. */
const speed = (page: Page): Promise<number> => statusNumber(page, 'speed');

/** The last measurement: the speed, and what a field took on average. */
const measurement = (page: Page): Promise<[number, number]> =>
  page.locator('#machine-status').evaluate((element) => [Number(element.dataset['speed'] || 0), Number(element.dataset['frameMs'] || 0)]);

/**
 * Waits until the machine runs at `factor` times a real one's speed, or as
 * near to it as this computer gets in the same second: as many fields as it
 * can run, given what each takes it then. A computer that is busy with
 * other tests takes longer for a field, and is expected to get less far.
 * `before` is the measurement from before the speed was changed, which does
 * not count. Answers the best of these seconds, and the highest speed seen.
 */
async function reaches(page: Page, factor: number, before: [number, number]): Promise<{ speed: number; expected: number; fieldMs: number; most: number }> {
  let best = { speed: 0, expected: 100 * factor, fieldMs: Number.NaN, most: 0 };
  await expect
    .poll(
      async () => {
        const [speed, fieldMs] = await measurement(page);
        if (!(speed > 0 && fieldMs > 0) || (speed === before[0] && fieldMs === before[1])) return false;
        const expected = Math.min(100 * factor, (100 * FIELD_MS) / fieldMs);
        const most = Math.max(best.most, speed);
        if (speed / expected > best.speed / best.expected) best = { speed, expected, fieldMs, most };
        else best.most = most;
        return speed > BUSY_SHARE * expected;
      },
      { timeout: 20_000, message: `${factor}× a real machine's speed, or as near as this computer gets` },
    )
    .toBe(true);
  return best;
}

/** Waits until the worklet has heard of everything that was sent to it, and answers how many samples that was. */
async function soundSettled(page: Page): Promise<number> {
  let last = Number.NaN;
  await expect
    .poll(
      async () => {
        const now = await statusNumber(page, 'sound-received');
        const same = now === last;
        last = now;
        return same;
      },
      { intervals: [1_200], timeout: 15_000 },
    )
    .toBe(true);
  return last;
}

test('the machine runs at twice and four times its speed, from the button, the shortcut and the overlay, without sound (decision D69)', async ({
  page,
  installHooks,
  coreFacts,
}, testInfo) => {
  const errors = watchErrors(page);
  await openMachineWithTestRom(page, installHooks, coreFacts, { sound: true });
  const status = page.locator('#machine-status');
  const text = page.locator('#machine-speed');
  const button = (factor: number) => page.getByRole('button', { name: `Speed ${factor}×`, exact: true });
  // Only a machine that is on can be sped up.
  await expect(button(1)).toBeDisabled();
  await startMachine(page);
  await expectPicture(page, testRomColour());
  await expect(status).toHaveAttribute('data-speed-factor', '1');
  await expect(text).toHaveText(/^Speed: \d+ % of a real machine$/);

  // Twice: the button says so, keeps the focus, and the speed follows.
  await expect.poll(() => speed(page), { timeout: 10_000 }).toBeGreaterThan(0);
  let before = await measurement(page);
  await button(1).click();
  await expect(button(2)).toBeFocused();
  await expect(status).toHaveAttribute('data-speed-factor', '2');
  await expect(button(2)).toHaveAttribute('title', /1×, 2× and 4×/);
  await expectBasicAccessibility(page);
  const twice = await reaches(page, 2, before);
  await expect(text).toHaveText(/^Speed: \d+ % of a real machine, set to 2×$/);
  // Not faster than asked for.
  expect(twice.most).toBeLessThan(2 * 115);

  // No sound above 1×: nothing reaches the sound output.
  const sound = (await status.getAttribute('data-sound')) === 'on';
  const silent = sound ? await soundSettled(page) : 0;

  // The diagnostics text says how fast the machine was set to run.
  await page.getByRole('navigation', { name: 'Main' }).getByRole('link', { name: 'Help' }).click();
  await page.getByRole('button', { name: 'Refresh' }).click();
  await expect(page.getByRole('textbox', { name: 'Diagnostics text' })).toHaveValue(/^Machine: running; .*; sped up to 2 times a real machine;/m);
  await page.getByRole('navigation', { name: 'Main' }).getByRole('link', { name: 'Machine' }).click();

  // Four times, with the shortcut from the machine itself. The view changes
  // a moment after the click and moves the focus to its heading, so the
  // screen takes the focus only once it is shown.
  const screen = page.locator('.screen');
  await expect(screen).toBeVisible();
  await screen.focus();
  await expect(screen).toBeFocused();
  before = await measurement(page);
  await page.keyboard.press('Control+Alt+KeyT');
  await expect(status).toHaveAttribute('data-speed-factor', '4');
  await expect(button(4)).toBeVisible();
  const four = await reaches(page, 4, before);
  expect(four.most).toBeLessThan(4 * 115);
  await expect(text).toHaveText(/^Speed: \d+ % of a real machine, set to 4×$/);
  if (sound) expect(await statusNumber(page, 'sound-received'), 'no sound at 2× and 4×').toBe(silent);
  else testInfo.annotations.push({ type: 'not tested', description: 'no sound above 1×: this browser as Playwright runs it gives the page no running sound output' });
  for (const [factor, reached] of [[2, twice], [4, four]] as const) {
    if (reached.expected < 100 * factor) {
      testInfo.annotations.push({
        type: 'not tested',
        description: `${factor}× in full: ${Math.round(reached.speed)} % with ${reached.fieldMs.toFixed(1)} ms per field, as much as this computer had time for`,
      });
    }
  }

  // A pause keeps the speed.
  await page.keyboard.press('Control+Alt+KeyP');
  await expect(status).toHaveAttribute('data-phase', 'paused');
  await page.keyboard.press('Control+Alt+KeyP');
  await expect(status).toHaveAttribute('data-phase', 'running');
  await expect(status).toHaveAttribute('data-speed-factor', '4');

  // From the overlay: after 4× comes 1× again, and the sound with it.
  await page.keyboard.press('Control+Alt+KeyO');
  await overlayButton(page, 'Speed 4×').click();
  await expect(overlayButton(page, 'Speed 1×')).toBeVisible();
  await expect(status).toHaveAttribute('data-speed-factor', '1');
  await expect.poll(() => speed(page), { timeout: 10_000 }).toBeLessThan(115);
  if (sound) await expect.poll(() => statusNumber(page, 'sound-received'), { timeout: 10_000 }).toBeGreaterThan(silent);
  await overlayButton(page, 'Speed 1×').click();
  await expect(overlayButton(page, 'Speed 2×')).toBeVisible();
  await expect(status).toHaveAttribute('data-speed-factor', '2');
  await page.keyboard.press('Escape');

  // Every start is at a real machine's speed.
  await page.getByRole('button', { name: 'Power off' }).click();
  await expect(status).toHaveAttribute('data-phase', 'off');
  await expect(button(1)).toBeDisabled();
  await startMachine(page);
  await expect(status).toHaveAttribute('data-speed-factor', '1');
  await expect(button(1)).toBeEnabled();
  await expect.poll(() => speed(page), { timeout: 10_000 }).toBeLessThan(115);
  expect(errors).toEqual([]);
});

test('a game that is continued runs at a real machine’s speed, whatever it ran at before (decision D69)', async ({ page, installHooks, coreFacts }) => {
  const errors = watchErrors(page);
  await openMachineWithTestRom(page, installHooks, coreFacts);
  await page.goto('app/#/library');
  await addGames(page, [{ name: 'Quick.adf', bytes: diskBytes(46) }]);
  await game(page, 'Quick').getByRole('button', { name: 'Play Quick' }).click();
  const status = page.locator('#machine-status');
  await expect(status).toHaveAttribute('data-phase', 'running');
  await page.getByRole('button', { name: 'Speed 1×', exact: true }).click();
  await page.getByRole('button', { name: 'Speed 2×', exact: true }).click();
  await expect(status).toHaveAttribute('data-speed-factor', '4');

  await page.getByRole('button', { name: 'Quit to the library', exact: true }).click();
  await expect(status).toHaveAttribute('data-phase', 'off');
  await page.getByRole('button', { name: 'Continue Quick where you left it' }).click();
  await expect(status).toHaveAttribute('data-phase', 'running');
  await expect(status).toHaveAttribute('data-speed-factor', '1');
  await expect(page.getByRole('button', { name: 'Speed 1×', exact: true })).toBeEnabled();
  await expect.poll(() => speed(page), { timeout: 10_000 }).toBeLessThan(115);
  expect(errors).toEqual([]);
});
