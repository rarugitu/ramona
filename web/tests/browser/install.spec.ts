// Installing the app (requirements OFF-6 and OFF-3). What a test can do: ask
// the browser what it thinks of the web app manifest, and open the app's
// start address without a network after the browser was closed. Pressing the
// browser's own install button, and Safari's Dock, are out of its reach.

import { mkdtempSync, rmSync } from 'node:fs';
import os from 'node:os';
import path from 'node:path';

import { chromium } from '@playwright/test';

import { expect, test } from './fixtures.ts';
import { expectBasicAccessibility, openApp, watchErrors } from './helpers.ts';
import { screenshots } from './library-helpers.ts';

test('the page names a manifest whose addresses stay in the folder of the app, and every icon can be shown', async ({ page, baseURL }) => {
  const errors = watchErrors(page);
  await openApp(page);
  const found = await page.evaluate(async () => {
    const link = document.querySelector<HTMLLinkElement>('link[rel="manifest"]');
    if (link === null) return null;
    const manifest = (await (await fetch(link.href)).json()) as { start_url: string; scope: string; icons: { src: string }[] };
    const icons = [...manifest.icons.map((icon) => new URL(icon.src, link.href).href), document.querySelector<HTMLLinkElement>('link[rel="apple-touch-icon"]')?.href ?? ''];
    const widths = await Promise.all(
      icons.map(
        (src) =>
          new Promise<number>((resolve) => {
            const image = new Image();
            image.onload = () => resolve(image.naturalWidth);
            image.onerror = () => resolve(-1);
            image.src = src;
          }),
      ),
    );
    return { start: new URL(manifest.start_url, link.href).href, scope: new URL(manifest.scope, link.href).href, icons, widths };
  });
  const folder = new URL('app/', baseURL).href;
  expect(found?.start).toBe(folder);
  expect(found?.scope).toBe(folder);
  for (const icon of found?.icons ?? []) expect(icon.startsWith(folder)).toBe(true);
  // The first is the SVG, whose width is the browser's own choice.
  expect(found?.widths.slice(1)).toEqual([192, 512, 512, 180]);
  expect(found?.widths[0]).toBeGreaterThan(0);
  expect(errors).toEqual([]);
});

test('Chromium can install the app, and its start address works with no network after the browser was closed', async ({ ownSite, browserName, launchOptions }) => {
  test.skip(browserName !== 'chromium', 'only Chromium tells a test whether a page can be installed');
  // Without a window Playwright starts a reduced Chromium of its own, which opens no app windows. The channel names the whole browser.
  const whole = launchOptions.executablePath === undefined ? { ...launchOptions, channel: 'chromium' } : launchOptions;
  const profile = mkdtempSync(path.join(os.tmpdir(), 'ramona-profile-'));
  try {
    // A browser with a profile of its own: private windows cannot install anything.
    const first = await chromium.launchPersistentContext(profile, whole);
    const page = await first.newPage();
    await page.goto(ownSite.appUrl);
    await expect(page.locator('#offline-status')).toHaveText('Ready for offline use.', { timeout: 20_000 });
    const session = await first.newCDPSession(page);
    const manifest = await session.send('Page.getAppManifest');
    expect(manifest.errors).toEqual([]);
    expect(manifest.url).toBe(`${ownSite.appUrl}manifest.webmanifest`);
    await expect.poll(async () => (await session.send('Page.getInstallabilityErrors')).installabilityErrors).toEqual([]);
    await first.close();

    // The network is gone, and the browser starts anew with the address an installed app opens, in a window without bars.
    await ownSite.server.close();
    const second = await chromium.launchPersistentContext(profile, { ...whole, args: [...(whole.args ?? []), `--app=${ownSite.appUrl}`] });
    const app = second.pages().find((candidate) => candidate.url().startsWith(ownSite.appUrl)) ?? (await second.waitForEvent('page'));
    await expect(app.locator('html[data-app="started"]')).toBeAttached({ timeout: 15_000 });
    await expect(app.locator('#offline-status')).toHaveText('Ready for offline use.');
    test.info().annotations.push({ type: 'display mode of the app window', description: String(await app.evaluate(() => window.matchMedia('(display-mode: standalone)').matches)) });
    await second.close();
  } finally {
    rmSync(profile, { recursive: true, force: true });
  }
});

test('Help says how to install the app, and that the app in the Dock has its own storage', async ({ page }) => {
  await openApp(page, '#/storage');
  const advice = page.locator('.install-advice');
  if (await advice.isVisible()) await advice.getByRole('link', { name: 'How to install Ramona' }).click();
  else await page.goto('app/#/help/start-installing-ramona');
  const heading = page.getByRole('heading', { name: 'Installing Ramona', exact: true });
  await expect(heading).toBeFocused();
  const help = page.locator('#view-help');
  await expect(help).toContainText('installing it is optional');
  await expect(help).toContainText('choose "Add to Dock" in the File menu');
  await expect(help).toContainText('It does not receive what Ramona stored in a Safari tab: ROMs and games have to be added again in the app.');
  await expectBasicAccessibility(page);
  await screenshots(page, 'help-install', heading);
});
