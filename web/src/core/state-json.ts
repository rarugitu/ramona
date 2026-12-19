// Reading what the core says about saved states: what a state is of and
// which files it needs, the answer to a save, and the answer to a load.
// The other side is `crates/ramona-wasm/src/session/saved.rs`.

import type { MachineFacts } from './machine-json.ts';
import { CoreFormatError, isRecord, parseJson, readSize, readString } from './rom-json.ts';

/**
 * How a saved state names a ROM or a disk image: by its length and its
 * CRC-32 (eight small hexadecimal digits). `shared/crc32.ts` computes the
 * same number from the bytes.
 */
export interface ImageRef {
  crc32: string;
  len: number;
}

/** What is in a drive of a saved state: a disk made from an image, or a disk that is in the state as a whole. */
export type StateDisk = ({ kind: 'image' } & ImageRef) | { kind: 'whole' };

/** What a saved state is of and which files it needs. */
export interface StateInfo {
  /** The version of the state format. */
  version: number;
  /** The machine preset: `a500` or `a500plus`. */
  preset: string;
  video: string;
  chipMemory: number;
  slowMemory: number;
  drives: number;
  /** The rate of sound the state was saved at. A machine that loads it keeps its own. */
  audioRate: number;
  rom: ImageRef;
  /** One entry per drive, DF0 first; `null` for an empty drive. */
  disks: (StateDisk | null)[];
}

/**
 * Why a state was not read or not loaded.
 *
 * `error` is `not-a-state`, `unsupported-version`, `damaged`, `too-large`,
 * `wrong-configuration`, `wrong-rom`, `missing-disk`, `wrong-disk`,
 * `no-machine`, `whole-disk` or `machine`; a newer core may know more.
 */
export interface StateFailure {
  error: string;
  /** The core's sentence, for a developer and for the log. */
  message: string;
  /** For `missing-disk`, `wrong-disk` and `whole-disk`: the drive. */
  drive: number | null;
  /** For `wrong-rom`, `missing-disk` and `wrong-disk`: the image the state asks for. */
  needed: ImageRef | null;
  /** For `wrong-rom` and `wrong-disk`: the image that was given. */
  given: ImageRef | null;
  /** For `unsupported-version`: the version found. */
  found: number | null;
}

export type StateInspection = { ok: true; info: StateInfo } | ({ ok: false } & StateFailure);

export type SaveAnswer = { ok: true; size: number; info: StateInfo } | ({ ok: false } & StateFailure);

/** A disk in a drive after a load. */
export interface RestoredDisk {
  name: string;
  /** How many tracks differ from the image the disk was made from. */
  changedTracks: number;
  writeProtected: boolean;
}

export type RestoreAnswer =
  | {
      ok: true;
      /** A machine was built for the state; `false`: the state went into the machine that was on. */
      built: boolean;
      facts: MachineFacts;
      /** One entry per drive, DF0 first. */
      disks: (RestoredDisk | null)[];
    }
  | ({ ok: false } & StateFailure);

function readRef(value: unknown, what: string): ImageRef {
  if (!isRecord(value)) throw new CoreFormatError(`${what} is not an object`);
  const crc32 = readString(value, 'crc32');
  if (!/^[0-9a-f]{8}$/.test(crc32)) throw new CoreFormatError(`${what} has no CRC-32`);
  return { crc32, len: readSize(value, 'len') };
}

function readOptionalRef(record: Record<string, unknown>, key: string): ImageRef | null {
  return record[key] === null || record[key] === undefined ? null : readRef(record[key], key);
}

function readOptionalSize(record: Record<string, unknown>, key: string): number | null {
  return record[key] === null || record[key] === undefined ? null : readSize(record, key);
}

function readFailure(record: Record<string, unknown>): StateFailure {
  return {
    error: readString(record, 'error'),
    message: readString(record, 'message'),
    drive: readOptionalSize(record, 'drive'),
    needed: readOptionalRef(record, 'needed'),
    given: readOptionalRef(record, 'given'),
    found: readOptionalSize(record, 'found'),
  };
}

function readInfo(record: Record<string, unknown>): StateInfo {
  const config = record['config'];
  if (!isRecord(config)) throw new CoreFormatError('a state has no configuration');
  const disks = record['disks'];
  if (!Array.isArray(disks)) throw new CoreFormatError('a state has no list of disks');
  return {
    version: readSize(record, 'version'),
    preset: readString(record, 'preset'),
    video: readString(config, 'video'),
    chipMemory: readSize(config, 'chip_memory'),
    slowMemory: readSize(config, 'slow_memory'),
    drives: readSize(config, 'drives'),
    audioRate: readSize(config, 'audio_rate'),
    rom: readRef(record['rom'], 'the ROM of a state'),
    disks: disks.map((disk: unknown): StateDisk | null => {
      if (disk === null) return null;
      if (!isRecord(disk)) throw new CoreFormatError('a disk of a state is not an object');
      if (readString(disk, 'kind') === 'whole') return { kind: 'whole' };
      return { kind: 'image', ...readRef(disk, 'a disk of a state') };
    }),
  };
}

function readObject(json: string, what: string): Record<string, unknown> {
  const value = parseJson(json);
  if (!isRecord(value)) throw new CoreFormatError(`${what} is not an object`);
  return value;
}

/** Reads the answer of `ramona_state_inspect`. */
export function parseStateInfo(json: string): StateInspection {
  const record = readObject(json, 'the description of a state');
  return record['ok'] === true ? { ok: true, info: readInfo(record) } : { ok: false, ...readFailure(record) };
}

/** Reads the answer of `ramona_state_save`. */
export function parseSave(json: string): SaveAnswer {
  const record = readObject(json, 'the answer to a save');
  if (record['ok'] !== true) return { ok: false, ...readFailure(record) };
  return { ok: true, size: readSize(record, 'size'), info: readInfo(record) };
}

/** Reads the answer of `ramona_state_load`. */
export function parseRestore(json: string): RestoreAnswer {
  const record = readObject(json, 'the answer to a load');
  if (record['ok'] !== true) return { ok: false, ...readFailure(record) };
  const disks = record['disks'];
  if (!Array.isArray(disks)) throw new CoreFormatError('the answer to a load has no list of disks');
  return {
    ok: true,
    built: record['built'] === true,
    facts: {
      preset: readString(record, 'preset'),
      frameWidth: readSize(record, 'frame_width'),
      frameHeight: readSize(record, 'frame_height'),
      audioRate: readSize(record, 'audio_rate'),
      drives: readSize(record, 'drives'),
      clockHz: readSize(record, 'clock_hz'),
    },
    disks: disks.map((disk: unknown): RestoredDisk | null => {
      if (disk === null) return null;
      if (!isRecord(disk)) throw new CoreFormatError('a disk after a load is not an object');
      return {
        name: readString(disk, 'name'),
        changedTracks: readSize(disk, 'changed_tracks'),
        writeProtected: disk['write_protected'] === true,
      };
    }),
  };
}
