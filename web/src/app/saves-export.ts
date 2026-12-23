// What goes into a file of saves (requirements DATA-4 and DATA-8): which
// games and disks it lists, and how a game that is larger than one entry of
// the file can be is spread over several. `saves-file.ts` writes the file,
// and `saves.ts` brings the two together with the library.
//
// The rule of this file: whatever is exported can be imported again. The
// reader takes a file completely or not at all, so one value beyond its
// limits would make the whole file worthless. A game with more disks or
// states than one entry holds becomes several entries with the same title
// and the same images, which an import puts back together. What cannot be
// written at all is counted, so that the user is told.
//
// Nothing here needs a browser: the unit tests export made-up libraries and
// read them back.

import type { TrackChange } from '../emu/disk-changes.ts';
import { ZipFormatError } from '../shared/stored-zip.ts';
import type { GameDisk, StoredGame } from './library-model.ts';
import type { ChangeSummary } from './library-store.ts';
import {
  isPictureForFile,
  MAX_DISKS,
  MAX_GAMES,
  MAX_NAME,
  MAX_SAVES_FILE,
  MAX_SHORT_NAME,
  MAX_STATE_BYTES,
  MAX_STATE_NAME,
  MAX_STATES,
  readSavesFile,
  STAMP,
  writeSavesFile,
  type SavedDisk,
  type SavedGame,
  type SavedState,
} from './saves-file.ts';
import { MACHINE_OWNER, orderStates, WAITING_OWNER, type StateRecord, type WaitingSave } from './saves-model.ts';

type ExportDisk = Pick<GameDisk, 'id' | 'sha256' | 'name' | 'blank'>;

/** A game as the export sees it: a game of the library, or saves that wait for one. */
export interface ExportGame {
  title: string | null;
  disks: ExportDisk[];
  states: StateRecord[];
}

/** What the library holds. */
export interface ExportFacts {
  games: readonly StoredGame[];
  states: readonly StateRecord[];
  waiting: readonly WaitingSave[];
  changes: readonly Pick<ChangeSummary, 'diskId' | 'sha256'>[];
  /** The checksum of the image that all blank disks share. */
  blankSha256: string;
  /** What a disk is called whose name is not known. */
  unnamedDisk: (number: number) => string;
}

/** Where the content of what is exported comes from. */
export interface ExportContent {
  /** What was written to a disk, in the form a file of saves holds it. */
  tracks(disk: ExportDisk): Promise<TrackChange[]>;
  /** The bytes of a state, or `null` if they are not stored. */
  data(stateId: string): Promise<Uint8Array | null>;
  picture(stateId: string): Promise<Uint8Array | null>;
}

/** The games of the library, as the export sees them. */
export function gamesToExport(facts: Pick<ExportFacts, 'games' | 'states'>): ExportGame[] {
  return facts.games.map((game) => ({ title: game.title, disks: game.disks, states: orderStates(facts.states, game.id) }));
}

/**
 * Everything there is to export: the games, the states of the machine
 * without a game, the saves that wait for their game, and what is left of
 * games that were removed. Every disk that has something on it and every
 * state is in the answer.
 */
export function everythingToExport(facts: ExportFacts): ExportGame[] {
  const { games, states, waiting } = facts;
  const inGames = new Set(games.flatMap((game) => game.disks.map((disk) => disk.id)));

  const groups = new Map<string, ExportGame>();
  /** The saves of one game that is not in the library. Its images come first, each known by its checksum only. */
  const group = (title: string | null, needs: readonly string[]): ExportGame => {
    const key = JSON.stringify([title, [...needs].sort()]);
    let found = groups.get(key);
    if (found === undefined) {
      found = { title, disks: needs.map((sha256, index) => ({ id: `image:${index}`, sha256, name: facts.unnamedDisk(index + 1) })), states: [] };
      groups.set(key, found);
    }
    return found;
  };
  /** A disk with something on it takes the place of its image, or stands behind the others. */
  const put = (target: ExportGame, disk: ExportDisk): void => {
    if (target.disks.some((other) => other.id === disk.id)) return;
    const at = disk.blank === true ? -1 : target.disks.findIndex((other) => other.id.startsWith('image:') && other.sha256 === disk.sha256);
    if (at >= 0) target.disks[at] = disk;
    else target.disks.push(disk);
  };

  for (const entry of waiting) {
    if (entry.diskId !== null && inGames.has(entry.diskId)) continue;
    const target = group(entry.title, entry.needs);
    if (entry.kind === 'state') {
      const record = states.find((candidate) => candidate.id === entry.stateId);
      if (record !== undefined) target.states.push(record);
    } else if (entry.diskId !== null) {
      put(target, { id: entry.diskId, sha256: entry.sha256 ?? '', name: entry.name, ...(entry.kind === 'save-disk' ? { blank: true } : {}) });
    }
  }

  // What is left of the disks of removed games. Every blank disk shares one image, so the checksum tells what it is.
  const known = new Set(waiting.map((entry) => entry.diskId));
  const left = new Map<string, ExportDisk>();
  for (const { diskId, sha256 } of facts.changes) {
    if (inGames.has(diskId) || known.has(diskId)) continue;
    left.set(diskId, { id: diskId, sha256, name: facts.unnamedDisk(left.size + 1), ...(sha256 === facts.blankSha256 ? { blank: true } : {}) });
  }
  // States whose game is gone, each with the disks it names.
  const owners = new Set([...games.map((game) => game.id), MACHINE_OWNER]);
  const placed = new Set<string>();
  for (const record of states) {
    if (owners.has(record.owner) || record.owner.startsWith(WAITING_OWNER)) continue;
    const ids = record.disks.map((disk) => disk.diskId);
    const kept = waiting.find((entry) => entry.diskId !== null && ids.includes(entry.diskId) && !inGames.has(entry.diskId));
    const target = kept === undefined ? group(null, [...new Set(record.disks.flatMap((disk) => (disk.blank ? [] : [disk.sha256])))]) : group(kept.title, kept.needs);
    target.states.push(record);
    for (const wanted of record.disks) {
      const disk = wanted.diskId === null ? undefined : left.get(wanted.diskId);
      if (disk === undefined) continue;
      placed.add(disk.id);
      put(target, { ...disk, name: wanted.name });
    }
  }
  for (const disk of left.values()) {
    if (!placed.has(disk.id)) put(group(null, disk.blank === true ? [] : [disk.sha256]), disk);
  }

  return [...gamesToExport(facts), { title: null, disks: [], states: orderStates(states, MACHINE_OWNER) }, ...groups.values()];
}

function cut(text: string, most: number): string {
  return text.length <= most ? text : text.slice(0, most);
}

function timeOr(text: string, otherwise: string): string {
  return text.length > 40 || Number.isNaN(Date.parse(text)) ? otherwise : text;
}

/** Whether a disk of a game carries anything of the user's. */
function holdsSomething(disk: SavedDisk): boolean {
  return !disk.foreign && (disk.kind === 'save-disk' || disk.tracks.length > 0);
}

/** One game with its content, whatever its size; `lost`: how many states have no content that a file can hold. */
async function savedGame(game: ExportGame, content: ExportContent, now: string): Promise<{ game: SavedGame; lost: number }> {
  const disks: SavedDisk[] = [];
  const keys = new Map<string, string>();
  for (const disk of game.disks) {
    const key = `d${disks.length + 1}`;
    keys.set(disk.id, key);
    const blank = disk.blank === true;
    disks.push({ key, name: cut(disk.name, MAX_NAME), kind: blank ? 'save-disk' : 'image', sha256: blank ? null : disk.sha256, foreign: false, tracks: await content.tracks(disk) });
  }
  const states: SavedState[] = [];
  let lost = 0;
  for (const record of game.states) {
    const data = await content.data(record.id);
    if (data === null || data.length === 0 || data.length > MAX_STATE_BYTES) {
      lost += 1;
      continue;
    }
    const stateDisks = record.disks.map((wanted) => {
      let key = wanted.diskId === null ? undefined : keys.get(wanted.diskId);
      // The same image in the game, if the very disk is gone; a disk of another game is listed as that.
      key ??= disks.find((disk) => !disk.foreign && disk.kind === 'image' && !wanted.blank && disk.sha256 === wanted.sha256)?.key;
      if (key === undefined) {
        key = `f${disks.length + 1}`;
        disks.push({ key, name: cut(wanted.name, MAX_NAME), kind: wanted.blank ? 'save-disk' : 'image', sha256: wanted.blank ? null : wanted.sha256, foreign: true, tracks: [] });
        if (wanted.diskId !== null) keys.set(wanted.diskId, key);
      }
      return { drive: wanted.drive, key, crc32: wanted.crc32, len: wanted.len, stamp: wanted.stamp !== null && STAMP.test(wanted.stamp) ? wanted.stamp : null };
    });
    const picture = record.picture ? await content.picture(record.id) : null;
    states.push({
      kind: record.kind,
      name: cut(record.name, MAX_STATE_NAME),
      createdAt: timeOr(record.createdAt, now),
      formatVersion: record.formatVersion,
      appVersion: cut(record.appVersion, MAX_SHORT_NAME),
      preset: cut(record.preset, MAX_SHORT_NAME),
      drives: record.drives,
      // Without a checksum of its own, a ROM is found by the CRC-32 and the length.
      rom: { ...record.rom, sha1: record.rom.sha1 === '' ? '0'.repeat(40) : record.rom.sha1, name: cut(record.rom.name, MAX_NAME) },
      disks: stateDisks,
      keys: record.keys,
      data,
      picture: picture !== null && isPictureForFile(picture) ? picture : null,
    });
  }
  return { game: { title: game.title === null ? null : cut(game.title, MAX_NAME), disks, states }, lost };
}

/**
 * A game as entries of a file: one, or as many as the limits of an entry ask
 * for. Every entry names the images of the game, by which an import finds it,
 * and lists the disks its states had in their drives. The changed tracks of an image are
 * in the first entry that lists it.
 */
export function splitGame(game: SavedGame): SavedGame[] {
  const byKey = new Map(game.disks.map((disk) => [disk.key, disk]));
  const images = game.disks.flatMap((disk) => (disk.kind === 'image' && !disk.foreign ? [disk.key] : []));
  // If they fit, all the images: the more there are, the surer the match.
  const base = game.disks.length <= MAX_DISKS ? images : images.slice(0, 1);
  interface Part {
    keys: Set<string>;
    states: SavedState[];
  }
  const parts: Part[] = [];
  const open = (): Part => {
    const part: Part = { keys: new Set(base), states: [] };
    parts.push(part);
    return part;
  };
  const roomFor = (part: Part, keys: readonly string[]): boolean => new Set([...part.keys, ...keys]).size <= MAX_DISKS;

  for (const state of game.states) {
    const keys = state.disks.map((disk) => disk.key);
    const part =
      parts.find(
        (candidate) =>
          candidate.states.length < MAX_STATES && (state.kind === 'slot' || !candidate.states.some((other) => other.kind === state.kind)) && roomFor(candidate, keys),
      ) ?? open();
    part.states.push(state);
    for (const key of keys) part.keys.add(key);
  }
  if (parts.length === 0) open();
  for (const disk of game.disks) {
    if (parts.some((part) => part.keys.has(disk.key))) continue;
    (parts.find((part) => roomFor(part, [disk.key])) ?? open()).keys.add(disk.key);
  }

  const written = new Set<string>();
  return parts.map((part) => ({
    title: game.title,
    disks: [...byKey.values()].flatMap((disk): SavedDisk[] => {
      if (!part.keys.has(disk.key)) return [];
      if (disk.kind !== 'image' || !written.has(disk.key)) {
        written.add(disk.key);
        return [disk];
      }
      return [{ ...disk, tracks: [] }];
    }),
    states: part.states,
  }));
}

/** All of it together is more than one file can hold. */
export class SavesTooLarge extends Error {
  constructor(options?: ErrorOptions) {
    super('The saves are too large for one file.', options);
    this.name = 'SavesTooLarge';
  }
}

export interface MadeSavesFile {
  /** `null`: there is nothing to put in a file. */
  data: Uint8Array<ArrayBuffer> | null;
  /** How many games, states and disks with something on them are in the file. */
  games: number;
  states: number;
  disks: number;
  /** How many states could not be put in it. */
  lost: number;
}

/**
 * Makes the file of saves of these games. A game that has nothing of the
 * user's making is left out.
 *
 * @throws SavesTooLarge if the file would be larger than one that an import takes.
 */
export async function makeSavesFile(games: readonly ExportGame[], content: ExportContent, appVersion: string, now: Date): Promise<MadeSavesFile> {
  const made = { games: 0, states: 0, disks: 0, lost: 0 };
  const parts: SavedGame[] = [];
  const createdAt = now.toISOString();
  for (const source of games) {
    const { game, lost } = await savedGame(source, content, createdAt);
    made.lost += lost;
    const disks = game.disks.filter(holdsSomething).length;
    if (game.states.length + disks === 0) continue;
    made.games += 1;
    made.states += game.states.length;
    made.disks += disks;
    parts.push(...splitGame(game));
  }
  if (parts.length === 0) return { data: null, ...made };
  const size = parts.reduce((sum, game) => sum + game.states.reduce((bytes, state) => bytes + state.data.length, 0), 0);
  if (parts.length > MAX_GAMES || size > MAX_SAVES_FILE) throw new SavesTooLarge();
  let data: Uint8Array<ArrayBuffer>;
  try {
    data = writeSavesFile({ appVersion: cut(appVersion, MAX_SHORT_NAME), createdAt, games: parts }, now);
  } catch (error) {
    throw error instanceof ZipFormatError ? new SavesTooLarge({ cause: error }) : error;
  }
  if (data.length > MAX_SAVES_FILE) throw new SavesTooLarge();
  // The promise of this file, kept: a backup that cannot be read must not be handed out.
  readSavesFile(data);
  return { data, ...made };
}
