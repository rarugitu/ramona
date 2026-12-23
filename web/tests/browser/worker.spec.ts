// The worker that runs the machine, when it is slow to load and when the
// core runs out of memory. The machine runs the test ROM of
// `tests/test-rom.ts`, and every disk is made up.

import type { Page } from '@playwright/test';

import { diskBytes } from '../disks.ts';
import { testRomColour } from '../test-rom.ts';
import { expect, test } from './fixtures.ts';
import { expectPicture, openMachineWithTestRom } from './machine-helpers.ts';

// The files of the worker are held back or changed on their way here, which a service worker would get round.
test.use({ serviceWorkers: 'block' });

const LONE = { name: 'Lone Star.adf', bytes: diskBytes(3) };
const RALLY = { name: 'Moon Rally.adf', bytes: diskBytes(4) };

async function addGames(page: Page, files: readonly { name: string; bytes: Uint8Array }[]): Promise<void> {
  await page.goto('app/#/library');
  await page
    .locator('input[data-picker="game-files"]')
    .setInputFiles(files.map((file) => ({ name: file.name, mimeType: 'application/octet-stream', buffer: Buffer.from(file.bytes) })));
  await expect(page.locator('#library-games li.game')).toHaveCount(files.length);
  await expect(page.locator('#view-library .progress')).toHaveText('');
}

const phase = (page: Page) => page.locator('#machine-status');

for (const arrives of [true, false]) {
  test(`what is asked of the machine while its core loads is answered when the core ${arrives ? 'is there' : 'does not arrive'}`, async ({ page, installHooks, coreFacts }) => {
    await openMachineWithTestRom(page, installHooks, coreFacts);
    await addGames(page, [LONE]);
    // A state, so that there is something to export.
    await page.locator('#library-games').getByRole('button', { name: 'Play Lone Star' }).click();
    await expectPicture(page, testRomColour());
    await page.getByRole('button', { name: 'Quick save', exact: true }).click();
    await expect(page.locator('#save-status')).toHaveAttribute('data-saves', '1');
    await page.getByRole('button', { name: 'Power off' }).click();
    await expect(phase(page)).toHaveAttribute('data-phase', 'off');
    await page.goto('app/#/library');
    await page.reload();
    await expect(page.locator('html[data-app="started"]')).toBeAttached();

    // From now on the core's file is held back: the worker is the only one that still wants it.
    let release = (): void => {};
    const held = new Promise<void>((resolve) => (release = resolve));
    let asked = false;
    await page.route(/\.wasm$/, async (route) => {
      asked = true;
      await held;
      await (arrives ? route.continue() : route.abort());
    });
    await page.locator('#library-games').getByRole('button', { name: 'Start Lone Star from the beginning' }).click();
    await expect.poll(() => asked).toBe(true);

    // The export wants everything the machine has written first, and waits for the worker to say so.
    await page.goto('app/#/storage');
    const answer = page.waitForEvent('download', { timeout: 15_000 }).then(
      () => 'a file',
      () => 'nothing',
    );
    await page.locator('#export-saves').click();
    release();
    expect(await answer).toBe('a file');
    await expect(page.locator('#export-saves')).toBeEnabled();
    await page.goto('app/#/machine');
    await expect(phase(page)).toHaveAttribute('data-phase', arrives ? 'running' : 'off');
  });
}

test('a file the core has no memory for is refused, and the machine that is on goes on', async ({ page, installHooks, coreFacts }) => {
  // The worker's core says that it has no memory while the test wants it to.
  await page.route(/\/emu-worker\.[^/]*\.js$/, async (route) => {
    const response = await route.fetch();
    const before = `{
      let full = false;
      self.addEventListener('message', (event) => {
        if (event.data.type !== 'test-full') return;
        full = event.data.on;
        event.stopImmediatePropagation();
      });
      const instantiate = WebAssembly.instantiate.bind(WebAssembly);
      WebAssembly.instantiate = async (module, imports) => {
        const { exports } = await instantiate(module, imports);
        return { exports: { ...exports, ramona_alloc: (length) => (full && length > 100000 ? 0 : exports.ramona_alloc(length)) } };
      };
    }\n`;
    await route.fulfill({ response, body: before + (await response.text()) });
  });
  await page.addInitScript(() => {
    const started: Worker[] = [];
    (window as Window & { __startedWorkers?: Worker[] }).__startedWorkers = started;
    window.Worker = class extends Worker {
      constructor(url: string | URL, options?: WorkerOptions) {
        super(url, options);
        started.push(this);
      }
    };
  });
  const memoryFull = (on: boolean): Promise<void> =>
    page.evaluate((on) => (window as Window & { __startedWorkers?: Worker[] }).__startedWorkers?.at(-1)?.postMessage({ type: 'test-full', on }), on);

  await openMachineWithTestRom(page, installHooks, coreFacts);
  await addGames(page, [LONE, RALLY]);
  await page.locator('#library-games').getByRole('button', { name: 'Play Lone Star' }).click();
  await expectPicture(page, testRomColour());
  const press = async (key: string, lastKey: number): Promise<void> => {
    await page.locator('.screen').focus();
    await page.keyboard.press(key);
    await expectPicture(page, testRomColour({ lastKey }), `after ${key}`);
  };
  await press('KeyA', 0xa0);
  await page.getByRole('button', { name: 'Quick save', exact: true }).click();
  await expect(page.locator('#save-status')).toHaveAttribute('data-saves', '1');
  await press('KeyB', 0xb5);

  // A saved state.
  await memoryFull(true);
  await page.getByRole('button', { name: 'Quick load', exact: true }).click();
  await expect(page.locator('#save-problem')).toContainText('The core has no memory left for this file.');
  await expect(phase(page)).toHaveAttribute('data-phase', 'running');
  await expect(page.locator('#machine-problem')).toBeHidden();
  await press('KeyC', 0xb3);

  // A disk: the one in the drive stays.
  const df0 = page.locator('.drive[data-drive="0"]');
  await page.getByLabel('A disk from the library for DF0').selectOption({ label: 'Disk 1: Moon Rally.adf' });
  await df0.getByRole('button', { name: 'Insert the chosen disk into DF0' }).click();
  await expect(df0).toContainText('No disk went in: there is not enough memory for it.');
  await expect(df0.locator('.drive-disk')).toHaveText('Disk: Lone Star.adf');
  await press('KeyD', 0xa2);

  // With memory again, the same state loads.
  await memoryFull(false);
  await page.getByRole('button', { name: 'Quick load', exact: true }).click();
  await expectPicture(page, testRomColour({ lastKey: 0xa0 }), 'the quick save is back');
});
