// Importing ROM files: examine every file, keep what is usable, and say what
// was left out and why (requirements ROM-2, ROM-3, ROM-8 and LIB-style
// reporting in `docs/PRD.md`).
//
// This module holds the decisions and no browser code: files, the core and
// the storage are handed in, so the whole import can be tested without a
// browser.

import type { KnownRom, RomFault, RomInfo } from '../core/rom-json.ts';
import { unrecognisedId } from './machines.ts';

/**
 * The largest file that is read at all. The largest ROM image that exists
 * for these machines is 1 MB; twice that leaves room and still keeps a
 * mistakenly dropped disk image or video out of memory (PRD section 7.3:
 * imported files are untrusted and sizes are limited).
 */
export const MAX_ROM_FILE_BYTES = 2 * 1024 * 1024;

/** The most files examined in one import. A `rom` folder has a few dozen. */
export const MAX_IMPORT_FILES = 2000;

/** A file offered for import. */
export interface CandidateFile {
  /** Name for the report, with the folder path when it came from a folder. */
  name: string;
  size: number;
  read(): Promise<Uint8Array>;
}

export type ImportOutcome =
  | { status: 'added'; rom: KnownRom }
  | { status: 'already-stored'; rom: KnownRom }
  | { status: 'other-machine'; rom: KnownRom }
  | { status: 'encoded' }
  | {
      status: 'unrecognised';
      size: number;
      sha1: string;
      fault: RomFault | null;
      /** Why no machine can start on it, or `null`: the user may keep it (requirement ROM-11). */
      unusable: UnusableReason | null;
      /** The file, for keeping it when the user asks for that. It is read again then. */
      file: CandidateFile;
    }
  | { status: 'not-a-rom' }
  | { status: 'too-large'; size: number }
  | { status: 'empty' }
  | { status: 'unknown-kind' }
  | { status: 'unreadable' }
  /** The file is not the one that was examined any more. */
  | { status: 'changed' }
  | { status: 'failed'; reason: string };

/** Why a file that looks like a ROM cannot start any machine. */
export type UnusableReason =
  /** The core accepts images of other sizes only. */
  | 'size'
  /** Every pair of bytes is exchanged: the processor finds no program in it. */
  | 'byte-swapped';

export interface ImportEntry {
  name: string;
  outcome: ImportOutcome;
}

export interface ImportReport {
  entries: ImportEntry[];
  kept: number;
  alreadyStored: number;
  leftOut: number;
  /** More files were offered than {@link MAX_IMPORT_FILES}. */
  truncated: boolean;
}

/** What the import needs from the rest of the app. */
export interface ImportServices {
  /** Examines the content of a file. */
  identify(data: Uint8Array): Promise<RomInfo>;
  /** Stores a usable ROM. Says whether it was new or an identical file was there already. */
  store(rom: KnownRom, data: Uint8Array): Promise<'added' | 'already-stored'>;
  /** The sizes a machine can start on, from the core. */
  romSizes: readonly number[];
  /** The entry of a ROM that is stored under this checksum, or `null`. */
  stored(sha1: string): KnownRom | null;
  /** Called before each file is examined. */
  progress?(done: number, total: number): void;
}

/** Whether an outcome means that the ROM is now in storage. */
export function isKept(outcome: ImportOutcome): boolean {
  return outcome.status === 'added' || outcome.status === 'already-stored';
}

/** Why no machine can start on an unrecognised file, or `null` if one might. */
export function whyUnusable(info: Pick<RomInfo, 'size' | 'fault'>, romSizes: readonly number[]): UnusableReason | null {
  if (info.fault?.kind === 'byte-swapped') return 'byte-swapped';
  return romSizes.includes(info.size) ? null : 'size';
}

/**
 * The entry under which an unrecognised ROM is stored. It says nothing
 * about the content: no version and no machine, as nobody knows them.
 */
export function unrecognisedRom(info: Pick<RomInfo, 'size' | 'crc32' | 'sha1'>, name: string): KnownRom {
  return { id: unrecognisedId(info.sha1), name, version: '', revision: '', size: info.size, crc32: info.crc32, sha1: info.sha1, machines: [], amigaForeverFile: null };
}

/**
 * Decides what to do with an examined file, before storing.
 * Returns the table entry to store, or the outcome if the file is left out.
 */
export function decide(info: RomInfo, file: CandidateFile, services: Pick<ImportServices, 'romSizes' | 'stored'>): { keep: KnownRom } | { outcome: ImportOutcome } {
  switch (info.kind) {
    case 'known': {
      const rom = info.rom;
      if (rom === null) return { outcome: { status: 'failed', reason: 'The core named no ROM.' } };
      // A ROM that serves none of Ramona's machines is recognised and set aside.
      if (rom.machines.length === 0) return { outcome: { status: 'other-machine', rom } };
      return { keep: rom };
    }
    case 'encoded':
      return { outcome: { status: 'encoded' } };
    case 'unrecognised': {
      // One that the user kept earlier is stored, like any other.
      const kept = services.stored(info.sha1);
      if (kept !== null) return { outcome: { status: 'already-stored', rom: kept } };
      return { outcome: { status: 'unrecognised', size: info.size, sha1: info.sha1, fault: info.fault, unusable: whyUnusable(info, services.romSizes), file } };
    }
    case 'not-a-rom':
      return { outcome: { status: 'not-a-rom' } };
    case 'other':
      return { outcome: { status: 'unknown-kind' } };
  }
}

async function importOne(file: CandidateFile, services: ImportServices): Promise<ImportOutcome> {
  if (file.size > MAX_ROM_FILE_BYTES) return { status: 'too-large', size: file.size };

  let data: Uint8Array;
  try {
    data = await file.read();
  } catch {
    return { status: 'unreadable' };
  }
  // The size a file claims and what reading it gives can differ; the content decides.
  if (data.length > MAX_ROM_FILE_BYTES) return { status: 'too-large', size: data.length };
  if (data.length === 0) return { status: 'empty' };

  try {
    const decision = decide(await services.identify(data), file, services);
    if ('outcome' in decision) return decision.outcome;
    const result = await services.store(decision.keep, data);
    return { status: result, rom: decision.keep };
  } catch (error) {
    return { status: 'failed', reason: error instanceof Error ? error.message : String(error) };
  }
}

/**
 * Keeps an unrecognised ROM after all, because the user asked for it. The
 * file is read and examined again: it may have changed since the report.
 */
export async function keepUnrecognised(
  outcome: ImportOutcome & { status: 'unrecognised' },
  services: ImportServices,
  nameFor: (sha1: string, size: number) => string,
): Promise<ImportOutcome> {
  const { file, sha1, unusable } = outcome;
  if (unusable !== null) return outcome;
  let data: Uint8Array;
  try {
    data = await file.read();
  } catch {
    return { status: 'unreadable' };
  }
  try {
    const info = await services.identify(data);
    if (info.sha1 !== sha1) return { status: 'changed' };
    const rom = unrecognisedRom(info, nameFor(info.sha1, info.size));
    return { status: await services.store(rom, data), rom };
  } catch (error) {
    return { status: 'failed', reason: error instanceof Error ? error.message : String(error) };
  }
}

/** Examines the files one after another and returns the report. */
export async function importRoms(files: readonly CandidateFile[], services: ImportServices): Promise<ImportReport> {
  const truncated = files.length > MAX_IMPORT_FILES;
  const batch = truncated ? files.slice(0, MAX_IMPORT_FILES) : files;
  const entries: ImportEntry[] = [];

  for (const [index, file] of batch.entries()) {
    services.progress?.(index + 1, batch.length);
    entries.push({ name: file.name, outcome: await importOne(file, services) });
  }

  return summarise(entries, truncated);
}

export function summarise(entries: ImportEntry[], truncated = false): ImportReport {
  const kept = entries.filter((entry) => entry.outcome.status === 'added').length;
  const alreadyStored = entries.filter((entry) => entry.outcome.status === 'already-stored').length;
  return {
    entries,
    kept,
    alreadyStored,
    leftOut: entries.length - kept - alreadyStored,
    truncated,
  };
}

/** How many entries ended with each status: for the log, which holds no file names. */
export function countByStatus(report: ImportReport): Record<string, number> {
  const counts: Record<string, number> = {};
  for (const entry of report.entries) {
    counts[entry.outcome.status] = (counts[entry.outcome.status] ?? 0) + 1;
  }
  return counts;
}
