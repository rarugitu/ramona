// The app shell: it starts, the core is loaded, the views can be reached by
// keyboard, and nothing is requested from anywhere else.

import { expect, test } from './fixtures.ts';
import {
  contentSecurityPolicy,
  expectBasicAccessibility,
  expectNoSidewaysScroll,
  openApp,
  watchErrors,
  watchRequests,
} from './helpers.ts';

const VIEWS = [
  { link: 'Library', heading: 'Library', hash: '#/library' },
  { link: 'Machine', heading: 'Machine', hash: '#/machine' },
  { link: 'Profiles', heading: 'Profiles', hash: '#/profiles' },
  { link: 'ROMs', heading: 'Kickstart ROMs', hash: '#/roms' },
  { link: 'Storage', heading: 'Storage', hash: '#/storage' },
  { link: 'Help', heading: 'Help', hash: '#/help' },
] as const;

test('the app starts, loads the core and requests nothing from elsewhere', async ({ page, baseURL }) => {
  const requests = watchRequests(page, baseURL);
  const errors = watchErrors(page);
  await openApp(page);

  await expect(page).toHaveTitle('Library · Ramona');
  await expect(page.locator('.brand')).toContainText('Ramona');
  await expect(page.locator('.brand')).toContainText('Preview 0.');
  await expect(page.getByRole('navigation', { name: 'Main' }).getByRole('link')).toHaveText(VIEWS.map((view) => view.link));

  // Every view is visited, so that anything a view would fetch shows up.
  for (const view of VIEWS) {
    await page.getByRole('navigation', { name: 'Main' }).getByRole('link', { name: view.link }).click();
    await expect(page.getByRole('heading', { level: 1 })).toHaveText(view.heading);
    await expect(page).toHaveURL(new RegExp(`${view.hash}$`));
  }

  // The core answered: its version is on the Help view.
  await expect(page.locator('#view-help')).toContainText(/Emulation core: version \d+\.\d+\.\d+\./);
  await expect(page.locator('#about-version')).toHaveText(/^Version \d+\.\d+\.\d+ \(build [0-9a-f]{16}\), a preview\.$/);
  await expect(page.locator('footer')).toContainText('It is not affiliated with, or endorsed by, the owners of the Amiga trademarks');

  expect(requests.all.some((url) => url.endsWith('.wasm')), 'the core was fetched').toBe(true);
  expect(requests.foreign, 'requests to other addresses').toEqual([]);
  expect(errors).toEqual([]);
});

test('the content security policy allows only the app\u2019s own files, and is enforced', async ({ page }) => {
  // Requests that get past the policy arrive here. Nothing leaves the test
  // machine even then: they are recorded and stopped.
  const passedThePolicy: string[] = [];
  await page.route(/^https?:\/\/(?!localhost)/, (route) => {
    passedThePolicy.push(route.request().url());
    return route.abort();
  });
  await openApp(page);

  const policy = await contentSecurityPolicy(page);
  expect(policy).toContain("default-src 'none'");
  expect(policy).toContain("script-src 'self' 'wasm-unsafe-eval'");
  expect(policy).toContain("connect-src 'self'");
  expect(policy).not.toContain('unsafe-inline');
  expect(policy).not.toContain("'unsafe-eval'");
  expect(policy).not.toMatch(/https?:|\*/);

  // A request to another address is stopped by the browser.
  const violated = await page.evaluate(
    () =>
      new Promise<string>((resolve) => {
        document.addEventListener('securitypolicyviolation', (event) => resolve(event.violatedDirective));
        fetch('https://example.org/ramona-test').then(
          () => resolve('the request was allowed'),
          () => undefined,
        );
        setTimeout(() => resolve('no violation was reported'), 5000);
      }),
  );
  expect(violated).toBe('connect-src');

  // So is a picture from elsewhere, and a script written into the page.
  const blocked = await page.evaluate(
    () =>
      new Promise<string[]>((resolve) => {
        const seen: string[] = [];
        document.addEventListener('securitypolicyviolation', (event) => seen.push(event.violatedDirective.split('-')[0] ?? ''));
        const image = document.createElement('img');
        image.alt = '';
        image.src = 'https://example.org/ramona-test.png';
        const script = document.createElement('script');
        script.textContent = 'window.__inlineScriptRan = true';
        document.body.append(image, script);
        setTimeout(() => {
          image.remove();
          script.remove();
          const ran = (window as Window & { __inlineScriptRan?: boolean }).__inlineScriptRan === true;
          resolve([...new Set(seen)].sort().concat(ran ? ['the script ran'] : []));
        }, 500);
      }),
  );
  expect(blocked).toEqual(['img', 'script']);
  expect(passedThePolicy, 'requests that the policy let through').toEqual([]);
});

test('the views are reached with the keyboard alone', async ({ page, browserName }) => {
  await openApp(page);
  // Safari moves between links with Option+Tab unless the user changed a
  // system setting; other browsers use Tab.
  const next = browserName === 'webkit' ? 'Alt+Tab' : 'Tab';

  // The first stop is the skip link, which leads past the navigation.
  await page.keyboard.press(next);
  const skip = page.getByRole('link', { name: 'Skip to content' });
  await expect(skip).toBeFocused();
  await expect(skip).toBeInViewport();
  await page.keyboard.press('Enter');
  await expect(page.locator('main')).toBeFocused();
  await expect(page).toHaveURL(/\/app\/$/);
  await expect(page.getByRole('heading', { level: 1 })).toHaveText('Library');

  // From the top again: the version, which leads to what is new in it, and
  // the navigation follow the skip link, in order.
  await skip.focus();
  await page.keyboard.press(next);
  await expect(page.locator('a.brand-version')).toBeFocused();
  for (const view of VIEWS) {
    await page.keyboard.press(next);
    const link = page.getByRole('navigation', { name: 'Main' }).getByRole('link', { name: view.link });
    await expect(link).toBeFocused();
    // The focus can be seen.
    const outline = await link.evaluate((element) => getComputedStyle(element).outlineStyle);
    expect(outline, `focus ring on ${view.link}`).not.toBe('none');
  }

  // Enter opens the view and moves the focus to its heading.
  for (const view of VIEWS) {
    const link = page.getByRole('navigation', { name: 'Main' }).getByRole('link', { name: view.link });
    await link.focus();
    await page.keyboard.press('Enter');
    const heading = page.getByRole('heading', { level: 1 });
    await expect(heading).toHaveText(view.heading);
    await expect(heading).toBeFocused();
    await expect(link).toHaveAttribute('aria-current', 'page');
    await expect(page.getByRole('navigation', { name: 'Main' }).locator('[aria-current]')).toHaveCount(1);
    await expect(page).toHaveTitle(`${view.heading} · Ramona`);
  }
});

test('every view passes the basic accessibility check and fits a 1024 by 768 window', async ({ page }) => {
  await openApp(page);
  for (const view of VIEWS) {
    await page.goto(`app/${view.hash}`);
    await expect(page.getByRole('heading', { level: 1 })).toHaveText(view.heading);
    await expectBasicAccessibility(page);
    await expectNoSidewaysScroll(page);
  }
});

test('an unknown address inside the app leads to the library', async ({ page }) => {
  await openApp(page, '#/no-such-view');
  await expect(page.getByRole('heading', { level: 1 })).toHaveText('Library');
  await expect(page.locator('#view-library')).toContainText('No games yet');
  await expect(page.locator('#view-library')).toContainText('Ramona ships no games: add disk images of your own');
  await page.getByRole('link', { name: 'Set up Kickstart ROMs' }).click();
  await expect(page.getByRole('heading', { level: 1 })).toHaveText('Kickstart ROMs');
});

test('reduced motion is honoured', async ({ page }) => {
  await page.emulateMedia({ reducedMotion: 'reduce' });
  await openApp(page);
  const durations = await page.evaluate(() =>
    Array.from(document.querySelectorAll('*'), (element) => getComputedStyle(element))
      .filter((style) => parseFloat(style.transitionDuration) > 0 || parseFloat(style.animationDuration) > 0)
      .length,
  );
  expect(durations).toBe(0);
});

test('help shows the ROM guide, offline and inside the app', async ({ page }) => {
  await openApp(page, '#/help');
  const help = page.locator('#view-help');
  await expect(help.getByRole('heading', { level: 2, name: 'ROM guide' })).toBeVisible();
  await expect(help.getByRole('heading', { level: 3, name: 'Which ROM goes with which machine' })).toBeVisible();
  await expect(help.locator('.guide pre')).toContainText('amiga-<type>-<version>-<machine>.rom');
  await expect(help.locator('.guide')).toContainText('891e9a547772fe0c6c19b610baf8bc4ea7fcb785');

  // The contents list leads to a section: the address names it, and the section gets the focus.
  await help.getByRole('navigation', { name: 'On this page' }).getByRole('link', { name: 'Encoded ROMs' }).click();
  await expect(page).toHaveURL(/#\/help\/encoded-roms$/);
  await expect(page.locator('#guide-encoded-roms')).toBeFocused();
  await expect(page.locator('#guide-encoded-roms')).toBeInViewport();

  // So does a link inside the guide's text, and a section address works when opened directly.
  await help.locator('.guide a[href="#/help/aros-rom"]').first().click();
  await expect(page.locator('#guide-aros-rom')).toBeInViewport();
  await page.goto('app/#/help/checking-your-files');
  await expect(page.locator('#guide-checking-your-files')).toBeInViewport();

  // Links to other sites open in a new tab, without access to the app.
  const external = help.locator('.guide a[href^="http"]');
  expect(await external.count()).toBeGreaterThan(10);
  for (const link of await external.all()) {
    await expect(link).toHaveAttribute('target', '_blank');
    await expect(link).toHaveAttribute('rel', 'noopener noreferrer');
  }

  // The link from the ROM screen lands on the guide.
  await page.goto('app/#/roms');
  await page.getByRole('link', { name: /Read the ROM guide/ }).click();
  await expect(page.locator('#guide-rom-guide')).toBeFocused();
});

test('"Copy diagnostics" gives version, browser and log, and nothing about files', async ({ page, browserName, context }) => {
  if (browserName === 'chromium') await context.grantPermissions(['clipboard-read', 'clipboard-write']);
  await openApp(page, '#/roms');
  // An import leaves a trace in the log; the name of the file must not be in it.
  await page.locator('input[data-picker="files"]').setInputFiles({
    name: 'my-private-file-name.rom',
    mimeType: 'application/octet-stream',
    buffer: Buffer.from('not a rom'),
  });
  await expect(page.locator('#import-report .report-summary')).toContainText('1 file examined');

  await page.getByRole('navigation', { name: 'Main' }).getByRole('link', { name: 'Help' }).click();
  const area = page.getByRole('textbox', { name: 'Diagnostics text' });
  const result = page.locator('#view-help [role="status"]');
  await page.getByRole('button', { name: 'Copy diagnostics' }).click();
  // The text is made anew for the copy; the answer below it says when that is done.
  await expect(result).toHaveText(/Copied to the clipboard\.|did not allow copying/);
  const text = await area.inputValue();

  expect(text).toMatch(/^Ramona diagnostics\n/);
  expect(text).toMatch(/Version: \d+\.\d+\.\d+ \(build [0-9a-f]{16}\)/);
  expect(text).toMatch(/Core: \d+\.\d+\.\d+, \d+ ROMs in its table, stopped 0 times/);
  expect(text).toContain(`Browser: ${await page.evaluate(() => navigator.userAgent)}`);
  expect(text).toContain('Settings: {}');
  expect(text).toContain('ROMs stored: 0');
  expect(text).toMatch(/Offline copy: /);
  expect(text).toMatch(/Storage protection: /);
  expect(text).toMatch(/info\s+Import: 1 files examined\. \{"not-a-rom":1\}/);
  expect(text).not.toContain('my-private-file-name');

  if (browserName === 'chromium') {
    await expect(result).toHaveText('Copied to the clipboard.');
    expect(await page.evaluate(() => navigator.clipboard.readText())).toBe(text);
  } else {
    // This engine may refuse the clipboard under automation. Either way the
    // user is told, and the text is there to copy by hand.
    await expect(result).toHaveText(/Copied to the clipboard\.|did not allow copying/);
  }
});

test('a core that cannot be loaded is reported, and loading can be tried again', async ({ page }) => {
  // The core's file does not arrive, as with a broken connection.
  await page.route(/\.wasm$/, (route) => route.abort());
  await page.goto('app/#/roms');
  await expect(page.locator('html[data-app="started"]')).toBeAttached();

  const view = page.locator('#view-roms');
  const problem = view.getByRole('alert');
  await expect(problem).toContainText('The emulation core could not be loaded, so files cannot be examined.');
  await expect(view.getByRole('button', { name: 'Choose files…' })).toBeDisabled();
  await expect(view).toContainText('The list of machines is part of the emulation core, which could not be loaded.');
  // The rest of the app goes on: the views open, and Help says what is missing.
  await page.goto('app/#/help');
  await expect(page.locator('#view-help')).toContainText('Emulation core: not loaded.');
  await expect(page.getByRole('textbox', { name: 'Diagnostics text' })).toHaveValue(/Core: not loaded: /);

  // The connection is back.
  await page.unroute(/\.wasm$/);
  await page.goto('app/#/roms');
  await problem.getByRole('button', { name: 'Try again' }).click();
  await expect(page.locator('table.machines tbody tr').first()).toBeVisible();
  await expect(problem).toBeHidden();
  await expect(view.getByRole('button', { name: 'Choose files…' })).toBeEnabled();
});
