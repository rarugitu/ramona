// Offline use and updates (requirements OFF-1 to OFF-3, UPD-1, and
// constraint A4: a version is stored completely or not at all).
//
// Each test has a server of its own, so that "no network" is real: the
// server is simply stopped, which works the same in every browser engine.

import { appendFileSync } from 'node:fs';
import path from 'node:path';

import type { Page } from '@playwright/test';

import { expect, test } from './fixtures.ts';
import { testRomColour } from '../test-rom.ts';
import { madeUpBytes, watchErrors } from './helpers.ts';
import { expectPicture, openMachineWithTestRom, startMachine, statusNumber } from './machine-helpers.ts';

/** The names of the caches that hold versions of the app. */
function appCaches(page: Page): Promise<string[]> {
  return page.evaluate(async () => (await caches.keys()).filter((name) => name.startsWith('ramona-app:')).sort());
}

function buildOf(page: Page): Promise<string | null> {
  return page.locator('meta[name="ramona-build"]').getAttribute('content');
}

/** Opens the app and reports whether this browser can store it at all. */
async function openAndStore(page: Page, url: string): Promise<boolean> {
  await page.goto(url);
  await expect(page.locator('html[data-app="started"]')).toBeAttached();
  const status = page.locator('#offline-status');
  await expect(status).not.toHaveAttribute('data-status', 'storing', { timeout: 20_000 });
  return (await status.getAttribute('data-status')) !== 'unsupported';
}

test('with no network the machine still starts: its worker, the audio worklet and the core are stored', async ({
  page,
  ownSite,
  installHooks,
  coreFacts,
  browserName,
}) => {
  const errors = watchErrors(page);
  const supported = await openAndStore(page, ownSite.appUrl);
  test.skip(!supported, `service workers are not available in ${browserName} as Playwright runs it`);
  await expect(page.locator('#offline-status')).toHaveText('Ready for offline use.');

  // The stored copy holds the three scripts beside the app's own, named after their content.
  const manifest = ownSite.manifest();
  const paths = manifest.files.map((file) => file.path);
  expect(paths.filter((name) => /^emu-worker\.[0-9a-f]{10}\.js$/.test(name))).toHaveLength(1);
  expect(paths.filter((name) => /^inspect-worker\.[0-9a-f]{10}\.js$/.test(name))).toHaveLength(1);
  expect(paths.filter((name) => /^audio-worklet\.[0-9a-f]{10}\.js$/.test(name))).toHaveLength(1);
  expect(paths.filter((name) => /^ramona-core\.[0-9a-f]{10}\.wasm$/.test(name))).toHaveLength(1);

  await openMachineWithTestRom(page, installHooks, coreFacts, { url: ownSite.appUrl, sound: true });
  // The network goes away for good, and the app is opened anew.
  await ownSite.server.close();
  await page.reload();
  await expect(page.locator('html[data-app="started"]')).toBeAttached();
  await expect(page.locator('#offline-status')).toHaveText('Ready for offline use.');

  const failed: string[] = [];
  page.on('requestfailed', (request) => failed.push(request.url()));
  await startMachine(page);
  await expectPicture(page, testRomColour());
  await expect.poll(() => statusNumber(page, 'frames')).toBeGreaterThan(25);
  // The worklet came from the stored copy as well: with a sound output, samples arrive.
  const status = page.locator('#machine-status');
  await expect(status).not.toHaveAttribute('data-sound', 'idle');
  if ((await status.getAttribute('data-sound')) === 'on') {
    await expect.poll(() => statusNumber(page, 'sound-received'), { timeout: 10_000 }).toBeGreaterThan(10_000);
  } else {
    test.info().annotations.push({
      type: 'not tested',
      description: `the audio worklet offline: ${browserName} as Playwright runs it gives the page no running sound output`,
    });
  }
  // A disk goes in offline like online: nothing about it needs a network.
  await page.locator('input[data-picker="df0"]').setInputFiles({
    name: 'Made up.adf',
    mimeType: 'application/octet-stream',
    buffer: Buffer.from(madeUpBytes(901_120, 61)),
  });
  await expect(page.locator('.drive[data-drive="0"] .drive-disk')).toHaveText('Disk: Made up.adf');
  expect(failed, 'requests that found no stored copy').toEqual([]);
  expect(errors).toEqual([]);
});

test('after the first visit the app starts with no network', async ({ page, ownSite, browserName }) => {
  const errors = watchErrors(page);
  const supported = await openAndStore(page, ownSite.appUrl);
  test.skip(!supported, `service workers are not available in ${browserName} as Playwright runs it`);

  const status = page.locator('#offline-status');
  await expect(status).toHaveText('Ready for offline use.');
  const manifest = ownSite.manifest();
  expect(await appCaches(page)).toEqual([`ramona-app:/own/app/:${manifest.build}`]);

  // The stored copy holds every file of the version, and they are what the manifest says.
  const stored = await page.evaluate(async (name) => {
    const cache = await caches.open(name);
    return (await cache.keys()).map((request) => new URL(request.url).pathname).sort();
  }, `ramona-app:/own/app/:${manifest.build}`);
  expect(stored).toEqual(
    [...manifest.files.map((file) => `/own/app/${file.path}`), '/own/app/__ramona-stored-completely__'].sort(),
  );

  // The network goes away for good.
  await ownSite.server.close();

  await page.reload();
  await expect(page.locator('html[data-app="started"]')).toBeAttached();
  await expect(page.getByRole('heading', { level: 1 })).toHaveText('Library');
  await expect(status).toHaveText('Ready for offline use.');
  // The core runs: the machines come from it.
  await page.getByRole('navigation', { name: 'Main' }).getByRole('link', { name: 'ROMs' }).click();
  await expect(page.locator('table.machines tbody tr').first()).toBeVisible();
  // Help and the ROM guide are there (requirement OFF-1).
  await page.getByRole('navigation', { name: 'Main' }).getByRole('link', { name: 'Help' }).click();
  await expect(page.locator('#view-help .guide')).toContainText('Which ROM goes with which machine');
  await expect(page.locator('#view-help')).toContainText(/Emulation core: version \d/);
  await page.getByRole('navigation', { name: 'Main' }).getByRole('link', { name: 'Storage' }).click();
  await expect(page.locator('#view-storage')).toContainText('The complete app is stored on this device and starts without a network.');

  // A new tab, as after closing and opening the browser: still there.
  const second = await page.context().newPage();
  await second.goto(`${ownSite.appUrl}#/roms`);
  await expect(second.getByRole('heading', { level: 1 })).toHaveText('Kickstart ROMs');
  await expect(second.locator('#offline-status')).toHaveText('Ready for offline use.');
  await second.close();
  expect(errors).toEqual([]);
});

test('the page of the first visit has every file with no network, once Ramona says that it is ready for it', async ({ page, ownSite, browserName }) => {
  const supported = await openAndStore(page, ownSite.appUrl);
  test.skip(!supported, `service workers are not available in ${browserName} as Playwright runs it`);
  await expect(page.locator('#offline-status')).toHaveText('Ready for offline use.');

  // The network goes away before a machine was started: its worker and its sound were never fetched by the page.
  await ownSite.server.close();
  const files = ownSite.manifest().files.map((file) => file.path);
  await expect
    .poll(() =>
      page.evaluate(async (files) => {
        const missing: string[] = [];
        for (const file of files) await fetch(file).then((answer) => answer.ok || missing.push(file), () => missing.push(file));
        return missing;
      }, files),
    )
    .toEqual([]);
});

test('a version that follows one that was put off is offered again', async ({ page, ownSite, browserName }) => {
  const supported = await openAndStore(page, ownSite.appUrl);
  test.skip(!supported, `service workers are not available in ${browserName} as Playwright runs it`);
  await expect(page.locator('#offline-status')).toHaveText('Ready for offline use.');
  const bar = page.locator('.update-notice');
  await expect(bar).toBeHidden();
  const publish = async (mark: string): Promise<void> => {
    ownSite.publishNewVersion(mark);
    await page.evaluate(() => {
      const now = Date.now.bind(Date);
      Date.now = () => now() + 11 * 60 * 1000;
      document.dispatchEvent(new Event('visibilitychange'));
    });
  };

  await publish('second');
  await expect(bar).toHaveAttribute('data-state', 'ready', { timeout: 20_000 });
  await expect(bar).toBeVisible();
  await bar.getByRole('button', { name: 'Later' }).click();
  await expect(bar).toBeHidden();
  // Looking again finds nothing newer, and says nothing.
  await page.evaluate(() => document.dispatchEvent(new Event('visibilitychange')));
  await expect(bar).toBeHidden();

  await publish('third');
  await expect(bar).toBeVisible({ timeout: 20_000 });
  await bar.getByRole('button', { name: 'Update now' }).click();
  await expect(page.locator('meta[name="ramona-test"]')).toHaveAttribute('content', 'third', { timeout: 20_000 });
});

test('a version whose files do not match is not stored, and the app says so', async ({ page, ownSite, browserName }) => {
  // One file is not what the manifest promises, as when a site is updated
  // halfway or a host changes files on the way.
  const manifest = ownSite.manifest();
  const style = manifest.files.find((file) => file.path.endsWith('.css'));
  expect(style).toBeDefined();
  appendFileSync(path.join(ownSite.root, 'app', style?.path ?? ''), '\n/* changed after the build */\n');

  const supported = await openAndStore(page, ownSite.appUrl);
  test.skip(!supported, `service workers are not available in ${browserName} as Playwright runs it`);

  const status = page.locator('#offline-status');
  await expect(status).toHaveAttribute('data-status', 'failed');
  await expect(status).toContainText('Ramona could not be stored for offline use:');
  await expect(status).toContainText(`${style?.path} is not the file this version expects`);
  // Not a single file of the broken version is kept.
  expect(await appCaches(page)).toEqual([]);
  // The app itself works while the network is there.
  await expect(page.getByRole('heading', { level: 1 })).toHaveText('Library');
  await page.goto(`${ownSite.appUrl}#/storage`);
  await expect(page.locator('#view-storage')).toContainText('Ramona works while you are online. Reload the page to try again.');
});

test('a new version is stored in the background and starts with the next start', async ({ page, ownSite, browserName }) => {
  const supported = await openAndStore(page, ownSite.appUrl);
  test.skip(!supported, `service workers are not available in ${browserName} as Playwright runs it`);
  await expect(page.locator('#offline-status')).toHaveText('Ready for offline use.');
  const first = ownSite.manifest();

  // The site is updated.
  const second = ownSite.publishNewVersion('second');
  expect(second.build).not.toBe(first.build);

  // The app is opened again. It is still the first version, whole: the page
  // and all its files come from the stored copy.
  await page.reload();
  await expect(page.locator('html[data-app="started"]')).toBeAttached();
  expect(await buildOf(page)).toBe(first.build);
  await expect(page.locator('meta[name="ramona-test"]')).toHaveCount(0);

  // Meanwhile the new version arrives and waits; the app says so.
  await page.goto(`${ownSite.appUrl}#/storage`);
  const view = page.locator('#view-storage');
  await expect(view).toContainText('A newer version of Ramona is stored. It starts the next time you open Ramona.', {
    timeout: 20_000,
  });
  await expect(page.locator('#offline-status')).toHaveText('Ready for offline use.');
  // Both versions are stored completely, side by side; the running one is untouched.
  expect(await appCaches(page)).toEqual([first.build, second.build].map((build) => `ramona-app:/own/app/:${build}`).sort());
  expect(await buildOf(page)).toBe(first.build);

  // The next start: every page of the app is closed, then it is opened again.
  const context = page.context();
  await page.close();
  const next = await context.newPage();
  await next.goto(ownSite.appUrl);
  await expect(next.locator('html[data-app="started"]')).toBeAttached();
  await expect(async () => {
    // Browsers hand over to the new version once the old pages are gone;
    // that can take a moment.
    await next.reload();
    expect(await buildOf(next)).toBe(second.build);
  }).toPass({ timeout: 20_000 });
  await expect(next.locator('meta[name="ramona-test"]')).toHaveAttribute('content', 'second');
  await expect(next.locator('#offline-status')).toHaveText('Ready for offline use.');
  // The old version is gone as a whole.
  await expect(async () => {
    expect(await appCaches(next)).toEqual([`ramona-app:/own/app/:${second.build}`]);
  }).toPass({ timeout: 10_000 });

  // And the new version works with no network.
  await ownSite.server.close();
  await next.reload();
  await expect(next.locator('html[data-app="started"]')).toBeAttached();
  expect(await buildOf(next)).toBe(second.build);
  await expect(next.locator('#offline-status')).toHaveText('Ready for offline use.');
});

test('the user can restart with a waiting version at once', async ({ page, ownSite, browserName }) => {
  const supported = await openAndStore(page, ownSite.appUrl);
  test.skip(!supported, `service workers are not available in ${browserName} as Playwright runs it`);
  await expect(page.locator('#offline-status')).toHaveText('Ready for offline use.');
  const first = ownSite.manifest();
  const second = ownSite.publishNewVersion('second');

  await page.goto(`${ownSite.appUrl}#/storage`);
  await page.reload();
  expect(await buildOf(page)).toBe(first.build);
  const restart = page.getByRole('button', { name: 'Restart with the new version' });
  await expect(restart).toBeVisible({ timeout: 20_000 });
  expect(await buildOf(page)).toBe(first.build);

  await restart.click();
  await expect(page.locator('meta[name="ramona-build"]')).toHaveAttribute('content', second.build, { timeout: 20_000 });
  await expect(page.locator('html[data-app="started"]')).toBeAttached();
  await expect(page.locator('#offline-status')).toHaveText('Ready for offline use.');
  await expect(page.getByRole('button', { name: 'Restart with the new version' })).toHaveCount(0);
  await expect(async () => {
    expect(await appCaches(page)).toEqual([`ramona-app:/own/app/:${second.build}`]);
  }).toPass({ timeout: 10_000 });
});

test('a newer version is offered, never starts while a machine is on, and says afterwards what it is', async ({ page, ownSite, installHooks, coreFacts, browserName }) => {
  const supported = await openAndStore(page, ownSite.appUrl);
  test.skip(!supported, `service workers are not available in ${browserName} as Playwright runs it`);
  await expect(page.locator('#offline-status')).toHaveText('Ready for offline use.');
  await openMachineWithTestRom(page, installHooks, coreFacts, { url: ownSite.appUrl });
  const bar = page.locator('.update-notice');
  await expect(bar).toBeHidden();
  const first = ownSite.manifest();
  await startMachine(page);
  await expectPicture(page, testRomColour());

  // The site is updated while the machine runs. Ramona looks again when the
  // page comes back into sight after a while: the clock is put forward for that.
  const second = ownSite.publishNewVersion('second');
  await page.evaluate(() => {
    const now = Date.now.bind(Date);
    Date.now = () => now() + 11 * 60 * 1000;
    document.dispatchEvent(new Event('visibilitychange'));
  });
  await expect(bar).toHaveAttribute('data-state', 'machine-on', { timeout: 20_000 });
  await expect(bar).toContainText('It can start when the machine is off, or the next time you open Ramona.');
  const update = bar.getByRole('button', { name: 'Update now' });
  await expect(update).toBeDisabled();
  // The machine runs on in the version it was started with.
  const frames = await statusNumber(page, 'frames');
  await expect.poll(() => statusNumber(page, 'frames')).toBeGreaterThan(frames);
  expect(await buildOf(page)).toBe(first.build);

  // Another window may not pull the version away from under it either.
  const other = await page.context().newPage();
  await other.goto(ownSite.appUrl);
  const otherBar = other.locator('.update-notice');
  await expect(otherBar).toHaveAttribute('data-state', 'ready', { timeout: 20_000 });
  await otherBar.getByRole('button', { name: 'Update now' }).click();
  await expect(otherBar).toContainText('Another window of Ramona has a machine on.');
  expect(await buildOf(other)).toBe(first.build);
  await other.close();

  // With the machine off, the user agrees.
  await page.getByRole('button', { name: 'Power off', exact: true }).click();
  await expect(bar).toHaveAttribute('data-state', 'ready');
  await update.click();
  await expect(page.locator('meta[name="ramona-build"]')).toHaveAttribute('content', second.build, { timeout: 20_000 });
  await expect(page.locator('html[data-app="started"]')).toBeAttached();
  await expect(bar).toContainText('Ramona was updated.');
  await bar.getByRole('link', { name: 'What’s new' }).click();
  await expect(page.getByRole('heading', { name: "What's new", exact: true })).toBeFocused();
  // What was stored is still there (requirement UPD-2): the machine is ready to start.
  await page.goto(`${ownSite.appUrl}#/machine`);
  await expect(page.getByRole('button', { name: 'Start', exact: true })).toBeEnabled();
  await bar.getByRole('button', { name: 'Close' }).click();
  await expect(bar).toBeHidden();
  await page.reload();
  await expect(page.locator('html[data-app="started"]')).toBeAttached();
  await expect(bar).toBeHidden();
});

test('a stored copy that was cleared is stored again', async ({ page, ownSite, browserName }) => {
  const supported = await openAndStore(page, ownSite.appUrl);
  test.skip(!supported, `service workers are not available in ${browserName} as Playwright runs it`);
  await expect(page.locator('#offline-status')).toHaveText('Ready for offline use.');
  const manifest = ownSite.manifest();

  // The files vanish while the service worker stays, as when a browser clears caches.
  await page.evaluate(async () => {
    for (const name of await caches.keys()) await caches.delete(name);
  });
  expect(await appCaches(page)).toEqual([]);

  await page.reload();
  await expect(page.locator('html[data-app="started"]')).toBeAttached();
  await expect(page.locator('#offline-status')).toHaveText('Ready for offline use.', { timeout: 20_000 });
  expect(await appCaches(page)).toEqual([`ramona-app:/own/app/:${manifest.build}`]);
});
