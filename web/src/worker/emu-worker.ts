// The worker that runs the emulated machine, so that the interface stays
// responsive whatever the machine does (constraint A5 in PRD section 9).
//
// It owns the core and the machine, runs one field at a time at the pace
// `pacing.ts` sets, and hands pictures to the page and sound to the audio
// worklet. See `protocol.ts` for the messages.

import { CoreError, describeError } from '../core/core.ts';
import { MachineCore, type OfferedDisk } from '../core/machine-core.ts';
import { DRIVE_SLOTS, STATUS_LEN, statusClock, statusDriveWork, statusFrames, type MachineFacts } from '../core/machine-json.ts';
import type { RestoreAnswer, StateFailure } from '../core/state-json.ts';
import { AudioSeam } from '../emu/audio-seam.ts';
import { EARLY_MS, Pacer, SpareTime, SpeedMeter } from '../emu/pacing.ts';
import {
  AUDIO_CHUNK_VALUES,
  CHANGES_INTERVAL_MS,
  frameBufferLength,
  MAX_FRAME_BUFFERS,
  type FromWorker,
  type FromWorklet,
  type LoadedDisk,
  type SavedState,
  type ToWorker,
  type ToWorklet,
} from '../emu/protocol.ts';

declare const self: DedicatedWorkerGlobalScope;

/** The most counts the mouse moves per field and axis; see `Machine::move_mouse` in the core. */
const MOUSE_STEP_LIMIT = 127;

let core: MachineCore | null = null;
/** What the page asked for while the core was still loading, in order: each request gets its answer once it is there. */
let early: ToWorker[] = [];
let facts: MachineFacts | null = null;
let running = false;
/** A timer or a message is on its way that will call `tick`. */
let scheduled = false;
let timer: ReturnType<typeof setTimeout> | null = null;

const pacer = new Pacer();
const meter = new SpeedMeter();
const spare = new SpareTime();
const seam = new AudioSeam();
/** The option of the game, as the page has it: a loaded state carries a setting of its own, which does not count. */
let fastLoading = false;
let picturesSkipped = 0;
let framesAhead = 0;
/** When the page last heard how far the machine has got (`performance.now()`). */
let reportedAt = 0;

/** Picture buffers that are free to be filled. */
let frameBuffers: ArrayBuffer[] = [];
/** How many picture buffers exist, here and at the page. */
let frameBufferCount = 0;
let frameLength = 0;

let audioPort: MessagePort | null = null;
let audioBuffers: ArrayBuffer[] = [];

/**
 * The controls as the user holds them now: the keys that are down, by raw
 * code, and the switches and buttons of the two controller ports. A saved
 * state holds the controls of its own moment; after a load the machine is
 * given these again, so that nothing stays held that nobody holds.
 */
const keysDown = new Set<number>();
const joystickNow = [0, 0];
const mouseButtonsNow = [0, 0];

function forgetControls(): void {
  keysDown.clear();
  joystickNow.fill(0);
  mouseButtonsNow.fill(0);
}

/** After a load: lets go of the keys the state had down and the user does not hold, and sets the ports to what the user holds. */
function controlsAfterLoad(machine: MachineCore, stateKeys: readonly number[]): void {
  for (const raw of stateKeys) {
    if (!keysDown.has(raw)) machine.key(raw, false);
  }
  joystickNow.forEach((bits, port) => {
    const buttons = mouseButtonsNow[port] ?? 0;
    machine.joystick(port, bits);
    machine.mouseButtons(port, buttons);
    // The fire button and the left mouse button are one line of the port:
    // what is said last about it holds. One device is in a port at a time.
    if (bits !== 0) machine.joystick(port, bits);
  });
}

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
  reportedAt = performance.now();
  post({ type: 'speed', sample, frames, droppedFrames: pacer.droppedFrames, picturesSkipped, framesAhead });
}

/** Hands the samples of the last field to the worklet, or throws them away if nobody listens. */
function sendAudio(machine: MachineCore): void {
  const samples = machine.audio();
  if (audioPort !== null && facts !== null && samples.length > 0 && samples.length <= AUDIO_CHUNK_VALUES) {
    const buffer = audioBuffers.pop() ?? new ArrayBuffer(AUDIO_CHUNK_VALUES * 2);
    new Int16Array(buffer).set(samples);
    seam.join(new Int16Array(buffer, 0, samples.length), facts.audioRate);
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

/**
 * Runs one field. `shown`: it is one of those that make up real time, with
 * its picture, and its sound at a real machine's speed: faster, there is
 * none (decision D69). Otherwise it is run ahead while the machine loads:
 * nobody sees or hears it, and the next field is due when it was due before
 * (see `pacing.ts`).
 */
function runField(machine: MachineCore, clockHz: number, shown: boolean): void {
  applyMouse(machine);
  const clockBefore = statusClock(statusView(machine));
  const started = performance.now();
  // The core ends a field that has no end after the time of two long ones
  // and says so. The clock has moved on all the same, so the pace is right
  // and messages get their turn; the picture sent is the last complete one.
  machine.runFrame();
  const ended = performance.now();
  // The machine time this field covered, from the core's own clock: a long
  // field of an interlaced picture is one line longer than a short one.
  const emulatedMs = ((statusClock(statusView(machine)) - clockBefore) * 1000) / clockHz;
  if (shown) pacer.ran(emulatedMs);
  else framesAhead += 1;
  if (shown && pacer.factor === 1) {
    sendAudio(machine);
  } else {
    machine.clearAudio();
    seam.skipped();
  }
  watchDisks(machine, ended);
  if (shown) sendPicture(machine);
  spare.took(performance.now() - started);
  // Every field counts for the speed: while a machine loads faster, the number says by how much.
  const sample = meter.frame(ended, emulatedMs, ended - started);
  if (sample !== null) reportSpeed(sample, framesOf(machine));
}

/** Whether the machine may run ahead (requirement DISK-5) and there is time for a field before the next one is due. */
function canRunAhead(machine: MachineCore, wait: number): boolean {
  return fastLoading && spare.fits(wait) && machine.mayRunUnthrottled();
}

function tick(): void {
  if (!running || core === null || facts === null) return;
  try {
    const droppedBefore = pacer.droppedFrames;
    let ran = 0;
    for (; ran < pacer.mostInARow; ran += 1) {
      if (pacer.wait(performance.now()) > EARLY_MS) break;
      runField(core, facts.clockHz, true);
    }
    // One field ahead per turn: what the user does, a pause and a disk that
    // is changed get theirs in between.
    if (ran === 0 && canRunAhead(core, pacer.wait(performance.now()))) runField(core, facts.clockHz, false);
    // A stretch with dropped fields is not a measure of anything.
    if (pacer.droppedFrames !== droppedBefore) meter.restart();
    // A computer that cannot keep up drops fields again and again, so a
    // stretch never ends and the meter has nothing to say. The page still
    // hears how many fields have run and how many were lost: without a
    // speed, which it shows as being measured.
    if (performance.now() - reportedAt > 2 * meter.windowMs) reportSpeed(null, framesOf(core));
    const wait = pacer.wait(performance.now());
    schedule(canRunAhead(core, wait) ? 0 : wait);
  } catch (error) {
    crashed(error);
  }
}

function go(): void {
  if (running || core === null || facts === null) return;
  running = true;
  pacer.restart(performance.now());
  meter.restart();
  reportedAt = performance.now();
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

/** The state of the machine as it is now, with the picture of this moment if asked. */
function snapshot(machine: MachineCore, withPicture: boolean): { saved: SavedState | null; failure: StateFailure | null } {
  const { answer, data } = machine.saveState();
  if (!answer.ok) return { saved: null, failure: answer };
  if (data === null || facts === null) {
    return { saved: null, failure: { error: 'no-machine', message: 'no machine is on', drive: null, needed: null, given: null, found: null } };
  }
  // The last complete field, which is also what the state itself holds.
  const picture = withPicture ? machine.frame().slice().buffer : null;
  return { saved: { info: answer.info, data: data.buffer, picture, width: facts.frameWidth, height: facts.frameHeight, keys: [...keysDown] }, failure: null };
}

function savedTransfers(saved: SavedState | null): Transferable[] {
  if (saved === null) return [];
  return saved.picture === null ? [saved.data] : [saved.data, saved.picture];
}

/** Loads a state, all or nothing; see `protocol.ts`. */
function loadState(machine: MachineCore, message: Extract<ToWorker, { type: 'load-state' }>): void {
  // What was written until now belongs to the disks as the page has them.
  handOverAll(machine);
  const wasOn = facts !== null;
  const before = message.keep && wasOn ? snapshot(machine, true).saved : null;
  const offered: OfferedDisk[] = message.disks.map((disk) => ({
    drive: disk.drive,
    name: disk.name,
    image: new Uint8Array(disk.image),
    writeProtected: disk.writeProtected,
  }));
  const state = new Uint8Array(message.state);
  // Into the machine that is on, if it is the state's machine. Otherwise a
  // machine is built for the state, if the page gave the ROM for it.
  let answer: RestoreAnswer | null = wasOn || message.rom === null ? machine.loadState(state, null, message.audioRate, offered) : null;
  const otherMachine = answer !== null && !answer.ok && (answer.error === 'wrong-configuration' || answer.error === 'wrong-rom');
  if (message.rom !== null && (answer === null || otherMachine)) {
    answer = machine.loadState(state, new Uint8Array(message.rom), message.audioRate, offered);
  }
  if (answer === null || !answer.ok) {
    message.audio?.close();
    const failure: StateFailure = answer ?? { error: 'no-machine', message: 'no machine is on', drive: null, needed: null, given: null, found: null };
    post({ type: 'state-loaded', id: message.id, loaded: null, failure, status: statusCopy(machine) });
    return;
  }

  if (answer.built) {
    halt();
    // A machine that was on keeps the place its sound goes to.
    if (!wasOn) {
      setAudioPort(message.audio);
      seam.restart();
    } else message.audio?.close();
  } else {
    message.audio?.close();
  }
  facts = answer.facts;
  const length = frameBufferLength(facts);
  if (answer.built || length !== frameLength) {
    frameLength = length;
    frameBuffers = [];
    frameBufferCount = 0;
  }
  for (const pending of mouse) pending.dx = pending.dy = 0;
  controlsAfterLoad(machine, message.keys);
  // The state carries the setting of its own moment; the game's option counts.
  machine.fastLoading(fastLoading);
  // The clock went on while the state lay in storage.
  machine.hostTime(new Date());

  const disks: (LoadedDisk | null)[] = [];
  const transfer: Transferable[] = savedTransfers(before);
  for (let drive = 0; drive < DRIVE_SLOTS; drive += 1) {
    const restored = answer.disks[drive] ?? null;
    const given = message.disks.find((disk) => disk.drive === drive);
    writtenSince[drive] = null;
    if (restored === null || given === undefined) {
      diskTokens[drive] = null;
      disks.push(null);
      continue;
    }
    diskTokens[drive] = given.token;
    // Everything the state carries for this disk: the page stores exactly this.
    const block = machine.collectAllChanges(drive)?.buffer ?? null;
    if (block !== null) transfer.push(block);
    disks.push({ token: given.token, name: restored.name, writeProtected: restored.writeProtected, block });
  }
  post(
    { type: 'state-loaded', id: message.id, loaded: { built: answer.built, facts, disks, before }, failure: null, status: statusCopy(machine) },
    transfer,
  );
  if (answer.built) go();
  // A paused machine shows the picture of the state it holds now.
  else if (!running) sendPicture(machine);
}

async function load(coreUrl: string): Promise<void> {
  try {
    const response = await fetch(coreUrl, { credentials: 'omit' });
    if (!response.ok) throw new Error(`The core could not be fetched (status ${response.status}).`);
    // Compiled from the bytes, not while streaming: see `core-loader.ts`.
    core = await MachineCore.load(await response.arrayBuffer());
    post({ type: 'ready', version: core.version() });
  } catch (error) {
    // The page ends this worker, and answers what it still waited for itself.
    post({ type: 'load-failed', reason: describeError(error) });
    return;
  }
  const waiting = early;
  early = [];
  for (const message of waiting) take(message);
}

function handle(message: ToWorker): void {
  if (message.type === 'load') {
    void load(message.coreUrl);
    return;
  }
  if (core === null) {
    early.push(message);
    return;
  }
  const machine = core;
  switch (message.type) {
    case 'start': {
      halt();
      // Every machine starts at a real one's speed (decision D69).
      pacer.setFactor(1, performance.now());
      setAudioPort(message.audio);
      const result = machine.start(message.preset, new Uint8Array(message.rom), message.audioRate, message.drives, message.choice);
      if (!result.ok) {
        facts = null;
        post({ type: 'start-failed', error: result.error, message: result.message, status: statusCopy(machine) });
        return;
      }
      facts = result.facts;
      fastLoading = message.fastLoading;
      machine.fastLoading(fastLoading);
      machine.hostTime(new Date());
      seam.restart();
      frameLength = frameBufferLength(facts);
      frameBuffers = [];
      frameBufferCount = 0;
      picturesSkipped = 0;
      framesAhead = 0;
      for (const pending of mouse) pending.dx = pending.dy = 0;
      forgetControls();
      post({ type: 'started', facts, status: statusCopy(machine) });
      go();
      return;
    }
    case 'stop':
      halt();
      handOverAll(machine);
      machine.stop();
      // The next machine, started or loaded, runs at a real one's speed (decision D69).
      pacer.setFactor(1, performance.now());
      facts = null;
      forgetControls();
      setAudioPort(null);
      post({ type: 'stopped', status: statusCopy(machine) });
      return;
    case 'pause':
      halt();
      handOverAll(machine);
      post({ type: 'status', status: statusCopy(machine) });
      return;
    case 'resume':
      machine.hostTime(new Date());
      go();
      return;
    case 'reset':
      machine.reset();
      break;
    case 'power-cycle':
      machine.powerCycle();
      machine.hostTime(new Date());
      break;
    case 'speed-up':
      pacer.setFactor(message.factor, performance.now());
      // A stretch at two speeds is not a measure of either.
      meter.restart();
      return;
    case 'fast-loading':
      fastLoading = message.on;
      machine.fastLoading(message.on);
      break;
    case 'key':
      if (machine.key(message.raw, message.down)) {
        if (message.down) keysDown.add(message.raw);
        else keysDown.delete(message.raw);
      }
      return;
    case 'joystick':
      if (machine.joystick(message.port, message.bits) && message.port in joystickNow) joystickNow[message.port] = message.bits;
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
      if (machine.mouseButtons(message.port, message.bits) && message.port in mouseButtonsNow) mouseButtonsNow[message.port] = message.bits;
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
    case 'save-state': {
      // First to the page what was written: the state is saved on top of it.
      handOverAll(machine);
      const { saved, failure } = snapshot(machine, message.picture);
      post({ type: 'state-saved', id: message.id, saved, failure, status: statusCopy(machine) }, savedTransfers(saved));
      return;
    }
    case 'load-state':
      loadState(machine, message);
      return;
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

/**
 * The core had no memory for a file that came with a request. It goes on,
 * and so does the machine that is on: the request is answered with a
 * failure. Returns `false` for a request that brings no file.
 */
function refused(machine: MachineCore, message: ToWorker, error: CoreError): boolean {
  switch (message.type) {
    case 'start':
      facts = null;
      setAudioPort(null);
      post({ type: 'start-failed', error: error.kind, message: error.message, status: statusCopy(machine) });
      return true;
    case 'insert-image':
      post({
        type: 'inserted',
        id: message.id,
        report: { drive: message.drive, inserted: null, packing: null, images: [], skipped: [], replaced: false, error: error.kind },
        status: statusCopy(machine),
      });
      return true;
    case 'load-state': {
      message.audio?.close();
      const failure: StateFailure = { error: error.kind, message: error.message, drive: null, needed: null, given: null, found: null };
      post({ type: 'state-loaded', id: message.id, loaded: null, failure, status: statusCopy(machine) });
      return true;
    }
    default:
      return false;
  }
}

function take(message: ToWorker): void {
  try {
    handle(message);
  } catch (error) {
    if (core !== null && !core.stopped && error instanceof CoreError && error.kind === 'out-of-memory' && refused(core, message, error)) return;
    crashed(error);
  }
}

self.onmessage = (event: MessageEvent<ToWorker>) => take(event.data);
