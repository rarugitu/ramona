// Saved states while the app runs: quick save and quick load, slots, the
// resume point, "Undo load", and the file of saves (PRD section 6.5 and
// requirements DATA-3 to DATA-5). `saves-model.ts` holds the decisions,
// `saves-store.ts` the storage, `saves-file.ts` the file; this file brings
// them together with the machine and with the library.
//
// # Whose a state is
//
// A state belongs to the game of the session it was saved in: the game
// that was started with "Play", or else the game of the first disk in a
// drive. A machine that was started with no disk of the library in a drive
// has states of its own, under "the machine without a game"; it has no
// resume point, because there is no game to continue.
//
// # The resume point (requirement SAVE-3)
//
// It is written when the user leaves a game: before the machine is
// switched off (which is also how another game is started), when the page
// goes out of sight and when it is put away. PRD section 7.1 says why the
// moment of hiding counts: a tablet ends a hidden tab without another
// word. The write is one transaction that replaces the earlier resume
// point; if it is cut short, the earlier one is still there (DATA-2).
//
// # Loading
//
// A load is all or nothing in the core. Before it, this file finds the ROM
// and the disk images the state names in the library and says in plain
// words what is missing (SAVE-4). After it, the stored changes of the
// disks follow the tracks the state carries, and what they replace is kept
// for "Undo load" (SAVE-7): the rule is at the top of `saves-model.ts`.

import { describeError } from '../core/core.ts';
import { parseStateInfo, type StateFailure, type StateInfo } from '../core/state-json.ts';
import { anyPartial, changedSectors, completeChanges, decodeChanges, sortChanges, type TrackChange } from '../emu/disk-changes.ts';
import type { LoadedState, SavedState as WorkerState } from '../emu/protocol.ts';
import { APP_VERSION } from './build-info.ts';
import { Observable } from './dom.ts';
import {
  driveSlots,
  ejectDisk,
  flushDisks,
  loadMachineState,
  machineRom,
  machineState,
  resumeMachine,
  saveMachineState,
  setBeforeStop,
  stopMachine,
  type DriveSlot,
} from './emulator.ts';
import {
  afterStoredChanges,
  blankImage,
  changeLibrary,
  changeSets,
  changesReplaced,
  checksum,
  diskById,
  diskForLoad,
  type DiskForLoad,
  diskImage,
  dropInsertions,
  gameById,
  games,
  insertedOriginal,
  newId,
  playingGame,
  refreshChanges,
  replaceLater,
  setGameRemovedHook,
  storedChanges,
} from './library.ts';
import type { MachineFacts } from '../core/machine-json.ts';
import type { GameDisk, StoredGame } from './library-model.ts';
import { log } from './log.ts';
import { changePlaySettings } from './play-settings.ts';
import { drivesOf, sessionPart, type SessionSettings } from './session-settings.ts';
import { parseRoute, routeHash } from './router.ts';
import { giveKeyboardToMachine } from './session.ts';
import { MAX_SAVES_FILE, readSavesFile, SavesFormatError, writeSavesFile, type SavedDisk, type SavedGame, type SavedState, type SavesFile } from './saves-file.ts';
import {
  adoptOwner,
  changesStamp,
  cleanSlotName,
  demoteDuplicates,
  gameImages,
  MACHINE_OWNER,
  MAX_SLOTS,
  nextSlotName,
  orderStates,
  placeGame,
  resolveStateDisk,
  settleWaiting,
  singleState,
  WAITING_OWNER,
  willChangeDisk,
  type LibraryFacts,
  type StateDiskRef,
  type StateKind,
  type StateRecord,
  type WaitingSave,
} from './saves-model.ts';
import { SaveStore, waitingOwner, type ChangedDisk, type ImportWrite, type LoadedTracks, type StoredState, type UndoRecord } from './saves-store.ts';
import { prepareSound } from './sound.ts';
import { coreState, knownRomTable, machineStatuses, romBytes, shownRoms, storedRoms } from './state.ts';
import { makePicture } from './state-picture.ts';
import { refreshStorageState } from './storage-status.ts';
import { texts } from './texts.ts';

// ---------------------------------------------------------------------------
// What the views show

/** Every stored state, in no particular order. */
export const stateRecords = new Observable<StateRecord[]>([]);
/** Imported saves whose game is not in the library. */
export const waitingSaves = new Observable<WaitingSave[]>([]);

/** What "Undo load" would bring back, as far as the views need it. */
export interface UndoInfo {
  owner: string;
  createdAt: string;
  /** The name of the state that was loaded. */
  loaded: string;
  /** The machine as it was before the load is kept; `false`: it was off, and only disks are put back. */
  machine: boolean;
  /** How many disks get their earlier content back. */
  disks: number;
  /** Bytes the record takes. */
  bytes: number;
}
export const loadUndo = new Observable<UndoInfo | null>(null);

export type SaveActivity = 'idle' | 'saving' | 'loading' | 'exporting' | 'importing';
export const saveActivity = new Observable<SaveActivity>('idle');

/** Why a state cannot be loaded, for the user (requirements SAVE-4 and SAVE-5). */
export type LoadProblem =
  /** The Kickstart the state was saved on is not stored. */
  | { kind: 'rom-missing'; name: string }
  /** The image of a disk the state names is not in the library. */
  | { kind: 'disk-missing'; name: string; drive: number; game: string | null; blank: boolean }
  /** The state is of another version of the state format. */
  | { kind: 'other-version'; found: number | null; newer: boolean }
  | { kind: 'damaged' }
  /** The bytes of the state are not in storage any more. */
  | { kind: 'gone' }
  | { kind: 'failed'; reason: string };

/** What the last save or load has to say. */
export type SaveNotice =
  | { kind: 'saved'; what: StateKind; name: string }
  | { kind: 'save-failed'; reason: string }
  | { kind: 'machine-off' }
  | { kind: 'busy' }
  | { kind: 'no-quick-save' }
  | { kind: 'no-undo' }
  | { kind: 'full' }
  /** A load would change what is stored for these disks: it waits for a yes. */
  | { kind: 'confirm'; name: string; disks: string[]; quick: boolean }
  | { kind: 'loaded'; name: string; undoing: boolean; changed: { name: string; tracks: number }[]; undo: boolean }
  /** The machine holds the state, and the library could not be brought in line with its disks. */
  | { kind: 'loaded-not-stored'; name: string; reason: string }
  /** A load into a machine that was off was undone: the machine is off again and the disks are as before. */
  | { kind: 'undone-off'; disks: number }
  | { kind: 'problem'; name: string; problem: LoadProblem };

export const saveNotice = new Observable<SaveNotice | null>(null);

/** How long the last saves and loads took, in milliseconds, as the user experienced them (PRD section 7.2). */
export interface SaveTimings {
  /** From the request to the state being in storage, with its picture. */
  saves: number[];
  /** From the request to the machine holding the loaded state. */
  loads: number[];
  /** From the request to the library's disks being in line with the loaded state. */
  loadsStored: number[];
}
export const saveTimings = new Observable<SaveTimings>({ saves: [], loads: [], loadsStored: [] });

/** The guides of PRD section 7.2, in milliseconds. */
export const SAVE_GUIDE_MS = 300;
export const LOAD_GUIDE_MS = 500;

let store: SaveStore | null = null;

function need(): SaveStore {
  if (store === null) throw new Error(texts.saves.noStorage);
  return store;
}

function isOn(): boolean {
  const phase = machineState.get().phase;
  return phase === 'running' || phase === 'paused';
}

function timed(key: keyof SaveTimings, milliseconds: number): void {
  const now = saveTimings.get();
  saveTimings.set({ ...now, [key]: [...now[key], Math.round(milliseconds * 10) / 10].slice(-20) });
}

/**
 * Whose the states of the session are: the game that is being played, or
 * the game of the first disk in a drive, or the machine by itself.
 */
export function sessionOwner(): string {
  const playing = gameById(playingGame.get());
  if (playing !== null) return playing.id;
  for (const slot of driveSlots.get()) {
    const game = slot.disk === null ? null : gameById(slot.disk.gameId);
    if (game !== null) return game.id;
  }
  return MACHINE_OWNER;
}

/** The states of an owner in the order they are shown. */
export function statesOf(owner: string): StateRecord[] {
  return orderStates(stateRecords.get(), owner);
}

/** The name of a state for people. */
export function stateLabel(record: Pick<StateRecord, 'kind' | 'name'>): string {
  if (record.kind === 'quick') return texts.saves.kind.quick;
  if (record.kind === 'resume') return texts.saves.kind.resume;
  return record.name === '' ? texts.saves.kind.slot : record.name;
}

function setRecords(change: (records: StateRecord[]) => StateRecord[]): void {
  stateRecords.set(change(stateRecords.get()));
}

function undoInfo(undo: UndoRecord | null): UndoInfo | null {
  if (undo === null) return null;
  const tracks = undo.disks.reduce((sum, disk) => sum + disk.tracks.reduce((bytes, track) => bytes + track.data.byteLength, 0), 0);
  return {
    owner: undo.owner,
    createdAt: undo.createdAt,
    loaded: undo.loaded,
    machine: undo.state !== null,
    disks: undo.disks.length,
    bytes: tracks + (undo.state === null ? 0 : undo.state.data.byteLength + (undo.state.picture?.byteLength ?? 0)),
  };
}

// One save or load at a time: each waits for the one before.
let chain: Promise<unknown> = Promise.resolve();

function inTurn<T>(work: () => Promise<T>): Promise<T> {
  const run = chain.then(work, work);
  chain = run.catch(() => undefined);
  return run;
}

// ---------------------------------------------------------------------------
// Stamps: what is stored for a disk, in short

const stamps = new Map<string, { updatedAt: string | null; stamp: string }>();

/** The stamp of what is stored for a disk now, once everything on its way has arrived. */
async function currentStamp(diskId: string): Promise<string> {
  const tracks = await storedChanges(diskId);
  // `storedChanges` has waited for the storing: the summary is the one that goes with the tracks.
  const updatedAt = changeSets.get().find((entry) => entry.diskId === diskId)?.updatedAt ?? null;
  const known = stamps.get(diskId);
  if (known !== undefined && known.updatedAt === updatedAt && updatedAt !== null) return known.stamp;
  const stamp = changesStamp(tracks);
  stamps.set(diskId, { updatedAt, stamp });
  return stamp;
}

// ---------------------------------------------------------------------------
// Saving (requirements SAVE-1 to SAVE-3)

/** What a state needs, from what the core said about it and from the drives at that moment. */
async function describe(
  saved: { info: StateInfo; size: number },
  slots: readonly DriveSlot[],
  romSha1: string | null,
  withStamps: boolean,
): Promise<Pick<StateRecord, 'formatVersion' | 'size' | 'preset' | 'drives' | 'rom' | 'disks'>> {
  const { info } = saved;
  const disks: StateDiskRef[] = [];
  for (const [drive, disk] of info.disks.entries()) {
    if (disk === null) continue;
    const slot = slots[drive]?.disk ?? null;
    // Every disk comes from the library, and none is in a state as a whole.
    if (disk.kind !== 'image' || slot === null) throw new Error(texts.saves.unknownDisk(drive));
    const found = diskById(slot.diskId);
    disks.push({
      drive,
      diskId: slot.diskId,
      sha256: slot.sha256,
      crc32: disk.crc32,
      len: disk.len,
      name: found?.disk.name ?? slots[drive]?.name ?? `DF${drive}`,
      blank: found?.disk.blank === true,
      stamp: withStamps ? await currentStamp(slot.diskId) : null,
    });
  }
  const stored = storedRoms.get().find((rom) => rom.sha1 === romSha1);
  return {
    formatVersion: info.version,
    size: saved.size,
    preset: info.preset,
    drives: info.drives,
    rom: { sha1: romSha1 ?? '', crc32: info.rom.crc32, len: info.rom.len, name: stored?.rom.name ?? texts.saves.someKickstart },
    disks,
  };
}

async function saveNow(kind: StateKind, replaceId: string | null, quiet: boolean): Promise<StateRecord | null> {
  const from = need();
  if (!isOn()) {
    if (!quiet) saveNotice.set({ kind: 'machine-off' });
    return null;
  }
  const owner = sessionOwner();
  // The machine without a game has nothing to continue.
  if (kind === 'resume' && owner === MACHINE_OWNER) return null;
  const own = statesOf(owner);
  const existing = kind === 'slot' ? (own.find((record) => record.id === replaceId && record.kind === 'slot') ?? null) : singleState(stateRecords.get(), owner, kind);
  if (kind === 'slot' && existing === null && own.filter((record) => record.kind === 'slot').length >= MAX_SLOTS) {
    saveNotice.set({ kind: 'full' });
    return null;
  }
  const started = performance.now();
  if (!quiet) saveActivity.set('saving');
  try {
    // The drives as they are when the request leaves: the worker answers for that moment.
    const slots = driveSlots.get();
    const romSha1 = machineRom();
    const outcome = await saveMachineState(true);
    if (outcome === null) throw new Error(texts.saves.lost);
    if (!outcome.ok) throw new Error(outcome.failure.message);
    const saved = outcome.saved;
    const data = new Uint8Array(saved.data);
    const [facts, sha256, picture] = await Promise.all([
      describe({ info: saved.info, size: data.length }, slots, romSha1, true),
      checksum(data),
      saved.picture === null ? Promise.resolve(null) : makePicture(saved.picture, saved.width, saved.height),
    ]);
    const record: StateRecord = {
      id: existing?.id ?? newId(),
      owner,
      kind,
      name: kind !== 'slot' ? '' : (existing?.name ?? nextSlotName(own.map((entry) => entry.name), texts.saves.slotName)),
      createdAt: new Date().toISOString(),
      appVersion: APP_VERSION,
      sha256,
      keys: saved.keys,
      picture: picture !== null,
      imported: false,
      ...facts,
    };
    await from.put({ record, data, picture });
    setRecords((records) => [...records.filter((entry) => entry.id !== record.id), record]);
    const took = performance.now() - started;
    timed('saves', took);
    // Counts and times only: no titles and no names (see `log.ts`).
    log('info', `A state was saved (${kind}): ${data.length} bytes, ${record.disks.length} disks, ${took.toFixed(0)} ms.`);
    if (!quiet) saveNotice.set({ kind: 'saved', what: kind, name: stateLabel(record) });
    return record;
  } catch (error) {
    const reason = describeError(error);
    log('error', `A state could not be saved (${kind}): ${reason}`);
    if (!quiet) saveNotice.set({ kind: 'save-failed', reason });
    return null;
  } finally {
    if (!quiet) saveActivity.set('idle');
  }
}

function save(kind: StateKind, replaceId: string | null = null): Promise<StateRecord | null> {
  if (saveActivity.get() !== 'idle') {
    saveNotice.set({ kind: 'busy' });
    return Promise.resolve(null);
  }
  return inTurn(() => saveNow(kind, replaceId, false));
}

/** Saves the machine as it is now over the quick save of the session's game. */
export async function quickSave(): Promise<void> {
  await save('quick');
}

/** Saves the machine as it is now to a new slot. Returns the new state. */
export function saveToNewSlot(): Promise<StateRecord | null> {
  return save('slot');
}

/** Saves the machine as it is now over a slot, which keeps its name. */
export async function overwriteSlot(id: string): Promise<void> {
  await save('slot', id);
}

let resumeWriting: Promise<void> | null = null;
/** A resume point was written since the page went out of sight, and the page has not been seen since. */
let writtenOutOfSight = false;
let skipResume = false;

/**
 * Writes the resume point of the session's game, if a game is on. Never
 * fails; a write that is under way is not started twice.
 */
export function writeResumePoint(): Promise<void> {
  if (store === null || skipResume || !isOn()) return Promise.resolve();
  if (resumeWriting !== null) return resumeWriting;
  const writing = inTurn(() => saveNow('resume', null, true))
    .then(() => undefined)
    .finally(() => {
      resumeWriting = null;
    });
  resumeWriting = writing;
  return writing;
}

export async function renameState(id: string, text: string): Promise<boolean> {
  const name = cleanSlotName(text);
  if (name === null) return false;
  const changed = await need().change([id], (record) => (record.kind === 'slot' ? { ...record, name } : record));
  setRecords((records) => records.map((record) => changed.find((entry) => entry.id === record.id) ?? record));
  return changed.length > 0;
}

export async function deleteState(id: string): Promise<void> {
  await need().delete([id]);
  setRecords((records) => records.filter((record) => record.id !== id));
  await refreshStorageState();
}

/** For the Storage view: every state goes, with the record for "Undo load" and the states that wait for their game. */
export async function deleteAllStates(): Promise<void> {
  await need().deleteAll();
  stateRecords.set([]);
  loadUndo.set(null);
  waitingSaves.set(waitingSaves.get().filter((entry) => entry.kind !== 'state'));
  saveNotice.set(null);
  log('info', 'All save states were deleted.');
  await refreshStorageState();
}

/** The picture of a state as a PNG file, or `null`. */
export async function statePicture(id: string): Promise<Uint8Array<ArrayBuffer> | null> {
  try {
    return await need().picture(id);
  } catch {
    return null;
  }
}

// ---------------------------------------------------------------------------
// Loading (requirements SAVE-1, SAVE-4, SAVE-5, SAVE-7)

export type LoadResult = 'loaded' | 'confirm' | 'problem' | 'busy';

/** What is to be loaded. */
interface LoadSource {
  record: StateRecord;
  data: Uint8Array<ArrayBuffer>;
  /** The name of the state for people. */
  label: string;
  /** For "Undo load": the earlier content of disks, to be put back beside the state's own. */
  restore: UndoRecord['disks'];
  undoing: boolean;
}

/** A load that waits for the user's yes, and until when a repeated request counts as that yes. */
let pending: { key: string; until: number; run: () => Promise<LoadResult> } | null = null;

function problemOf(failure: StateFailure, record: StateRecord, hadRom: boolean): LoadProblem {
  switch (failure.error) {
    case 'unsupported-version':
      return { kind: 'other-version', found: failure.found, newer: failure.found !== null && failure.found > record.formatVersion };
    case 'not-a-state':
    case 'damaged':
    case 'too-large':
      return { kind: 'damaged' };
    case 'wrong-rom':
      return { kind: 'rom-missing', name: record.rom.name };
    case 'wrong-configuration':
    case 'no-machine':
      // The machine that is on is another one, and there is no ROM to build the state's machine on.
      return hadRom ? { kind: 'failed', reason: failure.message } : { kind: 'rom-missing', name: record.rom.name };
    case 'missing-disk':
    case 'wrong-disk': {
      const wanted = record.disks.find((disk) => disk.drive === failure.drive);
      return {
        kind: 'disk-missing',
        name: wanted?.name ?? `DF${failure.drive ?? 0}`,
        drive: failure.drive ?? 0,
        game: gameById(record.owner)?.title ?? null,
        blank: wanted?.blank === true,
      };
    }
    default:
      return { kind: 'failed', reason: failure.message };
  }
}

/** The stored ROM a state was saved on: by the checksum it is stored under, or else by what the state itself says. */
async function romFor(record: StateRecord): Promise<{ sha1: string; bytes: Uint8Array } | null> {
  const stored = storedRoms.get();
  const found =
    stored.find((rom) => rom.sha1 === record.rom.sha1) ?? stored.find((rom) => rom.rom.crc32 === record.rom.crc32 && rom.size === record.rom.len);
  if (found === undefined) return null;
  const bytes = await romBytes(found.sha1);
  return bytes === null ? null : { sha1: found.sha1, bytes };
}

/** What the session was before a load, for the record of "Undo load". */
interface Before {
  owner: string;
  slots: readonly DriveSlot[];
  romSha1: string | null;
}

async function undoBase(saved: WorkerState | null, before: Before, loaded: string): Promise<Omit<UndoRecord, 'disks'>> {
  const createdAt = new Date().toISOString();
  if (saved === null) return { owner: before.owner, createdAt, loaded, state: null };
  const data = new Uint8Array(saved.data);
  const [facts, sha256, picture] = await Promise.all([
    describe({ info: saved.info, size: data.length }, before.slots, before.romSha1, false),
    checksum(data),
    saved.picture === null ? Promise.resolve(null) : makePicture(saved.picture, saved.width, saved.height),
  ]);
  const record: StateRecord = {
    id: 'undo',
    owner: before.owner,
    kind: 'slot',
    name: '',
    createdAt,
    appVersion: APP_VERSION,
    sha256,
    keys: saved.keys,
    picture: picture !== null,
    imported: false,
    ...facts,
  };
  return { owner: before.owner, createdAt, loaded, state: { record, data: saved.data, picture: picture?.buffer ?? null } };
}

/**
 * The moment a load has succeeded: the tracks the state carries are the
 * truth for its disks. Queued at once, so that it is stored before
 * anything the machine writes from here on.
 */
function bringInLine(
  loaded: LoadedState,
  prepared: readonly (DiskForLoad & { drive: number })[],
  source: LoadSource,
  before: Before,
  keepUndo: boolean,
): Promise<{ changed: ChangedDisk[]; undo: UndoRecord | null }> {
  const targets: LoadedTracks[] = [];
  try {
    for (const [drive, disk] of loaded.disks.entries()) {
      const from = prepared.find((candidate) => candidate.drive === drive);
      if (disk === null || from === undefined) continue;
      const carried = disk.block === null ? [] : decodeChanges(new Uint8Array(disk.block));
      // A track that equals the imported image is no change.
      const tracks = sortChanges(insertedOriginal(disk.token), carried).store;
      targets.push({ diskId: from.disk.diskId, sha256: from.disk.sha256, name: from.name, tracks });
    }
  } catch (error) {
    return Promise.reject(error instanceof Error ? error : new Error(String(error)));
  }
  for (const kept of source.restore) {
    if (targets.some((target) => target.diskId === kept.diskId)) continue;
    const tracks = kept.tracks.map((track): TrackChange => ({ track: track.track, form: track.form, bits: track.bits, data: new Uint8Array(track.data) }));
    targets.push({ diskId: kept.diskId, sha256: kept.sha256, name: kept.name, tracks });
  }
  return afterStoredChanges(async () => {
    try {
      const base = keepUndo ? await undoBase(loaded.before, before, source.label) : null;
      const result = await need().applyLoad(targets, base);
      changesReplaced(result.changed);
      loadUndo.set(undoInfo(result.undo));
      return result;
    } catch (error) {
      // Not lost: the replacement waits in memory for the next batch of each disk.
      const reason = describeError(error);
      for (const target of targets) replaceLater(target.diskId, target.tracks, reason);
      throw error;
    }
  });
}

/** The settings that stand for a machine that was built for a state, on the ROM with this checksum. */
function machineOf(facts: MachineFacts, romSha1: string | null): Partial<SessionSettings> {
  const status = machineStatuses().find((candidate) => candidate.machine.id === facts.preset);
  const options = status?.machine.options ?? null;
  const rom = shownRoms(storedRoms.get(), knownRomTable()).find((candidate) => candidate.sha1 === romSha1) ?? null;
  return {
    ...drivesOf(facts.drives),
    video: facts.video,
    chipMemory: facts.chipMemory === options?.defaultChipMemory ? null : facts.chipMemory,
    slowMemory: facts.slowMemory === options?.defaultSlowMemory ? null : facts.slowMemory,
    kickstart: rom === null || rom.id === status?.using?.id ? null : rom.id,
  };
}

async function loadNow(source: LoadSource, confirmed: boolean, fresh: boolean, again: () => Promise<LoadResult>): Promise<LoadResult> {
  const { record } = source;
  const problem = (found: LoadProblem): LoadResult => {
    log('warning', `A state was not loaded: ${found.kind}.`);
    saveNotice.set({ kind: 'problem', name: source.label, problem: found });
    return 'problem';
  };
  const started = performance.now();

  // What the state needs: its ROM, unless the machine that is on has it, and the image of each of its disks.
  const willBeOn = isOn() && !fresh;
  const rom = await romFor(record);
  if (!willBeOn && rom === null) return problem({ kind: 'rom-missing', name: record.rom.name });
  const all = games.get();
  const wanted: { wanted: StateDiskRef; disk: GameDisk }[] = [];
  for (const disk of record.disks) {
    const found = resolveStateDisk(all, record.owner, disk);
    if (found === null) {
      return problem({ kind: 'disk-missing', name: disk.name, drive: disk.drive, game: gameById(record.owner)?.title ?? null, blank: disk.blank });
    }
    wanted.push({ wanted: disk, disk: found.disk });
  }

  // Rule 4: a load that changes what is stored for a disk asks first.
  if (!confirmed) {
    await flushDisks();
    const changing: string[] = [];
    for (const entry of wanted) {
      if (willChangeDisk(entry.wanted.stamp, await currentStamp(entry.disk.id))) changing.push(entry.disk.name);
    }
    if (changing.length > 0) {
      pending = { key: record.id, until: Date.now() + 20_000, run: again };
      saveNotice.set({ kind: 'confirm', name: source.label, disks: changing, quick: record.kind === 'quick' });
      return 'confirm';
    }
  }
  pending = null;

  if (fresh && isOn()) {
    // Another session is on: it ends here, and its own resume point is written first. Written here and
    // not by the hook of `stopMachine`: the hook would wait for its turn, and this load holds the turn.
    await saveNow('resume', null, true);
    skipResume = true;
    try {
      await stopMachine();
    } finally {
      skipResume = false;
    }
    driveSlots.get().forEach((slot, drive) => {
      if (slot.name !== null) ejectDisk(drive);
    });
  }
  const wasOn = isOn();
  const before: Before = { owner: sessionOwner(), slots: driveSlots.get(), romSha1: machineRom() };

  const prepared: (DiskForLoad & { drive: number })[] = [];
  const tokens = (): number[] => prepared.map((disk) => disk.disk.token);
  for (const entry of wanted) {
    const disk = await diskForLoad(entry.disk.id);
    if (disk === null) {
      dropInsertions(tokens());
      return problem({ kind: 'disk-missing', name: entry.wanted.name, drive: entry.wanted.drive, game: gameById(record.owner)?.title ?? null, blank: entry.wanted.blank });
    }
    prepared.push({ ...disk, drive: entry.wanted.drive });
  }

  let inLine: Promise<{ changed: ChangedDisk[]; undo: UndoRecord | null }> | null = null;
  const outcome = await loadMachineState({
    state: source.data,
    rom: rom?.bytes ?? null,
    romSha1: rom?.sha1 ?? record.rom.sha1,
    disks: prepared.map((disk) => ({ drive: disk.drive, disk: disk.disk, name: disk.name, image: disk.image, writeProtected: disk.writeProtected })),
    keep: wasOn,
    keys: record.keys,
    onLoaded: (loaded) => {
      inLine = bringInLine(loaded, prepared, source, before, true);
      // Looked at below; a failure must not count as unhandled meanwhile.
      inLine.catch(() => undefined);
    },
  });
  if (outcome === null) {
    dropInsertions(tokens());
    return problem({ kind: 'failed', reason: texts.saves.lost });
  }
  if (!outcome.ok) {
    dropInsertions(tokens());
    log('warning', `The core refused a state: ${outcome.failure.error}.`);
    return problem(problemOf(outcome.failure, record, rom !== null));
  }
  const loadMs = performance.now() - started;
  timed('loads', loadMs);

  // A machine that was built for the state is the session of the state's game.
  if (!wasOn) {
    const game = gameById(record.owner);
    // The settings first: the Machine view shows the machine that was built, and the game keeps its own.
    changePlaySettings({ ...(game === null ? {} : sessionPart(game.settings)), preset: record.preset, ...machineOf(outcome.loaded.facts, rom?.sha1 ?? null) });
    playingGame.set(game?.id ?? null);
  }

  try {
    const result = await (inLine as Promise<{ changed: ChangedDisk[]; undo: UndoRecord | null }> | null);
    timed('loadsStored', performance.now() - started);
    const changed = (result?.changed ?? []).map((disk) => ({ name: disk.name, tracks: disk.differing }));
    log('info', `A state was loaded: ${loadMs.toFixed(0)} ms, ${outcome.loaded.built ? 'into a machine built for it' : 'into the running machine'}, ${changed.length} disks brought in line.`);
    saveNotice.set({ kind: 'loaded', name: source.label, undoing: source.undoing, changed, undo: result?.undo != null });
  } catch (error) {
    const reason = describeError(error);
    log('error', `After a load the library could not be brought in line: ${reason}`);
    saveNotice.set({ kind: 'loaded-not-stored', name: source.label, reason });
  }
  await refreshStorageState();
  return 'loaded';
}

function load(key: string, makeSource: () => Promise<LoadSource | LoadProblem>, name: string, confirmed: boolean, fresh: boolean): Promise<LoadResult> {
  if (saveActivity.get() !== 'idle') {
    saveNotice.set({ kind: 'busy' });
    return Promise.resolve('busy');
  }
  // Asked twice: the second time is the yes to the question the first one raised.
  const again = pending !== null && pending.key === key && Date.now() < pending.until;
  const run = (yes: boolean): Promise<LoadResult> =>
    inTurn(async () => {
      saveActivity.set('loading');
      try {
        const source = await makeSource();
        if ('kind' in source) {
          saveNotice.set({ kind: 'problem', name, problem: source });
          return 'problem';
        }
        return await loadNow(source, yes, fresh, () => run(true));
      } catch (error) {
        // The undoing of a load into a machine that was off has said what it did.
        if (error instanceof UndoneOff) return 'loaded';
        const reason = describeError(error);
        log('error', `A state could not be loaded: ${reason}`);
        saveNotice.set({ kind: 'problem', name, problem: { kind: 'failed', reason } });
        return 'problem';
      } finally {
        saveActivity.set('idle');
      }
    });
  return run(confirmed || again);
}

function sourceOf(id: string): () => Promise<LoadSource | LoadProblem> {
  return async () => {
    const record = stateRecords.get().find((entry) => entry.id === id);
    const data = record === undefined ? null : await need().data(id);
    if (record === undefined || data === null) return { kind: 'gone' };
    return { record, data, label: stateLabel(record), restore: [], undoing: false };
  };
}

/**
 * Loads a stored state into the session. If the load would change what is
 * stored for a disk, it asks first (the answer is {@link confirmLoad}, or
 * the same request once more); otherwise it happens at once.
 */
export function loadState(id: string, confirmed = false): Promise<LoadResult> {
  const record = stateRecords.get().find((entry) => entry.id === id);
  return load(id, sourceOf(id), record === undefined ? '' : stateLabel(record), confirmed, false);
}

/** Loads the quick save of the session's game. */
export function quickLoad(): Promise<LoadResult> {
  const record = singleState(stateRecords.get(), sessionOwner(), 'quick');
  if (record === null) {
    saveNotice.set({ kind: 'no-quick-save' });
    return Promise.resolve('problem');
  }
  return loadState(record.id);
}

/** Says yes to the load that asked. */
export function confirmLoad(): Promise<LoadResult> {
  const waiting = pending;
  pending = null;
  if (waiting === null) {
    saveNotice.set(null);
    return Promise.resolve('problem');
  }
  return waiting.run();
}

/** Says no to the load that asked. */
export function cancelLoad(): void {
  pending = null;
  if (saveNotice.get()?.kind === 'confirm') saveNotice.set(null);
}

/**
 * "Continue" (requirement SAVE-3): starts a game from its resume point. A
 * session that is on ends first, and its own resume point is written on
 * the way. Call this from a click or a key press, so that sound may start.
 */
export function continueGame(gameId: string): Promise<LoadResult> {
  // First, and before anything is awaited: this is the user's gesture.
  prepareSound();
  giveKeyboardToMachine();
  if (parseRoute(window.location.hash).view !== 'machine') window.location.hash = routeHash('machine');
  // The game is on already: it is continued by going back to it.
  if (isOn() && sessionOwner() === gameId) {
    resumeMachine();
    return Promise.resolve('loaded');
  }
  const record = singleState(stateRecords.get(), gameId, 'resume');
  if (record === null) {
    saveNotice.set({ kind: 'problem', name: texts.saves.kind.resume, problem: { kind: 'gone' } });
    return Promise.resolve('problem');
  }
  return load(record.id, sourceOf(record.id), stateLabel(record), false, true);
}

/**
 * "Undo load" (requirement SAVE-7): the machine and the disks as they were
 * just before the last load. It is a load itself, so it can be undone in
 * turn.
 */
export function undoLoad(): Promise<LoadResult> {
  if (loadUndo.get() === null) {
    saveNotice.set({ kind: 'no-undo' });
    return Promise.resolve('problem');
  }
  if (saveActivity.get() !== 'idle') {
    saveNotice.set({ kind: 'busy' });
    return Promise.resolve('busy');
  }
  const label = texts.saves.beforeLoad;
  return load(
    'undo',
    async () => {
      const undo = await need().undo();
      if (undo === null) return { kind: 'gone' };
      if (undo.state === null) return undoDisks(undo);
      return { record: undo.state.record, data: new Uint8Array(undo.state.data), label, restore: undo.disks, undoing: true };
    },
    label,
    // Never asks: what it replaces is kept in turn.
    true,
    false,
  );
}

/**
 * Undoes a load into a machine that was off: the machine goes off again,
 * without a new resume point, and the disks get their earlier content
 * back. Says itself what it did, and ends with {@link UndoneOff}: there is
 * no state to load.
 */
async function undoDisks(undo: UndoRecord): Promise<LoadSource | LoadProblem> {
  skipResume = true;
  try {
    await stopMachine();
  } finally {
    skipResume = false;
  }
  // The disks leave the drives: the machine's copies are the loaded ones.
  driveSlots.get().forEach((slot, drive) => {
    if (slot.name !== null) ejectDisk(drive);
  });
  await flushDisks();
  const targets = undo.disks.map(
    (disk): LoadedTracks => ({
      diskId: disk.diskId,
      sha256: disk.sha256,
      name: disk.name,
      tracks: disk.tracks.map((track): TrackChange => ({ track: track.track, form: track.form, bits: track.bits, data: new Uint8Array(track.data) })),
    }),
  );
  const result = await afterStoredChanges(() => need().applyLoad(targets, null));
  changesReplaced(result.changed);
  loadUndo.set(null);
  saveNotice.set({ kind: 'undone-off', disks: targets.length });
  await refreshStorageState();
  throw new UndoneOff();
}

/** Thrown by {@link undoDisks} once it is done: there is no state to load. */
class UndoneOff extends Error {}

// ---------------------------------------------------------------------------
// The file of saves (requirements DATA-3 to DATA-5, DATA-8)

/** What became of the items of an imported file. */
export interface SavesImportReport {
  states: { added: number; beside: number; identical: number; waiting: number; refused: number };
  disks: { added: number; beside: number; identical: number; waiting: number };
  /** Games of the file that are not in the library, by their titles there; `null` stands for a game without a title. */
  missingGames: (string | null)[];
}

export type SavesExport =
  | { ok: true; name: string; data: ArrayBuffer; states: number; disks: number }
  /** There is nothing to export. */
  | { ok: false; reason: 'nothing' }
  | { ok: false; reason: 'failed'; message: string };

/** A game as the export sees it: a game of the library, or saves that wait for one. */
interface ExportGame {
  title: string | null;
  disks: Pick<GameDisk, 'id' | 'sha256' | 'name' | 'blank'>[];
  states: StateRecord[];
}

/**
 * What was written to a disk, for a file of saves: of a disk of a game only
 * the sectors that differ from the imported image (decision D58). If that
 * image is gone from the library, nothing tells which sectors those are,
 * and the tracks stay whole.
 */
async function tracksForFile(disk: Pick<GameDisk, 'id' | 'sha256' | 'blank'>): Promise<TrackChange[]> {
  const tracks = await storedChanges(disk.id);
  if (disk.blank === true || tracks.length === 0) return tracks;
  const image = await diskImage(disk.sha256);
  return image === null ? tracks : tracks.map((change) => changedSectors(image, change));
}

/** A disk of a file of saves with its tracks whole, if the library has the image they belong to. */
async function withWholeTracks(disk: SavedDisk): Promise<SavedDisk> {
  if (disk.sha256 === null || !anyPartial(disk.tracks)) return disk;
  const image = await diskImage(disk.sha256);
  return image === null ? disk : { ...disk, tracks: completeChanges(image, disk.tracks) };
}

async function exportGame(game: ExportGame, from: SaveStore): Promise<SavedGame | null> {
  const disks: SavedDisk[] = [];
  const keys = new Map<string, string>();
  for (const disk of game.disks) {
    const key = `d${disks.length + 1}`;
    keys.set(disk.id, key);
    const blank = disk.blank === true;
    disks.push({ key, name: disk.name, kind: blank ? 'save-disk' : 'image', sha256: blank ? null : disk.sha256, foreign: false, tracks: await tracksForFile(disk) });
  }
  const states: SavedState[] = [];
  for (const record of game.states) {
    const data = await from.data(record.id);
    if (data === null) continue;
    const stateDisks = record.disks.map((wanted) => {
      let key = wanted.diskId === null ? undefined : keys.get(wanted.diskId);
      // The same image in the game, if the very disk is gone; a disk of another game is listed as that.
      key ??= disks.find((disk) => !disk.foreign && disk.kind === 'image' && !wanted.blank && disk.sha256 === wanted.sha256)?.key;
      if (key === undefined) {
        key = `f${disks.length + 1}`;
        disks.push({ key, name: wanted.name, kind: wanted.blank ? 'save-disk' : 'image', sha256: wanted.blank ? null : wanted.sha256, foreign: true, tracks: [] });
        if (wanted.diskId !== null) keys.set(wanted.diskId, key);
      }
      return { drive: wanted.drive, key, crc32: wanted.crc32, len: wanted.len, stamp: wanted.stamp };
    });
    states.push({
      kind: record.kind,
      name: record.name,
      createdAt: record.createdAt,
      formatVersion: record.formatVersion,
      appVersion: record.appVersion,
      preset: record.preset,
      drives: record.drives,
      rom: record.rom,
      disks: stateDisks,
      keys: record.keys,
      data,
      picture: record.picture ? await from.picture(record.id) : null,
    });
  }
  // A game that has nothing of the user's making is left out.
  const anything = states.length > 0 || disks.some((disk) => !disk.foreign && (disk.kind === 'save-disk' || disk.tracks.length > 0));
  return anything ? { title: game.title, disks, states } : null;
}

/**
 * Makes the file of saves: of one game, or of everything (requirement
 * DATA-4). It holds no ROM and no imported disk image. Nothing leaves the
 * device here: the caller hands the file to the browser as a download,
 * because the user asked for it (DATA-3).
 */
export async function exportSaves(gameId: string | null): Promise<SavesExport> {
  if (saveActivity.get() !== 'idle') return { ok: false, reason: 'failed', message: texts.saves.busy };
  saveActivity.set('exporting');
  try {
    const from = need();
    // What the machine wrote until now belongs in the file.
    await flushDisks();
    const all = games.get();
    const records = stateRecords.get();
    const sources: ExportGame[] = (gameId === null ? all : all.filter((game) => game.id === gameId)).map((game) => ({
      title: game.title,
      disks: game.disks,
      states: orderStates(records, game.id),
    }));
    if (gameId === null) {
      sources.push({ title: null, disks: [], states: orderStates(records, MACHINE_OWNER) });
      // States whose game is gone from the library, and saves that wait for their game: each with the disks it names.
      const inGames = new Set(all.flatMap((game) => game.disks.map((disk) => disk.id)));
      const waiting = waitingSaves.get();
      const groups = new Map<string, ExportGame>();
      const group = (title: string | null, needs: readonly string[]): ExportGame => {
        const key = JSON.stringify([title, [...needs].sort()]);
        let found = groups.get(key);
        if (found === undefined) {
          found = { title, disks: needs.map((sha256, index) => ({ id: `image:${key}:${index}`, sha256, name: texts.saves.unnamedDisk(index + 1) })), states: [] };
          groups.set(key, found);
        }
        return found;
      };
      for (const entry of waiting) {
        const target = group(entry.title, entry.needs);
        if (entry.kind === 'state') {
          const record = records.find((candidate) => candidate.id === entry.stateId);
          if (record !== undefined) target.states.push(record);
        } else if (entry.diskId !== null) {
          const at = entry.kind === 'changes' ? target.disks.findIndex((disk) => disk.sha256 === entry.sha256 && disk.id.startsWith('image:')) : -1;
          const disk = { id: entry.diskId, sha256: entry.sha256 ?? '', name: entry.name, ...(entry.kind === 'save-disk' ? { blank: true } : {}) };
          if (at >= 0) target.disks[at] = disk;
          else target.disks.push(disk);
        }
      }
      const known = new Set(waiting.flatMap((entry) => (entry.diskId === null ? [] : [entry.diskId])));
      for (const summary of changeSets.get()) {
        // What is left of a removed game's disks: named by the image alone.
        if (inGames.has(summary.diskId) || known.has(summary.diskId)) continue;
        group(null, [summary.sha256]).disks[0] = { id: summary.diskId, sha256: summary.sha256, name: texts.saves.unnamedDisk(1) };
      }
      const owners = new Set([...all.map((game) => game.id), MACHINE_OWNER]);
      for (const record of records) {
        if (owners.has(record.owner) || record.owner.startsWith(WAITING_OWNER)) continue;
        group(null, record.disks.flatMap((disk) => (disk.blank ? [] : [disk.sha256]))).states.push(record);
      }
      sources.push(...groups.values());
    }
    const file: SavesFile = { appVersion: APP_VERSION, createdAt: new Date().toISOString(), games: [] };
    for (const source of sources) {
      const game = await exportGame(source, from);
      if (game !== null) file.games.push(game);
    }
    if (file.games.length === 0) return { ok: false, reason: 'nothing' };
    const now = new Date();
    const data = writeSavesFile(file, now);
    const day = now.toISOString().slice(0, 10);
    const title = gameId === null ? null : (gameById(gameId)?.title ?? null);
    const states = file.games.reduce((sum, game) => sum + game.states.length, 0);
    const disks = file.games.reduce((sum, game) => sum + game.disks.filter((disk) => !disk.foreign && (disk.kind === 'save-disk' || disk.tracks.length > 0)).length, 0);
    log('info', `Saves were exported: ${file.games.length} games, ${states} states, ${disks} disks, ${data.length} bytes.`);
    return { ok: true, name: texts.saves.fileName(title, day), data: data.buffer, states, disks };
  } catch (error) {
    const message = describeError(error);
    log('error', `Saves could not be exported: ${message}`);
    return { ok: false, reason: 'failed', message };
  } finally {
    saveActivity.set('idle');
  }
}

/** What the core says about a state of a file, or `null` if the core is not loaded. */
async function inspect(data: Uint8Array): Promise<ReturnType<typeof parseStateInfo> | null> {
  const core = coreState.get();
  if (core.status !== 'ready') return null;
  return parseStateInfo(await core.core.inspectState(data));
}

/**
 * Reads a file of saves and stores what is in it (requirement DATA-5). The
 * file is read and checked completely first; then everything is written in
 * one transaction, or nothing is.
 *
 * @throws SavesFormatError, or another error, with a sentence for the user. Nothing was stored then.
 */
export async function importSaves(file: File): Promise<SavesImportReport> {
  if (saveActivity.get() !== 'idle') throw new Error(texts.saves.busy);
  saveActivity.set('importing');
  try {
    const from = need();
    if (file.size > MAX_SAVES_FILE) throw new SavesFormatError('damaged', texts.saves.fileTooLarge);
    const parsed = readSavesFile(new Uint8Array(await file.arrayBuffer()));
    if (coreState.get().status !== 'ready') throw new Error(texts.saves.coreNotReady);
    await flushDisks();

    const report: SavesImportReport = {
      states: { added: 0, beside: 0, identical: 0, waiting: 0, refused: 0 },
      disks: { added: 0, beside: 0, identical: 0, waiting: 0 },
      missingGames: [],
    };
    const blank = await blankImage();
    const write: { games: Map<string, StoredGame>; changes: LoadedTracks[]; states: StoredState[]; waiting: WaitingSave[]; needsBlank: boolean } = {
      games: new Map(),
      changes: [],
      states: [],
      waiting: [],
      needsBlank: false,
    };
    const now = new Date().toISOString();
    const mark = texts.saves.importedMark;
    const allGames = games.get();
    const inDrives = new Set(driveSlots.get().flatMap((slot) => (slot.disk === null ? [] : [slot.disk.diskId])));

    // What the disks hold once the games of the file before this one are stored: several can go to one game.
    const given = new Map<string, string>();

    for (const found of parsed.games) {
      const incoming: SavedGame = { ...found, disks: await Promise.all(found.disks.map(withWholeTracks)) };
      // What the core makes of each state: one it calls damaged is left out, and said so.
      const usable: { state: SavedState; sha256: string; info: StateInfo | null }[] = [];
      for (const state of incoming.states) {
        const data = new Uint8Array(state.data);
        const said = await inspect(data);
        if (said === null || (!said.ok && said.error !== 'unsupported-version')) {
          report.states.refused += 1;
          continue;
        }
        usable.push({ state, sha256: await checksum(data), info: said.ok ? said.info : null });
      }
      // What is stored for the disks of the games this could go to, as far as stamps are needed.
      const stampsNow = new Map<string, string>();
      for (const known of allGames) {
        const game = write.games.get(known.id) ?? known;
        if (!incoming.disks.some((disk) => disk.sha256 !== null && game.disks.some((own) => own.sha256 === disk.sha256))) continue;
        for (const disk of game.disks) stampsNow.set(disk.id, given.get(disk.id) ?? (await currentStamp(disk.id)));
      }
      const library: LibraryFacts = {
        games: [...allGames.map((game) => write.games.get(game.id) ?? game)],
        stamps: stampsNow,
        inDrives,
        states: [...stateRecords.get(), ...write.states.map((entry) => entry.record)],
      };
      const shaped = { title: incoming.title, disks: incoming.disks, states: usable.map((entry) => ({ kind: entry.state.kind, name: entry.state.name, sha256: entry.sha256, disks: entry.state.disks })) };
      const placement = placeGame(shaped, library, newId, mark);
      for (const [diskId, stamp] of placement.stamps) given.set(diskId, stamp);
      const needs = gameImages(shaped);
      if (placement.gameId === null && incoming.disks.length > 0) report.missingGames.push(incoming.title);

      incoming.disks.forEach((disk, index) => {
        const placed = placement.disks[index];
        if (placed === undefined || placed.outcome === 'nothing') return;
        const sha256 = disk.kind === 'save-disk' ? blank.disk.sha256 : (disk.sha256 ?? '');
        if (placed.outcome === 'identical') {
          report.disks.identical += 1;
          return;
        }
        write.changes.push({ diskId: placed.diskId, sha256, name: disk.name, tracks: disk.tracks });
        if (placed.outcome === 'attached') {
          report.disks.added += 1;
        } else if (placed.outcome === 'waiting') {
          report.disks.waiting += 1;
          write.waiting.push({
            id: newId(),
            importedAt: now,
            title: incoming.title,
            needs,
            kind: disk.kind === 'save-disk' ? 'save-disk' : 'changes',
            stateId: null,
            diskId: placed.diskId,
            sha256: disk.kind === 'save-disk' ? null : sha256,
            name: disk.name,
          });
        } else {
          // One more disk of the game: a save disk, or the imported tracks beside the game's own.
          const game = write.games.get(placed.gameId) ?? allGames.find((candidate) => candidate.id === placed.gameId);
          if (game === undefined) return;
          const added: GameDisk = { id: placed.diskId, sha256, name: placed.name, number: null, writeProtected: false, ...(disk.kind === 'save-disk' ? { blank: true } : {}) };
          write.games.set(game.id, { ...game, disks: [...game.disks, added] });
          if (disk.kind === 'save-disk') write.needsBlank = true;
          if (placed.outcome === 'beside') report.disks.beside += 1;
          else report.disks.added += 1;
        }
      });

      usable.forEach((entry, index) => {
        const placed = placement.states[index];
        if (placed === undefined || placed.outcome === 'identical') {
          report.states.identical += 1;
          return;
        }
        const { state, info } = entry;
        const id = newId();
        const waitingId = newId();
        // A state that stands beside the game's own quick save or resume point is a slot, named after what it was.
        // One that waits stays what it is: when its game comes, the newest of each kind is the one.
        const kind: StateKind = placed.outcome === 'beside' ? 'slot' : state.kind;
        const name = state.kind === 'slot' ? state.name : kind === 'slot' ? texts.saves.kind[state.kind] : '';
        const record: StateRecord = {
          id,
          owner: placed.outcome === 'waiting' ? waitingOwner(waitingId) : placed.owner,
          kind,
          name,
          createdAt: state.createdAt,
          formatVersion: info?.version ?? state.formatVersion,
          appVersion: state.appVersion,
          size: state.data.length,
          sha256: entry.sha256,
          preset: info?.preset ?? state.preset,
          drives: info?.drives ?? state.drives,
          rom: { ...state.rom, ...(info === null ? {} : { crc32: info.rom.crc32, len: info.rom.len }) },
          disks: state.disks.map((wanted): StateDiskRef => {
            const disk = incoming.disks.find((candidate) => candidate.key === wanted.key);
            return {
              drive: wanted.drive,
              diskId: placement.diskIds.get(wanted.key) ?? null,
              sha256: disk?.kind === 'image' ? (disk.sha256 ?? '') : blank.disk.sha256,
              crc32: wanted.crc32,
              len: wanted.len,
              name: disk?.name ?? `DF${wanted.drive}`,
              blank: disk?.kind === 'save-disk',
              // As the file says: if what is stored for the disk here has the same stamp, a load changes nothing.
              stamp: wanted.stamp,
            };
          }),
          keys: state.keys,
          picture: state.picture !== null,
          imported: true,
        };
        write.states.push({ record, data: new Uint8Array(state.data), picture: state.picture === null ? null : new Uint8Array(state.picture) });
        if (placed.outcome === 'waiting') {
          report.states.waiting += 1;
          write.waiting.push({ id: waitingId, importedAt: now, title: incoming.title, needs, kind: 'state', stateId: id, diskId: null, sha256: null, name: stateLabel(record) });
        } else if (placed.outcome === 'beside') {
          report.states.beside += 1;
        } else {
          report.states.added += 1;
        }
      });
    }

    const everything: ImportWrite = {
      games: [...write.games.values()],
      blank: write.needsBlank ? blank : null,
      changes: write.changes,
      states: write.states,
      waiting: write.waiting,
    };
    // After everything the machine wrote so far, and as one change of the library.
    await changeLibrary(() => afterStoredChanges(() => from.applyImport(everything)));
    await refreshChanges();
    await readStore();
    log('info', `Saves were imported: ${JSON.stringify(report.states)} states, ${JSON.stringify(report.disks)} disks.`);
    await settle();
    await refreshStorageState();
    return report;
  } finally {
    saveActivity.set('idle');
  }
}

/** Forgets saves that wait for their game. */
export async function deleteWaitingSaves(): Promise<void> {
  const entries = waitingSaves.get();
  await need().deleteWaiting(entries);
  await refreshChanges();
  await readStore();
  await refreshStorageState();
}

// ---------------------------------------------------------------------------
// Keeping states with their games

let settling: Promise<void> = Promise.resolve();

/**
 * After the library changed: saves that waited for a game go to it, and
 * states whose game is gone go to the game that holds their disks now (two
 * games were merged, or a removed game was imported again).
 */
function settle(): Promise<void> {
  settling = settling.then(settleNow, settleNow).catch((error: unknown) => {
    log('error', `Saves could not be put with their games: ${describeError(error)}`);
  });
  return settling;
}

async function settleNow(): Promise<void> {
  if (store === null) return;
  const from = store;
  const all = games.get();
  const records = stateRecords.get();
  let waiting = waitingSaves.get();
  const owners = new Set([...all.map((game) => game.id), MACHINE_OWNER]);
  // Nothing waits and every state has its game: the usual case, and nothing to do.
  if (waiting.length === 0 && records.every((record) => owners.has(record.owner))) return;

  // Tracks that waited and are gone (everything written was deleted) wait no more.
  const stored = new Set(changeSets.get().map((entry) => entry.diskId));
  const inGames = new Set(all.flatMap((game) => game.disks.map((disk) => disk.id)));
  const empty = waiting.filter((entry) => entry.kind === 'changes' && entry.diskId !== null && !stored.has(entry.diskId) && !inGames.has(entry.diskId));
  const gone = waiting.filter((entry) => entry.kind === 'state' && !records.some((record) => record.id === entry.stateId));
  waiting = waiting.filter((entry) => !empty.includes(entry) && !gone.includes(entry));

  const blank = await blankImage();
  const found = settleWaiting(waiting, all, (stateId) => records.find((record) => record.id === stateId)?.disks ?? [], blank.disk.sha256, texts.saves.importedMark);
  // Tracks that came with only some of their sectors get the others from the image, which is here now.
  const whole: LoadedTracks[] = [];
  const without = new Set<string>();
  for (const { waiting: entry, step } of found) {
    if (step === 'attach-state' || entry.diskId === null || entry.sha256 === null) continue;
    const tracks = await storedChanges(entry.diskId);
    if (!anyPartial(tracks)) continue;
    const image = await diskImage(entry.sha256);
    if (image === null) without.add(entry.id);
    else whole.push({ diskId: entry.diskId, sha256: entry.sha256, name: entry.name, tracks: completeChanges(image, tracks) });
  }
  const steps = found.filter((step) => !without.has(step.waiting.id));
  const adopted = records.flatMap((record) => {
    if (owners.has(record.owner) || record.owner.startsWith(WAITING_OWNER)) return [];
    const game = adoptOwner(all, record.disks);
    return game === null ? [] : [{ ...record, owner: game.id }];
  });
  if (steps.length === 0 && adopted.length === 0 && empty.length === 0 && gone.length === 0) return;

  const changedGames = new Map<string, StoredGame>();
  const changedStates = new Map(adopted.map((record) => [record.id, record]));
  let needsBlank = false;
  for (const step of steps) {
    if (step.step === 'add-disk') {
      const game = changedGames.get(step.gameId) ?? all.find((candidate) => candidate.id === step.gameId);
      if (game === undefined) continue;
      changedGames.set(game.id, { ...game, disks: [...game.disks, step.disk] });
      needsBlank ||= step.disk.blank === true;
    } else if (step.step === 'attach-state') {
      const record = records.find((candidate) => candidate.id === step.waiting.stateId);
      if (record !== undefined) changedStates.set(record.id, { ...record, owner: step.gameId });
    }
  }
  // The disks of the states that moved, by the identities the games have now.
  const after = all.map((game) => changedGames.get(game.id) ?? game);
  for (const [id, record] of changedStates) {
    const disks = record.disks.map((disk) => ({ ...disk, diskId: resolveStateDisk(after, record.owner, disk)?.disk.id ?? disk.diskId }));
    changedStates.set(id, { ...record, disks });
  }
  // One quick save and one resume point per game: older ones become slots.
  const merged = records.map((record) => changedStates.get(record.id) ?? record);
  for (const record of demoteDuplicates(merged, (kind) => (kind === 'quick' ? texts.saves.earlierQuick : texts.saves.earlierResume))) {
    changedStates.set(record.id, record);
  }

  const done = [...steps.map((step) => step.waiting.id), ...empty.map((entry) => entry.id), ...gone.map((entry) => entry.id)];
  const change = { games: [...changedGames.values()], blank: needsBlank ? blank : null, changes: whole, states: [...changedStates.values()], done };
  if (change.games.length > 0) await changeLibrary(() => from.settleWaiting(change));
  else await from.settleWaiting(change);
  if (whole.length > 0) await refreshChanges();
  await readStore();
  log('info', `Saves were put with their games: ${steps.length} that waited, ${adopted.length} whose game had gone.`);
}

async function readStore(): Promise<void> {
  const from = need();
  const [records, waiting, undo] = await Promise.all([from.list(), from.listWaiting(), from.undo()]);
  stateRecords.set(records);
  waitingSaves.set(waiting);
  loadUndo.set(undoInfo(undo));
}

/** Counts and times for the diagnostics text: no titles, no names. */
export function describeSaves(): string {
  const records = stateRecords.get();
  const count = (kind: StateKind): number => records.filter((record) => record.kind === kind).length;
  const bytes = records.reduce((sum, record) => sum + record.size, 0);
  const times = saveTimings.get();
  const line = (values: readonly number[], guide: number): string => {
    if (values.length === 0) return 'none yet';
    const sorted = [...values].sort((a, b) => a - b);
    const median = sorted[Math.floor(sorted.length / 2)] ?? 0;
    return `${values.length} measured, last ${values[values.length - 1]} ms, median ${median} ms, slowest ${sorted[sorted.length - 1]} ms (guide: ${guide} ms)`;
  };
  return [
    `${count('slot')} slots, ${count('quick')} quick saves, ${count('resume')} resume points (${bytes} bytes)`,
    `${waitingSaves.get().length} imported saves waiting for their game`,
    loadUndo.get() === null ? 'no load to undo' : 'a load can be undone',
    `saves: ${line(times.saves, SAVE_GUIDE_MS)}`,
    `loads: ${line(times.loads, LOAD_GUIDE_MS)}`,
    `loads with the disks in line: ${line(times.loadsStored, LOAD_GUIDE_MS)}`,
  ].join('; ');
}

/** Reads the saved states from the open database and sets up what keeps them. Called once, after the library is read. */
export async function startSaves(database: IDBDatabase): Promise<void> {
  store = new SaveStore(database);
  try {
    await readStore();
    log('info', `Saves opened: ${stateRecords.get().length} states, ${waitingSaves.get().length} waiting.`);
  } catch (error) {
    log('error', `The saved states could not be read: ${describeError(error)}`);
  }

  // Leaving a game: the resume point is written while the machine is still what the user left.
  setBeforeStop(() => Promise.race([writeResumePoint(), new Promise<void>((resolve) => setTimeout(resolve, 4000))]));
  document.addEventListener('visibilitychange', () => {
    writtenOutOfSight = document.hidden;
    if (document.hidden) void writeResumePoint();
  });
  window.addEventListener('pagehide', () => {
    // A page that goes away while out of sight has its resume point from the moment it went out of sight:
    // a second save in a page that is closing would rarely be finished. A page that is closed while it is
    // seen gets its only chance here.
    if (!(document.hidden && writtenOutOfSight)) void writeResumePoint();
  });

  setGameRemovedHook(async (gameId, withSaves) => {
    if (!withSaves) return;
    const ids = stateRecords.get().flatMap((record) => (record.owner === gameId ? [record.id] : []));
    await need().delete(ids);
    setRecords((records) => records.filter((record) => record.owner !== gameId));
    if (loadUndo.get()?.owner === gameId) {
      await need().clearUndo();
      loadUndo.set(null);
    }
  });

  // The library changed: something may have found its game.
  let first = true;
  const changed = (): void => {
    if (!first) void settle();
  };
  games.watch(changed);
  changeSets.watch(changed);
  first = false;
  await settle();
}
