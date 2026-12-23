// Reading what the core says about the machine: the JSON documents of a
// start, of a disk that was offered and of an export, the table of keys, and
// the status block. The other side is `crates/ramona-wasm/src/session.rs`.

import { CoreFormatError, isRecord, parseJson, readNames, readSize, readString, readVideo, type VideoStandard } from './rom-json.ts';

/** What the shell needs to know about a machine that has started. */
export interface MachineFacts {
  preset: string;
  /** Pixels per row of the frame buffer. */
  frameWidth: number;
  /** Rows of the frame buffer: the raster lines of one field. */
  frameHeight: number;
  /** Audio samples per second. */
  audioRate: number;
  drives: number;
  /** Clock periods of the processor per second. */
  clockHz: number;
  video: VideoStandard;
  /** Bytes of chip memory. */
  chipMemory: number;
  /** Bytes of slow memory. */
  slowMemory: number;
}

/** Reads the facts of a machine out of the answer to a start or to a load. */
export function readFacts(value: Record<string, unknown>): MachineFacts {
  return {
    preset: readString(value, 'preset'),
    frameWidth: readSize(value, 'frame_width'),
    frameHeight: readSize(value, 'frame_height'),
    audioRate: readSize(value, 'audio_rate'),
    drives: readSize(value, 'drives'),
    clockHz: readSize(value, 'clock_hz'),
    video: readVideo(value, 'video'),
    chipMemory: readSize(value, 'chip_memory'),
    slowMemory: readSize(value, 'slow_memory'),
  };
}

/** Why a machine did not start, in the core's words. */
export interface StartFailure {
  /** `unknown-preset`, `not-available`, `rom-size` or `config`. */
  error: string;
  message: string;
}

export type StartResult = { ok: true; facts: MachineFacts } | ({ ok: false } & StartFailure);

/** Reads the answer of `ramona_machine_start`. */
export function parseStart(json: string): StartResult {
  const value = parseJson(json);
  if (!isRecord(value)) throw new CoreFormatError('the answer to a start is not an object');
  if (value['ok'] !== true) {
    return { ok: false, error: readString(value, 'error'), message: readString(value, 'message') };
  }
  return { ok: true, facts: readFacts(value) };
}

/** Something that was left out when a disk file was read, with the core's reason in one sentence. */
export interface SkippedFile {
  name: string;
  reason: string;
}

/** What became of a file that was offered as a disk. */
export interface InsertReport {
  drive: number;
  /** The name of the image that went into the drive, or `null` if none did. */
  inserted: string | null;
  /** How that image was packed: `plain`, `gzip` or `zip`. */
  packing: string | null;
  /** Every disk image found in the file; the first is the one that was inserted. */
  images: string[];
  skipped: SkippedFile[];
  /** A disk was in the drive and has been taken out. */
  replaced: boolean;
  /** `null`, `no-image`, `no-drive` or `bad-changes` from the core, or `out-of-memory` if the core had no memory for the disk. */
  error: string | null;
}

function readOptionalString(record: Record<string, unknown>, key: string): string | null {
  return record[key] === null ? null : readString(record, key);
}

/** Reads the answer of `ramona_disk_insert`. */
export function parseInsert(json: string): InsertReport {
  const value = parseJson(json);
  if (!isRecord(value)) throw new CoreFormatError('the answer to an inserted disk is not an object');
  const skipped = value['skipped'];
  if (!Array.isArray(skipped)) throw new CoreFormatError('"skipped" is not a list');
  return {
    drive: readSize(value, 'drive'),
    inserted: readOptionalString(value, 'inserted'),
    packing: readOptionalString(value, 'packing'),
    images: readNames(value, 'images'),
    skipped: skipped.map((item: unknown): SkippedFile => {
      if (!isRecord(item)) throw new CoreFormatError('a skipped file is not an object');
      return { name: readString(item, 'name'), reason: readString(item, 'reason') };
    }),
    replaced: value['replaced'] === true,
    error: readOptionalString(value, 'error'),
  };
}

/** What an export made. Track numbers are 0 to 159: twice the cylinder, plus the side. */
export interface ExportReport {
  drive: number;
  name: string;
  size: number;
  /** The written tracks that are in the image. */
  saved: number[];
  /** The written tracks that are not standard tracks, and therefore not in the image. */
  nonStandard: number[];
}

function readTracks(record: Record<string, unknown>, key: string): number[] {
  const value = record[key];
  if (!Array.isArray(value) || !value.every((track): track is number => Number.isSafeInteger(track))) {
    throw new CoreFormatError(`"${key}" is not a list of tracks`);
  }
  return [...value];
}

/** Reads the answer of `ramona_disk_export`: the report, or `null` if the drive is empty. */
export function parseExport(json: string): ExportReport | null {
  const value = parseJson(json);
  if (!isRecord(value)) throw new CoreFormatError('the answer to an export is not an object');
  if (value['ok'] !== true) return null;
  return {
    drive: readSize(value, 'drive'),
    name: readString(value, 'name'),
    size: readSize(value, 'size'),
    saved: readTracks(value, 'saved'),
    nonStandard: readTracks(value, 'non_standard'),
  };
}

/** One key of the Amiga keyboard. */
export interface KeyInfo {
  /** The raw key code, `$00` to `$67`. */
  raw: number;
  /** What the key is, in words: its legend on the USA keyboard. */
  legend: string;
  /** The `code` values of a browser's keyboard events that act as this key. */
  codes: string[];
}

/** Reads the answer of `ramona_key_map`. */
export function parseKeyMap(json: string): KeyInfo[] {
  const value = parseJson(json);
  if (!isRecord(value)) throw new CoreFormatError('the table of keys is not an object');
  const keys = value['keys'];
  if (!Array.isArray(keys)) throw new CoreFormatError('"keys" is not a list');
  return keys.map((key: unknown): KeyInfo => {
    if (!isRecord(key)) throw new CoreFormatError('a key is not an object');
    return { raw: readSize(key, 'raw'), legend: readString(key, 'legend'), codes: readNames(key, 'codes') };
  });
}

/** The table of keys as a lookup from a keyboard event's `code` to the raw key code. */
export function rawCodes(keys: readonly KeyInfo[]): Map<string, number> {
  const map = new Map<string, number>();
  for (const key of keys) {
    for (const code of key.codes) map.set(code, key.raw);
  }
  return map;
}

// ---------------------------------------------------------------------------
// The status block

/** The length of the status block in bytes. */
export const STATUS_LEN = 60;
/** The layout this shell reads. */
export const STATUS_VERSION = 2;
/** How many drives the block has room for. */
export const DRIVE_SLOTS = 4;

const OFFSET = {
  version: 0,
  flags: 4,
  frames: 8,
  clock: 16,
  clockHz: 24,
  audioRate: 28,
  audioDropped: 32,
  drives: 36,
  driveTable: 40,
  driveEntry: 4,
  pictureRows: 56,
} as const;

const FLAG = { on: 1, powerLed: 2, interlace: 4, longFrame: 8, fieldEnded: 16, audioFilter: 32, capsLock: 64, fastLoading: 128, loading: 256 } as const;
const DRIVE = { connected: 1, hasDisk: 2, motor: 4, writeProtected: 8, unsaved: 16, modified: 32 } as const;

export interface DriveStatus {
  /** The machine has this drive. */
  connected: boolean;
  hasDisk: boolean;
  /** The motor is on, and with it the drive's light. */
  motor: boolean;
  writeProtected: boolean;
  /** The disk has tracks that were written and not exported since. */
  unsaved: boolean;
  /** Changes of the disk were exported: it is no longer the image that was inserted. */
  modified: boolean;
  cylinder: number;
  side: number;
}

export interface MachineStatus {
  /** A machine exists: the power is on. */
  on: boolean;
  powerLed: boolean;
  /** The field in the frame buffer belongs to an interlaced picture. */
  interlace: boolean;
  /** The field in the frame buffer is a long one: its lines lie above those of the short field that follows. */
  longFrame: boolean;
  /** The last run ended with a complete field. */
  fieldEnded: boolean;
  audioFilter: boolean;
  capsLock: boolean;
  /** The fast loading option is switched on. */
  fastLoading: boolean;
  /** The machine is loading from a disk, as far as the core can tell. */
  loading: boolean;
  /** Fields completed since power-on. */
  frames: number;
  /** Clock periods of the processor since power-on. */
  clock: number;
  clockHz: number;
  audioRate: number;
  /** Stereo samples lost because nobody took them. */
  audioDropped: number;
  /** The number of drives of the machine; 0 while it is off. */
  driveCount: number;
  /** One entry per drive slot, DF0 first. */
  drives: DriveStatus[];
}

/** A 64-bit number of the block. It stays exact far beyond any session: 2^53 clock periods are 40 years. */
function readU64(view: DataView, at: number): number {
  return view.getUint32(at, true) + view.getUint32(at + 4, true) * 0x1_0000_0000;
}

/** Clock periods since power-on, straight from a status block: for the pacing, which needs nothing else. */
export function statusClock(view: DataView, at = 0): number {
  return readU64(view, at + OFFSET.clock);
}

/** Reads a status block that starts at `at` in `view`. */
export function parseStatus(view: DataView, at = 0): MachineStatus {
  if (view.byteLength - at < STATUS_LEN) throw new CoreFormatError('the status block is too short');
  const version = view.getUint32(at + OFFSET.version, true);
  if (version !== STATUS_VERSION) throw new CoreFormatError(`the status block has the unknown layout ${version}`);
  const flags = view.getUint32(at + OFFSET.flags, true);
  const drives: DriveStatus[] = [];
  for (let drive = 0; drive < DRIVE_SLOTS; drive += 1) {
    const entry = at + OFFSET.driveTable + drive * OFFSET.driveEntry;
    const bits = view.getUint8(entry);
    drives.push({
      connected: (bits & DRIVE.connected) !== 0,
      hasDisk: (bits & DRIVE.hasDisk) !== 0,
      motor: (bits & DRIVE.motor) !== 0,
      writeProtected: (bits & DRIVE.writeProtected) !== 0,
      unsaved: (bits & DRIVE.unsaved) !== 0,
      modified: (bits & DRIVE.modified) !== 0,
      cylinder: view.getUint8(entry + 1),
      side: view.getUint8(entry + 2),
    });
  }
  return {
    on: (flags & FLAG.on) !== 0,
    powerLed: (flags & FLAG.powerLed) !== 0,
    interlace: (flags & FLAG.interlace) !== 0,
    longFrame: (flags & FLAG.longFrame) !== 0,
    fieldEnded: (flags & FLAG.fieldEnded) !== 0,
    audioFilter: (flags & FLAG.audioFilter) !== 0,
    capsLock: (flags & FLAG.capsLock) !== 0,
    fastLoading: (flags & FLAG.fastLoading) !== 0,
    loading: (flags & FLAG.loading) !== 0,
    frames: readU64(view, at + OFFSET.frames),
    clock: readU64(view, at + OFFSET.clock),
    clockHz: view.getUint32(at + OFFSET.clockHz, true),
    audioRate: view.getUint32(at + OFFSET.audioRate, true),
    audioDropped: view.getUint32(at + OFFSET.audioDropped, true),
    driveCount: view.getUint32(at + OFFSET.drives, true),
    drives,
  };
}

/** The rows of a field that show bit-planes: the first one, and the one after the last. */
export interface PictureRows {
  first: number;
  end: number;
}

/** What the picture needs to know about the field it shows, straight from a status block. `rows` is `null` if it shows no bit-planes. */
export function statusField(view: DataView, at = 0): { interlace: boolean; longFrame: boolean; rows: PictureRows | null } {
  const flags = view.getUint32(at + OFFSET.flags, true);
  const first = view.getUint16(at + OFFSET.pictureRows, true);
  const end = view.getUint16(at + OFFSET.pictureRows + 2, true);
  return { interlace: (flags & FLAG.interlace) !== 0, longFrame: (flags & FLAG.longFrame) !== 0, rows: end > first ? { first, end } : null };
}

/**
 * What the worker needs to know about a drive to decide when to hand over
 * what was written, straight from a status block as bytes: whether the disk
 * holds tracks that were written and not handed over, and whether the motor
 * runs.
 */
export function statusDriveWork(status: Uint8Array, drive: number): { unsaved: boolean; motor: boolean } {
  const bits = status[OFFSET.driveTable + drive * OFFSET.driveEntry] ?? 0;
  return { unsaved: (bits & DRIVE.unsaved) !== 0, motor: (bits & DRIVE.motor) !== 0 };
}

/** Fields completed since power-on, straight from a status block. */
export function statusFrames(view: DataView, at = 0): number {
  return readU64(view, at + OFFSET.frames);
}

/**
 * Whether two status blocks differ in anything a light or a label shows:
 * everything but the counters, which change with every field, the kind of
 * field, which alternates in an interlaced picture, and the rows of the
 * picture.
 */
export function statusLooksDifferent(a: DataView, aAt: number, b: DataView, bAt: number): boolean {
  const steady = ~(FLAG.longFrame | FLAG.fieldEnded);
  if ((a.getUint32(aAt + OFFSET.flags, true) & steady) !== (b.getUint32(bAt + OFFSET.flags, true) & steady)) return true;
  for (let offset: number = OFFSET.clockHz; offset < STATUS_LEN; offset += 4) {
    // The count of lost samples is a counter as well.
    if (offset === OFFSET.audioDropped || offset === OFFSET.pictureRows) continue;
    if (a.getUint32(aAt + offset, true) !== b.getUint32(bAt + offset, true)) return true;
  }
  return false;
}
