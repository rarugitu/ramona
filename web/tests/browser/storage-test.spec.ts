// The Safari storage test page (the experiment for question Q3 of the PRD).
// What Safari does over two weeks cannot be tested here; what can be tested
// is that the page writes its markers, finds them again, notices a cleared
// kind of storage, and never asks for permanent storage by itself.

import type { Page } from '@playwright/test';

import { expect, test } from './fixtures.ts';
import { contentSecurityPolicy, expectBasicAccessibility, expectNoSidewaysScroll, watchErrors, watchRequests } from './helpers.ts';

const KINDS = ['IndexedDB', 'Cache Storage', 'Origin private file system (OPFS)', 'localStorage'] as const;
const OPFS = 'Origin private file system (OPFS)';

interface MarkerRow {
  kind: string;
  state: string;
  text: string;
  visits: string;
  id: string;
}

async function openTestPage(page: Page, url = 'storage-test/'): Promise<void> {
  await page.goto(url);
  await expect(page.locator('html[data-storage-test="done"]')).toBeAttached({ timeout: 20_000 });
}

function markers(page: Page): Promise<MarkerRow[]> {
  return page.locator('#markers tbody tr').evaluateAll((rows) =>
    rows.map((row) => ({
      kind: row.getAttribute('data-kind') ?? '',
      state: row.querySelector('td')?.getAttribute('data-state') ?? '',
      text: row.querySelector('td')?.textContent ?? '',
      visits: row.querySelectorAll('td')[3]?.textContent ?? '',
      id: row.querySelectorAll('td')[4]?.textContent ?? '',
    })),
  );
}

/**
 * The kinds of storage that work in this browser as the test runs it. A
 * kind that fails is reported by the page as failed, and the test says so
 * in its annotations instead of passing over it in silence.
 */
function workingKinds(rows: MarkerRow[], browserName: string): string[] {
  const broken = rows.filter((row) => row.state === 'error' || row.state === 'unavailable');
  for (const row of broken) {
    test.info().annotations.push({
      type: 'not tested',
      description: `${row.kind}, which does not work in ${browserName} as it runs here. The page reports: ${row.text}`,
    });
  }
  // Only the file system may be missing: the build of WebKit that Playwright
  // provides for Linux fails every OPFS call. The other three must work.
  expect(broken.map((row) => row.kind).filter((kind) => kind !== OPFS), 'kinds that must work everywhere').toEqual([]);
  return rows.filter((row) => !broken.includes(row)).map((row) => row.kind);
}

test('the first visit writes a marker into every kind of storage', async ({ page, baseURL, browserName }) => {
  const requests = watchRequests(page, baseURL);
  const errors = watchErrors(page);
  await openTestPage(page);

  await expect(page).toHaveTitle('Storage test · Ramona');
  const rows = await markers(page);
  expect(rows.map((row) => row.kind)).toEqual([...KINDS]);
  const working = workingKinds(rows, browserName);
  expect(working.length).toBeGreaterThanOrEqual(3);
  for (const row of rows.filter((entry) => working.includes(entry.kind))) {
    expect(row.state, row.kind).toBe('new');
    expect(row.text, row.kind).toContain('written just now');
    expect(row.visits, row.kind).toBe('1');
    expect(row.id, row.kind).toMatch(/^[0-9a-f-]{8,}$/);
  }
  // Every kind got a marker of its own.
  expect(new Set(rows.filter((row) => working.includes(row.kind)).map((row) => row.id)).size).toBe(working.length);

  await expect(page.locator('#verdict')).toHaveAttribute('data-verdict', 'first');
  await expect(page.locator('#verdict')).toContainText('Nothing was stored in');
  await expect(page.locator('#fact-mode')).toHaveText('a tab in the browser');
  await expect(page.locator('#fact-persisted')).toHaveText(/^(yes|no|not available)/);
  await expect(page.locator('#fact-persist-log')).toHaveText('none so far');
  await expect(page.locator('#fact-user-agent')).toHaveText(await page.evaluate(() => navigator.userAgent));
  await expect(page.locator('#fact-estimate')).toHaveText(/used of|not available/);
  await expect(page.locator('#visits tbody tr')).toHaveCount(1);

  // The IndexedDB marker comes with about a megabyte of data, as a ROM would.
  const blobSize = await page.evaluate(
    () =>
      new Promise<number>((resolve) => {
        const opening = indexedDB.open('ramona-storage-test');
        opening.onsuccess = () => {
          const database = opening.result;
          const store = database.transaction(database.objectStoreNames[0] ?? '', 'readonly').objectStore(database.objectStoreNames[0] ?? '');
          const all = store.getAll();
          all.onsuccess = () => {
            let largest = 0;
            const measure = (value: unknown): void => {
              if (value instanceof Blob) largest = Math.max(largest, value.size);
              else if (value instanceof ArrayBuffer || ArrayBuffer.isView(value)) largest = Math.max(largest, value.byteLength);
              else if (value !== null && typeof value === 'object') Object.values(value).forEach(measure);
            };
            (all.result as unknown[]).forEach(measure);
            database.close();
            resolve(largest);
          };
        };
        opening.onerror = () => resolve(-1);
      }),
  );
  expect(blobSize).toBe(1024 * 1024);

  await expectBasicAccessibility(page);
  await expectNoSidewaysScroll(page);
  expect(requests.foreign, 'requests to other addresses').toEqual([]);
  expect(errors.filter((error) => !/OPFS|file system/i.test(error))).toEqual([]);
});

test('the markers are found again on the next visits, and visits are counted', async ({ page, browserName }) => {
  await openTestPage(page);
  const first = await markers(page);
  const working = workingKinds(first, browserName);

  await page.reload();
  await expect(page.locator('html[data-storage-test="done"]')).toBeAttached({ timeout: 20_000 });
  const second = await markers(page);
  for (const row of second.filter((entry) => working.includes(entry.kind))) {
    expect(row.state, row.kind).toBe('kept');
    expect(row.text, row.kind).toContain('still there');
    expect(row.visits, row.kind).toBe('2');
    // The same marker as before, not a new one.
    expect(row.id, row.kind).toBe(first.find((entry) => entry.kind === row.kind)?.id);
  }
  await expect(page.locator('#verdict')).toHaveAttribute('data-verdict', 'kept');
  await expect(page.locator('#verdict')).toContainText('Everything is still here.');
  await expect(page.locator('#visits tbody tr')).toHaveCount(2);

  // A third visit in a new tab of the same browser: the storage is shared.
  const other = await page.context().newPage();
  await openTestPage(other);
  const third = await markers(other);
  for (const row of third.filter((entry) => working.includes(entry.kind))) {
    expect(row.state, row.kind).toBe('kept');
    expect(row.visits, row.kind).toBe('3');
  }
  await other.close();
});

test('the marker in the origin private file system is kept', async ({ page, browserName }) => {
  await openTestPage(page);
  const first = (await markers(page)).find((row) => row.kind === OPFS);
  test.skip(
    first?.state === 'error' || first?.state === 'unavailable',
    `the origin private file system does not work in ${browserName} as it runs here; the page reports: ${first?.text}`,
  );
  expect(first?.state).toBe('new');
  await page.reload();
  await expect(page.locator('html[data-storage-test="done"]')).toBeAttached({ timeout: 20_000 });
  const second = (await markers(page)).find((row) => row.kind === OPFS);
  expect(second?.state).toBe('kept');
  expect(second?.id).toBe(first?.id);
  expect(second?.visits).toBe('2');
});

test('a kind of storage that was cleared in between is pointed out', async ({ page, browserName }) => {
  await openTestPage(page);
  workingKinds(await markers(page), browserName);

  // The browser clears one kind and leaves the others, as Safari may.
  await page.evaluate(() => localStorage.clear());
  await page.reload();
  await expect(page.locator('html[data-storage-test="done"]')).toBeAttached({ timeout: 20_000 });

  const rows = await markers(page);
  const cleared = rows.find((row) => row.kind === 'localStorage');
  expect(cleared?.state).toBe('cleared');
  expect(cleared?.text).toContain('cleared: was empty, written again just now');
  expect(cleared?.visits).toBe('1');
  expect(rows.find((row) => row.kind === 'IndexedDB')?.state).toBe('kept');
  expect(rows.find((row) => row.kind === 'IndexedDB')?.visits).toBe('2');
  await expect(page.locator('#verdict')).toHaveAttribute('data-verdict', 'cleared');
  await expect(page.locator('#verdict')).toContainText('Some storage was cleared: localStorage was empty');
  // The visit log shows the earlier visit as missing from the cleared kind.
  await expect(page.locator('#visits tbody tr')).toHaveCount(2);
  await expect(page.locator('#visits tbody tr').last()).toContainText('no');
  await expect(page.locator('#results')).toHaveValue(/- localStorage: CLEARED \(was empty, written again\)/);
});

test('permanent storage is asked for only when the button is pressed', async ({ page }) => {
  await page.addInitScript(() => {
    const state = { asked: 0, persisted: false };
    (window as Window & { __persist?: typeof state }).__persist = state;
    // On the prototype, not on `navigator.storage` itself: WebKit may make
    // that object anew, and a method put on the old one would be gone.
    StorageManager.prototype.persisted = () => Promise.resolve(state.persisted);
    StorageManager.prototype.persist = () => {
      state.asked += 1;
      state.persisted = true;
      return Promise.resolve(true);
    };
  });
  const asked = (): Promise<number> =>
    page.evaluate(() => (window as Window & { __persist?: { asked: number } }).__persist?.asked ?? -1);

  await openTestPage(page);
  await page.reload();
  await expect(page.locator('html[data-storage-test="done"]')).toBeAttached({ timeout: 20_000 });
  expect(await asked()).toBe(0);
  await expect(page.locator('#fact-persisted')).toHaveText('no');
  await expect(page.locator('#fact-persist-log')).toHaveText('none so far');

  await page.getByRole('button', { name: 'Ask the browser to keep this storage' }).click();
  await expect(page.locator('#persist-result')).toHaveText('The browser answered: granted. It says it will keep this storage.');
  expect(await asked()).toBe(1);
  await expect(page.locator('#fact-persisted')).toHaveText('yes');
  await expect(page.locator('#fact-persist-log')).toContainText('in a tab: granted (before: no)');
  await expect(page.locator('#results')).toHaveValue(/persist\(\) requests: .* in a tab: granted \(before: no\)/);

  // The request is part of the record and is still there on the next visit.
  await page.reload();
  await expect(page.locator('html[data-storage-test="done"]')).toBeAttached({ timeout: 20_000 });
  await expect(page.locator('#fact-persist-log')).toContainText('in a tab: granted (before: no)');
  expect(await asked()).toBe(0);
});

test('"Copy results" gives the whole record as text', async ({ page, browserName, context }) => {
  if (browserName === 'chromium') await context.grantPermissions(['clipboard-read', 'clipboard-write']);
  await openTestPage(page);
  const text = await page.locator('#results').inputValue();
  expect(text).toMatch(/^Ramona storage test results\n/);
  expect(text).toMatch(/Page build: [0-9a-f]{16}/);
  expect(text).toContain('Running as: a tab in the browser');
  expect(text).toContain(`User agent: ${await page.evaluate(() => navigator.userAgent)}`);
  expect(text).toMatch(/persisted\(\): (yes|no|not available)/);
  expect(text).toContain('persist() requests: none so far');
  expect(text).toMatch(/estimate\(\): /);
  expect(text).toMatch(/Service worker: /);
  for (const kind of KINDS) expect(text).toContain(`- ${kind}: `);
  expect(text).toContain('Visit log, per kind of storage');

  await page.getByRole('button', { name: 'Copy results' }).click();
  if (browserName === 'chromium') {
    await expect(page.locator('#copy-result')).toHaveText('Copied to the clipboard.');
    expect(await page.evaluate(() => navigator.clipboard.readText())).toBe(text);
  } else {
    await expect(page.locator('#copy-result')).toHaveText(/Copied to the clipboard\.|did not allow copying/);
  }
});

test('the page explains the two-week procedure and where its facts come from', async ({ page }) => {
  await openTestPage(page);
  const procedure = page.locator('section[aria-labelledby="procedure-title"]');
  await expect(procedure.getByRole('heading', { level: 2 })).toHaveText('The two-week test');
  await expect(procedure.getByRole('heading', { level: 3 })).toHaveText([
    'Day 0, in a Safari tab',
    'Day 0, in the Dock app',
    'The first week: stay away',
    'After seven days of Safari use',
    'The second week: stay away again',
    'After another seven days of Safari use',
    'What to report',
  ]);
  await expect(procedure).toContainText('Safari copies the site’s cookies to the web app and does not copy any other kind of local storage');
  await expect(procedure.getByRole('link', { name: 'notes on Safari 17.0' })).toHaveAttribute(
    'href',
    'https://webkit.org/blog/14445/webkit-features-in-safari-17-0/',
  );
  for (const link of await procedure.locator('a[href^="http"]').all()) {
    await expect(link).toHaveAttribute('rel', 'noopener noreferrer');
    await expect(link).toHaveAttribute('target', '_blank');
  }
  const policy = await contentSecurityPolicy(page);
  expect(policy).toContain("default-src 'none'");
  expect(policy).not.toContain('wasm');
  expect(policy).not.toMatch(/https?:|unsafe-inline/);
});

test('"Start over" deletes the test data after a second press', async ({ page, browserName }) => {
  await openTestPage(page);
  const working = workingKinds(await markers(page), browserName);
  const reset = page.locator('#reset');
  await reset.click();
  await expect(reset).toHaveText('Press again to delete the test data');
  await reset.click();
  if (working.includes(OPFS)) {
    await expect(page.locator('#reset-result')).toHaveText('Deleted. Reload the page to write fresh markers.');
  } else {
    // Where the file system does not work, deleting from it fails as well,
    // and the page says so. Everything else is deleted.
    await expect(page.locator('#reset-result')).toHaveText(/^Not everything could be deleted: Origin private file system \(OPFS\): [^;]+$/);
  }

  await page.reload();
  await expect(page.locator('html[data-storage-test="done"]')).toBeAttached({ timeout: 20_000 });
  await expect(page.locator('#verdict')).toHaveAttribute('data-verdict', 'first');
  for (const row of (await markers(page)).filter((entry) => working.includes(entry.kind))) {
    expect(row.state, row.kind).toBe('new');
    expect(row.visits, row.kind).toBe('1');
  }
});

test('the page works with no network after the first visit, and keeps its markers', async ({ page, ownSite, browserName }) => {
  await openTestPage(page, ownSite.storageTestUrl);
  const worker = (await page.locator('#fact-worker').textContent()) ?? '';
  test.skip(/not available|could not be registered/i.test(worker), `service workers are not available in ${browserName} as Playwright runs it`);
  const first = await markers(page);
  const working = workingKinds(first, browserName);

  // The page's own worker stores the page; then the network goes away.
  await page.evaluate(async () => {
    await navigator.serviceWorker.ready;
  });
  await expect(async () => {
    const names = await page.evaluate(() => caches.keys());
    expect(names.some((name) => name.startsWith('ramona-storage-test-page:'))).toBe(true);
  }).toPass({ timeout: 20_000 });
  await ownSite.server.close();

  await page.reload();
  await expect(page.locator('html[data-storage-test="done"]')).toBeAttached({ timeout: 20_000 });
  await expect(page.getByRole('heading', { level: 1 })).toHaveText('Ramona storage test');
  for (const row of (await markers(page)).filter((entry) => working.includes(entry.kind))) {
    expect(row.state, row.kind).toBe('kept');
    expect(row.visits, row.kind).toBe('2');
  }
  // The page's worker left the marker cache alone.
  expect(await page.evaluate(() => caches.has('ramona-storage-test-marker'))).toBe(true);
});
