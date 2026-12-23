// The page's side of the emulated machine: it starts the worker that runs
// the machine, sends it what the user does, and keeps what the views show.
//
// The worker is started the first time it is needed (a start, or a disk put
// into a drive) and then stays: the machine and its disks live in it. If the
// core stops, the worker is of no more use; it is ended, the views say what
// happened, and the next start makes a new one. The drives are empty then.
//
// Saved states pass through here as bytes as well: `saves.ts` decides what
// is saved and loaded, and stores it.
//
// Disks come from the game library (`library.ts`), which also stores what
// the machine writes to them: this file only carries the bytes. The worker
// hands written tracks over early and often (see `../emu/protocol.ts`), so
// what is lost when the core stops or the page is closed is at most the
// last second of writing.

import { describeError } from '../core/core.ts';
import {
  DRIVE_SLOTS,
  parseStatus,
  STATUS_LEN,
  statusLooksDifferent,
  type ExportReport,
  type InsertReport,
  type MachineFacts,
  type MachineStatus,
} from '../core/machine-json.ts';
import { SPEED_FACTORS, type SpeedFactor, type SpeedSample } from '../emu/pacing.ts';
import type { StateFailure } from '../core/state-json.ts';
import type { FromWorker, LoadDisk, LoadedState, SavedState, ToWorker } from '../emu/protocol.ts';
import { CORE_FILE, WORKER_FILE } from './build-info.ts';
import { Observable } from './dom.ts';
import type { Port } from './ports.ts';
import { log } from './log.ts';
import { playSettings } from './play-settings.ts';
import type { MachineChoice } from './session-settings.ts';
import { connectSound, prepareSound, soundSampleRate, suspendSound } from './sound.ts';
import { romBytes } from './state.ts';

export type Phase = 'off' | 'starting' | 'running' | 'paused';

export interface MachineState {
  phase: Phase;
  /** Who paused the machine: the user, or the tab that went out of sight. */
  pausedBy: 'user' | 'hidden' | null;
  /** What the machine is, while it is on. */
  facts: MachineFacts | null;
  /** Why the last start did not work, or `null`. */
  problem: StartProblem | null;
  /** What the core said when it stopped, or `null`. */
  crash: string | null;
}

export type StartProblem =
  /** The stored ROM is gone from the browser's storage. */
  | { kind: 'rom-gone' }
  /** The core refused, with its own sentence. */
  | { kind: 'refused'; message: string }
  /** The worker or the core could not be loaded, or something else failed. */
  | { kind: 'failed'; reason: string };

export interface SpeedState {
  /** The last measurement, or `null` while the machine does not run. */
  sample: SpeedSample | null;
  /** Fields completed since power-on. */
  frames: number;
  droppedFrames: number;
  picturesSkipped: number;
  /** Fields that were run ahead of real time while the machine loaded (requirement DISK-5). */
  framesAhead: number;
}

/** Which disk of the library is in a drive. */
export interface SlotDisk {
  gameId: string;
  /** The identity of the disk in its game: what the machine writes is stored under it. */
  diskId: string;
  /** The image, by its checksum. */
  sha256: string;
  /** The number made up for this insertion: the worker's changes carry it. */
  token: number;
}

export interface DriveSlot {
  /** The name of the disk image in the drive, or `null`. */
  name: string | null;
  /** The library's disk in the drive, or `null`. */
  disk: SlotDisk | null;
  /** What became of the last file offered to this drive. */
  report: InsertReport | null;
  /** A file is being read. */
  busy: boolean;
  /** Why the last file could not even be handed to the core, or `null`. */
  problem: string | null;
}

const OFF: MachineState = { phase: 'off', pausedBy: null, facts: null, problem: null, crash: null };
const EMPTY_SLOT: DriveSlot = { name: null, disk: null, report: null, busy: false, problem: null };

export const machineState = new Observable<MachineState>(OFF);
/** The lights and the drives. Changes only when something a person can see changes. */
export const machineStatus = new Observable<MachineStatus | null>(null);
export const speedState = new Observable<SpeedState | null>(null);
/**
 * How many times as fast as a real machine the machine runs (decision D69).
 * For the running machine only: every start is at 1, and a machine that is
 * off is at 1. It is not kept anywhere.
 */
export const speedFactor = new Observable<SpeedFactor>(1);
machineState.watch((state) => {
  if ((state.phase === 'off' || state.phase === 'starting') && speedFactor.get() !== 1) speedFactor.set(1);
});
export const driveSlots = new Observable<DriveSlot[]>(Array.from({ length: DRIVE_SLOTS }, () => EMPTY_SLOT));

/** The largest file that is read as a disk: far more than any archive of floppy disks. */
export const MAX_DISK_FILE = 64 * 1024 * 1024;

let worker: Worker | null = null;
let workerReady: Promise<Worker> | null = null;
let coreVersion: string | null = null;
let frameSink: ((buffer: ArrayBuffer) => void) | null = null;
const lastStatus = new Uint8Array(STATUS_LEN);
let nextRequest = 1;
const insertWaiters = new Map<number, (report: InsertReport | null) => void>();
const exportWaiters = new Map<number, (result: ExportedDisk | null) => void>();
const flushWaiters = new Map<number, () => void>();
const saveWaiters = new Map<number, (answer: SaveOutcome | null) => void>();
const loadWaiters = new Map<number, { request: LoadRequest; resolve: (answer: LoadOutcome | null) => void }>();
let stopWaiters: (() => void)[] = [];
let beforeStop: (() => Promise<void>) | null = null;
/** The checksum under which the ROM of the machine that is on is stored, or `null`. */
let runningRom: string | null = null;
let changeSink: ((token: number, block: Uint8Array<ArrayBuffer>) => void) | null = null;
let unstoredCheck: (() => boolean) | null = null;
let nextToken = 1;

export interface ExportedDisk {
  report: ExportReport;
  data: ArrayBuffer;
}

/** The answer to a save: the state, or why there is none. */
export type SaveOutcome = { ok: true; saved: SavedState } | { ok: false; failure: StateFailure };

/** The answer to a load: what it did, or why nothing was loaded. */
export type LoadOutcome = { ok: true; loaded: LoadedState } | { ok: false; failure: StateFailure };

/** A disk of the library for a load: its image as it was imported. */
export interface LoadRequestDisk {
  drive: number;
  disk: SlotDisk;
  name: string;
  image: Uint8Array<ArrayBuffer>;
  writeProtected: boolean;
}

/** What a load needs. */
export interface LoadRequest {
  /** The state. The buffer is handed to the worker and is of no use to the caller afterwards. */
  state: Uint8Array<ArrayBuffer>;
  /** The ROM the state was saved on, if it is stored: a machine is built on it if the one that is on is another one, or none is. */
  rom: Uint8Array | null;
  /** The checksum under which that ROM is stored. */
  romSha1: string;
  /** The image of every disk the state names. */
  disks: LoadRequestDisk[];
  /** Keep the machine as it was just before the load, for "Undo load". */
  keep: boolean;
  /** The keys that were down in the machine when the state was saved. */
  keys: readonly number[];
  /**
   * Called the moment the answer of a successful load arrives, before any
   * later message of the worker is looked at: what it queues up comes
   * before what the machine writes after the load.
   */
  onLoaded: (loaded: LoadedState) => void;
}

function patch(change: Partial<MachineState>): void {
  machineState.set({ ...machineState.get(), ...change });
}

/** Changes what is known about a drive: for the library, which fills the drives. */
export function patchSlot(drive: number, change: Partial<DriveSlot>): void {
  driveSlots.set(driveSlots.get().map((slot, index) => (index === drive ? { ...slot, ...change } : slot)));
}

function send(message: ToWorker, transfer: Transferable[] = []): boolean {
  if (worker === null) return false;
  worker.postMessage(message, transfer);
  return true;
}

function takeStatus(buffer: ArrayBuffer, at: number, force = false): void {
  const view = new DataView(buffer, at, STATUS_LEN);
  if (!force && !statusLooksDifferent(view, 0, new DataView(lastStatus.buffer), 0)) return;
  lastStatus.set(new Uint8Array(buffer, at, STATUS_LEN));
  try {
    machineStatus.set(parseStatus(view));
  } catch (error) {
    log('error', `The machine's status could not be read: ${describeError(error)}`);
  }
}

/** Ends the worker, and with it the wait of everybody who asked it for something. */
function endWorker(): void {
  worker?.terminate();
  worker = null;
  workerReady = null;
  for (const waiter of insertWaiters.values()) waiter(null);
  for (const waiter of exportWaiters.values()) waiter(null);
  for (const waiter of flushWaiters.values()) waiter();
  for (const waiter of saveWaiters.values()) waiter(null);
  for (const waiter of loadWaiters.values()) waiter.resolve(null);
  for (const waiter of stopWaiters) waiter();
  insertWaiters.clear();
  exportWaiters.clear();
  flushWaiters.clear();
  saveWaiters.clear();
  loadWaiters.clear();
  stopWaiters = [];
}

/** The worker is gone: nothing that lived in it is left. */
function lost(reason: string): void {
  log('error', `The machine was lost: ${reason}`);
  endWorker();
  runningRom = null;
  lastStatus.fill(0);
  machineStatus.set(null);
  speedState.set(null);
  driveSlots.set(driveSlots.get().map(() => EMPTY_SLOT));
  machineState.set({ ...OFF, crash: reason });
}

function receive(message: FromWorker): void {
  switch (message.type) {
    case 'frame': {
      const buffer = message.buffer;
      takeStatus(buffer, buffer.byteLength - STATUS_LEN);
      if (frameSink !== null) frameSink(buffer);
      else recycleFrame(buffer);
      return;
    }
    case 'speed':
      speedState.set({
        sample: message.sample,
        frames: message.frames,
        droppedFrames: message.droppedFrames,
        picturesSkipped: message.picturesSkipped,
        framesAhead: message.framesAhead,
      });
      return;
    case 'status':
      takeStatus(message.status, 0, true);
      return;
    case 'started':
      takeStatus(message.status, 0, true);
      log('info', `Machine ${message.facts.preset} started: sound at ${message.facts.audioRate} Hz, ${message.facts.drives} drives.`);
      patch({ phase: 'running', pausedBy: null, facts: message.facts, problem: null });
      return;
    case 'start-failed':
      takeStatus(message.status, 0, true);
      log('warning', `The machine did not start: ${message.error}`);
      patch({ phase: 'off', pausedBy: null, facts: null, problem: { kind: 'refused', message: message.message } });
      return;
    case 'stopped':
      takeStatus(message.status, 0, true);
      speedState.set(null);
      runningRom = null;
      patch({ phase: 'off', pausedBy: null, facts: null });
      for (const waiter of stopWaiters) waiter();
      stopWaiters = [];
      return;
    case 'changes':
      takeStatus(message.status, 0, true);
      changeSink?.(message.token, new Uint8Array(message.block));
      return;
    case 'flushed':
      flushWaiters.get(message.id)?.();
      flushWaiters.delete(message.id);
      return;
    case 'inserted':
      takeStatus(message.status, 0, true);
      insertWaiters.get(message.id)?.(message.report);
      insertWaiters.delete(message.id);
      return;
    case 'exported':
      takeStatus(message.status, 0, true);
      exportWaiters.get(message.id)?.(
        message.report !== null && message.data !== null ? { report: message.report, data: message.data } : null,
      );
      exportWaiters.delete(message.id);
      return;
    case 'state-saved':
      takeStatus(message.status, 0, true);
      saveWaiters.get(message.id)?.(
        message.saved !== null
          ? { ok: true, saved: message.saved }
          : message.failure !== null
            ? { ok: false, failure: message.failure }
            : null,
      );
      saveWaiters.delete(message.id);
      return;
    case 'state-loaded': {
      const waiter = loadWaiters.get(message.id);
      loadWaiters.delete(message.id);
      takeStatus(message.status, 0, true);
      if (message.loaded === null) {
        // Nothing was loaded: a machine that was on goes on, and one that was to be built is not there.
        if (machineState.get().phase === 'starting') patch({ phase: 'off', pausedBy: null, facts: null });
        waiter?.resolve(message.failure === null ? null : { ok: false, failure: message.failure });
        return;
      }
      const loaded = message.loaded;
      const given = waiter?.request.disks ?? [];
      // The drives hold what the state says, all of them.
      driveSlots.set(
        driveSlots.get().map((_, drive) => {
          const disk = loaded.disks[drive] ?? null;
          const from = given.find((candidate) => candidate.drive === drive);
          return disk === null || from === undefined ? EMPTY_SLOT : { ...EMPTY_SLOT, name: disk.name, disk: from.disk };
        }),
      );
      const before = machineState.get();
      if (loaded.built) {
        runningRom = waiter?.request.romSha1 ?? null;
        speedState.set(null);
        log('info', `Machine ${loaded.facts.preset} built for a saved state: sound at ${loaded.facts.audioRate} Hz, ${loaded.facts.drives} drives.`);
        patch({ phase: 'running', pausedBy: null, facts: loaded.facts, problem: null, crash: null });
      } else {
        patch({ phase: before.phase === 'paused' ? 'paused' : 'running', facts: loaded.facts, problem: null });
      }
      waiter?.request.onLoaded(loaded);
      waiter?.resolve({ ok: true, loaded });
      return;
    }
    case 'crashed':
      lost(message.reason);
      return;
    case 'ready':
    case 'load-failed':
      // Answered where the worker is started.
      return;
  }
}

function startWorker(): Promise<Worker> {
  return new Promise<Worker>((resolve, reject) => {
    const made = new Worker(new URL(WORKER_FILE, document.baseURI), { name: 'ramona-machine' });
    worker = made;
    made.onmessage = (event: MessageEvent<FromWorker>) => {
      const message = event.data;
      if (message.type === 'ready') {
        coreVersion = message.version;
        log('info', `The machine's worker is ready with core ${message.version}.`);
        resolve(made);
      } else if (message.type === 'load-failed') {
        reject(new Error(message.reason));
      } else {
        receive(message);
      }
    };
    made.onerror = (event) => {
      event.preventDefault();
      const reason = `The machine's worker failed: ${event.message || 'its script could not be run'}`;
      reject(new Error(reason));
      // After a successful start this is the only notice.
      if (worker === made && coreVersion !== null) lost(reason);
    };
    const load: ToWorker = { type: 'load', coreUrl: new URL(CORE_FILE, document.baseURI).href };
    made.postMessage(load);
  });
}

function ensureWorker(): Promise<Worker> {
  if (workerReady === null) {
    coreVersion = null;
    const starting = startWorker().then((made) => {
      sendFastLoading();
      return made;
    });
    workerReady = starting;
    starting.catch(() => {
      if (workerReady === starting) endWorker();
    });
  }
  return workerReady;
}

/** Where pictures go. Without a sink they are handed straight back to the worker. */
export function setFrameSink(sink: ((buffer: ArrayBuffer) => void) | null): void {
  frameSink = sink;
}

/** Hands a picture buffer back to the worker, to be filled again. */
export function recycleFrame(buffer: ArrayBuffer): void {
  if (buffer.byteLength > 0) send({ type: 'recycle', buffer }, [buffer]);
}

/**
 * Turns a machine on: the preset, running the stored ROM with the checksum
 * `romSha1`, with the memory and the television standard of `choice`. Call this from a click or a key press, so that sound may start.
 */
export async function startMachine(preset: string, romSha1: string, drives: number, choice: MachineChoice): Promise<void> {
  if (machineState.get().phase !== 'off') return;
  machineState.set({ ...OFF, phase: 'starting' });
  // First, and before anything is awaited: this is the user's gesture.
  prepareSound();
  try {
    const [ready, rom] = await Promise.all([ensureWorker(), romBytes(romSha1)]);
    if (rom === null) {
      if (machineState.get().phase === 'starting') patch({ phase: 'off', problem: { kind: 'rom-gone' } });
      return;
    }
    // Switched off again while the ROM was being fetched.
    if (machineState.get().phase !== 'starting') return;
    const audio = await connectSound();
    const image = rom.slice().buffer;
    const message: ToWorker = { type: 'start', preset, rom: image, audioRate: soundSampleRate(), drives, choice, audio, fastLoading: playSettings.get().fastLoading };
    runningRom = romSha1;
    ready.postMessage(message, audio === null ? [image] : [image, audio]);
  } catch (error) {
    const reason = describeError(error);
    log('error', `The machine could not be started: ${reason}`);
    if (machineState.get().phase === 'starting') patch({ phase: 'off', problem: { kind: 'failed', reason } });
  }
}

export function pauseMachine(by: 'user' | 'hidden' = 'user'): void {
  if (machineState.get().phase !== 'running') return;
  send({ type: 'pause' });
  patch({ phase: 'paused', pausedBy: by });
}

export function resumeMachine(): void {
  if (machineState.get().phase !== 'paused') return;
  send({ type: 'resume' });
  patch({ phase: 'running', pausedBy: null });
}

export function togglePause(): void {
  if (machineState.get().phase === 'running') pauseMachine();
  else resumeMachine();
}

function isOn(): boolean {
  const phase = machineState.get().phase;
  return phase === 'running' || phase === 'paused';
}

export function resetMachine(): void {
  if (isOn()) send({ type: 'reset' });
}

export function powerCycleMachine(): void {
  if (isOn()) send({ type: 'power-cycle' });
}

/** Turns the machine off. Disks stay in their drives. */
export function powerOffMachine(): void {
  void stopMachine();
}

/**
 * What is done with the machine before it is switched off, while it still
 * is what the user left: the resume point is written then (requirement
 * SAVE-3). The hook must not fail and must not take long.
 */
export function setBeforeStop(hook: (() => Promise<void>) | null): void {
  beforeStop = hook;
}

/**
 * Turns the machine off and waits until it is: what it wrote to its disks
 * has been handed over by then. Resolves at once if it is off already.
 */
export async function stopMachine(): Promise<void> {
  if (!isOn()) return;
  if (beforeStop !== null) {
    try {
      await beforeStop();
    } catch (error) {
      log('error', `What was to be done before the machine goes off failed: ${describeError(error)}`);
    }
    // Lost or switched off meanwhile.
    if (!isOn()) return;
  }
  await new Promise<void>((resolve) => {
    stopWaiters.push(resolve);
    if (!send({ type: 'stop' })) resolve();
  });
}

/** The checksum under which the ROM of the machine that is on is stored, or `null`. */
export function machineRom(): string | null {
  return isOn() ? runningRom : null;
}

/**
 * The complete state of the machine as it is now (requirement SAVE-1), with
 * the picture of this moment if asked. What the machine wrote to its disks
 * is handed over first, so the library holds it when the answer arrives.
 * `null`: there is no worker, or it was lost.
 */
export function saveMachineState(picture: boolean): Promise<SaveOutcome | null> {
  if (worker === null) return Promise.resolve(null);
  const id = nextRequest++;
  return new Promise((resolve) => {
    saveWaiters.set(id, resolve);
    send({ type: 'save-state', id, picture });
  });
}

/**
 * Loads a saved state: into the machine that is on if it is the state's
 * machine, into a machine built for it otherwise. All or nothing: after a
 * failure the machine and the drives are as they were. Call this from a
 * click or a key press when the machine is off, so that sound may start.
 * `null`: the worker was lost.
 */
export async function loadMachineState(request: LoadRequest): Promise<LoadOutcome | null> {
  const wasOff = machineState.get().phase === 'off';
  if (machineState.get().phase === 'starting') return null;
  if (wasOff) {
    machineState.set({ ...OFF, phase: 'starting' });
    prepareSound();
  }
  try {
    const ready = await ensureWorker();
    const audio = wasOff ? await connectSound() : null;
    const id = nextRequest++;
    const answer = new Promise<LoadOutcome | null>((resolve) => loadWaiters.set(id, { request, resolve }));
    const rom = request.rom === null ? null : request.rom.slice().buffer;
    const disks: LoadDisk[] = request.disks.map((disk) => ({
      drive: disk.drive,
      token: disk.disk.token,
      name: disk.name,
      image: disk.image.buffer,
      writeProtected: disk.writeProtected,
    }));
    const message: ToWorker = { type: 'load-state', id, state: request.state.buffer, rom, audioRate: soundSampleRate(), audio, disks, keep: request.keep, keys: [...request.keys] };
    const transfer: Transferable[] = [request.state.buffer, ...disks.map((disk) => disk.image)];
    if (rom !== null) transfer.push(rom);
    if (audio !== null) transfer.push(audio);
    ready.postMessage(message, transfer);
    const outcome = await answer;
    if (outcome === null && machineState.get().phase === 'starting') patch({ phase: 'off' });
    return outcome;
  } catch (error) {
    const reason = describeError(error);
    log('error', `A state could not be loaded: ${reason}`);
    if (machineState.get().phase === 'starting') patch({ phase: 'off', problem: { kind: 'failed', reason } });
    return null;
  }
}

export function sendKey(raw: number, down: boolean): void {
  if (isOn()) send({ type: 'key', raw, down });
}

/** Runs the machine that is on at 1, 2 or 4 times its speed (decision D69). */
export function setSpeedFactor(factor: SpeedFactor): void {
  if (!isOn() || factor === speedFactor.get()) return;
  speedFactor.set(factor);
  send({ type: 'speed-up', factor });
}

/** The next speed: 1, 2, 4 and 1 again. */
export function cycleSpeed(): void {
  const next = SPEED_FACTORS[(SPEED_FACTORS.indexOf(speedFactor.get()) + 1) % SPEED_FACTORS.length];
  if (next !== undefined) setSpeedFactor(next);
}

/** Tells the worker whether the game loads fast (requirement DISK-5): when that changes, and when there is a new worker. */
let fastLoadingSent: boolean | null = null;
function sendFastLoading(): void {
  fastLoadingSent = playSettings.get().fastLoading;
  send({ type: 'fast-loading', on: fastLoadingSent });
}

/** The switches of the joystick in a controller port. */
export function sendJoystick(port: Port, bits: number): void {
  if (isOn()) send({ type: 'joystick', port, bits });
}

/** The mouse in a controller port moved, in counts. */
export function sendMouseMove(port: Port, dx: number, dy: number): void {
  if (machineState.get().phase === 'running') send({ type: 'mouse-move', port, dx, dy });
}

export function sendMouseButtons(port: Port, bits: number): void {
  if (isOn()) send({ type: 'mouse-buttons', port, bits });
}

/** A number for one insertion of a disk, never used twice in a visit. */
export function newDiskToken(): number {
  return nextToken++;
}

/** Whether the machine's worker exists: without it no drive holds a disk. */
export function hasWorker(): boolean {
  return worker !== null;
}

/**
 * Puts a disk of the library into a drive: its plain image as it was
 * imported, and the changes stored for it as a block of
 * `../emu/disk-changes.ts`. Both buffers are handed to the worker and are
 * of no use to the caller afterwards. Works while the machine is off as
 * well. Returns what the core said, or `null` if the worker was lost.
 */
export async function insertImage(
  drive: number,
  disk: SlotDisk,
  name: string,
  image: Uint8Array<ArrayBuffer>,
  changes: Uint8Array<ArrayBuffer>,
  writeProtected: boolean,
): Promise<InsertReport | null> {
  const ready = await ensureWorker();
  const id = nextRequest++;
  const answer = new Promise<InsertReport | null>((resolve) => insertWaiters.set(id, resolve));
  const message: ToWorker = {
    type: 'insert-image',
    id,
    drive,
    token: disk.token,
    name,
    image: image.buffer,
    changes: changes.buffer,
    writeProtected,
  };
  ready.postMessage(message, [image.buffer, changes.buffer]);
  const report = await answer;
  // `null`: the worker was lost meanwhile, and the views say so already.
  if (report === null) return null;
  // No file names in the log: see `log.ts`.
  log('info', `A disk was offered to DF${drive}: ${report.error ?? 'it went in'}.`);
  if (report.inserted !== null) patchSlot(drive, { name: report.inserted, disk });
  return report;
}

/** Takes the disk out of a drive. What the machine wrote to it is handed over first. */
export function ejectDisk(drive: number): void {
  if (!send({ type: 'eject', drive })) return;
  patchSlot(drive, { name: null, disk: null, report: null, problem: null });
}

/**
 * Asks the worker to hand over, now, everything the machine wrote to the
 * disks in its drives, and waits until it has. Resolves at once if there is
 * no worker.
 */
export function flushDisks(): Promise<void> {
  if (worker === null) return Promise.resolve();
  const id = nextRequest++;
  return new Promise((resolve) => {
    flushWaiters.set(id, resolve);
    send({ type: 'flush', id });
  });
}

/** Where the tracks go that the machine wrote: the block of one disk, named by the token of its insertion. */
export function setChangeSink(sink: ((token: number, block: Uint8Array<ArrayBuffer>) => void) | null): void {
  changeSink = sink;
}

/** A second opinion for the question before the page closes: whether changes are still on their way into storage. */
export function setUnstoredCheck(check: (() => boolean) | null): void {
  unstoredCheck = check;
}

export function setWriteProtected(drive: number, on: boolean): void {
  send({ type: 'write-protect', drive, on });
}

/**
 * A standard disk image of the disk in a drive as it is now, with what the
 * machine wrote to it. `null` if the drive is empty.
 */
export async function exportDisk(drive: number): Promise<ExportedDisk | null> {
  if (worker === null) return null;
  const id = nextRequest++;
  const answer = new Promise<ExportedDisk | null>((resolve) => exportWaiters.set(id, resolve));
  send({ type: 'export', id, drive });
  return answer;
}

/** Whether something the machine wrote to a disk is not in the browser's storage yet. */
export function hasUnsavedDisks(): boolean {
  const waiting = machineStatus.get()?.drives.some((drive) => drive.unsaved) ?? false;
  return waiting || unstoredCheck?.() === true;
}

/** One line for the diagnostics text. No file names. */
export function describeMachine(): string {
  const state = machineState.get();
  const speed = speedState.get();
  const parts: string[] = [state.phase];
  if (state.facts !== null) parts.push(`${state.facts.preset}, ${state.facts.drives} drives, sound at ${state.facts.audioRate} Hz`);
  if (speed !== null) {
    parts.push(`${speed.frames} fields`, `${speed.droppedFrames} dropped`, `${speed.picturesSkipped} pictures skipped`, `${speed.framesAhead} run ahead`);
    if (speed.sample !== null) {
      parts.push(
        `speed ${speed.sample.speedPercent.toFixed(1)} %`,
        `${speed.sample.frameMs.toFixed(2)} ms per field (at most ${speed.sample.frameMsMax.toFixed(2)} ms)`,
      );
    }
  }
  if (speedFactor.get() !== 1) parts.push(`sped up to ${speedFactor.get()} times a real machine`);
  if (state.facts !== null) parts.push(`${state.facts.video}, ${state.facts.chipMemory / 1024} KB chip and ${state.facts.slowMemory / 1024} KB slow memory`);
  if (state.problem !== null) parts.push(`last start: ${state.problem.kind}`);
  if (state.crash !== null) parts.push(`stopped: ${state.crash}`);
  parts.push(worker === null ? 'no worker' : `worker with core ${coreVersion ?? '(loading)'}`);
  return parts.join('; ');
}

/** Sets up what does not belong to any view: pausing while hidden, and keeping what the machine wrote when the page goes. */
export function startEmulatorWatch(): void {
  playSettings.watch((settings) => {
    if (settings.fastLoading !== fastLoadingSent) sendFastLoading();
  });
  // Requirement PLAY-5: a hidden session pauses and goes silent, and goes
  // on when the user returns.
  document.addEventListener('visibilitychange', () => {
    const state = machineState.get();
    if (document.hidden) {
      // A hidden page may be ended without another word, on a tablet
      // especially: whatever was written goes into storage now.
      void flushDisks();
      if (state.phase === 'running' && playSettings.get().pauseWhenHidden) {
        pauseMachine('hidden');
        suspendSound(true);
      }
    } else if (state.phase === 'paused' && state.pausedBy === 'hidden') {
      suspendSound(false);
      resumeMachine();
    }
  });
  // The last chance on the way out. The page may be gone before the answer
  // arrives, which is why the worker does not wait for this to hand over.
  window.addEventListener('pagehide', () => void flushDisks());
  // What the machine wrote in the last moments may not be stored yet. The
  // browser asks before the page goes, in its own words.
  window.addEventListener('beforeunload', (event) => {
    if (!hasUnsavedDisks()) return;
    void flushDisks();
    event.preventDefault();
  });
}
