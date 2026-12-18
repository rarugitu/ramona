// Offline use and updates (requirements OFF-1 to OFF-3, UPD-1, and
// constraint A4: a version is stored completely or not at all).
//
// Each test has a server of its own, so that "no network" is real: the
// server is simply stopped, which works the same in every browser engine.

import { appendFileSync } from 'node:fs';
import path from 'node:path';

import type { Page } from '@playwright/test';

import { expect, test } from './fixtures.ts';
import { watchErrors } from './helpers.ts';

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
