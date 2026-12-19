// The page's side of the emulated machine: it starts the worker that runs
// the machine, sends it what the user does, and keeps what the views show.
//
// The worker is started the first time it is needed (a start, or a disk put
// into a drive) and then stays: the machine and its disks live in it. If the
// core stops, the worker is of no more use; it is ended, the views say what
// happened, and the next start makes a new one. Disks that were in the
// drives are gone then, with anything the machine had written to them.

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
import type { SpeedSample } from '../emu/pacing.ts';
import type { FromWorker, ToWorker } from '../emu/protocol.ts';
import { CORE_FILE, WORKER_FILE } from './build-info.ts';
import { Observable } from './dom.ts';
import { JOYSTICK_PORT, MOUSE_PORT } from './input-map.ts';
import { log } from './log.ts';
import { playSettings } from './play-settings.ts';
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
}

export interface DriveSlot {
  /** The name of the disk image in the drive, or `null`. */
  name: string | null;
  /** What became of the last file offered to this drive. */
  report: InsertReport | null;
  /** A file is being read. */
  busy: boolean;
  /** Why the last file could not even be handed to the core, or `null`. */
  problem: string | null;
}

const OFF: MachineState = { phase: 'off', pausedBy: null, facts: null, problem: null, crash: null };
const EMPTY_SLOT: DriveSlot = { name: null, report: null, busy: false, problem: null };

export const machineState = new Observable<MachineState>(OFF);
/** The lights and the drives. Changes only when something a person can see changes. */
export const machineStatus = new Observable<MachineStatus | null>(null);
export const speedState = new Observable<SpeedState | null>(null);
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

export interface ExportedDisk {
  report: ExportReport;
  data: ArrayBuffer;
}

function patch(change: Partial<MachineState>): void {
  machineState.set({ ...machineState.get(), ...change });
}

function patchSlot(drive: number, change: Partial<DriveSlot>): void {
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

/** The worker is gone: nothing that lived in it is left. */
function lost(reason: string): void {
  log('error', `The machine was lost: ${reason}`);
  worker?.terminate();
  worker = null;
  workerReady = null;
  for (const waiter of insertWaiters.values()) waiter(null);
  for (const waiter of exportWaiters.values()) waiter(null);
  insertWaiters.clear();
  exportWaiters.clear();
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
      patch({ phase: 'off', pausedBy: null, facts: null });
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
    const starting = startWorker();
    workerReady = starting;
    starting.catch(() => {
      if (workerReady !== starting) return;
      worker?.terminate();
      worker = null;
      workerReady = null;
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
 * `romSha1`. Call this from a click or a key press, so that sound may start.
 */
export async function startMachine(preset: string, romSha1: string, drives: number): Promise<void> {
  if (machineState.get().phase !== 'off') return;
  machineState.set({ ...OFF, phase: 'starting' });
  // First, and before anything is awaited: this is the user's gesture.
  prepareSound();
  try {
    const [ready, rom] = await Promise.all([ensureWorker(), romBytes(romSha1)]);
    if (rom === null) {
      patch({ phase: 'off', problem: { kind: 'rom-gone' } });
      return;
    }
    const audio = await connectSound();
    const image = rom.slice().buffer;
    const message: ToWorker = { type: 'start', preset, rom: image, audioRate: soundSampleRate(), drives, audio };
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
  if (isOn()) send({ type: 'stop' });
}

export function sendKey(raw: number, down: boolean): void {
  if (isOn()) send({ type: 'key', raw, down });
}

/** The joystick in port 2. */
export function sendJoystick(bits: number): void {
  if (isOn()) send({ type: 'joystick', port: JOYSTICK_PORT, bits });
}

/** The mouse in port 1 moved, in counts. */
export function sendMouseMove(dx: number, dy: number): void {
  if (machineState.get().phase === 'running') send({ type: 'mouse-move', port: MOUSE_PORT, dx, dy });
}

export function sendMouseButtons(bits: number): void {
  if (isOn()) send({ type: 'mouse-buttons', port: MOUSE_PORT, bits });
}

/**
 * Reads a file and puts the first disk image in it into a drive. Works
 * while the machine is off as well. The outcome is in `driveSlots`.
 */
export async function insertDisk(drive: number, file: File): Promise<void> {
  if (driveSlots.get()[drive]?.busy !== false) return;
  if (file.size > MAX_DISK_FILE) {
    patchSlot(drive, { report: null, problem: 'too-large' });
    return;
  }
  patchSlot(drive, { busy: true, problem: null });
  try {
    const data = await file.arrayBuffer();
    const ready = await ensureWorker();
    const id = nextRequest++;
    const answer = new Promise<InsertReport | null>((resolve) => insertWaiters.set(id, resolve));
    const message: ToWorker = { type: 'insert', id, drive, name: file.name, data, writeProtected: false };
    ready.postMessage(message, [data]);
    const report = await answer;
    // `null`: the worker was lost meanwhile, and the views say so already.
    if (report === null) return;
    // No file names in the log: see `log.ts`.
    log('info', `A file was offered to DF${drive}: ${report.error ?? 'a disk went in'}, ${report.skipped.length} left out.`);
    patchSlot(drive, { busy: false, report, problem: null, ...(report.inserted !== null ? { name: report.inserted } : {}) });
  } catch (error) {
    const reason = describeError(error);
    log('error', `A disk file could not be read: ${reason}`);
    patchSlot(drive, { busy: false, report: null, problem: reason });
  }
}

export function ejectDisk(drive: number): void {
  if (!send({ type: 'eject', drive })) return;
  patchSlot(drive, { name: null, report: null, problem: null });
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

/** Whether a disk in any drive holds something the machine wrote that is in no file yet. */
export function hasUnsavedDisks(): boolean {
  return machineStatus.get()?.drives.some((drive) => drive.unsaved) ?? false;
}

/** One line for the diagnostics text. No file names. */
export function describeMachine(): string {
  const state = machineState.get();
  const speed = speedState.get();
  const parts: string[] = [state.phase];
  if (state.facts !== null) parts.push(`${state.facts.preset}, ${state.facts.drives} drives, sound at ${state.facts.audioRate} Hz`);
  if (speed !== null) {
    parts.push(`${speed.frames} fields`, `${speed.droppedFrames} dropped`, `${speed.picturesSkipped} pictures skipped`);
    if (speed.sample !== null) {
      parts.push(
        `speed ${speed.sample.speedPercent.toFixed(1)} %`,
        `${speed.sample.frameMs.toFixed(2)} ms per field (at most ${speed.sample.frameMsMax.toFixed(2)} ms)`,
      );
    }
  }
  if (state.problem !== null) parts.push(`last start: ${state.problem.kind}`);
  if (state.crash !== null) parts.push(`stopped: ${state.crash}`);
  parts.push(worker === null ? 'no worker' : `worker with core ${coreVersion ?? '(loading)'}`);
  return parts.join('; ');
}

/** Sets up what does not belong to any view: pausing while hidden, and the warning before unsaved changes are lost. */
export function startEmulatorWatch(): void {
  // Requirement PLAY-5: a hidden session pauses and goes silent, and goes
  // on when the user returns.
  document.addEventListener('visibilitychange', () => {
    const state = machineState.get();
    if (document.hidden) {
      if (state.phase === 'running' && playSettings.get().pauseWhenHidden) {
        pauseMachine('hidden');
        suspendSound(true);
      }
    } else if (state.phase === 'paused' && state.pausedBy === 'hidden') {
      suspendSound(false);
      resumeMachine();
    }
  });
  // What the machine wrote to a disk is in memory only. The browser asks
  // before the page goes, in its own words.
  window.addEventListener('beforeunload', (event) => {
    if (hasUnsavedDisks()) event.preventDefault();
  });
}
