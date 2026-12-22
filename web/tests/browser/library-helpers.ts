// What the browser tests of games, their settings and their pictures share.

import { expect, type Locator, type Page } from '@playwright/test';

export interface TestFile {
  name: string;
  bytes: Uint8Array;
}

const asUpload = (file: TestFile): { name: string; mimeType: string; buffer: Buffer } => ({
  name: file.name,
  mimeType: 'application/octet-stream',
  buffer: Buffer.from(file.bytes),
});

/** Hands disk images to the Library view through its file picker, and waits for the report. */
export async function addGames(page: Page, files: readonly TestFile[]): Promise<void> {
  await page.locator('input[data-picker="game-files"]').setInputFiles(files.map(asUpload));
  await expect(page.locator('#view-library .progress')).toHaveText('');
}

/** Hands files to the ROMs view through its file picker. */
export async function offerRoms(page: Page, files: readonly TestFile[]): Promise<void> {
  await page.locator('input[data-picker="files"]').setInputFiles(files.map(asUpload));
  await expect(page.locator('#import-report .report-summary')).toContainText(`${files.length} file`);
}

export function game(page: Page, title: string): Locator {
  return page.locator(`#library-games li.game[data-game="${title}"]`);
}

export async function openDetails(page: Page, title: string): Promise<Locator> {
  const card = game(page, title);
  if ((await card.getAttribute('data-open')) !== 'true') await card.getByRole('button', { name: `Details of ${title}` }).click();
  await expect(card).toHaveAttribute('data-open', 'true');
  return card;
}

/** A button of the overlay over the picture. */
export function overlayButton(page: Page, name: string): Locator {
  return page.getByRole('button', { name: `${name} (overlay)`, exact: true });
}

/** Makes a profile of the user's own that starts like another one, and leaves it open on the Profiles view (requirement IN-12). */
export async function makeProfile(page: Page, name: string, from = 'Standard'): Promise<Locator> {
  await page.getByRole('navigation', { name: 'Main' }).getByRole('link', { name: 'Profiles' }).click();
  const view = page.locator('#view-profiles');
  await view.locator('.profile-list').getByRole('button', { name: from }).first().click();
  await view.getByRole('button', { name: /^Make a copy/ }).click();
  await expect(view.getByLabel('Name', { exact: true })).toBeFocused();
  await view.getByLabel('Name', { exact: true }).fill(name);
  await expect(view.locator('.profile-editor h2')).toHaveText(name);
  return view;
}

/** Takes screenshots at the two window sizes the shell is looked at in, with `place` in view, if `RAMONA_SCREENSHOTS` names a folder for them. */
export async function screenshots(page: Page, name: string, place?: Locator): Promise<void> {
  const folder = process.env['RAMONA_SCREENSHOTS'];
  // WebKit takes a screenshot by way of a style sheet, which the app's content security policy refuses and reports.
  if (folder === undefined || folder === '' || page.context().browser()?.browserType().name() !== 'chromium') return;
  const before = page.viewportSize();
  for (const size of [
    { width: 1024, height: 768 },
    { width: 1280, height: 800 },
  ]) {
    await page.setViewportSize(size);
    await place?.evaluate((element) => element.scrollIntoView({ block: 'center' }));
    await page.screenshot({ path: `${folder}/${name}-${size.width}.png`, scale: 'css' });
  }
  if (before !== null) await page.setViewportSize(before);
}
