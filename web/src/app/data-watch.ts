// Connects the rules of `data-care.ts` to what is stored: follows the
// library, the ROMs and the saves, and keeps the two small texts.

import { afterExport, newerSaves, readExportMemory, readInventory, takeInventory, whatIsGone, writeText, type ExportMemory, type Gone, type Inventory } from './data-care.ts';
import { Observable } from './dom.ts';
import { onlyFormatted } from './library-model.ts';
import { changeSets, diskById, games, libraryReady, storedDisks } from './library.ts';
import { log } from './log.ts';
import { stateRecords } from './saves.ts';
import { storedRoms, storeProblem } from './state.ts';

const EXPORT_KEY = 'ramona.export-reminder';
const INVENTORY_KEY = 'ramona.inventory';

function read(key: string): string | null {
  try {
    return localStorage.getItem(key);
  } catch {
    return null;
  }
}

function write(key: string, value: ExportMemory | Inventory): void {
  try {
    localStorage.setItem(key, writeText(value));
  } catch {
    // No storage for small texts: there is no reminder across visits, and no comparison.
  }
}

/** When the saves were exported, and whether the user wants to be reminded. */
export const exportMemory = new Observable<ExportMemory>(readExportMemory(read(EXPORT_KEY)));
/** How many saves no exported file holds. */
export const unexported = new Observable<number>(0);
/** What has gone from the storage since the last visit, until the user has read it. */
export const goneData = new Observable<Gone | null>(null);

// Another tab exported, or changed the reminder.
window.addEventListener('storage', (event) => {
  if (event.key === EXPORT_KEY) exportMemory.set(readExportMemory(event.newValue));
});

export function changeExportMemory(change: Partial<ExportMemory>): void {
  const next = { ...exportMemory.get(), ...change };
  exportMemory.set(next);
  write(EXPORT_KEY, next);
}

/** Call this when a file of saves was handed to the browser: of one game, or of everything (`null`). */
export function noteExport(gameId: string | null): void {
  changeExportMemory(afterExport(exportMemory.get(), gameId, new Date().toISOString()));
}

/** Starts following what is stored, once the library and the saves have been read. */
export function startDataWatch(): void {
  // Storage that could not be opened or read is another matter, with a message of its own.
  if (storeProblem.get() !== null || !libraryReady.get()) return;

  const count = (): void => {
    // A save disk that was only formatted holds nothing yet.
    const written = changeSets.get().filter((entry) => {
      const found = diskById(entry.diskId);
      return found === null || !onlyFormatted(found.disk, entry);
    });
    unexported.set(newerSaves(exportMemory.get(), stateRecords.get(), written, (diskId) => diskById(diskId)?.game.id ?? null));
  };
  exportMemory.watch(count);
  stateRecords.watch(count);
  changeSets.watch(count);

  const now = (): Inventory => takeInventory(new Date().toISOString(), games.get(), storedRoms.get(), stateRecords.get());
  const gone = whatIsGone(readInventory(read(INVENTORY_KEY)), now(), games.get(), new Set(storedDisks.get().map((disk) => disk.sha256)));
  if (gone !== null) log('error', `Stored data is missing: ${gone.games.length} games, ${gone.roms.length} ROMs, ${gone.states} save states; ${gone.withoutDisk.length} games lack a disk image.`);
  goneData.set(gone);
  // Until the user has read the notice the old list stays, so that a reload says the same again.
  let keeping = gone === null;
  // Every tab writes the list, each from what it has read. They tell each other what they change
  // (`tabs.ts`), so all of them write the same in the end.
  const keep = (): void => {
    if (keeping) write(INVENTORY_KEY, now());
  };
  goneData.watch((value) => {
    keeping = value === null;
    keep();
  });
  games.watch(keep);
  storedRoms.watch(keep);
  stateRecords.watch(keep);
}
