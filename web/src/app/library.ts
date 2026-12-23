// The game library while the app runs: what the views show, and every
// action that changes it. `library-model.ts` holds the decisions,
// `library-store.ts` the storage; this file brings them together with the
// core, which reads the files, and with the machine, which uses the disks.
//
// # Disks and what is written to them
//
// An imported image is stored once and never changed (requirement DISK-3).
// When a disk goes into a drive, the machine gets the image together with
// the tracks that were stored for this disk of this game before. What the
// machine writes comes back from its worker track by track, early and often
// (see `../emu/protocol.ts`), and each batch is stored in one step. Closing
// the page, a stopped core or an empty battery can therefore cost the last
// second of writing at most, and never what was stored before (DATA-2).
//
// Changes belong to a disk of a game, not to an image: the same image in
// two entries has two sets of changes. "Restore original disk" forgets the
// changes of one disk.
//
// Saved states are the business of `saves.ts`, which uses the last part of
// this file to get at the disks: a state names the images of its disks, and
// after a load the stored changes follow the tracks the state carries.

import { describeError } from '../core/core.ts';
import { parseFormatAnswer, parseInspection } from '../core/disk-json.ts';
import type { InsertReport } from '../core/machine-json.ts';
import { applyChanges, decodeChanges, DISK_BYTES, DISK_TRACKS, diffImages, encodeChanges, sortChanges, type TrackChange } from '../emu/disk-changes.ts';
import { adfFileName } from '../shared/format.ts';
import { STORES } from './database.ts';
import { endInspector, inspectFile } from './disk-inspector.ts';
import { Observable } from './dom.ts';
import {
  driveSlots,
  ejectDisk,
  exportDisk,
  flushDisks,
  insertImage,
  machineState,
  MAX_DISK_FILE,
  newDiskToken,
  patchSlot,
  setChangeSink,
  setUnstoredCheck,
  setWriteProtected,
  startMachine,
  stopMachine,
  type SlotDisk,
} from './emulator.ts';
import { candidateFromFile, type CollectedFiles } from './file-drop.ts';
import {
  baseName,
  buildImportReport,
  cleanNote,
  cleanTitle,
  countLines,
  entryOfSetup,
  groupDisks,
  mergeGames,
  moveDisk,
  nextDiskOf,
  planImport,
  splitDisk,
  type ChosenPicture,
  type FoundDisk,
  type FoundPackage,
  type GameDisk,
  type GameSettings,
  type ImportLine,
  type ImportPlan,
  type LibraryImportReport,
  type PlanServices,
  type StoredDisk,
  type StoredGame,
} from './library-model.ts';
import { LibraryStore, type ChangeSummary, type GameChange } from './library-store.ts';
import { log } from './log.ts';
import { kickstartFor } from './machines.ts';
import { changePlaySettings, playSettings } from './play-settings.ts';
import { changedSession, controlsPart, driveCount, machineChoice, sameSession, sessionPart } from './session-settings.ts';
import { keepSaveDisks } from './saves-model.ts';
import { MAX_IMPORT_FILES, type CandidateFile } from './rom-import.ts';
import { parseRoute, routeHash } from './router.ts';
import { giveKeyboardToMachine } from './session.ts';
import { prepareSound } from './sound.ts';
import { packageSetup } from './rp9.ts';
import { coreState, knownRomTable, machineStatuses, storedRomSha1, storeProblem } from './state.ts';
import { makeCover } from './state-picture.ts';
import { refreshStorageState, requestProtection, storageState } from './storage-status.ts';
import { whenOtherTabsChange } from './tabs.ts';
import { texts } from './texts.ts';

export type LibraryImportState =
  | { status: 'idle' }
  | { status: 'collecting' }
  | { status: 'examining'; done: number; total: number };

/** Whether what was written to a disk is in storage. */
export interface StoringState {
  /** Batches of tracks that are on their way into storage. */
  pending: number;
  /** Why the last batch could not be stored, or `null`. Its tracks are kept in memory and tried again. */
  problem: string | null;
}

/** Every game of the library, in no particular order. */
export const games = new Observable<StoredGame[]>([]);
export const storedDisks = new Observable<StoredDisk[]>([]);
/** What is stored of the machines' writing, per disk; also for disks whose game was removed. */
export const changeSets = new Observable<ChangeSummary[]>([]);
/** The library has been read from storage. */
export const libraryReady = new Observable<boolean>(false);
export const libraryImport = new Observable<LibraryImportState>({ status: 'idle' });
export const libraryReport = new Observable<LibraryImportReport | null>(null);
/** Why the last action on the library failed, in plain words, or `null`. */
export const libraryProblem = new Observable<string | null>(null);
/** The game that was started with "Play" and whose settings the Machine view shows, or `null`. */
export const playingGame = new Observable<string | null>(null);
/** By the identity of a game's disk. */
export const storing = new Observable<ReadonlyMap<string, StoringState>>(new Map());

let store: LibraryStore | null = null;

/** What is known about one insertion of a disk. */
interface Insertion {
  diskId: string;
  sha256: string;
  /** The image as it was imported, to tell a track that is back to what it was; dropped when the disk has left its drive. */
  original: Uint8Array | null;
  /** The changes of this insertion are of no interest any more: the disk was restored or deleted. */
  dead: boolean;
}

const insertions = new Map<number, Insertion>();
/** Tracks that could not be stored, by disk and track; `null` stands for "forget this track". */
const unstored = new Map<string, Map<number, TrackChange | null>>();

/** One thing at a time changes the games: an import and a removal must not cross. */
let gameQueue: Promise<unknown> = Promise.resolve();
/** Batches of tracks are stored in the order in which they arrived. */
let changeQueue: Promise<unknown> = Promise.resolve();

function serial<T>(work: () => Promise<T>): Promise<T> {
  const run = gameQueue.then(work, work);
  gameQueue = run.catch(() => undefined);
  return run;
}

function need(): LibraryStore {
  if (store === null) throw new Error(storeProblem.get() ?? 'The browser’s storage is not available.');
  return store;
}

/** An identity that nothing else has. */
export function newId(): string {
  if (typeof crypto.randomUUID === 'function') return crypto.randomUUID();
  // Before `randomUUID`, and on pages that are not served securely.
  const bytes = crypto.getRandomValues(new Uint8Array(16));
  return Array.from(bytes, (byte) => byte.toString(16).padStart(2, '0')).join('');
}

const planServices: PlanServices = { newId, now: () => new Date() };

/** The preset with the AGA chipset (requirement LIB-13). */
const AGA_MACHINE = 'a1200';

export function gameById(id: string | null): StoredGame | null {
  return id === null ? null : (games.get().find((game) => game.id === id) ?? null);
}

/** The game a disk belongs to, and the disk, by the disk's identity. */
export function diskById(diskId: string): { game: StoredGame; disk: GameDisk } | null {
  for (const game of games.get()) {
    const disk = game.disks.find((candidate) => candidate.id === diskId);
    if (disk !== undefined) return { game, disk };
  }
  return null;
}

async function reload(): Promise<void> {
  const stored = await need().list();
  games.set(stored.games);
  storedDisks.set(stored.disks);
  changeSets.set(stored.changes);
}

/**
 * Changes one game as it is stored now, whatever this page last read:
 * another tab may have changed it since. `change` answers with the changed
 * game, or with the same one or `null` for no change. Returns whether the
 * game is there.
 */
async function editGame(find: (game: StoredGame) => boolean, change: (game: StoredGame) => StoredGame | null): Promise<boolean> {
  let there = false;
  await need().changeGames((stored) => {
    const game = stored.games.find(find);
    if (game === undefined) return null;
    there = true;
    const next = change(game);
    return next === null || next === game ? null : { put: [next] };
  });
  await reload();
  return there;
}

const withId = (id: string) => (game: StoredGame): boolean => game.id === id;
const withDisk = (diskId: string) => (game: StoredGame): boolean => game.disks.some((disk) => disk.id === diskId);

/** What another tab wrote is read anew, so that this one shows it and counts with it. */
function followOtherTabs(database: string): void {
  whenOtherTabsChange(database, (stores) => {
    const changed = (...names: string[]): boolean => stores === null || names.some((name) => stores.has(name));
    const what = async (): Promise<void> => {
      if (changed(STORES.games, STORES.diskMeta)) {
        await serial(reload);
        relabelSlots();
      } else if (changed(STORES.changesMeta)) await refreshChanges();
    };
    what().catch((error: unknown) => log('error', `What another tab changed could not be read: ${describeError(error)}`));
  });
}

/** Runs an action on the library and reports its failure on the screen instead of throwing. */
async function act<T>(what: string, work: () => Promise<T>): Promise<T | null> {
  try {
    const result = await serial(work);
    libraryProblem.set(null);
    return result;
  } catch (error) {
    const reason = describeError(error);
    log('error', `${what} failed: ${reason}`);
    libraryProblem.set(reason);
    return null;
  }
}

/** What `saves.ts` does when a game goes, or all of them (`null`): `withSaves` says whether its saved states go with it. */
let gameRemoved: ((gameId: string | null, withSaves: boolean) => Promise<void>) | null = null;

export function setGameRemovedHook(hook: ((gameId: string | null, withSaves: boolean) => Promise<void>) | null): void {
  gameRemoved = hook;
}

/** Reads the library from the open database. Called once at the start. */
export async function startLibrary(database: IDBDatabase): Promise<void> {
  store = new LibraryStore(database);
  followOtherTabs(database.name);
  setChangeSink(takeChanges);
  setUnstoredCheck(() => unstored.size > 0 || [...storing.get().values()].some((state) => state.pending > 0));
  try {
    await reload();
    log('info', `Library opened: ${games.get().length} games, ${storedDisks.get().length} disk images, changes for ${changeSets.get().length} disks.`);
  } catch (error) {
    const reason = describeError(error);
    log('error', `The library could not be read: ${reason}`);
    storeProblem.set(reason);
  }
  libraryReady.set(true);
}

// ---------------------------------------------------------------------------
// What machines write

function setStoring(diskId: string, change: (state: StoringState) => StoringState): void {
  const next = new Map(storing.get());
  const state = change(next.get(diskId) ?? { pending: 0, problem: null });
  if (state.pending <= 0 && state.problem === null) next.delete(diskId);
  else next.set(diskId, state);
  storing.set(next);
}

function setSummary(diskId: string, summary: ChangeSummary | null): void {
  const others = changeSets.get().filter((entry) => entry.diskId !== diskId);
  changeSets.set(summary === null ? others : [...others, summary]);
}

/** Stores a batch for one disk, together with whatever of that disk could not be stored before. */
async function storeBatch(diskId: string, sha256: string, put: TrackChange[], forget: number[]): Promise<void> {
  const waiting = unstored.get(diskId) ?? new Map<number, TrackChange | null>();
  for (const track of forget) waiting.set(track, null);
  for (const change of put) waiting.set(change.track, change);
  const all = [...waiting.entries()];
  try {
    const summary = await need().storeChanges(
      diskId,
      sha256,
      all.flatMap(([, change]) => (change === null ? [] : [change])),
      all.flatMap(([track, change]) => (change === null ? [track] : [])),
    );
    unstored.delete(diskId);
    setSummary(diskId, summary);
    setStoring(diskId, (state) => ({ pending: state.pending - 1, problem: null }));
  } catch (error) {
    // Kept in memory and tried again with the next batch. The machine still
    // has the tracks as well, so a download of the disk holds them.
    unstored.set(diskId, waiting);
    const reason = describeError(error);
    log('error', `Changes of a disk could not be stored: ${reason}`);
    setStoring(diskId, (state) => ({ pending: state.pending - 1, problem: reason }));
  }
}

/** The tracks the machine wrote to the disk of one insertion. */
function takeChanges(token: number, block: Uint8Array<ArrayBuffer>): void {
  const insertion = insertions.get(token);
  if (insertion === undefined || insertion.dead) return;
  let changes: TrackChange[];
  try {
    changes = decodeChanges(block);
  } catch (error) {
    log('error', describeError(error));
    return;
  }
  const { store: put, forget } = sortChanges(insertion.original, changes);
  log('info', `The machine wrote to a disk: ${put.length} tracks to store, ${forget.length} back to the original.`);
  setStoring(insertion.diskId, (state) => ({ ...state, pending: state.pending + 1 }));
  const { diskId, sha256 } = insertion;
  changeQueue = changeQueue.then(() => storeBatch(diskId, sha256, put, forget));
}

/** Waits until everything the machine has written so far is in storage, or has failed to get there. */
async function settleChanges(): Promise<void> {
  await flushDisks();
  await changeQueue;
}

/** The changes of insertions that are over are of no interest any more. */
function retire(diskIds: readonly string[]): void {
  for (const insertion of insertions.values()) {
    if (diskIds.includes(insertion.diskId)) insertion.dead = true;
  }
  for (const diskId of diskIds) unstored.delete(diskId);
}

// An image is kept for as long as its disk is in a drive, and let go a
// moment after: the last tracks of an ejected disk are still on their way.
driveSlots.watch((slots) => {
  const live = new Set(slots.flatMap((slot) => (slot.disk === null ? [] : [slot.disk.token])));
  const gone = [...insertions.entries()].filter(([token, insertion]) => !live.has(token) && insertion.original !== null);
  if (gone.length === 0) return;
  void flushDisks().then(() => {
    const now = new Set(driveSlots.get().flatMap((slot) => (slot.disk === null ? [] : [slot.disk.token])));
    for (const [token, insertion] of gone) {
      if (!now.has(token)) insertion.original = null;
    }
  });
});

// ---------------------------------------------------------------------------
// Import (requirements LIB-1 to LIB-3, LIB-5)

async function sha256Hex(data: Uint8Array<ArrayBuffer>): Promise<string> {
  if (typeof crypto !== 'object' || crypto.subtle === undefined) throw new Error(texts.library.noChecksums);
  const digest = new Uint8Array(await crypto.subtle.digest('SHA-256', data));
  return Array.from(digest, (byte) => byte.toString(16).padStart(2, '0')).join('');
}

/** A disk image that an import found, with how it was packed. */
interface Imported extends FoundDisk {
  packing: string;
}

interface ImportResult {
  report: LibraryImportReport;
  /** Every disk image found, in the order of the files. */
  found: Imported[];
}

/** Examines files, stores the disk images in them and puts them into games. */
async function importNow(files: readonly CandidateFile[], truncated: boolean, progress?: (done: number, total: number) => void): Promise<ImportResult> {
  const core = coreState.get();
  if (core.status !== 'ready') throw new Error(texts.library.coreNotReady);
  const from = need();
  const found: Imported[] = [];
  const packages = new Map<string, FoundPackage>();
  const skipped: ImportLine[] = [];
  const skip = (name: string, reason: Extract<ImportLine, { kind: 'skipped' }>['reason'], sentence: string, format: string | null = null): void => {
    skipped.push({ kind: 'skipped', name, reason, format, sentence });
  };

  for (const [index, file] of files.entries()) {
    progress?.(index + 1, files.length);
    if (file.size > MAX_DISK_FILE) {
      skip(file.name, 'too-large', texts.library.reason.tooLarge(MAX_DISK_FILE));
      continue;
    }
    let data: Uint8Array;
    try {
      data = await file.read();
    } catch {
      skip(file.name, 'unreadable', texts.library.reason.unreadable);
      continue;
    }
    if (data.length > MAX_DISK_FILE) {
      skip(file.name, 'too-large', texts.library.reason.tooLarge(MAX_DISK_FILE));
      continue;
    }
    try {
      const { json, images, picture } = await inspectFile(file.name, data);
      const inspection = parseInspection(json);
      for (const item of inspection.skipped) {
        // Something inside an archive is named with the archive.
        const name = item.name === file.name ? file.name : `${file.name}: ${item.name}`;
        const later = item.format === 'dms' || item.format === 'hard-disk' || item.format === 'ipf';
        skip(name, item.kind, later ? `${item.reason} ${texts.library.reason.plannedLater}` : item.reason, item.format);
      }
      const about = inspection.package;
      if (about !== undefined) {
        packages.set(file.name, {
          title: about.title,
          setup: packageSetup(about, machineStatuses(), knownRomTable()),
          // Drawn anew, like a picture file of the user's (requirement LIB-16).
          picture: picture === null ? null : await makeCover(new Blob([picture])),
        });
      }
      for (const [at, image] of inspection.images.entries()) {
        const bytes = images[at];
        if (bytes === undefined) continue;
        const sha256 = await sha256Hex(bytes);
        await from.putDisk({ sha256, size: bytes.length, volume: image.volume, bootable: image.bootable, addedAt: new Date().toISOString() }, bytes);
        found.push({ file: file.name, inner: image.packing === 'zip' ? image.name : null, sha256, volume: image.volume, packing: image.packing });
      }
    } catch (error) {
      skip(file.name, 'failed', describeError(error));
    }
  }
  // Its core has grown to the size of the largest file.
  endInspector();

  let plan: ImportPlan | null = null;
  const agaMachine = machineStatuses().some(({ machine }) => machine.id === AGA_MACHINE && machine.available) ? AGA_MACHINE : null;
  await from.changeGames((stored) => {
    // A disk whose game was removed while its changes were kept gets them back.
    const inUse = new Set(stored.games.flatMap((game) => game.disks.map((disk) => disk.id)));
    // A save disk waits for its whole game, and has no image to be known by.
    const saveDisks = new Set(stored.waiting.flatMap((entry) => (entry.kind === 'save-disk' ? [entry.diskId] : [])));
    const kept = stored.changes.filter((entry) => !inUse.has(entry.diskId) && !saveDisks.has(entry.diskId));
    plan = planImport(stored.games, groupDisks(found, packages), {
      ...planServices,
      agaMachine,
      diskId: (sha256) => {
        const at = kept.findIndex((entry) => entry.sha256 === sha256);
        return at < 0 ? null : (kept.splice(at, 1)[0]?.diskId ?? null);
      },
    });
    // An image that ended up in no game goes again: an import never leaves one behind.
    return { put: plan.changed, pictures: plan.pictures, release: found.map((disk) => disk.sha256) };
  });
  await reload();
  const lines = (plan as ImportPlan | null)?.lines ?? [];
  return { report: buildImportReport([...lines, ...skipped], files.length, truncated), found };
}

/** After an import: the log, and requirement DATA-1. */
async function afterImport(report: LibraryImportReport, hadGames: boolean): Promise<void> {
  // Counts only: no titles and no file names (see `log.ts`).
  log('info', `Game import: ${report.examined} files examined, ${report.disksAdded} disks added. ${JSON.stringify(countLines(report))}`);
  // After the first import that left something worth keeping, ask the
  // browser to protect the storage.
  if (report.disksAdded > 0 && !hadGames && storageState.get().protection !== 'protected') {
    await requestProtection('first-import');
  } else {
    await refreshStorageState();
  }
}

/** Imports the files the user chose or dropped. `collected` may still be reading a dropped folder. */
export async function importGames(collected: Promise<CollectedFiles> | CollectedFiles): Promise<void> {
  if (libraryImport.get().status !== 'idle') return;
  libraryImport.set({ status: 'collecting' });
  try {
    const { files, truncated } = await collected;
    const hadGames = games.get().length > 0;
    const batch = files.slice(0, MAX_IMPORT_FILES);
    const result = await serial(() =>
      importNow(batch, truncated || files.length > batch.length, (done, total) => libraryImport.set({ status: 'examining', done, total })),
    );
    libraryReport.set(result.report);
    libraryProblem.set(null);
    await afterImport(result.report, hadGames);
  } catch (error) {
    const reason = describeError(error);
    log('error', `Game import failed: ${reason}`);
    libraryProblem.set(reason);
  } finally {
    libraryImport.set({ status: 'idle' });
  }
}

// ---------------------------------------------------------------------------
// Disks in drives (requirements ADV-2, DISK-2)

/** The drive that holds a disk of the library, or -1. */
export function driveOf(diskId: string): number {
  return driveSlots.get().findIndex((slot) => slot.disk?.diskId === diskId);
}

/**
 * Puts a disk of a game into a drive, with everything that was written to
 * it before. A disk is in one drive at a time: if it is in another one, it
 * leaves that first. The outcome is in `driveSlots`. Returns whether the
 * disk went in.
 */
export async function insertGameDisk(drive: number, diskId: string): Promise<boolean> {
  const found = diskById(diskId);
  if (found === null || driveSlots.get()[drive]?.busy !== false) return false;
  patchSlot(drive, { busy: true, problem: null });
  try {
    const elsewhere = driveOf(diskId);
    if (elsewhere >= 0 && elsewhere !== drive) ejectDisk(elsewhere);
    // What the machine wrote to this disk until now has to be in storage
    // before the stored changes are read.
    await settleChanges();
    const from = need();
    const [image, stored] = await Promise.all([from.diskBytes(found.disk.sha256), from.changesOf(diskId)]);
    if (image === null) throw new Error(texts.library.imageGone);
    const waiting = unstored.get(diskId);
    const changes = stored.filter((change) => waiting?.has(change.track) !== true);
    for (const change of waiting?.values() ?? []) if (change !== null) changes.push(change);

    const disk: SlotDisk = { gameId: found.game.id, diskId, sha256: found.disk.sha256, token: newDiskToken() };
    insertions.set(disk.token, { diskId, sha256: disk.sha256, original: image.slice(), dead: false });
    const report = await insertImage(drive, disk, found.disk.name, image, encodeChanges(changes), found.disk.writeProtected);
    if (report === null) return false;
    patchSlot(drive, { busy: false, report, problem: null });
    return report.inserted !== null;
  } catch (error) {
    const reason = describeError(error);
    log('error', `A disk could not be put into a drive: ${reason}`);
    patchSlot(drive, { busy: false, report: null, problem: reason });
    return false;
  }
}

/**
 * Takes a file from the user for a drive: it is imported like any other
 * (requirement ADV-2: "a disk inserted from a file is stored locally like
 * any import"), and the first disk image in it goes into the drive.
 */
export async function insertFile(drive: number, file: File): Promise<void> {
  if (driveSlots.get()[drive]?.busy !== false) return;
  if (file.size > MAX_DISK_FILE) {
    patchSlot(drive, { report: null, problem: 'too-large' });
    return;
  }
  patchSlot(drive, { busy: true, problem: null });
  let result: ImportResult;
  const hadGames = games.get().length > 0;
  try {
    result = await serial(() => importNow([candidateFromFile(file)], false));
    await afterImport(result.report, hadGames);
  } catch (error) {
    const reason = describeError(error);
    log('error', `A disk file could not be imported: ${reason}`);
    patchSlot(drive, { busy: false, report: null, problem: reason });
    return;
  }
  // What the drive says about the file: the lines of the import, in the
  // shape of the core's own answer to a file.
  const skipped = result.report.lines.flatMap((line) =>
    line.kind === 'skipped' ? [{ name: line.name.startsWith(`${file.name}: `) ? line.name.slice(file.name.length + 2) : line.name, reason: line.sentence }] : [],
  );
  const names = result.found.map((disk) => baseName(disk.inner ?? disk.file).replace(/\.(adz|adf\.gz)$/i, '.adf'));
  const first = result.found[0];
  const target = first === undefined ? undefined : games.get().flatMap((game) => game.disks).find((disk) => disk.sha256 === first.sha256);
  const report: InsertReport = { drive, inserted: null, packing: null, images: names, skipped, replaced: false, error: 'no-image' };
  patchSlot(drive, { busy: false });
  if (first === undefined || target === undefined) {
    patchSlot(drive, { report, problem: null });
    return;
  }
  if (!(await insertGameDisk(drive, target.id))) return;
  const went = driveSlots.get()[drive]?.report;
  patchSlot(drive, { report: { ...report, inserted: target.name, packing: first.packing, replaced: went?.replaced === true, error: null } });
}

/**
 * The game whose disks a drive offers for a quick swap (requirement
 * DISK-2): that of the disk in the drive; for an empty drive, the game that
 * is being played, or the game of a disk in another drive.
 */
export function gameForDrive(drive: number): StoredGame | null {
  const slots = driveSlots.get();
  const own = slots[drive]?.disk?.gameId ?? null;
  const other = slots.find((slot) => slot.disk !== null)?.disk?.gameId ?? null;
  return gameById(own) ?? gameById(playingGame.get()) ?? gameById(other);
}

/** Puts the next disk of the game into a drive: the keyboard's way to swap. Returns the name of the disk that went in. */
export async function insertNextDisk(drive: number): Promise<string | null> {
  const game = gameForDrive(drive);
  if (game === null) return null;
  const slots = driveSlots.get();
  const elsewhere = slots.flatMap((slot, index) => (index !== drive && slot.disk !== null ? [slot.disk.diskId] : []));
  const next = nextDiskOf(game, slots[drive]?.disk?.diskId ?? null, elsewhere);
  if (next === null) return null;
  return (await insertGameDisk(drive, next.id)) ? next.name : null;
}

/**
 * Adds a blank disk to a game, for games that ask for a separate disk to
 * save on (requirement DISK-6). The disk is all zeroes: every sector can be
 * read and written, and there is no file system on it. All blank disks
 * share one stored image; what is written to each is stored per disk.
 */
export async function addBlankDisk(gameId: string): Promise<void> {
  await act('Adding a blank disk', async () => {
    const blank = await blankImage();
    await addSaveDisk(gameId, blank, (game) => newSaveDisk(game, blank.disk.sha256, texts.library.blankStem));
  });
  await refreshStorageState();
}

/** Gives a game one more disk to save on, with the image that all of them share. Returns whether the game is there. */
async function addSaveDisk(gameId: string, blank: Awaited<ReturnType<typeof blankImage>>, make: (game: StoredGame) => GameDisk): Promise<boolean> {
  let there = false;
  await need().changeGames((stored) => {
    const game = stored.games.find(withId(gameId));
    if (game === undefined) return null;
    there = true;
    return { put: [{ ...game, disks: [...game.disks, make(game)] }], images: [blank] };
  });
  await reload();
  return there;
}

/** A blank disk for a game, with a file name that no other disk of the game has. */
function newSaveDisk(game: StoredGame, sha256: string, stem: string): GameDisk {
  const taken = new Set(game.disks.map((disk) => disk.name));
  let number = 1;
  while (taken.has(texts.library.blankName(stem, number))) number += 1;
  return { id: newId(), sha256, name: texts.library.blankName(stem, number), number: null, writeProtected: false, blank: true };
}

/**
 * What formatting writes to a blank disk, as changed tracks. The date on
 * the disk is the user's local time, because an Amiga knows no time zones.
 * A name that cannot be the name of a disk gives the reason.
 */
async function formatting(name: string, now: Date): Promise<{ tracks: TrackChange[] } | { problem: string }> {
  const core = coreState.get();
  if (core.status !== 'ready') return { problem: texts.library.formatFailed };
  const { json, image } = await core.core.formatDisk(name, Math.floor(now.getTime() / 1000) - now.getTimezoneOffset() * 60);
  const problem = parseFormatAnswer(json);
  if (problem !== null) return { problem };
  if (image === null) return { problem: texts.library.formatFailed };
  return { tracks: diffImages(new Uint8Array(DISK_BYTES), image) };
}

/**
 * Adds a formatted, empty disk with a name to a game (requirement DISK-6).
 * It is a blank disk like the others with the formatting written to it, so
 * states, exports and imports treat it as what it is: a save disk. Returns
 * what is wrong with the name, or `null` if the disk was added.
 */
export async function addFormattedDisk(gameId: string, text: string): Promise<string | null> {
  const name = text.trim();
  const answer = await act('Adding a formatted disk', async (): Promise<{ problem: string | null }> => {
    if (gameById(gameId) === null) return { problem: texts.library.formatFailed };
    const now = new Date();
    const made = await formatting(name, now);
    if ('problem' in made) return made;
    const blank = await blankImage();
    const id = newId();
    setSummary(id, await need().storeChanges(id, blank.disk.sha256, made.tracks, [], now));
    if (await addSaveDisk(gameId, blank, (game) => ({ ...newSaveDisk(game, blank.disk.sha256, name), id, formatted: { name, at: now.toISOString() } }))) return { problem: null };
    // The game went meanwhile, and the disk with it.
    await need().deleteChanges([id]);
    setSummary(id, null);
    return { problem: texts.library.formatFailed };
  });
  await refreshStorageState();
  // Without an answer it failed, and the library says why.
  return answer === null ? texts.library.formatFailed : answer.problem;
}

/** The game with something of one of its disks changed. */
function editDisk(game: StoredGame, diskId: string, change: Partial<GameDisk>): StoredGame {
  return { ...game, disks: game.disks.map((disk) => (disk.id === diskId ? { ...disk, ...change } : disk)) };
}

/** Opens or closes the write-protect tab of a disk, and remembers it with the disk (requirement DISK-9). */
export async function setDiskProtected(diskId: string, on: boolean): Promise<void> {
  const drive = driveOf(diskId);
  if (drive >= 0) setWriteProtected(drive, on);
  // At once in what the views show, so that a switch never jumps back while
  // the machine and the storage catch up; the storage follows.
  games.set(games.get().map((game) => (withDisk(diskId)(game) ? editDisk(game, diskId, { writeProtected: on }) : game)));
  await act('Changing a disk', async () => {
    // What is shown now is what is stored: of two quick changes the later one counts.
    const shown = diskById(diskId)?.disk.writeProtected ?? on;
    await editGame(withDisk(diskId), (game) => editDisk(game, diskId, { writeProtected: shown }));
  });
}

/**
 * "Restore original disk" (requirement DISK-3): forgets everything that was
 * written to one disk of a game. If the disk is in a drive, the machine
 * gets the imported image in its place. A blank disk is empty again, and one
 * that Ramona formatted is formatted again.
 */
export async function restoreOriginal(diskId: string): Promise<void> {
  await act('Restoring a disk', async () => {
    // What is on its way into storage arrives first, and is deleted with the rest.
    await settleChanges();
    retire([diskId]);
    const found = diskById(diskId);
    const now = new Date();
    const again = found?.disk.formatted === undefined ? null : await formatting(found.disk.formatted.name, now);
    await need().deleteChanges([diskId]);
    setSummary(diskId, null);
    setStoring(diskId, () => ({ pending: 0, problem: null }));
    if (found?.disk.formatted !== undefined && again !== null && 'tracks' in again) {
      setSummary(diskId, await need().storeChanges(diskId, found.disk.sha256, again.tracks, [], now));
      const formatted = { name: found.disk.formatted.name, at: now.toISOString() };
      await editGame(withDisk(diskId), (game) => editDisk(game, diskId, { formatted }));
    }
    log('info', 'A disk was restored to what it was when it was added.');
  });
  const drive = driveOf(diskId);
  if (drive >= 0) await insertGameDisk(drive, diskId);
  await refreshStorageState();
}

export interface DiskFile {
  /** The name to save it under. */
  name: string;
  data: ArrayBuffer;
  /** Tracks that were written in a form an ADF file cannot hold, and are missing from it. */
  missing: number;
}

/**
 * A disk of a game as a standard ADF file, with what was written to it
 * (requirement DISK-10). If the disk is in a drive, the machine is asked,
 * so the file holds the disk as it is at this moment.
 */
export async function diskAsFile(diskId: string): Promise<DiskFile | null> {
  const found = diskById(diskId);
  if (found === null) return null;
  const name = adfFileName(found.disk.name);
  const drive = driveOf(diskId);
  if (drive >= 0) {
    const exported = await exportDisk(drive);
    if (exported !== null) return { name, data: exported.data, missing: exported.report.nonStandard.length };
  }
  try {
    await changeQueue;
    const from = need();
    const [image, changes] = await Promise.all([from.diskBytes(found.disk.sha256), from.changesOf(diskId)]);
    if (image === null) return null;
    const { image: changed, missing } = applyChanges(image, changes);
    return { name, data: changed.buffer, missing: missing.length };
  } catch (error) {
    log('error', `A disk could not be made into a file: ${describeError(error)}`);
    return null;
  }
}

// ---------------------------------------------------------------------------
// Changing entries (requirements LIB-4, LIB-6, LIB-9, LIB-10)

export async function renameGame(id: string, text: string): Promise<boolean> {
  const title = cleanTitle(text);
  if (title === null) return false;
  const done = await act('Renaming a game', () => editGame(withId(id), (game) => (game.title === title ? null : { ...game, title })));
  return done === true;
}

export async function setGameMachine(id: string, machine: string): Promise<void> {
  await act('Changing a game', () => editGame(withId(id), (game) => (game.machine === machine ? null : { ...game, machine })));
}

/** Requirement LIB-15: marks a game as a favourite, or takes the mark away. */
export async function setFavourite(id: string, on: boolean): Promise<void> {
  await act('Changing a game', () =>
    editGame(withId(id), (game) => {
      if ((game.favourite === true) === on) return null;
      const { favourite: _before, ...rest } = game;
      return on ? { ...rest, favourite: true } : rest;
    }),
  );
}

/** Requirement LIB-15: what the user wrote down about a game. An empty text takes the note away. */
export async function setGameNote(id: string, text: string): Promise<boolean> {
  const note = cleanNote(text);
  const done = await act('Changing a note', () =>
    editGame(withId(id), (game) => {
      if (note === (game.note ?? '')) return null;
      const { note: _before, ...rest } = game;
      return note === '' ? rest : { ...rest, note };
    }),
  );
  return done === true;
}

export async function setGameSettings(id: string, change: Partial<GameSettings>): Promise<void> {
  await act('Changing a game', () =>
    editGame(withId(id), (game) => {
      const settings = { ...game.settings, ...change };
      return JSON.stringify(settings) === JSON.stringify(game.settings) ? null : { ...game, settings };
    }),
  );
  // The game that is being played follows at once in its controls; the rest
  // is how its machine is built, and holds from the next start.
  if (playingGame.get() !== id) return;
  const controls = controlsPart(change);
  if (!sameSession({ ...playSettings.get(), ...controls }, playSettings.get())) changePlaySettings(controls);
}

/**
 * Saves what is on the Machine view as a new entry of the library
 * (requirement ADV-5): the machine, its settings and controls, and the disks
 * in the drives as they are now, with what the machine wrote to them. The
 * session goes on with the disks it has. Returns the title of the entry, or
 * `null` if none was made.
 */
export async function saveSetup(title: string): Promise<string | null> {
  return act('Saving the setup', async () => {
    await settleChanges();
    const settings = playSettings.get();
    const drives = driveSlots.get().map((slot) => (slot.disk === null ? null : (diskById(slot.disk.diskId)?.disk ?? null)));
    const first = drives[0] ?? null;
    const others = first === null ? [] : (diskById(first.id)?.game.disks ?? []);
    const made = entryOfSetup({ title, machine: settings.preset, settings: sessionPart(settings), drives, others }, planServices);
    if (made === null) return null;
    const from = need();
    for (const { from: diskId, to } of made.copies) {
      const written = await from.changesOf(diskId);
      if (written.length > 0) await from.storeChanges(to.id, to.sha256, written);
    }
    await from.changeGames(() => ({ put: [made.game] }));
    await reload();
    log('info', `A setup was saved as a new entry with ${made.game.disks.length} disks.`);
    return made.game.title;
  });
}

export async function moveGameDisk(id: string, diskId: string, to: number): Promise<void> {
  await act('Reordering disks', () => editGame(withId(id), (game) => moveDisk(game, diskId, to)));
}

/**
 * Sets the picture of a game (requirements LIB-12 and LIB-16): the bytes of
 * a picture file and where it is from. `null` goes back to the automatic
 * picture. Returns whether it is stored.
 */
export async function setGamePicture(id: string, chosen: { data: Uint8Array; kind: ChosenPicture['kind']; state: ChosenPicture['state'] } | null): Promise<boolean> {
  const done = await act('Changing the picture of a game', async () => {
    let there = false;
    await need().changeGames((stored) => {
      const game = stored.games.find(withId(id));
      if (game === undefined) return null;
      there = true;
      const { picture: _before, ...rest } = game;
      const put: StoredGame = chosen === null ? rest : { ...rest, picture: { kind: chosen.kind, setAt: new Date().toISOString(), state: chosen.state } };
      return { put: [put], pictures: [[id, chosen?.data ?? null]] };
    });
    await reload();
    return there;
  });
  return done === true;
}

/** The bytes of the picture the user chose for a game, or `null`. */
export async function chosenPicture(id: string): Promise<Uint8Array<ArrayBuffer> | null> {
  try {
    return await need().gamePicture(id);
  } catch {
    return null;
  }
}

/** Splits one disk off into an entry of its own. Returns the identity of the new entry. */
export async function splitGameDisk(id: string, diskId: string): Promise<string | null> {
  return act('Splitting a game', async () => {
    let split: string | null = null;
    await need().changeGames((stored) => {
      const game = stored.games.find(withId(id));
      const parts = game === undefined ? null : splitDisk(game, diskId, planServices);
      if (parts === null) return null;
      split = parts.split.id;
      return { put: [parts.rest, parts.split] };
    });
    await reload();
    relabelSlots();
    return split;
  });
}

/** Merges the game `sourceId` into the game `targetId`. */
export async function mergeGameInto(targetId: string, sourceId: string): Promise<boolean> {
  const done = await act('Merging games', async () => {
    const target = gameById(targetId);
    const source = gameById(sourceId);
    if (target === null || source === null || target.id === source.id) return false;
    // The source's chosen picture comes along where the target has none.
    const picture = target.picture === undefined && source.picture !== undefined ? await need().gamePicture(source.id) : null;
    const gone = mergeGames(target, source).dropped.map((disk) => disk.id);
    for (const diskId of gone) {
      const drive = driveOf(diskId);
      if (drive >= 0) ejectDisk(drive);
    }
    retire(gone);
    let there = false;
    await need().changeGames((stored): GameChange | null => {
      const [to, from] = [stored.games.find(withId(targetId)), stored.games.find(withId(sourceId))];
      if (to === undefined || from === undefined) return null;
      there = true;
      const { merged, dropped } = mergeGames(to, from);
      return {
        put: [merged],
        remove: [from.id],
        forget: dropped.map((disk) => disk.id),
        pictures: picture === null || to.picture !== undefined ? [] : [[to.id, picture]],
      };
    });
    await reload();
    if (!there) return false;
    relabelSlots();
    if (playingGame.get() === source.id) playingGame.set(target.id);
    return true;
  });
  return done === true;
}

/** After disks moved between entries: the drives name the entry their disk is in now. */
function relabelSlots(): void {
  driveSlots.get().forEach((slot, drive) => {
    if (slot.disk === null) return;
    const now = diskById(slot.disk.diskId);
    if (now !== null && now.game.id !== slot.disk.gameId) patchSlot(drive, { disk: { ...slot.disk, gameId: now.game.id } });
  });
}

/** Takes the disks of these games out of the drives. */
function ejectDisksOf(diskIds: readonly string[]): void {
  driveSlots.get().forEach((slot, drive) => {
    if (slot.disk !== null && diskIds.includes(slot.disk.diskId)) ejectDisk(drive);
  });
}

/**
 * Removes a game (requirement LIB-10). Its disk images go unless another
 * game uses them. `withSaves` says whether what was written to its disks
 * goes too; if it stays, a later import of the same disk gets it back.
 */
export async function removeGame(id: string, withSaves: boolean): Promise<boolean> {
  const done = await act('Removing a game', async () => {
    const game = gameById(id);
    if (game === null) return false;
    const diskIds = game.disks.map((disk) => disk.id);
    ejectDisksOf(diskIds);
    await settleChanges();
    if (withSaves) retire(diskIds);
    await need().changeGames((stored) => {
      const now = stored.games.find(withId(id));
      if (now === undefined) return null;
      if (withSaves) return { remove: [id], forget: now.disks.map((disk) => disk.id) };
      // The formatting of a save disk that nothing was saved on is no save: it goes either way.
      const { kept, empty } = keepSaveDisks(now, stored.changes, newId, new Date());
      return { remove: [id], forget: empty, waiting: kept };
    });
    await gameRemoved?.(id, withSaves);
    await reload();
    if (playingGame.get() === id) playingGame.set(null);
    log('info', `A game was removed, ${withSaves ? 'with' : 'without'} what was written to its disks.`);
    return true;
  });
  await refreshStorageState();
  return done === true;
}

/** For the Storage view: every game and every disk image goes. What was written to the disks stays. */
export async function deleteAllGames(): Promise<boolean> {
  const done = await act('Deleting all games', async () => {
    ejectDisksOf(games.get().flatMap((game) => game.disks.map((disk) => disk.id)));
    await settleChanges();
    await need().deleteAllGames(newId);
    await gameRemoved?.(null, false);
    await reload();
    playingGame.set(null);
    log('info', 'All games were deleted.');
    return true;
  });
  await refreshStorageState();
  return done === true;
}

/** For the Storage view: everything machines wrote goes; every disk is its imported image again. */
export async function deleteAllChanges(): Promise<boolean> {
  const done = await act('Deleting all saved changes', async () => {
    const inDrives = driveSlots.get().flatMap((slot) => (slot.disk === null ? [] : [slot.disk.diskId]));
    // The disks leave their drives: the machine must not go on with what is being deleted.
    ejectDisksOf(inDrives);
    await settleChanges();
    retire([...new Set([...changeSets.get().map((entry) => entry.diskId), ...inDrives, ...unstored.keys()])]);
    await need().deleteAllChanges();
    storing.set(new Map());
    await reload();
    log('info', 'Everything written to disks was deleted.');
    return true;
  });
  await refreshStorageState();
  return done === true;
}

// ---------------------------------------------------------------------------
// Play (requirements LIB-8, LIB-9, DISK-8)

export type PlayOutcome =
  /** The machine was started. */
  | 'started'
  /** The disks are in the drives, and the machine cannot start: the ROMs view or the Machine view says what is missing. */
  | 'not-ready'
  /** The game or its disk could not be used. */
  | 'failed';

/**
 * Starts a game: its machine with its settings, its first disk in DF0 and,
 * if it is set up so, its second disk in DF1. A machine that is running is
 * switched off first; what it wrote to its disks is stored before they
 * leave the drives. Call this from a click or a key press, so that sound
 * may start.
 */
export async function playGame(id: string): Promise<PlayOutcome> {
  // First, and before anything is awaited: this is the user's gesture.
  prepareSound();
  const game = gameById(id);
  if (game === null) return 'failed';
  await stopMachine();
  driveSlots.get().forEach((slot, drive) => {
    if (slot.name !== null) ejectDisk(drive);
  });
  playingGame.set(id);
  changePlaySettings({ ...sessionPart(game.settings), preset: game.machine });
  const status = machineStatuses().find((candidate) => candidate.machine.id === game.machine);
  const rom = status === undefined || !status.machine.available ? null : kickstartFor(status, game.settings.kickstart);
  if (status?.machine.available === true && rom === null) {
    // Requirement ROM-7: the ROMs view, with the machine that lacks its Kickstart marked.
    window.location.hash = routeHash('roms', game.machine);
  } else {
    giveKeyboardToMachine();
    if (parseRoute(window.location.hash).view !== 'machine') window.location.hash = routeHash('machine');
  }

  const [first, second] = game.disks;
  if (first === undefined || !(await insertGameDisk(0, first.id))) return 'failed';
  if (second !== undefined && game.settings.secondDrive && game.settings.spreadDisks) await insertGameDisk(1, second.id);

  const sha1 = rom === null ? null : storedRomSha1(rom.id);
  if (status === undefined || sha1 === null) return 'not-ready';
  await startMachine(game.machine, sha1, driveCount(game.settings), machineChoice(game.settings, status.machine.options));
  return machineState.get().phase === 'off' ? 'not-ready' : 'started';
}

// While a game runs, the Machine view shows its settings, and what the user
// changes there is remembered with the game.
// Only what changed: the rest may have been changed in the library since the
// game was started.
let lastSettings = playSettings.get();
playSettings.watch((settings) => {
  const before = lastSettings;
  lastSettings = settings;
  const game = gameById(playingGame.get());
  if (game === null) return;
  if (settings.preset !== before.preset) void setGameMachine(game.id, settings.preset);
  const changed = changedSession(before, settings);
  if (Object.keys(changed).length > 0) void setGameSettings(game.id, changed);
});

let lastPhase = machineState.get().phase;
machineState.watch((state) => {
  const before = lastPhase;
  lastPhase = state.phase;
  if (before === state.phase) return;
  // A machine that has started: the game in DF0 was played now.
  if (state.phase === 'running' && before === 'starting') {
    const gameId = driveSlots.get()[0]?.disk?.gameId ?? null;
    if (gameId !== null) {
      void act('Noting when a game was played', () => editGame(withId(gameId), (game) => ({ ...game, lastPlayedAt: new Date().toISOString() })));
    }
  }
  // A machine that is off again: the session of the game is over.
  if (state.phase === 'off' && before !== 'starting') playingGame.set(null);
});

// ---------------------------------------------------------------------------
// For saved states (`saves.ts`)

/** The checksum of the image that all blank disks share: a disk of zeroes. */
export async function blankImage(): Promise<{ disk: StoredDisk; data: Uint8Array<ArrayBuffer> }> {
  const data = new Uint8Array(DISK_BYTES);
  const sha256 = await sha256Hex(data);
  return { disk: { sha256, size: data.length, volume: null, bootable: false, addedAt: new Date().toISOString() }, data };
}

/** The SHA-256 of some bytes, in hexadecimal. */
export function checksum(data: Uint8Array<ArrayBuffer>): Promise<string> {
  return sha256Hex(data);
}

/** Runs something that changes the games after everything else that does, and reads the library anew afterwards. */
export function changeLibrary<T>(work: () => Promise<T>): Promise<T> {
  return serial(async () => {
    try {
      return await work();
    } finally {
      await reload();
    }
  });
}

/**
 * Runs something after every batch of written tracks that has arrived so
 * far is in storage, and before any that arrives later: a load uses this
 * to bring the stored changes in line with the loaded state.
 */
export function afterStoredChanges<T>(work: () => Promise<T>): Promise<T> {
  const run = changeQueue.then(work, work);
  changeQueue = run.catch(() => undefined);
  return run;
}

/** What is stored for a disk now, once everything on its way has arrived. Without tracks that could not be stored. */
export async function storedChanges(diskId: string): Promise<TrackChange[]> {
  await changeQueue;
  return need().changesOf(diskId);
}

/** An imported disk image, or `null` if it is not stored. */
export function diskImage(sha256: string): Promise<Uint8Array<ArrayBuffer> | null> {
  return need().diskBytes(sha256);
}

/** A disk of the library made ready for a load: its image as it was imported, and a new insertion for it. */
export interface DiskForLoad {
  disk: SlotDisk;
  name: string;
  image: Uint8Array<ArrayBuffer>;
  writeProtected: boolean;
}

/**
 * Makes a disk ready to be the disk of a loaded state. The insertion is
 * known from here on, so that what the machine writes after the load
 * finds its disk; if the load does not happen, {@link dropInsertions}
 * forgets it.
 */
export async function diskForLoad(diskId: string): Promise<DiskForLoad | null> {
  const found = diskById(diskId);
  if (found === null) return null;
  const image = await need().diskBytes(found.disk.sha256);
  if (image === null) return null;
  const disk: SlotDisk = { gameId: found.game.id, diskId, sha256: found.disk.sha256, token: newDiskToken() };
  insertions.set(disk.token, { diskId, sha256: disk.sha256, original: image.slice(), dead: false });
  return { disk, name: found.disk.name, image, writeProtected: found.disk.writeProtected };
}

/** The image a disk was inserted with, while it is still at hand. */
export function insertedOriginal(token: number): Uint8Array | null {
  return insertions.get(token)?.original ?? null;
}

/** Forgets insertions that never happened. */
export function dropInsertions(tokens: readonly number[]): void {
  for (const token of tokens) insertions.delete(token);
}

/**
 * After the stored changes of disks were replaced as a whole: the screens
 * show what is stored now, and tracks that had failed to be stored before
 * are of no interest any more.
 */
export function changesReplaced(disks: readonly { diskId: string; summary: ChangeSummary | null }[]): void {
  for (const { diskId, summary } of disks) {
    unstored.delete(diskId);
    setSummary(diskId, summary);
    setStoring(diskId, (state) => ({ pending: state.pending, problem: null }));
  }
}

/**
 * After the stored changes of a disk could not be replaced as a whole: the
 * replacement is kept in memory and goes into storage with the next batch
 * of tracks of that disk, like any track that could not be stored.
 */
export function replaceLater(diskId: string, tracks: readonly TrackChange[], reason: string): void {
  const waiting = new Map<number, TrackChange | null>();
  for (let track = 0; track < DISK_TRACKS; track += 1) waiting.set(track, null);
  for (const change of tracks) waiting.set(change.track, change);
  unstored.set(diskId, waiting);
  setStoring(diskId, (state) => ({ pending: state.pending, problem: reason }));
}

/** Reads what is stored of the machines' writing anew, after something else wrote it. */
export async function refreshChanges(): Promise<void> {
  changeSets.set(await need().listChanges());
}

/** Counts for the diagnostics text: no titles, no file names. */
export function describeLibrary(): string {
  const sets = changeSets.get();
  const bytes = (values: readonly number[]): number => values.reduce((sum, value) => sum + value, 0);
  const waiting = [...storing.get().values()];
  return [
    `${games.get().length} games`,
    `${storedDisks.get().length} disk images (${bytes(storedDisks.get().map((disk) => disk.size))} bytes)`,
    `changes for ${sets.length} disks (${bytes(sets.map((entry) => entry.tracks))} tracks, ${bytes(sets.map((entry) => entry.bitCellTracks))} of them as bit cells, ${bytes(sets.map((entry) => entry.bytes))} bytes)`,
    `${waiting.filter((state) => state.pending > 0).length} disks being stored, ${waiting.filter((state) => state.problem !== null).length} with a storage problem`,
    libraryReady.get() ? 'read' : 'not read yet',
  ].join('; ');
}
