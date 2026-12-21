// The browser tests: the built site (`web/dist`), served by the project's
// own static server, in both tier-1 browser engines (PRD section 7.1).
//
// Which Chromium runs:
//   RAMONA_CHROMIUM_PATH unset     /usr/bin/chromium if it exists, otherwise
//                                  the Chromium that Playwright installs
//   RAMONA_CHROMIUM_PATH=bundled   the Chromium that Playwright installs
//   RAMONA_CHROMIUM_PATH=/a/path   that browser
//
// The site is served under a sub-folder on purpose: every test thereby
// checks that the build works anywhere on a static host (constraint A2).

import { existsSync } from 'node:fs';

import { defineConfig, devices } from '@playwright/test';

const PORT = Number(process.env['RAMONA_TEST_PORT'] ?? 4173);
const BASE = '/sub/folder/';
const SYSTEM_CHROMIUM = '/usr/bin/chromium';

function chromiumPath(): string | undefined {
  const chosen = process.env['RAMONA_CHROMIUM_PATH'];
  if (chosen === 'bundled') return undefined;
  if (chosen !== undefined && chosen !== '') return chosen;
  return existsSync(SYSTEM_CHROMIUM) ? SYSTEM_CHROMIUM : undefined;
}

const executablePath = chromiumPath();
// The smallest window the shell is designed for (iPad readiness rule 2).
const viewport = { width: 1024, height: 768 };

export default defineConfig({
  testDir: 'tests/browser',
  outputDir: 'test-results',
  fullyParallel: true,
  forbidOnly: process.env['CI'] !== undefined,
  retries: 0,
  // The second reporter lists what was skipped or could not be tested, with reasons.
  reporter: [['list'], ['./tests/browser/notes-reporter.ts']],
  timeout: 30_000,
  use: {
    baseURL: `http://localhost:${PORT}${BASE}`,
    viewport,
    trace: 'retain-on-failure',
  },
  webServer: {
    command: `node scripts/serve.ts --port ${PORT} --base ${BASE}`,
    url: `http://localhost:${PORT}${BASE}`,
    reuseExistingServer: process.env['CI'] === undefined,
    stdout: 'ignore',
  },
  projects: [
    {
      name: 'chromium',
      use: {
        ...devices['Desktop Chrome'],
        viewport,
        launchOptions: executablePath === undefined ? {} : { executablePath },
      },
    },
    {
      name: 'webkit',
      use: { ...devices['Desktop Safari'], viewport },
      // WebKit runs the machine at about half the speed of Chromium on the
      // computers of continuous integration, and those vary by a third from
      // one run to the next: a test that takes 20 s on one took 31 s on
      // another. Its tests get twice the time. A test that sets its own
      // time keeps it; what each test checks, and how long each check
      // waits, is the same.
      timeout: 60_000,
    },
  ],
});
