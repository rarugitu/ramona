// What the app knows while it runs, and the actions that change it. The
// views watch these values and redraw their own parts.

import { Core, describeError } from '../core/core.ts';
import { parseKeyMap, type KeyInfo } from '../core/machine-json.ts';
import { parseKnownRoms, parseMachines, parseRomInfo, type KnownRom, type MachineList } from '../core/rom-json.ts';
import { loadCore } from './core-loader.ts';
import { openDatabase, STORES } from './database.ts';
import { Observable } from './dom.ts';
import type { CollectedFiles } from './file-drop.ts';
import { log } from './log.ts';
import { allMachineStatuses, type MachineStatus, type RomFacts } from './machines.ts';
import { countByStatus, importRoms, keepUnrecognised, summarise, type ImportEntry, type ImportReport, type ImportServices } from './rom-import.ts';
import { RomStore, type StoredRom } from './rom-store.ts';
import { refreshStorageState, requestProtection, storageState } from './storage-status.ts';
import { whenOtherTabsChange } from './tabs.ts';
import { texts } from './texts.ts';

export type CoreState =
  | { status: 'loading' }
  | { status: 'ready'; core: Core; version: string; table: KnownRom[]; machines: MachineList; keys: KeyInfo[] }
  | { status: 'failed'; reason: string };

export type ImportState =
  | { status: 'idle' }
  | { status: 'collecting' }
  | { status: 'examining'; done: number; total: number };

export const coreState = new Observable<CoreState>({ status: 'loading' });
export const storedRoms = new Observable<StoredRom[]>([]);
export const importState = new Observable<ImportState>({ status: 'idle' });
export const lastReport = new Observable<ImportReport | null>(null);
/** A problem with the browser's storage, in plain words, or `null`. */
export const storeProblem = new Observable<string | null>(null);

let store: RomStore | null = null;

/** The core's table, or an empty one while the core is not loaded. */
export function knownRomTable(): KnownRom[] {
  const state = coreState.get();
  return state.status === 'ready' ? state.table : [];
}

/** The core's machine presets, or `null` while the core is not loaded. */
export function machineList(): MachineList | null {
  const state = coreState.get();
  return state.status === 'ready' ? state.machines : null;
}

/** A stored ROM as the screens show it. */
export interface ShownRom extends RomFacts {
  /** The checksum of the stored file: its key in storage. */
  sha1: string;
  stored: StoredRom;
  /** Whether the table of this version of Ramona still lists the ROM. */
  inTable: boolean;
}

/**
 * The stored ROMs, described by the current table where it lists them. The
 * copy of the table entry that was stored with the ROM is the fallback, for
 * a ROM that a later version of the table no longer lists.
 */
export function shownRoms(stored: readonly StoredRom[], table: readonly KnownRom[]): ShownRom[] {
  return stored.map((entry) => {
    const current = table.find((rom) => rom.sha1 === entry.sha1);
    const rom = current ?? entry.rom;
    return {
      sha1: entry.sha1,
      id: rom.id,
      name: rom.name,
      machines: rom.machines,
      stored: entry,
      inTable: current !== undefined,
    };
  });
}

export async function startCore(): Promise<void> {
  coreState.set({ status: 'loading' });
  try {
    const core = await loadCore();
    const version = await core.version();
    const table = parseKnownRoms(await core.knownRoms());
    const machines = parseMachines(await core.machines());
    const keys = parseKeyMap(await core.keyMap());
    log('info', `Core ${version} loaded; its table lists ${table.length} ROMs and ${machines.machines.length} machines.`);
    coreState.set({ status: 'ready', core, version, table, machines, keys });
  } catch (error) {
    const reason = describeError(error);
    log('error', `The core could not be loaded: ${reason}`);
    coreState.set({ status: 'failed', reason });
  }
}

/** The current status of every machine preset. Empty while the core, which knows the machines, is not loaded. */
export function machineStatuses(): MachineStatus[] {
  const table = knownRomTable();
  return allMachineStatuses(machineList()?.machines ?? [], table, shownRoms(storedRoms.get(), table));
}

/** The checksum under which the ROM with a table identifier is stored, or `null`. */
export function storedRomSha1(romId: string): string | null {
  return shownRoms(storedRoms.get(), knownRomTable()).find((rom) => rom.id === romId)?.sha1 ?? null;
}

/**
 * Opens the browser's storage and lists the stored ROMs. Returns the open
 * database, which the game library shares, or `null` if storage cannot be
 * used; the screens then say why.
 */
export async function startStore(): Promise<IDBDatabase | null> {
  try {
    const database = await openDatabase();
    store = RomStore.over(database);
    whenOtherTabsChange(database.name, (stores) => {
      if (stores === null || stores.has(STORES.romMeta)) reloadStored().catch((error: unknown) => log('error', `The stored ROMs could not be read anew: ${describeError(error)}`));
    });
    storedRoms.set(await store.list());
    storeProblem.set(null);
    log('info', `Storage opened; ${storedRoms.get().length} ROMs stored.`);
    return database;
  } catch (error) {
    const reason = describeError(error);
    log('error', `Storage could not be opened: ${reason}`);
    storeProblem.set(reason);
    return null;
  }
}

async function reloadStored(): Promise<void> {
  if (store === null) return;
  storedRoms.set(await store.list());
}

/** What an import of ROMs needs, from the core and from the storage. */
function importServices(core: Extract<CoreState, { status: 'ready' }>): ImportServices {
  return {
    identify: async (data) => parseRomInfo(await core.core.identifyRom(data)),
    store: async (rom, data) => {
      if (store === null) throw new Error(storeProblem.get() ?? 'The browser’s storage is not available.');
      // The key is the checksum that the core computed from the content.
      return store.put(rom, data, rom.sha1);
    },
    romSizes: core.machines.romSizes,
    stored: (sha1) => storedRoms.get().find((entry) => entry.sha1 === sha1)?.rom ?? null,
  };
}

/** Requirement DATA-1: after the first import that left something worth keeping, ask the browser to protect the storage. */
async function afterKeeping(kept: number, hadRomsBefore: boolean): Promise<void> {
  if (kept > 0 && !hadRomsBefore && storageState.get().protection !== 'protected') await requestProtection('first-import');
  else await refreshStorageState();
}

/**
 * Stores an unrecognised ROM of the last report, at the user's wish
 * (requirement ROM-11). The report then says so. `true`: it is stored.
 */
export async function keepRom(entry: ImportEntry): Promise<boolean> {
  const core = coreState.get();
  const report = lastReport.get();
  if (core.status !== 'ready' || report === null || entry.outcome.status !== 'unrecognised' || importState.get().status !== 'idle') return false;
  const hadRomsBefore = storedRoms.get().length > 0;
  const outcome = await keepUnrecognised(entry.outcome, importServices(core), texts.roms.unrecognisedName);
  log('info', `An unrecognised ROM was to be kept: ${outcome.status}.`);
  await reloadStored();
  // Every row with this very file says the same from now on.
  const sha1 = entry.outcome.sha1;
  const entries = report.entries.map((other) => {
    if (other === entry) return { ...other, outcome };
    const same = other.outcome.status === 'unrecognised' && other.outcome.sha1 === sha1 && 'rom' in outcome;
    return same ? { ...other, outcome: { status: 'already-stored' as const, rom: outcome.rom } } : other;
  });
  lastReport.set(summarise(entries, report.truncated));
  const kept = outcome.status === 'added' || outcome.status === 'already-stored';
  await afterKeeping(kept ? 1 : 0, hadRomsBefore);
  return kept;
}

/** Examines the files and stores the usable ROMs. `collected` may still be reading a dropped folder. */
export async function importFiles(collected: Promise<CollectedFiles> | CollectedFiles): Promise<void> {
  if (importState.get().status !== 'idle') return;
  const core = coreState.get();
  if (core.status !== 'ready') return;

  importState.set({ status: 'collecting' });
  try {
    const { files, truncated } = await collected;
    const hadRomsBefore = storedRoms.get().length > 0;
    const report = await importRoms(files, {
      ...importServices(core),
      progress: (done, total) => importState.set({ status: 'examining', done, total }),
    });
    report.truncated = report.truncated || truncated;
    // The log holds counts only: no file names (see `log.ts`).
    log('info', `Import: ${files.length} files examined. ${JSON.stringify(countByStatus(report))}`);
    await reloadStored();
    lastReport.set(report);

    await afterKeeping(report.kept, hadRomsBefore);
  } catch (error) {
    const reason = describeError(error);
    log('error', `Import failed: ${reason}`);
    storeProblem.set(reason);
  } finally {
    importState.set({ status: 'idle' });
  }
}

/** Returns whether the ROM is gone. */
export async function deleteRom(sha1: string): Promise<boolean> {
  if (store === null) return false;
  try {
    await store.delete(sha1);
    log('info', 'A stored ROM was deleted.');
    await reloadStored();
    await refreshStorageState();
    return true;
  } catch (error) {
    const reason = describeError(error);
    log('error', `Deleting a ROM failed: ${reason}`);
    storeProblem.set(reason);
    return false;
  }
}

/** Deletes every stored ROM, from the Storage view. Returns whether they are gone. */
export async function deleteAllRoms(): Promise<boolean> {
  if (store === null) return false;
  try {
    await store.deleteAll();
    log('info', 'All stored ROMs were deleted.');
    await reloadStored();
    await refreshStorageState();
    return true;
  } catch (error) {
    const reason = describeError(error);
    log('error', `Deleting the ROMs failed: ${reason}`);
    storeProblem.set(reason);
    return false;
  }
}

/** The bytes of a stored ROM, for starting a machine on it; `null` if it is not stored (any more). */
export async function romBytes(sha1: string): Promise<Uint8Array | null> {
  if (store === null) return null;
  return store.bytes(sha1);
}

/** Every setting, for the diagnostics text. */
export async function allSettings(): Promise<Record<string, unknown>> {
  if (store === null) return {};
  try {
    return await store.allSettings();
  } catch {
    return {};
  }
}
