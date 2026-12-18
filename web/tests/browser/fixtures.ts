// Fixtures for the browser tests: a server of the test's own, a second
// version of the app, and the storage hook.

import { cpSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import os from 'node:os';
import path from 'node:path';

import { test as base, type Page } from '@playwright/test';
import * as esbuild from 'esbuild';

import { composeWorker, makeAppVersion, splitWorker } from '../../scripts/lib/app-version.ts';
import { startStaticServer, type StaticServer } from '../../scripts/lib/static-server.ts';
import { Core } from '../../src/core/core.ts';
import { parseKnownRoms, parseMachines, type KnownRom, type MachineList } from '../../src/core/rom-json.ts';
import { parseBuildManifest, type BuildManifest } from '../../src/shared/build-manifest.ts';
import { builtCore, distDir } from '../unit/helpers.ts';

export interface OwnSite {
  server: StaticServer;
  /** The folder being served: a copy of the build that the test may change. */
  root: string;
  /** The address of the app in it. */
  appUrl: string;
  storageTestUrl: string;
  /**
   * Publishes a new version of the app, as a deployment would: the page
   * gets a visible mark, and manifest and service worker are made anew.
   * Returns the new manifest.
   */
  publishNewVersion(mark: string): BuildManifest;
  manifest(): BuildManifest;
}

export interface CoreFacts {
  table: KnownRom[];
  machines: MachineList;
}

interface Fixtures {
  /** A copy of the built site on a server of its own, which the test can change or stop. */
  ownSite: OwnSite;
  /** Runs the storage hook in the page, which then has `__ramonaTest`. */
  installHooks: (page: Page) => Promise<void>;
  /** What the built core says about ROMs and machines: the expectations come from the core, not from the tests. */
  coreFacts: CoreFacts;
}

function readManifest(root: string): BuildManifest {
  return parseBuildManifest(JSON.parse(readFileSync(path.join(root, 'app', 'build-manifest.json'), 'utf8')));
}

export const test = base.extend<Fixtures>({
  ownSite: async ({}, use) => {
    const root = mkdtempSync(path.join(os.tmpdir(), 'ramona-site-'));
    cpSync(distDir, root, { recursive: true });
    const server = await startStaticServer({ root, base: '/own/' });
    const site: OwnSite = {
      server,
      root,
      appUrl: `${server.url}app/`,
      storageTestUrl: `${server.url}storage-test/`,
      manifest: () => readManifest(root),
      publishNewVersion(mark: string): BuildManifest {
        const appDir = path.join(root, 'app');
        const current = readManifest(root);
        const files = new Map<string, Uint8Array>();
        for (const file of current.files) files.set(file.path, readFileSync(path.join(appDir, file.path)));
        const index = new TextDecoder()
          .decode(files.get('index.html'))
          .replaceAll(current.build, '{{build}}')
          .replace(/<meta name="ramona-test"[^>]*>\n?/, '')
          .replace('<title>', `<meta name="ramona-test" content="${mark}">\n<title>`);
        files.set('index.html', new TextEncoder().encode(index));
        const next = makeAppVersion(files, current.version);
        const { workerCode } = splitWorker(readFileSync(path.join(appDir, 'sw.js'), 'utf8'));
        for (const [name, content] of next.files) writeFileSync(path.join(appDir, name), content);
        writeFileSync(path.join(appDir, 'sw.js'), composeWorker(next.manifest, workerCode));
        writeFileSync(path.join(appDir, 'build-manifest.json'), JSON.stringify(next.manifest, null, 2));
        return next.manifest;
      },
    };
    await use(site);
    await server.close();
    rmSync(root, { recursive: true, force: true });
  },

  installHooks: async ({}, use) => {
    const result = await esbuild.build({
      entryPoints: [path.resolve(import.meta.dirname, 'hooks', 'store-hooks.ts')],
      bundle: true,
      format: 'iife',
      write: false,
      logLevel: 'silent',
    });
    const code = result.outputFiles[0]?.text ?? '';
    await use(async (page) => {
      await page.evaluate(code);
    });
  },

  coreFacts: async ({}, use) => {
    const core = await Core.load(builtCore());
    await use({
      table: parseKnownRoms(await core.knownRoms()),
      machines: parseMachines(await core.machines()),
    });
  },
});

export { expect } from '@playwright/test';
