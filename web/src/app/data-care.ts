// Two ways in which Ramona looks after what is stored: a reminder to export
// saves (requirement DATA-9), and noticing that stored data has gone
// (DATA-10). The rules are plain functions, tested under Node; the notices
// are in `views/data-notices.ts`.
//
// # The list of what was there
//
// While Ramona runs it keeps a short list of the stored games, ROMs and save
// states in `localStorage`, away from the database that holds them. At the
// next start the two are compared: what is on the list and not in the
// database went without Ramona's doing. The list holds identities, titles
// and counts, and stays in this browser like everything else.
//
// A browser that clears all data of a site clears the list as well, and then
// nothing is left that could tell. The empty library says so and leads to
// the help (`texts.library.emptyGone`).

import type { StoredGame } from './library-model.ts';
import type { ChangeSummary } from './library-store.ts';
import type { StoredRom } from './rom-store.ts';
import type { StateRecord } from './saves-model.ts';

// ---------------------------------------------------------------------------
// The reminder (DATA-9)

/** The reminder appears when this many saves are newer than the last export. */
export const REMIND_AFTER = 5;

export interface ExportMemory {
  /** The user wants to be reminded. */
  remind: boolean;
  /** When everything was exported last, as an ISO 8601 time, or `null`. */
  exportedAt: string | null;
  /** When the saves of single games were exported last, by the game's identity. */
  games: Readonly<Record<string, string>>;
  /** After "Later": how many newer saves there were then. The reminder comes back when as many again have built up. */
  later: number;
}

export const NO_EXPORT: ExportMemory = { remind: true, exportedAt: null, games: {}, later: 0 };

/** The saves that no file holds: states, and disks with something written to them. Imported ones came from a file. */
export function newerSaves(
  memory: ExportMemory,
  states: readonly Pick<StateRecord, 'owner' | 'createdAt' | 'imported'>[],
  changes: readonly Pick<ChangeSummary, 'diskId' | 'updatedAt' | 'imported'>[],
  gameOfDisk: (diskId: string) => string | null,
): number {
  const exported = (owner: string | null): string => {
    const own = owner === null ? '' : (memory.games[owner] ?? '');
    const all = memory.exportedAt ?? '';
    return own > all ? own : all;
  };
  return (
    states.filter((state) => !state.imported && state.createdAt > exported(state.owner)).length +
    changes.filter((entry) => entry.imported !== true && entry.updatedAt > exported(gameOfDisk(entry.diskId))).length
  );
}

export function shouldRemind(memory: ExportMemory, newer: number): boolean {
  return memory.remind && newer >= memory.later + REMIND_AFTER;
}

/** After an export of one game, or of everything (`null`). */
export function afterExport(memory: ExportMemory, gameId: string | null, at: string): ExportMemory {
  return gameId === null ? { ...memory, exportedAt: at, games: {}, later: 0 } : { ...memory, games: { ...memory.games, [gameId]: at }, later: 0 };
}

// ---------------------------------------------------------------------------
// What has gone (DATA-10)

export interface Inventory {
  /** When the list was written, as an ISO 8601 time. */
  at: string;
  games: { id: string; title: string }[];
  roms: { id: string; name: string }[];
  /** The identities of the save states. */
  states: string[];
}

export interface Gone {
  /** When it was there last. */
  at: string;
  games: string[];
  roms: string[];
  states: number;
  /** Games that are in the library while the image of one of their disks is not stored. */
  withoutDisk: string[];
}

export function takeInventory(
  at: string,
  games: readonly Pick<StoredGame, 'id' | 'title'>[],
  roms: readonly Pick<StoredRom, 'sha1' | 'rom'>[],
  states: readonly Pick<StateRecord, 'id'>[],
): Inventory {
  return {
    at,
    games: games.map((game) => ({ id: game.id, title: game.title })),
    roms: roms.map((rom) => ({ id: rom.sha1, name: rom.rom.name })),
    states: states.map((state) => state.id),
  };
}

/** What was on the list and is not stored any more, or `null` if nothing is missing. */
export function whatIsGone(
  before: Inventory | null,
  now: Inventory,
  games: readonly Pick<StoredGame, 'title' | 'disks'>[],
  storedImages: ReadonlySet<string>,
): Gone | null {
  const missing = <T extends { id: string }>(old: readonly T[], here: readonly { id: string }[]): T[] => {
    const ids = new Set(here.map((entry) => entry.id));
    return old.filter((entry) => !ids.has(entry.id));
  };
  const states = new Set(now.states);
  const gone: Gone = {
    at: before?.at ?? now.at,
    games: missing(before?.games ?? [], now.games).map((game) => game.title),
    roms: missing(before?.roms ?? [], now.roms).map((rom) => rom.name),
    states: (before?.states ?? []).filter((id) => !states.has(id)).length,
    withoutDisk: games.filter((game) => game.disks.some((disk) => !storedImages.has(disk.sha256))).map((game) => game.title),
  };
  return gone.games.length + gone.roms.length + gone.states + gone.withoutDisk.length === 0 ? null : gone;
}

// ---------------------------------------------------------------------------
// The texts in `localStorage`

function record(value: unknown): Record<string, unknown> | null {
  return typeof value === 'object' && value !== null && !Array.isArray(value) ? (value as Record<string, unknown>) : null;
}

function parse(text: string | null): Record<string, unknown> | null {
  if (text === null) return null;
  try {
    const value = record(JSON.parse(text));
    return value !== null && value['version'] === 1 ? value : null;
  } catch {
    return null;
  }
}

/** Reads the stored memory of exports. Anything that cannot be used gives its default. */
export function readExportMemory(text: string | null): ExportMemory {
  const value = parse(text);
  if (value === null) return NO_EXPORT;
  const games = Object.entries(record(value['games']) ?? {}).filter((entry): entry is [string, string] => typeof entry[1] === 'string');
  const later = value['later'];
  return {
    remind: value['remind'] !== false,
    exportedAt: typeof value['exportedAt'] === 'string' ? value['exportedAt'] : null,
    games: Object.fromEntries(games),
    later: typeof later === 'number' && Number.isSafeInteger(later) && later >= 0 ? later : 0,
  };
}

/** Reads the stored list, or `null` if there is none that can be used. */
export function readInventory(text: string | null): Inventory | null {
  const value = parse(text);
  if (value === null || typeof value['at'] !== 'string') return null;
  const list = (entries: unknown, name: 'title' | 'name'): { id: string; text: string }[] =>
    (Array.isArray(entries) ? entries : []).flatMap((entry: unknown) => {
      const fields = record(entry);
      return typeof fields?.['id'] === 'string' && typeof fields[name] === 'string' ? [{ id: fields['id'], text: fields[name] }] : [];
    });
  return {
    at: value['at'],
    games: list(value['games'], 'title').map((entry) => ({ id: entry.id, title: entry.text })),
    roms: list(value['roms'], 'name').map((entry) => ({ id: entry.id, name: entry.text })),
    states: (Array.isArray(value['states']) ? value['states'] : []).filter((id): id is string => typeof id === 'string'),
  };
}

export function writeText(value: ExportMemory | Inventory): string {
  return JSON.stringify({ version: 1, ...value });
}
