// The project page and the ROM guide page (decision D44 in docs/PRD.md).

import { expect, test } from './fixtures.ts';
import { contentSecurityPolicy, expectBasicAccessibility, expectNoSidewaysScroll, watchErrors, watchRequests } from './helpers.ts';

test('the project page says what Ramona is and where it stands', async ({ page, baseURL }) => {
  const requests = watchRequests(page, baseURL);
  const errors = watchErrors(page);
  await page.goto('./');

  await expect(page).toHaveTitle('Ramona');
  await expect(page.getByRole('heading', { level: 1 })).toHaveText('Ramona');
  await expect(page.locator('.lead')).toContainText('An Amiga emulator for your web browser.');
  await expect(page.getByRole('heading', { name: 'Status' })).toBeVisible();
  await expect(page.locator('main')).toContainText(/Public preview, version \d+\.\d+\.\d+\. The emulator runs, but only a few games have been tried on it/);

  await expect(page.getByRole('link', { name: 'The repository on GitHub' })).toHaveAttribute(
    'href',
    'https://github.com/rarugitu/ramona',
  );
  await expect(page.getByRole('link', { name: 'The ROM guide' })).toHaveAttribute('href', 'rom-guide/');
  await expect(page.locator('footer')).toContainText(
    'It is not affiliated with, or endorsed by, the owners of the Amiga trademarks, Cloanto or Hyperion Entertainment.',
  );

  await expectBasicAccessibility(page);
  await expectNoSidewaysScroll(page);
  expect(requests.all.length).toBeGreaterThan(0);
  expect(requests.foreign, 'requests to other addresses').toEqual([]);
  expect(errors).toEqual([]);
});

test('the project page loads nothing but its own files and runs no script', async ({ page }) => {
  await page.goto('./');
  const policy = await contentSecurityPolicy(page);
  expect(policy).toContain("default-src 'none'");
  expect(policy).not.toContain('script-src');
  expect(policy).not.toContain('unsafe-inline');
  expect(policy).not.toMatch(/https?:/);
  expect(await page.locator('script').count()).toBe(0);
});

test('the project page leads to the ROM guide, the app and the storage test', async ({ page }) => {
  await page.goto('./');
  await page.getByRole('link', { name: 'The ROM guide' }).click();
  await expect(page.getByRole('heading', { level: 1 })).toHaveText('ROM guide');
  await page.getByRole('link', { name: 'Ramona', exact: true }).click();
  await expect(page.getByRole('heading', { level: 1 })).toHaveText('Ramona');

  await page.getByRole('link', { name: 'Open the app' }).click();
  await expect(page).toHaveURL(/\/app\/$/);
  await expect(page.locator('html[data-app="started"]')).toBeAttached();
  await page.goBack();
  await page.getByRole('link', { name: 'The Safari storage test' }).click();
  await expect(page.getByRole('heading', { level: 1 })).toHaveText('Ramona storage test');
});

test('the ROM guide page is the guide from the repository', async ({ page, baseURL }) => {
  const requests = watchRequests(page, baseURL);
  const errors = watchErrors(page);
  await page.goto('rom-guide/');

  await expect(page).toHaveTitle('ROM guide · Ramona');
  await expect(page.getByRole('heading', { name: 'Which ROM goes with which machine' })).toBeVisible();
  expect(await page.locator('table').count()).toBeGreaterThanOrEqual(10);
  // The naming pattern is shown as code, with its angle brackets intact.
  await expect(page.locator('pre')).toContainText('amiga-<type>-<version>-<machine>.rom');

  // A link inside the guide leads to its section.
  await page.getByRole('link', { name: 'encoded ROMs' }).first().click();
  await expect(page).toHaveURL(/#encoded-roms$/);
  await expect(page.locator('#encoded-roms')).toBeInViewport();

  // Links to other sites are for the reader to follow, in a new tab.
  const external = page.locator('main a[href^="http"]');
  expect(await external.count()).toBeGreaterThan(10);
  for (const link of await external.all()) {
    await expect(link).toHaveAttribute('target', '_blank');
    await expect(link).toHaveAttribute('rel', 'noopener noreferrer');
  }

  await expectBasicAccessibility(page);
  await expectNoSidewaysScroll(page);
  expect(requests.foreign, 'requests to other addresses').toEqual([]);
  expect(errors).toEqual([]);
});
