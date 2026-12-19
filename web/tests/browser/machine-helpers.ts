// What the tests of the emulated machine share: putting the test ROM into
// the app's storage, and reading the picture.

import { expect, type Page } from '@playwright/test';

import { shortcutModifiers } from '../../src/app/keyboard-layout.ts';
import { testRom, type TestRomOptions } from '../test-rom.ts';
import type { CoreFacts } from './fixtures.ts';
import type { TestHooks } from './hooks/store-hooks.ts';
import { openApp } from './helpers.ts';

/** What the app calls Control and Alt: the browsers under test report the platform they run on. */
export const MOD = shortcutModifiers(process.platform === 'darwin');

/**
 * Stores the test ROM in the app's own storage, under the identity of the
 * Kickstart that the Amiga 500 (or each of `presets`) prefers, and opens the Machine view. The app
 * then starts the machine the way a user would: with the Start button, on
 * the ROM it finds in its storage. No Kickstart is involved: the bytes are
 * the program of `tests/test-rom.ts`.
 */
export async function openMachineWithTestRom(
  page: Page,
  installHooks: (page: Page) => Promise<void>,
  coreFacts: CoreFacts,
  options: TestRomOptions & { url?: string; presets?: readonly string[] } = {},
): Promise<void> {
  const entries = (options.presets ?? ['a500']).map((preset) => {
    const machine = coreFacts.machines.machines.find((entry) => entry.id === preset);
    const entry = coreFacts.table.find((rom) => rom.id === machine?.preferred[0]);
    if (entry === undefined) throw new Error(`the core lists no Kickstart for ${preset}`);
    return entry;
  });

  const rom = testRom(options);
  // Only the beginning of the image is anything but zero: that much travels.
  let head = rom.length;
  while (head > 0 && rom[head - 1] === 0) head -= 1;
  if (head > 32 * 1024) throw new Error('the test ROM is longer than expected');

  if (options.url === undefined) await openApp(page, '#/machine');
  else {
    await page.goto(`${options.url}#/machine`);
    await expect(page.locator('html[data-app="started"]')).toBeAttached();
  }
  await installHooks(page);
  const stored = await page.evaluate(
    async ({ entries, start, size }) => {
      const hooks = (globalThis as typeof globalThis & { __ramonaTest: TestHooks }).__ramonaTest;
      const store = await hooks.RomStore.open();
      const data = new Uint8Array(size);
      data.set(start);
      const results: string[] = [];
      for (const entry of entries) results.push(await store.put(entry, data, entry.sha1));
      store.close();
      return results;
    },
    { entries, start: Array.from(rom.subarray(0, head)), size: rom.length },
  );
  for (const result of stored) expect(['added', 'already-stored']).toContain(result);

  // After a restart the app knows what is stored.
  await page.reload();
  await expect(page.locator('html[data-app="started"]')).toBeAttached();
  await expect(page.getByRole('button', { name: 'Start', exact: true })).toBeEnabled();
}

/** Presses Start and waits until the machine runs. */
export async function startMachine(page: Page): Promise<void> {
  await page.getByRole('button', { name: 'Start', exact: true }).click();
  await expect(page.locator('#machine-status')).toHaveAttribute('data-phase', 'running');
}

/** The colour in the middle of the picture, as the canvas shows it: red, green, blue. */
export function pictureColour(page: Page): Promise<number[]> {
  return page.evaluate(() => {
    const canvas = document.querySelector<HTMLCanvasElement>('#view-machine canvas.screen-picture');
    const context = canvas?.getContext('2d');
    if (canvas == null || context == null) return [];
    const x = Math.floor(canvas.width / 2);
    const y = Math.floor(canvas.height / 2);
    return Array.from(context.getImageData(x, y, 1, 1).data.subarray(0, 3));
  });
}

/** Waits until the picture has a colour. */
export async function expectPicture(page: Page, colour: readonly number[], message?: string, timeout = 10_000): Promise<void> {
  const options = message === undefined ? { timeout } : { message, timeout };
  await expect.poll(() => pictureColour(page), options).toEqual([...colour]);
}

/** A number the status line of the Machine view carries, such as the count of fields. */
export async function statusNumber(page: Page, name: string): Promise<number> {
  const value = await page.locator('#machine-status').getAttribute(`data-${name}`);
  return value === null || value === '' ? Number.NaN : Number(value);
}
