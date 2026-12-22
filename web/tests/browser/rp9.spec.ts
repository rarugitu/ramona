// RP9 packages (requirement LIB-17). The packages are made up here, after
// Cloanto's published description of the format; the disks and the ROMs are
// the tests' own.

import type { Locator } from '@playwright/test';

import { diskBytes } from '../disks.ts';
import { plainPng } from '../png.ts';
import { storedZip } from '../zip.ts';
import { expect, test } from './fixtures.ts';
import { expectBasicAccessibility, expectNoSidewaysScroll, openApp, watchErrors, watchRequests } from './helpers.ts';
import { addGames, game, openDetails, screenshots, type TestFile } from './library-helpers.ts';

interface Parts {
  description?: string;
  configuration?: string;
  media: string;
  extras?: string;
}

function rp9(name: string, parts: Parts, files: Record<string, Uint8Array>): TestFile {
  const manifest = `\uFEFF<?xml version="1.0" encoding="UTF-8"?>
<rp9 xmlns="http://www.retroplatform.com"><requirements><host>Test</host><playerversion>2.2.0.0</playerversion></requirements>
<application><description>${parts.description ?? ''}</description><configuration>${parts.configuration ?? ''}</configuration>
<media>${parts.media}</media><extras>${parts.extras ?? ''}</extras></application></rp9>`;
  const members = Object.entries(files).map(([file, data]) => ({ name: file, data }));
  return { name, bytes: storedZip([...members, { name: 'rp9-manifest.xml', data: new TextEncoder().encode(manifest) }]) };
}

/** The colour in the middle of the picture of a game. */
const middle = (card: Locator): Promise<number[]> =>
  card.locator('canvas').first().evaluate((canvas) => {
    const { width, height } = canvas as HTMLCanvasElement;
    const pixel = (canvas as HTMLCanvasElement).getContext('2d')?.getImageData(width >> 1, height >> 1, 1, 1).data;
    return [...(pixel ?? [])].slice(0, 3).map((value) => Math.round(value / 32));
  });

test('an RP9 package becomes a game with its title, its machine, its disks in order and its picture', async ({ page, baseURL }) => {
  const errors = watchErrors(page);
  const requests = watchRequests(page, baseURL);
  await openApp(page, '#/library');
  await addGames(page, [
    rp9(
      'moonrally (Nobody, 1995, Amiga).rp9',
      {
        description: '<title>Moon Rally &amp; Friends</title><year>1995</year>',
        configuration: '<system>a-1200</system><video>ntsc</video>',
        media: '<floppy priority="2">one.adf</floppy><floppy priority="1">two.adf</floppy>',
        extras: '<image root="embedded" type="screen-running" priority="1">shot.png</image>',
      },
      { 'one.adf': diskBytes(1), 'two.adf': diskBytes(2), 'shot.png': plainPng(160, 120, [200, 40, 40]), 'help.txt': new Uint8Array(10) },
    ),
    // Nothing but a disk, and a machine that Ramona does not have.
    rp9('Bare (Nobody).rp9', { configuration: '<system>a-600</system>', media: '<floppy>disk.adf</floppy>' }, { 'disk.adf': diskBytes(3) }),
    rp9('Hard.rp9', { description: '<title>Hard</title>', media: '<harddrive>hard.hdf</harddrive>' }, { 'hard.hdf': new Uint8Array(4096) }),
  ]);

  const report = page.locator('#library-report');
  await expect(report.locator('.report-summary')).toHaveText('3 files examined: 3 disks added (2 new games), 1 left out.');
  await expect(report.locator('table.added tbody tr').nth(1)).toContainText('which Ramona does not have: Amiga 600.');
  await expect(report.locator('table.skipped tbody tr')).toHaveText(
    /^Hard\.rp9\s*Unsupported format: the title is on a hard disk, and hard disks are not supported yet\. Support for this format is planned for after version 1\.0\.$/,
  );
  await screenshots(page, 'library-rp9', report);

  // After a reload, so all of it comes from the storage.
  await page.reload();
  const moon = await openDetails(page, 'Moon Rally & Friends');
  await expect(moon.locator('.game-facts')).toContainText('2 disks · Amiga 1200');
  await expect(moon.locator('.game-disk-name')).toHaveText(['Disk 1: two.adf', 'Disk 2: one.adf']);
  await expect(moon.getByLabel('Television standard', { exact: true })).toHaveValue('ntsc');
  await expect.poll(() => middle(moon)).toEqual([6, 1, 1]);
  await expect(game(page, 'Bare').locator('.game-facts')).toContainText('1 disk · Amiga 500');
  await screenshots(page, 'library-rp9-game', moon);
  await expectBasicAccessibility(page);
  await expectNoSidewaysScroll(page);
  expect(requests.foreign).toEqual([]);
  expect(errors).toEqual([]);
});
