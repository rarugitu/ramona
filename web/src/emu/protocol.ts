// The messages between the page and the worker that runs the emulated
// machine, and between that worker and the audio worklet.
//
// # Who owns what
//
// The worker owns the core and the machine. The page owns the picture, the
// sound output and everything the user touches. Nothing is shared: bytes
// move by transfer, which hands a buffer over without copying it.
//
// # Pictures
//
// After every field the worker copies the frame buffer and the status block
// out of the core into one buffer of `frameBufferLength` bytes (the picture
// first, the status block behind it) and transfers it to the page. The page
// keeps the newest two (it weaves the two fields of an interlaced picture)
// and transfers older ones back with `recycle`, so that after the first few
// fields no buffer is allocated any more. If the page does not hand buffers
// back, the worker stops sending pictures after `MAX_FRAME_BUFFERS`; the
// machine runs on.
//
// # Sound
//
// The samples of a field go straight from the worker to the audio worklet,
// through a channel of their own, so that a busy page cannot make the sound
// stutter. The worklet transfers the buffers back in the same way.
//
// # Fast loading
//
// With the option on, the worker runs fields in the time that is left until
// the next picture is due, for as long as the core says that the machine is
// loading. Those fields make no picture and no sound: the page still gets
// one picture per field of real time, and the worklet one field's worth of
// samples. What the machine writes is handed over as always.
//
// # Disks
//
// The page keeps the disks: the imported images and what machines wrote to
// them (requirement DISK-3). A disk goes to the worker as its plain image
// with the changes stored for it, and with a `token`, a number the page
// makes up for this one insertion. What the machine writes comes back as
// `changes` messages that carry the token, so that the page knows which disk
// they belong to even when the drive holds another one by then.
//
// The worker hands changes over early and often, because a page can be
// closed at any moment and a worker cannot store anything by itself: as
// soon as the drive's motor stops after a write, about once a second while
// it keeps running, and before a disk leaves its drive, before the machine
// pauses or is switched off, before an export, before a state is saved or
// loaded, and whenever the page asks with `flush`.
//
// # Saved states
//
// A state is everything that makes the machine go on as it does, without
// the ROM and without the images its disks were made from: those it names,
// and the page, which keeps them, gives them again for a load. The worker
// answers a save with the state and with the picture of that moment.
//
// A load is all or nothing. Before it, the worker hands over what was
// written, and, if asked, saves the machine as it is, so that the load can
// be undone. After it, the tracks the state carries are the truth for the
// disks in the drives: the answer brings every track that differs from the
// disk's image, for the page to bring its stored changes in line
// (`../app/saves.ts` says how).

import { STATUS_LEN } from '../core/machine-json.ts';
import type { ExportReport, InsertReport, MachineFacts } from '../core/machine-json.ts';
import type { StartChoice } from '../core/machine-core.ts';
import type { StateFailure, StateInfo } from '../core/state-json.ts';
import type { SpeedFactor, SpeedSample } from './pacing.ts';

/** The most picture buffers in circulation. */
export const MAX_FRAME_BUFFERS = 4;

/** The length of a picture buffer: the frame, then the status block. */
export function frameBufferLength(facts: Pick<MachineFacts, 'frameWidth' | 'frameHeight'>): number {
  return facts.frameWidth * facts.frameHeight * 4 + STATUS_LEN;
}

/** How long a disk may hold written tracks that the page does not have yet, while the drive's motor keeps running. */
export const CHANGES_INTERVAL_MS = 1000;

/** How many 16-bit values a sound buffer holds: more than the samples of two fields at 192,000 Hz. */
export const AUDIO_CHUNK_VALUES = 16_384;

/** The image of a disk that a saved state names, for a load. */
export interface LoadDisk {
  drive: number;
  /** The number the page made up for this insertion; see "Disks" above. */
  token: number;
  /** The name the drive shows afterwards. */
  name: string;
  /** The plain image as it was imported. Transferred. */
  image: ArrayBuffer;
  writeProtected: boolean;
}

/** A state as the worker saved it. */
export interface SavedState {
  info: StateInfo;
  /** The state. Transferred. */
  data: ArrayBuffer;
  /** The picture of that moment: one field, rows of pixels of four bytes (red, green, blue, alpha), or `null`. Transferred. */
  picture: ArrayBuffer | null;
  width: number;
  height: number;
  /** The raw codes of the keys that were down in the machine at that moment. */
  keys: number[];
}

/** A disk in a drive after a load. */
export interface LoadedDisk {
  token: number;
  name: string;
  writeProtected: boolean;
  /** Every track that differs from the disk's image, as a block of `disk-changes.ts`, or `null` if none does. Transferred. */
  block: ArrayBuffer | null;
}

/** What a load did. */
export interface LoadedState {
  /** A machine was built for the state, and runs; `false`: the state went into the machine that was on, which runs or pauses as before. */
  built: boolean;
  facts: MachineFacts;
  /** One entry per drive, DF0 first; `null` for an empty drive. */
  disks: (LoadedDisk | null)[];
  /** The machine as it was just before the load, if that was asked for and a machine was on. */
  before: SavedState | null;
}

/** From the page to the worker. */
export type ToWorker =
  /** Fetch the core from this address and start it. Answered by `ready` or `load-failed`. */
  | { type: 'load'; coreUrl: string }
  /** Build a machine and run it. `rom` is transferred. Answered by `started` or `start-failed`. */
  | {
      type: 'start';
      preset: string;
      rom: ArrayBuffer;
      audioRate: number;
      drives: number;
      /** Memory and television standard, as far as they are chosen. */
      choice: StartChoice;
      /** Where the sound goes, or `null` to make none. */
      audio: MessagePort | null;
      fastLoading: boolean;
    }
  /** Turn the machine off. Disks stay in their drives. Answered by `stopped`. */
  | { type: 'stop' }
  | { type: 'pause' }
  | { type: 'resume' }
  | { type: 'reset' }
  | { type: 'power-cycle' }
  /** Fast loading on or off (requirement DISK-5), from now on and after every load of a state. */
  | { type: 'fast-loading'; on: boolean }
  /**
   * The machine at 1, 2 or 4 times its speed (decision D69), until the next
   * message of this kind or the next start, which is at 1. Above 1 it makes
   * no sound.
   */
  | { type: 'speed-up'; factor: SpeedFactor }
  /** A key by its raw key code. */
  | { type: 'key'; raw: number; down: boolean }
  /** Joystick switches in controller port `port`: bit 0 up, 1 down, 2 left, 3 right, 4 fire, 5 the second fire button. */
  | { type: 'joystick'; port: number; bits: number }
  /** Mouse movement in counts, fractions allowed: they add up in the worker. */
  | { type: 'mouse-move'; port: number; dx: number; dy: number }
  /** Mouse buttons: bit 0 left, 1 right, 2 middle. */
  | { type: 'mouse-buttons'; port: number; bits: number }
  /**
   * Put a disk into a drive: its plain image and the changes stored for it,
   * as a block of `disk-changes.ts`. Both are transferred. What was written
   * to a disk that is in the drive is handed over first. Answered by
   * `inserted` with the same `id`.
   */
  | {
      type: 'insert-image';
      id: number;
      drive: number;
      token: number;
      name: string;
      image: ArrayBuffer;
      changes: ArrayBuffer;
      writeProtected: boolean;
    }
  /** Take the disk out. What was written to it is handed over first. */
  | { type: 'eject'; drive: number }
  /** Hand over what was written to the disks in all drives, now. Answered by `flushed` with the same `id`, after the `changes`. */
  | { type: 'flush'; id: number }
  | { type: 'write-protect'; drive: number; on: boolean }
  /** Make a disk image of a drive's disk as it is now. Answered by `exported` with the same `id`. */
  | { type: 'export'; id: number; drive: number }
  /**
   * Save the state of the running machine. What was written to its disks
   * is handed over first. Answered by `state-saved` with the same `id`.
   */
  | { type: 'save-state'; id: number; picture: boolean }
  /**
   * Load a state. `state` and `rom` are transferred. The state goes into
   * the machine that is on if it is the state's machine; otherwise, and if
   * `rom` is given, a machine is built for it on that ROM, with `audioRate`
   * samples per second and, if no machine was on, `audio` as the place for
   * its sound. With `keep`, a machine that is on is saved first. Answered
   * by `state-loaded` with the same `id`.
   */
  | {
      type: 'load-state';
      id: number;
      state: ArrayBuffer;
      rom: ArrayBuffer | null;
      audioRate: number;
      audio: MessagePort | null;
      disks: LoadDisk[];
      keep: boolean;
      /**
       * The keys that were down when the state was saved. After the load
       * the worker lets go of those the user does not hold now, and sets
       * the controller ports to what the user holds now.
       */
      keys: number[];
    }
  /** A picture buffer the page has no more use for. Transferred. */
  | { type: 'recycle'; buffer: ArrayBuffer }
  /** Makes the core stop on purpose. For tests of what the app does then; nothing in the interface sends it. */
  | { type: 'provoke-stop' };

/** Why the worker has nothing running. */
export type StartFailureKind =
  /** The core refused: `unknown-preset`, `not-available`, `rom-size` or `config`, with its sentence. */
  'refused';

/** From the worker to the page. */
export type FromWorker =
  | { type: 'ready'; version: string }
  | { type: 'load-failed'; reason: string }
  | { type: 'started'; facts: MachineFacts; status: ArrayBuffer }
  | { type: 'start-failed'; error: string; message: string; status: ArrayBuffer }
  | { type: 'stopped'; status: ArrayBuffer }
  /** A field: the picture and, behind it, the status block. Transferred. */
  | { type: 'frame'; buffer: ArrayBuffer }
  /** The status block after something changed while no pictures are coming: paused, or off. */
  | { type: 'status'; status: ArrayBuffer }
  /**
   * About once a second while the machine runs, and once more when it pauses or stops.
   * `sample` is null then, and also every two seconds while the computer cannot keep up,
   * when no stretch is long enough to measure. `framesAhead`: those of `frames` that were
   * run ahead of real time, while the machine loaded.
   */
  | { type: 'speed'; sample: SpeedSample | null; frames: number; droppedFrames: number; picturesSkipped: number; framesAhead: number }
  | { type: 'inserted'; id: number; report: InsertReport; status: ArrayBuffer }
  /** Tracks the machine wrote to the disk that went in with `token`: a block of `disk-changes.ts`. Transferred. */
  | { type: 'changes'; drive: number; token: number; block: ArrayBuffer; status: ArrayBuffer }
  | { type: 'flushed'; id: number }
  | { type: 'exported'; id: number; report: ExportReport | null; data: ArrayBuffer | null; status: ArrayBuffer }
  /** Exactly one of `saved` and `failure` is set. */
  | { type: 'state-saved'; id: number; saved: SavedState | null; failure: StateFailure | null; status: ArrayBuffer }
  /** Exactly one of `loaded` and `failure` is set. After a failure the machine and its disks are as they were. */
  | { type: 'state-loaded'; id: number; loaded: LoadedState | null; failure: StateFailure | null; status: ArrayBuffer }
  /** The core stopped (a panic) or the worker failed. The worker is of no more use. */
  | { type: 'crashed'; reason: string };

/** From the worker to the audio worklet, on their own channel. */
export type ToWorklet =
  /** `values` 16-bit numbers at the start of `samples`: interleaved left, right. Transferred. */
  { type: 'samples'; samples: ArrayBuffer; values: number };

/** From the audio worklet to the worker, on their own channel. */
export type FromWorklet =
  /** A sound buffer the worklet has played. Transferred. */
  { type: 'recycle'; samples: ArrayBuffer };

/** From the page to the audio worklet, on the node's port. */
export type PageToWorklet =
  /** The channel on which the worker sends sound from now on. It replaces an earlier one; the ring is emptied. */
  { type: 'source'; port: MessagePort };

/** From the audio worklet to the page, about twice a second. */
export interface WorkletReport {
  type: 'report';
  /** Stereo samples waiting to be played. */
  level: number;
  received: number;
  played: number;
  underruns: number;
  dropped: number;
  repeated: number;
  jumps: number;
}

/** The name under which the worklet registers its processor. */
export const WORKLET_PROCESSOR = 'ramona-audio';
