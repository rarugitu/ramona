// Deleting while the browser's storage fails: the app must not say that
// something is gone which is still there.

import { diskBytes } from '../disks.ts';
import { testRomColour } from '../test-rom.ts';
import { expect, test } from './fixtures.ts';
import { expectPicture, openMachineWithTestRom } from './machine-helpers.ts';

test('what could not be deleted is not called deleted, and what could is', async ({ page, installHooks, coreFacts }) => {
  // While the test wants it, a transaction that deletes something fails as a whole, as with a full or damaged disk.
  await page.addInitScript(() => {
    for (const name of ['delete', 'clear'] as const) {
      const real = IDBObjectStore.prototype[name] as (...values: unknown[]) => IDBRequest<undefined>;
      IDBObjectStore.prototype[name] = function (this: IDBObjectStore, ...values: unknown[]): IDBRequest<undefined> {
        const made = real.apply(this, values);
        if ((window as Window & { __failing?: boolean }).__failing === true) made.addEventListener('success', () => made.transaction?.abort());
        return made;
      } as never;
    }
  });
  const failing = (on: boolean): Promise<void> =>
    page.evaluate((on) => {
      (window as Window & { __failing?: boolean }).__failing = on;
    }, on);

  await openMachineWithTestRom(page, installHooks, coreFacts, { diskWrite: 'standard' });
  await page.goto('app/#/library');
  await page.locator('input[data-picker="game-files"]').setInputFiles({ name: 'Lone Star.adf', mimeType: 'application/octet-stream', buffer: Buffer.from(diskBytes(3)) });
  await page.locator('#library-games').getByRole('button', { name: 'Play Lone Star' }).click();
  const df0 = page.locator('.drive[data-drive="0"]');
  await expect(df0).toHaveAttribute('data-changed', 'true', { timeout: 15_000 });
  await expect(df0).toHaveAttribute('data-unsaved', 'false');
  await expectPicture(page, testRomColour());
  await page.getByRole('button', { name: 'Save to a new slot', exact: true }).click();
  await expect(page.locator('#machine-saves li.state')).toHaveCount(1);

  // One state.
  const slot = page.locator('#machine-saves li.state').first();
  const deleteSlot = async (): Promise<void> => {
    await slot.getByRole('button', { name: 'Delete Slot 1' }).click();
    await page.locator('#machine-saves').getByRole('button', { name: 'Delete it' }).click();
  };
  await failing(true);
  await deleteSlot();
  await expect(page.locator('#machine-saves')).toContainText('Slot 1 could not be deleted. It is still stored.');
  await expect(page.locator('#machine-saves li.state')).toHaveCount(1);
  await page.getByRole('button', { name: 'Power off' }).click();
  await expect(page.locator('#machine-status')).toHaveAttribute('data-phase', 'off');

  // One ROM.
  await page.goto('app/#/roms');
  const roms = page.locator('#view-roms');
  await roms.locator('button[data-delete]').click();
  await roms.getByRole('button', { name: 'Delete it' }).click();
  await expect(roms).toContainText('could not be deleted. It is still stored.');
  await expect(roms.locator('button[data-delete]')).toHaveCount(1);

  // Everything of one kind.
  await page.goto('app/#/storage');
  const kinds = ['states', 'changes', 'games', 'roms'] as const;
  const deleteAll = async (kind: string): Promise<void> => {
    const box = page.locator(`#view-storage [data-kind="${kind}"]`);
    await box.getByRole('button', { name: /^Delete .*…$/ }).click();
    await box.locator('.problem[role="alert"]').getByRole('button', { name: 'Delete', exact: true }).click();
  };
  for (const kind of kinds) {
    const box = page.locator(`#view-storage [data-kind="${kind}"]`);
    await deleteAll(kind);
    await expect(box.locator('[role="status"]'), kind).toHaveText('It could not be deleted: the browser reported a problem with its storage. Reload Ramona and try again.');
    await expect(box.getByRole('button', { name: /^Delete .*…$/ }), kind).toBeEnabled();
  }
  await failing(false);
  for (const kind of kinds) {
    const box = page.locator(`#view-storage [data-kind="${kind}"]`);
    await deleteAll(kind);
    await expect(box.locator('[role="status"]'), kind).toHaveText(/(was|were) deleted\.$/);
    await expect(box.getByRole('button', { name: /^Delete .*…$/ }), kind).toBeDisabled();
  }
});
