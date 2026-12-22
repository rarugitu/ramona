// The languages of the interface (requirement DOC-7, decision D68): the
// browser's language decides, the switch in the header changes it and is
// remembered, a game that is on goes on, and Help has the same sections in
// both languages. Also the keycaps of key combinations (requirement DOC-6).

import { diskBytes } from '../disks.ts';
import { testRomColour } from '../test-rom.ts';
import { expect, test } from './fixtures.ts';
import { expectBasicAccessibility, openApp, watchErrors } from './helpers.ts';
import { addGames, game } from './library-helpers.ts';
import { expectPicture, openMachineWithTestRom } from './machine-helpers.ts';

const POLISH_VIEWS = ['Biblioteka', 'Maszyna', 'Profile', 'ROM-y', 'Dane', 'Pomoc'];
const ENGLISH_VIEWS = ['Library', 'Machine', 'Profiles', 'ROMs', 'Storage', 'Help'];
const LONE = { name: 'Lone Star.adf', bytes: diskBytes(3) };

test.describe('in a browser that prefers Polish', () => {
  test.use({ locale: 'pl-PL' });

  test('the app is in Polish, and the switch shows it in English, which is remembered', async ({ page }) => {
    const errors = watchErrors(page);
    await openApp(page);
    await expect(page.locator('html')).toHaveAttribute('lang', 'pl');
    await expect(page.locator('.app-nav a')).toHaveText(POLISH_VIEWS);
    await expectBasicAccessibility(page);

    await page.locator('.app-footer').getByRole('button', { name: 'Show Ramona in English' }).click();
    await expect(page.locator('html')).toHaveAttribute('lang', 'en');
    await expect(page.locator('.app-nav a')).toHaveText(ENGLISH_VIEWS);
    await page.reload();
    await expect(page.locator('html[data-app="started"]')).toBeAttached();
    await expect(page.locator('.app-nav a')).toHaveText(ENGLISH_VIEWS);

    await page.locator('.app-footer').getByRole('button', { name: 'Pokaż Ramonę po polsku' }).click();
    await expect(page.locator('html')).toHaveAttribute('lang', 'pl');
    await expect(page.locator('.app-nav a')).toHaveText(POLISH_VIEWS);
    expect(errors).toEqual([]);
  });

  test('Help in Polish has the page about the Amiga, and its sections are at the addresses of the English ones', async ({ page }) => {
    await openApp(page, '#/help/encoded-roms');
    const help = page.locator('#view-help');
    // The same address leads to the same section, now with a Polish heading.
    const encoded = help.locator('#guide-encoded-roms');
    await expect(encoded).toBeFocused();
    await expect(encoded).not.toHaveText('Encoded ROMs');
    for (const id of ['guide-amiga', 'guide-start-troubleshooting', 'guide-start-installing-ramona', 'guide-aros-rom', 'guide-checking-your-files']) {
      await expect(help.locator(`[id="${id}"]`)).toHaveCount(1);
    }
    await expect(help.locator('#guide-amiga')).not.toHaveText('About the Amiga');
    await expect(help.locator('#guide-whats-new')).toBeAttached();
    await expect(help).toContainText('Wersja ');
    await expectBasicAccessibility(page);
  });
});

test('the project page and the ROM guide page link to each other\u2019s other language', async ({ page }) => {
  await page.goto('./');
  await page.getByRole('link', { name: 'Polski' }).click();
  await expect(page.locator('html')).toHaveAttribute('lang', 'pl');
  await page.locator('a[href="../rom-guide/pl/"]').click();
  await expect(page.locator('html')).toHaveAttribute('lang', 'pl');
  await expect(page.locator('#encoded-roms')).toHaveCount(1);
  await page.getByRole('link', { name: 'English' }).click();
  await expect(page.locator('html')).toHaveAttribute('lang', 'en');
  await expect(page.locator('#encoded-roms')).toHaveText('Encoded ROMs');
  await page.getByRole('link', { name: 'Ramona', exact: true }).click();
  await expect(page.getByRole('heading', { level: 1 })).toHaveText('Ramona');
  await expect(page.locator('html')).toHaveAttribute('lang', 'en');
});

test('a game that is on goes on after the language is switched', async ({ page, installHooks, coreFacts }) => {
  const errors = watchErrors(page);
  await openMachineWithTestRom(page, installHooks, coreFacts);
  await page.goto('app/#/library');
  await addGames(page, [LONE]);
  await game(page, 'Lone Star').getByRole('button', { name: 'Play Lone Star' }).click();
  await expect(page.locator('#machine-status')).toHaveAttribute('data-phase', 'running');
  await expectPicture(page, testRomColour());

  await page.getByRole('button', { name: 'Pokaż Ramonę po polsku' }).click();
  await expect(page.locator('html')).toHaveAttribute('lang', 'pl');
  await expect(page).toHaveURL(/#\/machine$/);
  await expect(page.locator('#machine-status')).toHaveAttribute('data-phase', 'running');
  await expectPicture(page, testRomColour());
  expect(errors).toEqual([]);
});

test('key combinations in the text are keycaps; the drawing of the Amiga keyboard keeps its own keys', async ({ page }) => {
  await openApp(page, '#/help/keyboard');
  const help = page.locator('#view-help');
  const first = help.locator('table kbd.keys').first();
  await expect(first).toBeVisible();
  // The text reads as before: the keys and the "+" between them.
  await expect(first).toHaveText(/^(Ctrl\+Alt|Control\+Option)\+O$/);
  await expect(first.locator('kbd.key')).toHaveCount(3);
  // Screen readers get the same words, without spaces put in between.
  await expect(help.getByRole('rowheader', { name: /^(Ctrl\+Alt|Control\+Option)\+O$/ })).toBeVisible();
  await expect(help.locator('.map-board kbd')).toHaveCount(0);
  // The ends of ranges are keys too, and Comma and Period show their signs.
  const range = help.locator('tr', { hasText: 'F1 to F10' });
  await expect(range.locator('kbd.key')).toHaveText([/^(Ctrl|Control)$/, /^(Alt|Option)$/, '1', '0', 'F1', 'F10']);
  const comma = help.locator('tr', { hasText: 'left Amiga' }).locator('kbd.key').last();
  await expect(comma).toHaveAttribute('data-symbol', ',');
  expect(await comma.evaluate((element) => getComputedStyle(element, '::before').content)).toContain(',');
  await expectBasicAccessibility(page);
});

test.describe('on a Mac', () => {
  test.beforeEach(async ({ page }) => {
    await page.addInitScript(() => {
      Object.defineProperty(Navigator.prototype, 'platform', { get: () => 'MacIntel' });
    });
  });

  test('the modifier keys show their symbols, and their names stay for screen readers', async ({ page }) => {
    await openApp(page, '#/help/keyboard');
    const first = page.locator('#view-help table kbd.keys').first();
    await expect(first).toHaveText('Control+Option+O');
    const control = first.locator('kbd.key').nth(0);
    await expect(control).toHaveAttribute('data-symbol', '⌃');
    await expect(control).toHaveAttribute('title', 'Control');
    await expect(first.locator('kbd.key').nth(1)).toHaveAttribute('data-symbol', '⌥');
    const shown = await control.evaluate((element) => getComputedStyle(element, '::before').content);
    expect(shown).toContain('⌃');
    // The "+" is not shown between symbols.
    await expect(first.locator('.plus').first()).toHaveClass(/unseen/);
    await expect(page.locator('#view-help').getByRole('rowheader', { name: 'Control+Option+O', exact: true })).toBeVisible();
  });
});
