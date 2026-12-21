// What the browser tests share.

import { expect, type Page, type Request } from '@playwright/test';

import { encodedRomBytes, madeUpBytes } from '../unit/helpers.ts';

export { encodedRomBytes, madeUpBytes };

/**
 * Watches every request a page makes and collects those that go anywhere
 * but the site's own address. Requirement OFF-4: there must be none.
 */
export function watchRequests(page: Page, baseURL: string | undefined): { all: string[]; foreign: string[] } {
  const all: string[] = [];
  const foreign: string[] = [];
  const own = new URL(baseURL ?? 'http://localhost').origin;
  page.on('request', (request: Request) => {
    const url = request.url();
    // `data:` and `blob:` addresses are content the page already holds, not requests to anywhere.
    if (url.startsWith('data:') || url.startsWith('blob:')) return;
    all.push(url);
    if (new URL(url).origin !== own) foreign.push(url);
  });
  return { all, foreign };
}

/** Collects errors the page reports: uncaught exceptions, console errors and violations of the content security policy. */
export function watchErrors(page: Page): string[] {
  const errors: string[] = [];
  page.on('pageerror', (error) => errors.push(`exception: ${error.message}`));
  page.on('console', (message) => {
    if (message.type() === 'error') errors.push(`console: ${message.text()}`);
  });
  return errors;
}

/** Opens the app and waits until the shell and the core are up. */
export async function openApp(page: Page, route = ''): Promise<void> {
  await page.goto(`app/${route}`);
  await expect(page.locator('html[data-app="started"]')).toBeAttached();
  // The machines come from the core: once they are listed, the core is loaded.
  await page.waitForFunction(() => document.querySelectorAll('table.machines tbody tr').length > 0);
}

/**
 * A basic accessibility check, written for this project. It is a sanity
 * check, not an audit: one main heading, a language, a title, and a name
 * for every control and every picture.
 */
export async function expectBasicAccessibility(page: Page): Promise<void> {
  const problems = await page.evaluate(() => {
    const found: string[] = [];
    const visible = (element: Element): boolean => {
      for (let node: Element | null = element; node !== null; node = node.parentElement) {
        if (node.hasAttribute('hidden') || getComputedStyle(node).display === 'none') return false;
      }
      return true;
    };
    const describe = (element: Element): string => element.outerHTML.slice(0, 120);
    const textOf = (id: string): string => document.getElementById(id)?.textContent?.trim() ?? '';
    const accessibleName = (element: Element): string => {
      const labelledBy = element.getAttribute('aria-labelledby');
      if (labelledBy !== null) return labelledBy.split(/\s+/).map(textOf).join(' ').trim();
      const label = element.getAttribute('aria-label');
      if (label !== null) return label.trim();
      if (element instanceof HTMLInputElement || element instanceof HTMLTextAreaElement || element instanceof HTMLSelectElement) {
        const labels = Array.from(element.labels ?? []);
        if (labels.length > 0) return labels.map((item) => item.textContent?.trim() ?? '').join(' ');
        return element.getAttribute('title')?.trim() ?? '';
      }
      if (element instanceof HTMLImageElement) return element.alt.trim();
      return element.textContent?.trim() ?? '';
    };

    if ((document.documentElement.getAttribute('lang') ?? '') === '') found.push('the page names no language');
    if (document.title.trim() === '') found.push('the page has no title');

    const mainHeadings = Array.from(document.querySelectorAll('h1')).filter(visible);
    if (mainHeadings.length !== 1) found.push(`${mainHeadings.length} main headings are visible, not 1`);

    for (const control of document.querySelectorAll('button, input, select, textarea, a[href], [role="button"]')) {
      if (control instanceof HTMLInputElement && control.type === 'hidden') continue;
      if (accessibleName(control) === '') found.push(`no name: ${describe(control)}`);
    }
    // Every button that can be seen has a hover text that says more than its label.
    for (const control of Array.from(document.querySelectorAll('button')).filter(visible)) {
      const hint = control.getAttribute('title')?.trim() ?? '';
      if (hint === '') found.push(`a button without a hover text: ${describe(control)}`);
      else if (hint.toLowerCase() === (control.textContent?.trim() ?? '').toLowerCase()) found.push(`a hover text that only repeats the label: ${describe(control)}`);
    }
    for (const image of document.querySelectorAll('img, svg[role="img"]')) {
      if (accessibleName(image) === '' && image.getAttribute('alt') === null) found.push(`no text for: ${describe(image)}`);
    }
    for (const table of Array.from(document.querySelectorAll('table')).filter(visible)) {
      if (table.querySelector('th') === null) found.push(`a table without header cells: ${describe(table)}`);
    }
    const ids = Array.from(document.querySelectorAll('[id]'), (element) => element.id);
    for (const id of new Set(ids.filter((id, index) => ids.indexOf(id) !== index))) found.push(`the id ${id} is used twice`);
    for (const element of document.querySelectorAll('[aria-labelledby], [aria-describedby], label[for]')) {
      for (const attribute of ['aria-labelledby', 'aria-describedby', 'for']) {
        for (const id of (element.getAttribute(attribute) ?? '').split(/\s+/).filter((part) => part !== '')) {
          if (document.getElementById(id) === null) found.push(`${attribute} points at the missing id ${id}`);
        }
      }
    }
    // Controls that can be seen are large enough to touch: 44 by 44 CSS
    // pixels (iPad readiness rule 2). Links inside running text are exempt.
    for (const control of Array.from(document.querySelectorAll('button, nav.app-nav a, a.action')).filter(visible)) {
      const box = control.getBoundingClientRect();
      if (box.width > 0 && (box.height < 43.5 || box.width < 43.5)) {
        found.push(`smaller than 44 pixels (${box.width.toFixed(0)} x ${box.height.toFixed(0)}): ${describe(control)}`);
      }
    }
    return found;
  });
  expect(problems, problems.join('\n')).toEqual([]);
}

/**
 * The name a download may have when the app called it `name`: WebKit as
 * Playwright runs it on some systems puts an underscore for a space.
 */
export function downloadName(name: string): RegExp {
  const escaped = name.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
  return new RegExp(`^${escaped.replaceAll(' ', '[ _]')}$`);
}

/** Whether the page fits its window without scrolling sideways. */
export async function expectNoSidewaysScroll(page: Page): Promise<void> {
  const overflow = await page.evaluate(() => document.documentElement.scrollWidth - document.documentElement.clientWidth);
  expect(overflow, 'the page is wider than the window').toBeLessThanOrEqual(0);
}

/** The content security policy of the current page, as its `<meta>` element states it. */
export async function contentSecurityPolicy(page: Page): Promise<string> {
  return (await page.locator('meta[http-equiv="Content-Security-Policy"]').getAttribute('content')) ?? '';
}
