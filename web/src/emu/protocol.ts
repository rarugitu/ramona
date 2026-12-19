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
// pauses or is switched off, before an export, and whenever the page asks
// with `flush`.

import { STATUS_LEN } from '../core/machine-json.ts';
import type { ExportReport, InsertReport, MachineFacts } from '../core/machine-json.ts';
import type { SpeedSample } from './pacing.ts';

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
      /** Where the sound goes, or `null` to make none. */
      audio: MessagePort | null;
    }
  /** Turn the machine off. Disks stay in their drives. Answered by `stopped`. */
  | { type: 'stop' }
  | { type: 'pause' }
  | { type: 'resume' }
  | { type: 'reset' }
  | { type: 'power-cycle' }
  /** A key by its raw key code. */
  | { type: 'key'; raw: number; down: boolean }
  /** Joystick switches in controller port `port`: bit 0 up, 1 down, 2 left, 3 right, 4 fire. */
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
  /** About once a second while the machine runs, and once more when it pauses or stops. */
  | { type: 'speed'; sample: SpeedSample | null; frames: number; droppedFrames: number; picturesSkipped: number }
  | { type: 'inserted'; id: number; report: InsertReport; status: ArrayBuffer }
  /** Tracks the machine wrote to the disk that went in with `token`: a block of `disk-changes.ts`. Transferred. */
  | { type: 'changes'; drive: number; token: number; block: ArrayBuffer; status: ArrayBuffer }
  | { type: 'flushed'; id: number }
  | { type: 'exported'; id: number; report: ExportReport | null; data: ArrayBuffer | null; status: ArrayBuffer }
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
