// Reads the JSON documents that the core writes about ROM files. Their
// format is described in `crates/ramona-wasm/src/report.rs`.
//
// The core is our own code, but its output is still checked here field by
// field: a mismatch between the two sides should fail loudly at this
// boundary, not somewhere inside the interface.

/** One entry of the core's table of known Kickstart images. */
export interface KnownRom {
  /** Stable identifier, used in stored data. */
  id: string;
  /** Plain name, such as "Kickstart 1.3 (34.5) for Amiga 500". */
  name: string;
  version: string;
  revision: string;
  /** Size of the plain image in bytes. */
  size: number;
  /** Eight small hexadecimal digits. */
  crc32: string;
  /** Forty small hexadecimal digits. */
  sha1: string;
  /** Machine presets this ROM serves: `a500`, `a500plus`, `a1200`. Empty for a model that Ramona does not emulate. */
  machines: string[];
  /** The name of the file in Amiga Forever's `Shared/rom` folder, if known. */
  amigaForeverFile: string | null;
}

/** What a file turned out to be. `other` is a kind that this shell does not know yet. */
export type RomKind = 'known' | 'encoded' | 'unrecognised' | 'not-a-rom' | 'other';

/** What is wrong with a file that is a faulty copy of a known image. `other`: a fault this shell does not know yet. */
export interface RomFault {
  kind: 'byte-swapped' | 'repeated' | 'over-dump' | 'other';
  /** The name of the image that the file contains. */
  romName: string;
  /** For `repeated`: how many times the image appears. */
  copies: number | null;
  /** For `over-dump`: the number of bytes after the image. */
  extraBytes: number | null;
  /** The core's own sentence about the fault, in English. */
  description: string;
}

/** The result of examining one file. */
export interface RomInfo {
  kind: RomKind;
  size: number;
  crc32: string;
  sha1: string;
  /** The table entry, for kind `known`; otherwise `null`. */
  rom: KnownRom | null;
  /** Set when an unrecognised file is a faulty copy of a known image. */
  fault: RomFault | null;
}

export type VideoStandard = 'pal' | 'ntsc';

/** What can be chosen about a machine (requirement ADV-1). Sizes in bytes, smallest first. */
export interface MachineOptions {
  chipMemory: number[];
  defaultChipMemory: number;
  /** The first is 0: none. */
  slowMemory: number[];
  defaultSlowMemory: number;
  maxDrives: number;
  video: VideoStandard[];
}

/** One machine preset and the Kickstarts it uses. The lists hold identifiers of table entries, best first. */
export interface MachineInfo {
  /** `a500`, `a500plus` or `a1200`. */
  id: string;
  /** The name for people, such as "Amiga 500". */
  name: string;
  /** The Kickstart version the machine uses by default, such as "1.3". */
  kickstart: string;
  /** Images of the default Kickstart. Any one makes the machine ready. */
  preferred: string[];
  /** Images accepted in place of the default. Any one makes the machine ready as well. */
  substitutes: string[];
  /** Images for single games. They do not make the machine ready by themselves. */
  optional: string[];
  /** The file to look for in Amiga Forever while the machine is not ready. */
  amigaForeverFile: string;
  /** Whether this version of the core can start the machine at all. */
  available: boolean;
  /** What can be chosen about it, or `null` for a machine that cannot be started. */
  options: MachineOptions | null;
}

export interface MachineList {
  /** The folder of an Amiga Forever installation that holds the ROM files. */
  amigaForeverFolder: string;
  /** The sizes in bytes a ROM image must have for any machine to start on it. */
  romSizes: number[];
  machines: MachineInfo[];
}

/** The core answered with something this shell cannot read. */
export class CoreFormatError extends Error {
  constructor(message: string) {
    super(`Unexpected answer from the core: ${message}`);
    this.name = 'CoreFormatError';
  }
}

const KNOWN_KINDS: readonly string[] = ['known', 'encoded', 'unrecognised', 'not-a-rom'];

export function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === 'object' && value !== null && !Array.isArray(value);
}

export function parseJson(json: string): unknown {
  try {
    return JSON.parse(json) as unknown;
  } catch {
    throw new CoreFormatError('not a JSON document');
  }
}

export function readString(record: Record<string, unknown>, key: string): string {
  const value = record[key];
  if (typeof value !== 'string') throw new CoreFormatError(`"${key}" is not a text`);
  return value;
}

export function readSize(record: Record<string, unknown>, key: string): number {
  const value = record[key];
  if (typeof value !== 'number' || !Number.isSafeInteger(value) || value < 0) {
    throw new CoreFormatError(`"${key}" is not a size`);
  }
  return value;
}

function readHex(record: Record<string, unknown>, key: string, digits: number): string {
  const value = readString(record, key);
  if (value.length !== digits || !/^[0-9a-f]+$/.test(value)) {
    throw new CoreFormatError(`"${key}" is not ${digits} hexadecimal digits`);
  }
  return value;
}

export function readNames(record: Record<string, unknown>, key: string): string[] {
  const value = record[key];
  if (!Array.isArray(value) || !value.every((name): name is string => typeof name === 'string')) {
    throw new CoreFormatError(`"${key}" is not a list of names`);
  }
  return [...value];
}

function readOptionalSize(record: Record<string, unknown>, key: string): number | null {
  return record[key] === null ? null : readSize(record, key);
}

const KNOWN_FAULTS: readonly string[] = ['byte-swapped', 'repeated', 'over-dump'];

function readFault(value: unknown): RomFault | null {
  // A core from before faults were reported leaves the field out.
  if (value === null || value === undefined) return null;
  if (!isRecord(value)) throw new CoreFormatError('"fault" is not an object');
  const kind = readString(value, 'kind');
  return {
    kind: KNOWN_FAULTS.includes(kind) ? (kind as RomFault['kind']) : 'other',
    romName: readString(value, 'rom_name'),
    copies: readOptionalSize(value, 'copies'),
    extraBytes: readOptionalSize(value, 'extra_bytes'),
    description: readString(value, 'description'),
  };
}

function readKnownRom(value: unknown): KnownRom {
  if (!isRecord(value)) throw new CoreFormatError('a ROM entry is not an object');
  const machines = readNames(value, 'machines');
  const file = value['amiga_forever_file'];
  if (file !== null && typeof file !== 'string') {
    throw new CoreFormatError('"amiga_forever_file" is neither a text nor null');
  }
  return {
    id: readString(value, 'id'),
    name: readString(value, 'name'),
    version: readString(value, 'version'),
    revision: readString(value, 'revision'),
    size: readSize(value, 'size'),
    crc32: readHex(value, 'crc32', 8),
    sha1: readHex(value, 'sha1', 40),
    machines,
    amigaForeverFile: file,
  };
}

/** Reads the answer of `ramona_identify_rom`. */
export function parseRomInfo(json: string): RomInfo {
  const value = parseJson(json);
  if (!isRecord(value)) throw new CoreFormatError('the answer is not an object');
  const kindText = readString(value, 'kind');
  const kind: RomKind = KNOWN_KINDS.includes(kindText) ? (kindText as RomKind) : 'other';
  const info: RomInfo = {
    kind,
    size: readSize(value, 'size'),
    crc32: readHex(value, 'crc32', 8),
    sha1: readHex(value, 'sha1', 40),
    rom: null,
    fault: readFault(value['fault']),
  };
  if (kind === 'known') {
    info.rom = readKnownRom(value['rom']);
  }
  return info;
}

/** Reads the answer of `ramona_known_roms`. */
export function parseKnownRoms(json: string): KnownRom[] {
  const value = parseJson(json);
  if (!isRecord(value)) throw new CoreFormatError('the table is not an object');
  const roms = value['roms'];
  if (!Array.isArray(roms)) throw new CoreFormatError('"roms" is not a list');
  return roms.map(readKnownRom);
}

function readSizes(record: Record<string, unknown>, key: string): number[] {
  const value = record[key];
  if (!Array.isArray(value)) throw new CoreFormatError(`"${key}" is not a list of sizes`);
  return value.map((size: unknown) => readSize({ [key]: size }, key));
}

/** A television standard by the name the core gives it. */
export function readVideo(record: Record<string, unknown>, key: string): VideoStandard {
  const value = readString(record, key);
  if (value !== 'pal' && value !== 'ntsc') throw new CoreFormatError(`"${key}" is not a television standard`);
  return value;
}

function readOptions(value: unknown): MachineOptions | null {
  // A core from before there was a choice leaves the field out.
  if (value === null || value === undefined) return null;
  if (!isRecord(value)) throw new CoreFormatError('"options" is not an object');
  return {
    chipMemory: readSizes(value, 'chip_memory'),
    defaultChipMemory: readSize(value, 'default_chip_memory'),
    slowMemory: readSizes(value, 'slow_memory'),
    defaultSlowMemory: readSize(value, 'default_slow_memory'),
    maxDrives: readSize(value, 'max_drives'),
    video: readNames(value, 'video').filter((name) => name === 'pal' || name === 'ntsc'),
  };
}

/** Reads the answer of `ramona_machines`. */
export function parseMachines(json: string): MachineList {
  const value = parseJson(json);
  if (!isRecord(value)) throw new CoreFormatError('the list of machines is not an object');
  const machines = value['machines'];
  if (!Array.isArray(machines)) throw new CoreFormatError('"machines" is not a list');
  return {
    amigaForeverFolder: readString(value, 'amiga_forever_folder'),
    romSizes: readSizes(value, 'rom_sizes'),
    machines: machines.map((machine: unknown): MachineInfo => {
      if (!isRecord(machine)) throw new CoreFormatError('a machine is not an object');
      return {
        id: readString(machine, 'id'),
        name: readString(machine, 'name'),
        kickstart: readString(machine, 'kickstart'),
        preferred: readNames(machine, 'preferred'),
        substitutes: readNames(machine, 'substitutes'),
        optional: readNames(machine, 'optional'),
        amigaForeverFile: readString(machine, 'amiga_forever_file'),
        // A core from before machines could be started leaves the field out.
        available: machine['available'] === true,
        options: readOptions(machine['options']),
      };
    }),
  };
}
