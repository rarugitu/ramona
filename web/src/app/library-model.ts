// The game library as plain data, and every decision about it that needs no
// browser: how a title is made from a file name (requirement LIB-6), which
// disks belong together (LIB-4, LIB-5), what an import adds and what it
// reports (LIB-2, LIB-3), and searching and sorting (LIB-7).
//
// Nothing here knows any game. Titles come from the names of the user's own
// files and from the volume names on their disks, and from nowhere else
// (LIB-11): there is no list of titles, and nothing is looked up.

import type { InspectedSkip } from '../core/disk-json.ts';
import type { PackageSetup } from './rp9.ts';
import { DEFAULT_SESSION_SETTINGS, readSessionSettings, type SessionSettings } from './session-settings.ts';

// ---------------------------------------------------------------------------
// The records

/** A disk image as the library stores it once, however many games use it (LIB-2). */
export interface StoredDisk {
  /** SHA-256 of the plain image, in hexadecimal: its key in storage. */
  sha256: string;
  size: number;
  /** The volume name of an AmigaDOS disk, or `null`. */
  volume: string | null;
  /** Its boot block is one that Kickstart starts. */
  bootable: boolean;
  /** When it was first imported, as an ISO 8601 time. */
  addedAt: string;
  /**
   * An import is about to give the image to a game: since when, as an ISO
   * 8601 time. Another tab that tidies up meanwhile leaves it alone.
   */
  held?: string;
}

/** One disk of one game. */
export interface GameDisk {
  /**
   * The identity of this disk in this game. What a machine writes to the
   * disk is stored under it, so the same image in two games has two sets
   * of changes, and a disk keeps its changes when it moves between entries.
   */
  id: string;
  /** The image: a key of the stored disks. */
  sha256: string;
  /** The name of the image file, without folders: "Game (Disk 1 of 2).adf". */
  name: string;
  /** The number the file name gives the disk, or `null`. */
  number: number | null;
  /** The write-protect tab of the disk is open (requirement DISK-9). */
  writeProtected: boolean;
  /**
   * A blank disk that was made for this game to save on (requirement
   * DISK-6), not an imported one. All blank disks share one stored image,
   * so their checksum says nothing about which disk it is.
   */
  blank?: boolean;
  /**
   * A blank disk that Ramona formatted: the name it gave the disk, and when.
   * The formatting is stored like anything else that is written to a disk,
   * and `at` is the time of that: as long as nothing newer is stored, the
   * disk is empty. Absent for a blank disk that is not formatted, and for
   * one that came from a file of saves, which does not say.
   */
  formatted?: { name: string; at: string };
}

/** Whether what is stored for a disk is its formatting and nothing else: there is nothing on it that could be lost. */
export function onlyFormatted(disk: GameDisk, changes: { updatedAt: string } | undefined): boolean {
  return disk.formatted !== undefined && changes !== undefined && changes.updatedAt === disk.formatted.at;
}

/** Whether a disk of a game is the imported image with this checksum. */
function holdsImage(disk: GameDisk, sha256: string): boolean {
  return disk.blank !== true && disk.sha256 === sha256;
}

/** What is remembered per game (requirement LIB-9), as far as this version has it. */
export interface GameSettings extends SessionSettings {
  /** Requirement DISK-8: the game starts with its disks spread across the drives. */
  spreadDisks: boolean;
}

export const DEFAULT_GAME_SETTINGS: GameSettings = { ...DEFAULT_SESSION_SETTINGS, spreadDisks: true };

/** The settings of a stored game. A game that was stored by an earlier version lacks those that came later. */
export function readGameSettings(stored: Readonly<Record<string, unknown>>): GameSettings {
  return { ...readSessionSettings(stored), spreadDisks: stored['spreadDisks'] !== false };
}

/** The machine a new game starts on (requirement LIB-13, as far as this version goes). */
export const DEFAULT_MACHINE = 'a500';

/** Which picture the user chose for a game; its bytes are in the store `game-pictures`. */
export interface ChosenPicture {
  /** `moment`: a picture of the machine (requirement LIB-12). `cover`: a picture from a file of the user's (LIB-16). */
  kind: 'moment' | 'cover';
  /** When it was chosen, as an ISO 8601 time. */
  setAt: string;
  /** The saved state the moment was taken from, with the time it was saved; `null` for the machine during play and for covers. */
  state: { id: string; createdAt: string } | null;
}

/** A library entry: a game and its disks. */
export interface StoredGame {
  id: string;
  /** Made from the file names, and the user's to change (LIB-6). */
  title: string;
  /**
   * What the file names of its disks have in common, in a form for
   * comparing, or `null`. A disk imported later joins the game when its name
   * says it is a numbered disk of the same thing.
   */
  groupKey: string | null;
  /** The machine preset the game starts on. */
  machine: string;
  settings: GameSettings;
  /** In the order the game uses them: the first goes into DF0. */
  disks: GameDisk[];
  /** ISO 8601 times. */
  addedAt: string;
  lastPlayedAt: string | null;
  /** The picture the user chose. Without one, the picture of the latest saved state stands for the game. */
  picture?: ChosenPicture;
  /** Requirement LIB-15: one of the user's favourites. */
  favourite?: boolean;
  /** Requirement LIB-15: what the user wrote down about the game. */
  note?: string;
}

// ---------------------------------------------------------------------------
// Names

/** What a file name says about a disk. */
export interface ParsedName {
  /** The name without folders and endings, as it is. */
  stem: string;
  /** The stem with the usual clutter removed; may be empty. */
  title: string;
  /** The number of the disk in its set, if the name carries one: "Disk 2", "Disk B", "(2 of 3)". */
  number: number | null;
  /** How many disks the set has, if the name says: "Disk 2 of 3". */
  of: number | null;
  /** The title in a form for comparing: lower case, letters and digits only. */
  key: string;
}

/** The last part of a path, whichever way its separators lean. */
export function baseName(path: string): string {
  return path.split(/[\\/]/).pop() ?? '';
}

/** Everything of a path before its last part, or an empty text. */
export function folderOf(path: string): string {
  const at = Math.max(path.lastIndexOf('/'), path.lastIndexOf('\\'));
  return at < 0 ? '' : path.slice(0, at);
}

/** "Disk 2 of 3", "Disc B", "disk_02", "dsk1": the words, a number or one letter from A to H, and how many there are. */
const DISK_MARKER = /[([]?\b(?:disk|disc|dsk)[\s._-]*(\d{1,2}|[a-h])(?:\s*of\s*(\d{1,2}))?(?![a-z0-9])[)\]]?/i;
/** "(2 of 3)", "[2 of 3]". */
const COUNT_MARKER = /[([]\s*(\d{1,2})\s*of\s*(\d{1,2})\s*[)\]]/i;

function diskNumber(text: string): number {
  return /^\d+$/.test(text) ? Number(text) : text.toLowerCase().charCodeAt(0) - 96;
}

/** The form of a title for comparing. */
export function titleKey(title: string): string {
  return title
    .normalize('NFKD')
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, '');
}

/** Clutter at the edges of a title: separators and stray punctuation. */
function tidy(text: string): string {
  return text
    .replace(/\s+/g, ' ')
    .replace(/^[\s\-–_.,:;+]+|[\s\-–_.,:;+]+$/g, '')
    .trim();
}

/**
 * Reads a file name the way collections of disk images are usually named:
 * endings go, underscores are spaces, a disk number is taken out, and what
 * stands in round or square brackets (years, publishers, versions, marks of
 * whoever made the image) is dropped.
 */
export function parseDiskName(path: string): ParsedName {
  const stem = baseName(path)
    .replace(/(\.(adf|adz|gz|zip|rp9))+$/i, '')
    .trim();
  let rest = stem.replace(/_/g, ' ');
  let number: number | null = null;
  let of: number | null = null;

  const disk = DISK_MARKER.exec(rest);
  const count = disk === null ? COUNT_MARKER.exec(rest) : null;
  const marker = disk ?? count;
  if (marker !== null) {
    number = diskNumber(marker[1] as string);
    of = marker[2] === undefined ? null : Number(marker[2]);
    rest = `${rest.slice(0, marker.index)} ${rest.slice(marker.index + marker[0].length)}`;
    if (number < 1) number = null;
  }
  // Twice, for brackets inside brackets.
  for (let pass = 0; pass < 2; pass += 1) rest = rest.replace(/\([^()]*\)|\[[^\][]*\]/g, ' ');
  const title = tidy(rest);
  return { stem, title, number, of, key: titleKey(title) };
}

// ---------------------------------------------------------------------------
// Grouping

/** A disk image that an import found. */
export interface FoundDisk {
  /** The path of the file the user supplied, with its folders if it came from one. */
  file: string;
  /** For an image from a ZIP archive: its path inside the archive. Otherwise `null`. */
  inner: string | null;
  sha256: string;
  volume: string | null;
}

/** A disk of a game the import proposes. */
export interface PlannedDisk {
  sha256: string;
  name: string;
  number: number | null;
  /** What the report calls it: the file, or the archive and the path inside it. */
  source: string;
}

/** What an RP9 package brings besides its disks (requirement LIB-17), ready to be used. */
export interface FoundPackage {
  title: string | null;
  setup: PackageSetup;
  /** The bytes of a picture for the game. */
  picture: Uint8Array | null;
}

/** A game the import proposes. */
export interface PlannedGame {
  title: string;
  groupKey: string | null;
  disks: PlannedDisk[];
  /** Only for a game from an RP9 package. */
  package?: FoundPackage;
}

/** Compares names so that "Disk 2" comes before "Disk 10". */
export function compareNames(a: string, b: string): number {
  return a.localeCompare(b, 'en', { numeric: true, sensitivity: 'base' });
}

/** By disk number where every disk has its own; by name otherwise. */
function orderDisks(disks: PlannedDisk[]): PlannedDisk[] {
  const numbers = disks.map((disk) => disk.number);
  const numbered = numbers.every((number) => number !== null) && new Set(numbers).size === numbers.length;
  return [...disks].sort((a, b) =>
    numbered ? (a.number as number) - (b.number as number) : compareNames(a.name, b.name),
  );
}

function sourceOf(disk: FoundDisk): string {
  return disk.inner === null ? disk.file : `${disk.file}: ${disk.inner}`;
}

/** The first of these that says anything; "Untitled" if none does. */
function firstTitle(...candidates: (string | null | undefined)[]): string {
  for (const candidate of candidates) {
    const title = tidy(candidate ?? '');
    if (title !== '') return title;
  }
  return 'Untitled';
}

/**
 * Puts the disks of one import into games (requirement LIB-5).
 *
 * - Disks that arrive in one archive are one game. Its title is what their
 *   names have in common; if they have nothing in common, the name of the
 *   archive.
 * - Loose files, and files from a folder, are grouped by name: files in the
 *   same folder whose names differ only in a disk number ("Disk 1 of 3",
 *   "Disk B") are one game. Every other file is a game by itself: a folder
 *   full of games stays a list of games.
 * - A name that says nothing ("disk1.adf") takes the name of its folder,
 *   then the volume name of the disk, then stays as it is.
 *
 * - Disks from an RP9 package have the title and the order that the package
 *   gives them, and no other disk joins them later: the package is complete.
 *
 * The same image twice in one game is kept once. The games come in the
 * order in which their first disk was found.
 */
export function groupDisks(found: readonly FoundDisk[], packages: ReadonlyMap<string, FoundPackage> = new Map()): PlannedGame[] {
  interface Bucket {
    archive: boolean;
    /** The archive, or the folder, the disks came from. */
    container: string;
    disks: { found: FoundDisk; parsed: ParsedName }[];
  }
  const buckets = new Map<string, Bucket>();
  for (const disk of found) {
    const parsed = parseDiskName(disk.inner ?? disk.file);
    const archive = disk.inner !== null;
    const folder = folderOf(disk.file);
    // An archive is one bucket. Outside archives, numbered disks of one
    // title in one folder share a bucket; any other file has its own.
    const id = archive
      ? `archive\n${disk.file}`
      : parsed.number !== null
        ? `set\n${folder}\n${parsed.key}`
        : `file\n${disk.file}`;
    let bucket = buckets.get(id);
    if (bucket === undefined) {
      bucket = { archive, container: archive ? disk.file : folder, disks: [] };
      buckets.set(id, bucket);
    }
    if (!bucket.disks.some((other) => other.found.sha256 === disk.sha256)) bucket.disks.push({ found: disk, parsed });
  }

  return [...buckets.values()].map((bucket): PlannedGame => {
    const keys = new Set(bucket.disks.map((disk) => disk.parsed.key));
    const shared = keys.size === 1 ? (bucket.disks[0]?.parsed ?? null) : null;
    const container = parseDiskName(bucket.container);
    const volume = bucket.disks.find((disk) => disk.found.volume !== null)?.found.volume;
    const first = bucket.disks[0]?.parsed;
    const numbered = first !== undefined && first.number !== null;
    // An archive and a set of numbered disks can take the name of what they
    // came in; a file by itself keeps its own name before any other.
    const title = bucket.archive
      ? firstTitle(shared?.title, container.title, volume, bucket.disks.length === 1 ? first?.stem : null, container.stem)
      : numbered
        ? firstTitle(shared?.title, container.title, volume, first.stem)
        : firstTitle(shared?.title, volume, first?.stem);
    const named = shared !== null && shared.key !== '' ? shared.key : bucket.archive ? container.key : '';
    const disks = bucket.disks.map(({ found: disk, parsed }) => ({
      sha256: disk.sha256,
      name: baseName(disk.inner ?? disk.file).replace(/\.(adz|adf\.gz)$/i, '.adf'),
      number: parsed.number,
      source: sourceOf(disk),
    }));
    const from = bucket.archive ? packages.get(bucket.container) : undefined;
    // Without a title in the package, the name of its file has it (Cloanto's KB 19-109).
    if (from !== undefined) return { title: cleanTitle(from.title ?? '') ?? firstTitle(container.title, title), groupKey: null, disks, package: from };
    return {
      title,
      // Only a name that says something can gather disks later.
      groupKey: named === '' ? null : named,
      disks: orderDisks(disks),
    };
  });
}

// ---------------------------------------------------------------------------
// What an import does to the library

/** One line of the import report. */
export type ImportLine =
  /** A new game. `lacking`: its package asks for this machine, which Ramona does not have. */
  | { kind: 'added'; title: string; disks: string[]; lacking?: string }
  /** Disks that joined a game the library already had. */
  | { kind: 'extended'; title: string; disks: string[] }
  /** Disks that are in the library already, in this game: nothing was stored again. */
  | { kind: 'already'; title: string; disks: string[] }
  /** Something that is no disk image Ramona reads, with the reason. */
  | { kind: 'skipped'; name: string; reason: InspectedSkip['kind'] | 'unreadable' | 'failed'; format: string | null; sentence: string };

export interface LibraryImportReport {
  lines: ImportLine[];
  /** Files the user supplied. */
  examined: number;
  gamesAdded: number;
  /** Disks that went into a new or an existing game. */
  disksAdded: number;
  /** Disks that were in the library already. */
  alreadyThere: number;
  skipped: number;
  /** More files were offered than one import takes. */
  truncated: boolean;
}

export interface ImportPlan {
  /** The library after the import: every game, changed or not, in its old order with new games behind. */
  games: StoredGame[];
  /** The games that are new or have gained disks: these are the records to write. */
  changed: StoredGame[];
  /** The pictures that came with new games. */
  pictures: [gameId: string, data: Uint8Array][];
  lines: ImportLine[];
}

/** What the planner needs from outside: identities and the time. */
export interface PlanServices {
  /** A new identity for a game or for a disk of a game. */
  newId(): string;
  now(): Date;
  /**
   * The identity to give a disk whose image is `sha256`. An import uses it
   * to hand a disk the changes that were kept when its game was removed;
   * left out, every disk gets a new identity.
   */
  diskId?(sha256: string): string | null;
  /** The machine for games whose files say that they need the AGA chipset, if this version has one (requirement LIB-13). */
  agaMachine?: string | null;
}

/** Whether the names of a game's files carry the marker of games for the AGA chipset. */
export function saysAga(names: readonly string[]): boolean {
  return names.some((name) => /(^|[^A-Za-z0-9])AGA([^A-Za-z0-9]|$)/i.test(name));
}

/**
 * Works out what an import adds (requirements LIB-2 and LIB-5).
 *
 * - A proposed game whose disks are all in one existing game adds nothing.
 * - A proposed game that has the name of an existing one gives that game
 *   the disks it lacks, if their names number them and the game has no disk
 *   with one of those numbers yet. "Game (Disk 2)" joins "Game (Disk 1)";
 *   a second, different "Game (Disk 1)" does not: it is another edition.
 * - Anything else is a new game.
 *
 * Nothing is changed in place: the plan holds new objects for what changed.
 */
export function planImport(existing: readonly StoredGame[], proposed: readonly PlannedGame[], services: PlanServices): ImportPlan {
  const games = [...existing];
  const changed = new Map<string, StoredGame>();
  const lines: ImportLine[] = [];
  const pictures: ImportPlan['pictures'] = [];

  const makeDisk = (disk: PlannedDisk): GameDisk => ({
    id: services.diskId?.(disk.sha256) ?? services.newId(),
    sha256: disk.sha256,
    name: disk.name,
    number: disk.number,
    writeProtected: false,
  });
  const replace = (game: StoredGame): void => {
    const at = games.findIndex((other) => other.id === game.id);
    if (at < 0) games.push(game);
    else games[at] = game;
    changed.set(game.id, game);
  };

  for (const plan of proposed) {
    if (plan.disks.length === 0) continue;
    const holder = games.find((game) => plan.disks.every((disk) => game.disks.some((own) => holdsImage(own, disk.sha256))));
    if (holder !== undefined) {
      lines.push({ kind: 'already', title: holder.title, disks: plan.disks.map((disk) => disk.source) });
      continue;
    }
    const lacking = (game: StoredGame): PlannedDisk[] =>
      plan.disks.filter((disk) => !game.disks.some((own) => holdsImage(own, disk.sha256)));
    const sibling =
      plan.groupKey === null
        ? undefined
        : games.find(
            (game) =>
              game.groupKey === plan.groupKey &&
              lacking(game).every((disk) => disk.number !== null && !game.disks.some((own) => own.number === disk.number)),
          );
    if (sibling !== undefined) {
      const fresh = lacking(sibling);
      const known = plan.disks.filter((disk) => !fresh.includes(disk));
      const all = [...sibling.disks, ...fresh.map(makeDisk)];
      const numbers = all.map((disk) => disk.number);
      // Numbered disks fall into their places; otherwise the new ones go last.
      const numbered = numbers.every((number) => number !== null) && new Set(numbers).size === numbers.length;
      if (numbered) all.sort((a, b) => (a.number as number) - (b.number as number));
      replace({ ...sibling, disks: all });
      lines.push({ kind: 'extended', title: sibling.title, disks: fresh.map((disk) => disk.source) });
      if (known.length > 0) lines.push({ kind: 'already', title: sibling.title, disks: known.map((disk) => disk.source) });
      continue;
    }
    const setup = plan.package?.setup;
    const picture = plan.package?.picture ?? null;
    const id = services.newId();
    const addedAt = services.now().toISOString();
    if (picture !== null) pictures.push([id, picture]);
    replace({
      id,
      title: plan.title,
      groupKey: plan.groupKey,
      machine: setup?.machine != null ? setup.machine : services.agaMachine != null && saysAga(plan.disks.flatMap((disk) => [disk.name, disk.source])) ? services.agaMachine : DEFAULT_MACHINE,
      settings: { ...DEFAULT_GAME_SETTINGS, ...setup?.settings },
      disks: plan.disks.map(makeDisk),
      addedAt,
      lastPlayedAt: null,
      ...(picture === null ? {} : { picture: { kind: 'cover', setAt: addedAt, state: null } }),
    });
    const noMachine = setup?.lacking ?? null;
    lines.push({ kind: 'added', title: plan.title, disks: plan.disks.map((disk) => disk.source), ...(noMachine === null ? {} : { lacking: noMachine }) });
  }
  return { games, changed: [...changed.values()], pictures, lines };
}

/** Counts the lines of a report. `examined` is the number of files the user supplied. */
export function buildImportReport(lines: readonly ImportLine[], examined: number, truncated = false): LibraryImportReport {
  const count = (kind: 'added' | 'extended' | 'already'): number =>
    lines.reduce((sum, line) => sum + (line.kind === kind ? line.disks.length : 0), 0);
  return {
    lines: [...lines],
    examined,
    gamesAdded: lines.filter((line) => line.kind === 'added').length,
    disksAdded: count('added') + count('extended'),
    alreadyThere: count('already'),
    skipped: lines.filter((line) => line.kind === 'skipped').length,
    truncated,
  };
}

/** How many lines of each kind a report has: for the log, which holds no names. */
export function countLines(report: LibraryImportReport): Record<string, number> {
  const counts: Record<string, number> = {};
  for (const line of report.lines) {
    const kind = line.kind === 'skipped' ? `skipped:${line.reason}` : line.kind;
    counts[kind] = (counts[kind] ?? 0) + 1;
  }
  return counts;
}

// ---------------------------------------------------------------------------
// Changing entries by hand (requirement LIB-4)

/** A title as it is stored: trimmed, in one line, at most 120 characters; `null` if nothing is left. */
export function cleanTitle(text: string): string | null {
  const title = text.replace(/\s+/g, ' ').trim().slice(0, 120).trim();
  return title === '' ? null : title;
}

/** The most characters a note can have. */
export const MAX_NOTE = 2000;

/** A note as it is stored: its lines stay, and the space around it goes. */
export function cleanNote(text: string): string {
  return text.replace(/\r\n?/g, '\n').trim().slice(0, MAX_NOTE).trim();
}

/** What is on the Machine view, for an entry of its own in the library (requirement ADV-5). */
export interface Setup {
  title: string;
  machine: string;
  settings: SessionSettings;
  /** The disk in each drive, DF0 first, or `null` for an empty one. */
  drives: readonly (GameDisk | null)[];
  /** The other disks of the game in DF0: the entry needs them for the swaps. */
  others: readonly GameDisk[];
}

/**
 * The library entry for a setup, or `null` if there is no disk in DF0: an
 * entry starts with its first disk. Its disks are disks of their own, so that
 * what the machine writes to one entry stays out of the other. `copies`
 * names, for each, the disk it was made from.
 */
export function entryOfSetup(setup: Setup, services: PlanServices): { game: StoredGame; copies: { from: string; to: GameDisk }[] } | null {
  const title = cleanTitle(setup.title);
  const [first, second] = setup.drives;
  if (title === null || first === null || first === undefined) return null;
  const inDrives = setup.drives.filter((disk) => disk !== null);
  const others = setup.others.filter((disk) => !inDrives.some((own) => own.id === disk.id));
  const copies = [...inDrives, ...others].map((disk) => ({ from: disk.id, to: { ...disk, id: services.newId() } }));
  const game: StoredGame = {
    id: services.newId(),
    title,
    // The next import must not put disks into it because of their names.
    groupKey: null,
    machine: setup.machine,
    settings: { ...setup.settings, spreadDisks: second !== null && second !== undefined },
    disks: copies.map((copy) => copy.to),
    addedAt: services.now().toISOString(),
    lastPlayedAt: null,
  };
  return { game, copies };
}

/** The game with one disk moved to another place in its order. */
export function moveDisk(game: StoredGame, diskId: string, to: number): StoredGame {
  const from = game.disks.findIndex((disk) => disk.id === diskId);
  if (from < 0) return game;
  const disks = [...game.disks];
  const [disk] = disks.splice(from, 1);
  disks.splice(Math.max(0, Math.min(disks.length, to)), 0, disk as GameDisk);
  return { ...game, disks };
}

/**
 * Splits one disk off into an entry of its own: the game without the disk,
 * and the new game. `null` if the game has no such disk or no other disk.
 * The disk keeps its identity, and with it what was written to it.
 */
export function splitDisk(game: StoredGame, diskId: string, services: PlanServices): { rest: StoredGame; split: StoredGame } | null {
  const disk = game.disks.find((candidate) => candidate.id === diskId);
  if (disk === undefined || game.disks.length < 2) return null;
  const parsed = parseDiskName(disk.name);
  return {
    rest: { ...game, disks: game.disks.filter((candidate) => candidate.id !== diskId) },
    split: {
      id: services.newId(),
      title: firstTitle(parsed.title, parsed.stem, game.title),
      // Not the key of the game it left: the next import must not put it back.
      groupKey: null,
      machine: game.machine,
      settings: { ...game.settings },
      disks: [disk],
      addedAt: services.now().toISOString(),
      lastPlayedAt: null,
    },
  };
}

/**
 * Merges `source` into `target`: its disks go behind the target's. A disk
 * whose image the target already has is not added again; it is returned in
 * `dropped`, because what was written to it has no place to go. A picture the
 * user chose for the source comes along if the target has none.
 */
export function mergeGames(target: StoredGame, source: StoredGame): { merged: StoredGame; dropped: GameDisk[] } {
  const dropped = source.disks.filter((disk) => disk.blank !== true && target.disks.some((own) => holdsImage(own, disk.sha256)));
  const added = source.disks.filter((disk) => !dropped.includes(disk));
  const played = [target.lastPlayedAt, source.lastPlayedAt].filter((time) => time !== null).sort();
  const picture = target.picture ?? source.picture;
  const note = [target.note, source.note].filter((text) => text !== undefined && text !== '').join('\n');
  return {
    merged: {
      ...target,
      disks: [...target.disks, ...added],
      lastPlayedAt: played.at(-1) ?? null,
      ...(picture === undefined ? {} : { picture }),
      ...(note === '' ? {} : { note: cleanNote(note) }),
      ...(target.favourite === true || source.favourite === true ? { favourite: true } : {}),
    },
    dropped,
  };
}

// ---------------------------------------------------------------------------
// Searching and sorting (requirement LIB-7)

export const SORTS = ['name', 'played', 'added'] as const;
export type Sort = (typeof SORTS)[number];

/** The games in the order the user chose. Never-played games come last when sorting by play. */
export function sortGames(games: readonly StoredGame[], sort: Sort): StoredGame[] {
  const byName = (a: StoredGame, b: StoredGame): number => compareNames(a.title, b.title) || a.id.localeCompare(b.id);
  const newest = (a: string | null, b: string | null): number => (a === b ? 0 : a === null ? 1 : b === null ? -1 : a < b ? 1 : -1);
  return [...games].sort((a, b) => {
    if (sort === 'played') return newest(a.lastPlayedAt, b.lastPlayedAt) || byName(a, b);
    if (sort === 'added') return newest(a.addedAt, b.addedAt) || byName(a, b);
    return byName(a, b);
  });
}

/**
 * The games that a search finds: every word of the query has to be in the
 * title, in the name of one of the disks or in the note, whatever the case. An empty
 * query finds everything.
 */
export function searchGames(games: readonly StoredGame[], query: string): StoredGame[] {
  const words = query.toLowerCase().split(/\s+/).filter((word) => word !== '');
  if (words.length === 0) return [...games];
  return games.filter((game) => {
    const text = [game.title, ...game.disks.map((disk) => disk.name), game.note ?? ''].join('\n').toLowerCase();
    return words.every((word) => text.includes(word));
  });
}

/** Where a disk stands in its game: its place, counted from 1, and how many disks there are. */
export function diskPlace(game: StoredGame, diskId: string): { place: number; of: number } {
  return { place: game.disks.findIndex((candidate) => candidate.id === diskId) + 1, of: game.disks.length };
}

/**
 * The disk that follows `currentId` in the order of its game, going round
 * to the first after the last, and passing over the disks in `skip` (those
 * that are in other drives). `null` if there is no other disk to offer.
 * Without a current disk, the first one that is free.
 */
export function nextDiskOf(game: StoredGame, currentId: string | null, skip: readonly string[] = []): GameDisk | null {
  const start = currentId === null ? -1 : game.disks.findIndex((disk) => disk.id === currentId);
  for (let step = 1; step <= game.disks.length; step += 1) {
    const disk = game.disks[(start + step + game.disks.length) % game.disks.length];
    if (disk !== undefined && disk.id !== currentId && !skip.includes(disk.id)) return disk;
  }
  return null;
}

/** Every disk of every game that uses an image: for finding out whether an image is still needed. */
export function usedImages(games: readonly StoredGame[]): Set<string> {
  const used = new Set<string>();
  for (const game of games) for (const disk of game.disks) used.add(disk.sha256);
  return used;
}
