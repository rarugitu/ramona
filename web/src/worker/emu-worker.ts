// The worker that runs the emulated machine, so that the interface stays
// responsive whatever the machine does (constraint A5 in PRD section 9).
//
// It owns the core and the machine, runs one field at a time at the pace
// `pacing.ts` sets, and hands pictures to the page and sound to the audio
// worklet. See `protocol.ts` for the messages.

import { describeError } from '../core/core.ts';
import { MachineCore } from '../core/machine-core.ts';
import { DRIVE_SLOTS, STATUS_LEN, statusClock, statusDriveWork, statusFrames, type MachineFacts } from '../core/machine-json.ts';
import { EARLY_MS, MAX_FRAMES_PER_TICK, Pacer, SpeedMeter } from '../emu/pacing.ts';
import {
  AUDIO_CHUNK_VALUES,
  CHANGES_INTERVAL_MS,
  frameBufferLength,
  MAX_FRAME_BUFFERS,
  type FromWorker,
  type FromWorklet,
  type ToWorker,
  type ToWorklet,
} from '../emu/protocol.ts';

declare const self: DedicatedWorkerGlobalScope;

/** The most counts the mouse moves per field and axis; see `Machine::move_mouse` in the core. */
const MOUSE_STEP_LIMIT = 127;

let core: MachineCore | null = null;
let facts: MachineFacts | null = null;
let running = false;
/** A timer or a message is on its way that will call `tick`. */
let scheduled = false;
let timer: ReturnType<typeof setTimeout> | null = null;

const pacer = new Pacer();
const meter = new SpeedMeter();
let picturesSkipped = 0;

/** Picture buffers that are free to be filled. */
let frameBuffers: ArrayBuffer[] = [];
/** How many picture buffers exist, here and at the page. */
let frameBufferCount = 0;
let frameLength = 0;

let audioPort: MessagePort | null = null;
let audioBuffers: ArrayBuffer[] = [];

/** Mouse movement that has not reached the machine yet, per controller port. */
const mouse = [
  { dx: 0, dy: 0 },
  { dx: 0, dy: 0 },
];

/** The page's token for the disk in each drive, or `null`. */
const diskTokens: (number | null)[] = Array.from({ length: DRIVE_SLOTS }, () => null);
/** Since when the disk in each drive has held tracks the page does not have, or `null`. */
const writtenSince: (number | null)[] = Array.from({ length: DRIVE_SLOTS }, () => null);

function post(message: FromWorker, transfer: Transferable[] = []): void {
  self.postMessage(message, transfer);
}

function statusCopy(machine: MachineCore): ArrayBuffer {
  return machine.status().slice().buffer;
}

/** Hands the page the tracks that were written to the disk in a drive since the last time. */
function handOver(machine: MachineCore, drive: number): void {
  writtenSince[drive] = null;
  const token = diskTokens[drive];
  if (token === null || token === undefined) return;
  const block = machine.collectChanges(drive);
  if (block === null) return;
  post({ type: 'changes', drive, token, block: block.buffer, status: statusCopy(machine) }, [block.buffer]);
}

function handOverAll(machine: MachineCore): void {
  for (let drive = 0; drive < DRIVE_SLOTS; drive += 1) handOver(machine, drive);
}

/**
 * After a field: hands written tracks over once the drive's motor has
 * stopped, which is when a save is complete, and otherwise about once a
 * second, so that little is lost if the page is closed or the core stops.
 */
function watchDisks(machine: MachineCore, now: number): void {
  const status = machine.status();
  let due = 0;
  for (let drive = 0; drive < DRIVE_SLOTS; drive += 1) {
    const work = statusDriveWork(status, drive);
    if (!work.unsaved) {
      writtenSince[drive] = null;
      continue;
    }
    const since = (writtenSince[drive] ??= now);
    if (!work.motor || now - since >= CHANGES_INTERVAL_MS) due |= 1 << drive;
  }
  // Only now: handing over calls the core, which makes `status` worthless.
  for (let drive = 0; drive < DRIVE_SLOTS; drive += 1) {
    if ((due & (1 << drive)) !== 0) handOver(machine, drive);
  }
}

// A message to itself is the quickest way to give other messages their turn:
// a timer of zero milliseconds is held back by browsers once timers nest.
const turn = new MessageChannel();
turn.port1.onmessage = () => {
  scheduled = false;
  tick();
};

function schedule(wait: number): void {
  if (scheduled || !running) return;
  scheduled = true;
  if (wait <= EARLY_MS) {
    turn.port2.postMessage(null);
  } else {
    timer = setTimeout(() => {
      timer = null;
      scheduled = false;
      tick();
    }, wait - EARLY_MS);
  }
}

function unschedule(): void {
  if (timer !== null) clearTimeout(timer);
  timer = null;
  // A message to itself that is already on its way finds `running` false.
  scheduled = false;
}

function reportSpeed(sample: ReturnType<SpeedMeter['frame']>, frames: number): void {
  post({ type: 'speed', sample, frames, droppedFrames: pacer.droppedFrames, picturesSkipped });
}

/** Hands the samples of the last field to the worklet, or throws them away if nobody listens. */
function sendAudio(machine: MachineCore): void {
  const samples = machine.audio();
  if (audioPort !== null && samples.length > 0 && samples.length <= AUDIO_CHUNK_VALUES) {
    const buffer = audioBuffers.pop() ?? new ArrayBuffer(AUDIO_CHUNK_VALUES * 2);
    new Int16Array(buffer).set(samples);
    const message: ToWorklet = { type: 'samples', samples: buffer, values: samples.length };
    audioPort.postMessage(message, [buffer]);
  }
  machine.clearAudio();
}

/** Copies the picture and the status block into a buffer and hands it to the page. */
function sendPicture(machine: MachineCore): void {
  let buffer = frameBuffers.pop();
  if (buffer === undefined) {
    if (frameBufferCount >= MAX_FRAME_BUFFERS) {
      // The page is not handing buffers back: it has no use for pictures now.
      picturesSkipped += 1;
      return;
    }
    buffer = new ArrayBuffer(frameLength);
    frameBufferCount += 1;
  }
  const bytes = new Uint8Array(buffer);
  // Each view of the core's memory is used at once, before the next call.
  bytes.set(machine.status(), frameLength - STATUS_LEN);
  bytes.set(machine.frame(), 0);
  post({ type: 'frame', buffer }, [buffer]);
}

function applyMouse(machine: MachineCore): void {
  mouse.forEach((pending, port) => {
    const dx = Math.max(-MOUSE_STEP_LIMIT, Math.min(MOUSE_STEP_LIMIT, Math.trunc(pending.dx)));
    const dy = Math.max(-MOUSE_STEP_LIMIT, Math.min(MOUSE_STEP_LIMIT, Math.trunc(pending.dy)));
    if (dx === 0 && dy === 0) return;
    machine.mouseMove(port, dx, dy);
    // Fractions and what did not fit stay for the next field, but no more
    // than one further field's worth: a pointer must not go on moving long
    // after the hand has stopped.
    pending.dx = Math.max(-MOUSE_STEP_LIMIT, Math.min(MOUSE_STEP_LIMIT, pending.dx - dx));
    pending.dy = Math.max(-MOUSE_STEP_LIMIT, Math.min(MOUSE_STEP_LIMIT, pending.dy - dy));
  });
}

function statusView(machine: MachineCore): DataView {
  const status = machine.status();
  return new DataView(status.buffer, status.byteOffset, status.byteLength);
}

function framesOf(machine: MachineCore): number {
  return statusFrames(statusView(machine));
}

function runField(machine: MachineCore, clockHz: number): void {
  applyMouse(machine);
  const clockBefore = statusClock(statusView(machine));
  const started = performance.now();
  machine.runFrame();
  const ended = performance.now();
  // The machine time this field covered, from the core's own clock: a long
  // field of an interlaced picture is one line longer than a short one.
  const emulatedMs = ((statusClock(statusView(machine)) - clockBefore) * 1000) / clockHz;
  pacer.ran(emulatedMs);
  sendAudio(machine);
  watchDisks(machine, ended);
  sendPicture(machine);
  const sample = meter.frame(ended, emulatedMs, ended - started);
  if (sample !== null) reportSpeed(sample, framesOf(machine));
}

function tick(): void {
  if (!running || core === null || facts === null) return;
  try {
    const droppedBefore = pacer.droppedFrames;
    for (let ran = 0; ran < MAX_FRAMES_PER_TICK; ran += 1) {
      if (pacer.wait(performance.now()) > EARLY_MS) break;
      runField(core, facts.clockHz);
    }
    // A stretch with dropped fields is not a measure of anything.
    if (pacer.droppedFrames !== droppedBefore) meter.restart();
    schedule(pacer.wait(performance.now()));
  } catch (error) {
    crashed(error);
  }
}

function go(): void {
  if (running || core === null || facts === null) return;
  running = true;
  pacer.restart(performance.now());
  meter.restart();
  schedule(0);
}

function halt(): void {
  if (!running) return;
  running = false;
  unschedule();
  if (core !== null && !core.stopped) reportSpeed(null, framesOf(core));
}

function crashed(error: unknown): void {
  running = false;
  unschedule();
  post({ type: 'crashed', reason: describeError(error) });
}

function setAudioPort(port: MessagePort | null): void {
  audioPort?.close();
  audioPort = port;
  audioBuffers = [];
  if (port === null) return;
  port.onmessage = (event: MessageEvent<FromWorklet>) => {
    if (event.data.type === 'recycle' && audioBuffers.length < 8) audioBuffers.push(event.data.samples);
  };
}

async function load(coreUrl: string): Promise<void> {
  try {
    const response = await fetch(coreUrl, { credentials: 'omit' });
    if (!response.ok) throw new Error(`The core could not be fetched (status ${response.status}).`);
    // Compiled from the bytes, not while streaming: see `core-loader.ts`.
    core = await MachineCore.load(await response.arrayBuffer());
    post({ type: 'ready', version: core.version() });
  } catch (error) {
    post({ type: 'load-failed', reason: describeError(error) });
  }
}

function handle(message: ToWorker): void {
  if (message.type === 'load') {
    void load(message.coreUrl);
    return;
  }
  if (core === null) return;
  const machine = core;
  switch (message.type) {
    case 'start': {
      halt();
      setAudioPort(message.audio);
      const result = machine.start(message.preset, new Uint8Array(message.rom), message.audioRate, message.drives);
      if (!result.ok) {
        facts = null;
        post({ type: 'start-failed', error: result.error, message: result.message, status: statusCopy(machine) });
        return;
      }
      facts = result.facts;
      frameLength = frameBufferLength(facts);
      frameBuffers = [];
      frameBufferCount = 0;
      picturesSkipped = 0;
      for (const pending of mouse) pending.dx = pending.dy = 0;
      post({ type: 'started', facts, status: statusCopy(machine) });
      go();
      return;
    }
    case 'stop':
      halt();
      handOverAll(machine);
      machine.stop();
      facts = null;
      setAudioPort(null);
      post({ type: 'stopped', status: statusCopy(machine) });
      return;
    case 'pause':
      halt();
      handOverAll(machine);
      post({ type: 'status', status: statusCopy(machine) });
      return;
    case 'resume':
      go();
      return;
    case 'reset':
      machine.reset();
      break;
    case 'power-cycle':
      machine.powerCycle();
      break;
    case 'key':
      machine.key(message.raw, message.down);
      return;
    case 'joystick':
      machine.joystick(message.port, message.bits);
      return;
    case 'mouse-move': {
      const pending = mouse[message.port];
      if (pending !== undefined) {
        pending.dx += message.dx;
        pending.dy += message.dy;
      }
      return;
    }
    case 'mouse-buttons':
      machine.mouseButtons(message.port, message.bits);
      return;
    case 'insert-image': {
      // The disk that is in the drive goes: what was written to it first.
      handOver(machine, message.drive);
      const report = machine.insertImage(
        message.drive,
        message.name,
        new Uint8Array(message.image),
        new Uint8Array(message.changes),
        message.writeProtected,
      );
      if (report.inserted !== null) diskTokens[message.drive] = message.token;
      post({ type: 'inserted', id: message.id, report, status: statusCopy(machine) });
      return;
    }
    case 'eject':
      handOver(machine, message.drive);
      machine.ejectDisk(message.drive);
      diskTokens[message.drive] = null;
      break;
    case 'flush':
      handOverAll(machine);
      post({ type: 'flushed', id: message.id });
      return;
    case 'write-protect':
      machine.writeProtect(message.drive, message.on);
      break;
    case 'export': {
      // First to the page what was written: the export counts it as saved.
      handOver(machine, message.drive);
      const exported = machine.exportDisk(message.drive);
      const data = exported?.data.buffer ?? null;
      post(
        { type: 'exported', id: message.id, report: exported?.report ?? null, data, status: statusCopy(machine) },
        data === null ? [] : [data],
      );
      return;
    }
    case 'recycle':
      // A buffer from before the last start has another size, or belongs to nobody.
      if (message.buffer.byteLength === frameLength && frameBuffers.length < MAX_FRAME_BUFFERS) {
        frameBuffers.push(message.buffer);
      }
      return;
    case 'provoke-stop':
      machine.provokeStop();
      return;
  }
  // While pictures are coming, the status travels with them.
  if (!running) post({ type: 'status', status: statusCopy(machine) });
}

self.onmessage = (event: MessageEvent<ToWorker>) => {
  try {
    handle(event.data);
  } catch (error) {
    crashed(error);
  }
};
