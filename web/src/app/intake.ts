// Files that arrive where games are expected: games go to the library, and
// Kickstart ROMs to the ROM import (requirement ROM-2).

import { sortFiles, type CollectedFiles } from './file-drop.ts';
import { importGames } from './library.ts';
import { routeHash } from './router.ts';
import { importFiles } from './state.ts';

/**
 * Imports files from the Library view. If they are ROMs and no games, the
 * ROMs view opens with its report; ROMs that come together with games are
 * imported beside them.
 */
export async function importFromLibrary(collected: Promise<CollectedFiles> | CollectedFiles): Promise<void> {
  const { roms, games } = sortFiles(await collected);
  if (roms.files.length > 0 && games.files.length === 0) {
    window.location.hash = routeHash('roms');
    await importFiles(roms);
    return;
  }
  await Promise.all([importGames(games), roms.files.length > 0 ? importFiles(roms) : undefined]);
}

/**
 * Takes what was dropped on the Machine view: a disk for the first drive,
 * or ROMs. Returns whether it was ROMs.
 */
export async function importRomsFromMachine(collected: Promise<CollectedFiles>): Promise<boolean> {
  const { roms, games } = sortFiles(await collected);
  if (roms.files.length === 0 || games.files.length > 0) return false;
  window.location.hash = routeHash('roms');
  await importFiles(roms);
  return true;
}
