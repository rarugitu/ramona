// The file of saves: everything of the user's own making that Ramona keeps,
// in one file to keep outside the browser and to carry to another one
// (requirements DATA-4, DATA-5 and DATA-8). `web/docs/saves-file.md`
// describes the format for people; this file writes and reads it.
//
// The file holds save states with their pictures and names, resume points,
// what machines wrote to disks, and save disks. It never holds a ROM, and it
// never holds an imported disk image: a state names its ROM and its disk
// images by checksum, and a game disk is in the file as the sectors that
// differ from the imported image, which the file names by its SHA-256. A
// save disk made in Ramona started as zeroes, so all of it is the user's:
// it is in the file as an ordinary ADF file.
//
// The reader is given bytes that came from anywhere (PRD section 7.3). It
// reads the whole file into plain values and checks every one of them
// before anything is stored: a file is taken completely or not at all.
//
// Plain arithmetic on bytes and JSON: used by the page and by the unit
// tests.

import { ALL_SECTORS, applyChanges, DISK_BYTES, DISK_TRACKS, diffImages, SECTOR_BYTES, TRACK_BYTES, TRACK_SECTORS, type TrackChange } from '../emu/disk-changes.ts';
import { readStoredZip, validEntryName, writeStoredZip, ZipFormatError, type ZipEntry } from '../shared/stored-zip.ts';
import { MAX_PICTURE_SIDE, pngSize } from '../shared/png-size.ts';
import { MAX_SLOTS, type IncomingDisk, type StateKind, type StateRom } from './saves-model.ts';

/** The word that says what the file is. */
export const SAVES_FORMAT = 'ramona-saves';
/** The version of the format this build writes, and the only one it reads. */
export const SAVES_VERSION = 1;
/** The name of the list of contents inside the file. */
export const MANIFEST_NAME = 'ramona-saves.json';
export const README_NAME = 'README.txt';

/** The largest file of saves that is read at all. */
export const MAX_SAVES_FILE = 1024 * 1024 * 1024;
/** The largest list of contents. */
export const MAX_MANIFEST_BYTES = 16 * 1024 * 1024;
/** The largest saved state: the limit of the core (`MAX_STATE_BYTES`). */
export const MAX_STATE_BYTES = 32 * 1024 * 1024;
/** The largest picture of a state. */
export const MAX_PICTURE_BYTES = 512 * 1024;
/** The most bit cells a track can have: twice the 100,000 of a track at the nominal speed, the limit of the core. */
export const MAX_TRACK_BIT_CELLS = 200_000;
/** The most games in one file. */
export const MAX_GAMES = 5_000;
/** The most disks of one game. */
export const MAX_DISKS = 64;
/** The most states of one game: its slots, its quick save and its resume point. */
export const MAX_STATES = MAX_SLOTS + 2;
/** The most characters of a title, and of the name of a disk or a ROM. */
export const MAX_NAME = 200;
/** The most characters of the name of a state. */
export const MAX_STATE_NAME = 120;
/** The most characters of the version of an app and of the name of a machine. */
export const MAX_SHORT_NAME = 40;
/** What the stamp of a disk looks like (`changesStamp` in `saves-model.ts`). */
export const STAMP = /^(\d{1,3}:[0-9a-f]{8})?$/;

/** The most keys that can be down at once: a raw key code has seven bits. */
export const MAX_KEYS_DOWN = 128;

const TRACKS_MAGIC = 'RAMONATR';
/** The layout this build writes. Version 1 had no form 3: it held every changed track whole. */
const TRACKS_VERSION = 2;
const FORM_SECTORS = 1;
const FORM_BIT_CELLS = 2;
const FORM_CHANGED_SECTORS = 3;
const TRACKS_HEADER = 16;
const RECORD_HEADER = 12;
/** The largest file of tracks: every track of a disk at its greatest length. */
export const MAX_TRACKS_BYTES = TRACKS_HEADER + DISK_TRACKS * (RECORD_HEADER + MAX_TRACK_BIT_CELLS / 8);

/** A file is not a file of saves that this build can read. The message is a sentence for the user. */
export class SavesFormatError extends Error {
  /** `newer`: a file of a later version of the format. `damaged`: anything else. */
  readonly kind: 'newer' | 'damaged';

  constructor(kind: 'newer' | 'damaged', message: string) {
    super(message);
    this.name = 'SavesFormatError';
    this.kind = kind;
  }
}

/** A disk of a game in a file of saves. */
export type SavedDisk = IncomingDisk;

/** A saved state in a file of saves. */
export interface SavedState {
  kind: StateKind;
  name: string;
  /** When it was saved, as an ISO 8601 time. */
  createdAt: string;
  /** The version of the state format. */
  formatVersion: number;
  /** The version of the app that saved it. */
  appVersion: string;
  preset: string;
  drives: number;
  rom: StateRom;
  /**
   * The disks in its drives: the key of a disk of the same game, how the
   * state itself names the image, and the stamp of the changed tracks that
   * were stored for the disk when the state was saved (`changesStamp` of
   * `saves-model.ts`; `null` if that is not known).
   */
  disks: { drive: number; key: string; crc32: string; len: number; stamp: string | null }[];
  /** The raw codes of the keys that were down in the machine when it was saved. */
  keys: number[];
  data: Uint8Array;
  /** A PNG file, or `null`. */
  picture: Uint8Array | null;
}

export interface SavedGame {
  /** The title of the game, or `null` for the states of a machine without a game. */
  title: string | null;
  disks: SavedDisk[];
  states: SavedState[];
}

export interface SavesFile {
  /** The version of the app that wrote the file. */
  appVersion: string;
  /** When it was written, as an ISO 8601 time. */
  createdAt: string;
  games: SavedGame[];
}

// ---------------------------------------------------------------------------
// Tracks

/**
 * Writes changed tracks as a file of tracks:
 *
 * | Bytes | Holds |
 * |---|---|
 * | 8 | the letters `RAMONATR` |
 * | 4 | the version of this layout: 2 |
 * | 4 | the number of records |
 *
 * and then one record per track, in rising order of track:
 *
 * | Bytes | Holds |
 * |---|---|
 * | 2 | the track, 0 to 159: twice the cylinder, plus the side |
 * | 1 | the form: 1 for a whole track of sectors, 2 for bit cells, 3 for the changed sectors of a track |
 * | 1 | zero |
 * | 4 | form 1: zero; form 2: how many bit cells there are; form 3: which sectors follow, bit 0 for the first of the track |
 * | 4 | the number of bytes that follow |
 * | … | form 1: the 11 sectors of 512 bytes, as in an ADF file; form 3: the sectors named, in rising order; bit cells: the cells as they lie on the track, the first in the top bit of the first byte |
 *
 * Numbers are little-endian.
 */
export function encodeTracks(changes: readonly TrackChange[]): Uint8Array<ArrayBuffer> {
  const last = new Map<number, TrackChange>();
  for (const change of changes) last.set(change.track, change);
  const tracks = [...last.values()].sort((a, b) => a.track - b.track).map((change) => ({ track: change.track, ...recordOf(change) }));
  const file = new Uint8Array(TRACKS_HEADER + tracks.reduce((sum, record) => sum + RECORD_HEADER + record.data.length, 0));
  const view = new DataView(file.buffer);
  file.set(new TextEncoder().encode(TRACKS_MAGIC));
  view.setUint32(8, TRACKS_VERSION, true);
  view.setUint32(12, tracks.length, true);
  let at = TRACKS_HEADER;
  for (const record of tracks) {
    view.setUint16(at, record.track, true);
    view.setUint8(at + 2, record.form);
    view.setUint32(at + 4, record.about, true);
    view.setUint32(at + 8, record.data.length, true);
    file.set(record.data, at + RECORD_HEADER);
    at += RECORD_HEADER + record.data.length;
  }
  return file;
}

/** The sectors that a set of bits names, in rising order. */
function sectorsIn(known: number): number[] {
  return Array.from({ length: TRACK_SECTORS }, (_, sector) => sector).filter((sector) => (known & (1 << sector)) !== 0);
}

/** One changed track as its record holds it. */
function recordOf(change: TrackChange): { form: number; about: number; data: Uint8Array } {
  if (change.form === 'bit-cells') return { form: FORM_BIT_CELLS, about: change.bits, data: change.data };
  if (change.known === undefined) return { form: FORM_SECTORS, about: 0, data: change.data };
  const sectors = sectorsIn(change.known);
  const data = new Uint8Array(sectors.length * SECTOR_BYTES);
  sectors.forEach((sector, index) => data.set(change.data.subarray(sector * SECTOR_BYTES, (sector + 1) * SECTOR_BYTES), index * SECTOR_BYTES));
  return { form: FORM_CHANGED_SECTORS, about: change.known, data };
}

/**
 * Reads a file of tracks, of this layout or of version 1. The data of each track is a copy with a buffer
 * of its own.
 *
 * @throws SavesFormatError if the file is anything but what {@link encodeTracks} writes or wrote.
 */
export function decodeTracks(file: Uint8Array, name: string): TrackChange[] {
  const refuse = (detail: string): never => {
    throw new SavesFormatError('damaged', `The file of saves is damaged: ${name} ${detail}.`);
  };
  if (file.length < TRACKS_HEADER) refuse('is too short');
  const view = new DataView(file.buffer, file.byteOffset, file.length);
  const magic = new TextEncoder().encode(TRACKS_MAGIC);
  if (!magic.every((byte, index) => file[index] === byte)) refuse('is not a file of tracks');
  const version = view.getUint32(8, true);
  if (version !== 1 && version !== TRACKS_VERSION) {
    throw new SavesFormatError('newer', `The file of saves holds tracks in a layout this version of Ramona does not know (version ${version}).`);
  }
  const count = view.getUint32(12, true);
  if (count > DISK_TRACKS) refuse('holds more tracks than a disk has');
  const changes: TrackChange[] = [];
  let at = TRACKS_HEADER;
  let before = -1;
  for (let index = 0; index < count; index += 1) {
    if (file.length - at < RECORD_HEADER) refuse('is cut short');
    const track = view.getUint16(at, true);
    const form = view.getUint8(at + 2);
    const about = view.getUint32(at + 4, true);
    const length = view.getUint32(at + 8, true);
    if (view.getUint8(at + 3) !== 0) refuse('holds a record that is not laid out as it should be');
    if (track >= DISK_TRACKS) refuse(`names the track ${track}, which no disk has`);
    if (track <= before) refuse('does not hold its tracks in rising order, each once');
    before = track;
    if (form === FORM_SECTORS) {
      if (length !== TRACK_BYTES || about !== 0) refuse(`holds a track of sectors that does not have ${TRACK_BYTES} bytes`);
    } else if (form === FORM_BIT_CELLS) {
      // None at all is a track, too: the core has it in a state, and what it has must come back.
      if (about > MAX_TRACK_BIT_CELLS) refuse('holds a track of a length no track has');
      if (length !== Math.ceil(about / 8)) refuse('holds a track whose bit cells do not fill its bytes');
    } else if (form === FORM_CHANGED_SECTORS && version >= 2) {
      if (about > ALL_SECTORS) refuse('names a sector that no track has');
      if (length !== sectorsIn(about).length * SECTOR_BYTES) refuse('holds changed sectors that are not as many as it names');
    } else {
      refuse('holds a track in a form this version of Ramona does not know');
    }
    if (file.length - at - RECORD_HEADER < length) refuse('is cut short');
    const data = file.slice(at + RECORD_HEADER, at + RECORD_HEADER + length);
    if (form === FORM_CHANGED_SECTORS) {
      const whole = new Uint8Array(TRACK_BYTES);
      sectorsIn(about).forEach((sector, place) => whole.set(data.subarray(place * SECTOR_BYTES, (place + 1) * SECTOR_BYTES), sector * SECTOR_BYTES));
      changes.push({ track, form: 'sectors', bits: 0, data: whole, known: about });
    } else {
      changes.push({ track, form: form === FORM_SECTORS ? 'sectors' : 'bit-cells', bits: form === FORM_SECTORS ? 0 : about, data });
    }
    at += RECORD_HEADER + length;
  }
  if (at !== file.length) refuse('holds more than its tracks');
  return changes;
}

// ---------------------------------------------------------------------------
// Writing

/** A part of a file name inside the archive that is safe everywhere: plain letters, digits and a few signs. */
export function safeName(text: string): string {
  return text
    .normalize('NFKD')
    .replace(/[^A-Za-z0-9 ._()-]+/g, '_')
    .replace(/\s+/g, ' ')
    .replace(/^[ ._]+|[ ._]+$/g, '')
    .slice(0, 40)
    .replace(/[ ._]+$/, '');
}

const README = [
  'Ramona saves',
  '',
  'This archive was written by Ramona, an Amiga emulator for the web browser. It holds',
  'what you made yourself: save states with their pictures, resume points, save disks,',
  'and the sectors that games changed on their disks. It holds no ROM and no game.',
  '',
  'To use it, open Ramona, go to Storage and choose "Import saves". Leave the archive',
  'as it is: Ramona reads only archives that it wrote itself.',
  '',
  'ramona-saves.json lists everything in the archive.',
  'Files ending in .adf are save disks, as ordinary disk images.',
  'Files ending in .tracks hold what differs on a disk from the disk image that',
  'you imported. Files ending in .state are save states of Ramona; files ending in .png',
  'are their pictures.',
  '',
].join('\r\n');

/**
 * Writes a file of saves. Disks and states are named in the archive after
 * their place, so that nothing in the file depends on a title. The games have
 * to be within the limits above: `saves-export.ts` sees to that.
 *
 * @throws ZipFormatError if there is more than one file can hold.
 */
export function writeSavesFile(file: SavesFile, when: Date): Uint8Array<ArrayBuffer> {
  const entries: ZipEntry[] = [];
  const games = file.games.map((game, gameIndex) => {
    const title = game.title === null ? '' : safeName(game.title);
    const folder = `games/${gameIndex + 1}${title === '' ? '' : ` ${title}`}`;
    const disks = game.disks.map((disk) => {
      let adf: string | null = null;
      let tracks: string | null = null;
      if (disk.kind === 'save-disk' && !disk.foreign) {
        // An ordinary disk image: zeroes with every standard track in place.
        const made = applyChanges(new Uint8Array(DISK_BYTES), disk.tracks);
        const stem = safeName(disk.name.replace(/\.adf$/i, ''));
        adf = `${folder}/${disk.key}${stem === '' ? '' : ` ${stem}`}.adf`;
        entries.push({ name: adf, data: made.image });
        // What no disk image can hold stays beside it, as bit cells.
        const odd = disk.tracks.filter((change) => made.missing.includes(change.track) && change.form === 'bit-cells');
        if (odd.length > 0) {
          tracks = `${folder}/${disk.key}.tracks`;
          entries.push({ name: tracks, data: encodeTracks(odd) });
        }
      } else if (disk.kind === 'image' && !disk.foreign && disk.tracks.length > 0) {
        tracks = `${folder}/${disk.key}.tracks`;
        entries.push({ name: tracks, data: encodeTracks(disk.tracks) });
      }
      return { key: disk.key, name: disk.name, kind: disk.kind, sha256: disk.sha256, foreign: disk.foreign, adf, tracks };
    });
    const states = game.states.map((state, stateIndex) => {
      const stem = `${folder}/s${stateIndex + 1}`;
      entries.push({ name: `${stem}.state`, data: state.data });
      if (state.picture !== null) entries.push({ name: `${stem}.png`, data: state.picture });
      return {
        kind: state.kind,
        name: state.name,
        created: state.createdAt,
        stateVersion: state.formatVersion,
        app: state.appVersion,
        preset: state.preset,
        drives: state.drives,
        rom: state.rom,
        disks: state.disks,
        keys: state.keys,
        file: `${stem}.state`,
        picture: state.picture === null ? null : `${stem}.png`,
      };
    });
    return { title: game.title, disks, states };
  });
  const manifest = { format: SAVES_FORMAT, version: SAVES_VERSION, app: file.appVersion, created: file.createdAt, games };
  const text = new TextEncoder();
  const list = text.encode(`${JSON.stringify(manifest, null, 2)}\n`);
  if (list.length > MAX_MANIFEST_BYTES) throw new ZipFormatError('The list of contents is longer than a file of saves can have.');
  return writeStoredZip(
    [
      { name: MANIFEST_NAME, data: list },
      { name: README_NAME, data: text.encode(README) },
      ...entries,
    ],
    when,
  );
}

// ---------------------------------------------------------------------------
// Reading

/**
 * Whether these bytes can be the picture of a state. A small file can say
 * that it is a picture of thousands of millions of pixels, and a browser
 * that is to show it makes room for all of them: the size counts, too.
 */
export function isPictureForFile(file: Uint8Array): boolean {
  const size = file.length > MAX_PICTURE_BYTES ? null : pngSize(file);
  return size !== null && size.width >= 1 && size.height >= 1 && size.width <= MAX_PICTURE_SIDE && size.height <= MAX_PICTURE_SIDE;
}

function entryLimit(name: string): number | null {
  if (name === MANIFEST_NAME) return MAX_MANIFEST_BYTES;
  if (name === README_NAME) return 64 * 1024;
  if (name.endsWith('.state')) return MAX_STATE_BYTES;
  if (name.endsWith('.png')) return MAX_PICTURE_BYTES;
  if (name.endsWith('.adf')) return DISK_BYTES;
  if (name.endsWith('.tracks')) return MAX_TRACKS_BYTES;
  // Nothing else is in a file of saves.
  return null;
}

type Json = Record<string, unknown>;

function isObject(value: unknown): value is Json {
  return typeof value === 'object' && value !== null && !Array.isArray(value);
}

/**
 * Reads a file of saves completely and checks all of it. Nothing is
 * returned unless everything is in order.
 *
 * @throws SavesFormatError with a sentence for the user.
 */
export function readSavesFile(bytes: Uint8Array): SavesFile {
  const damaged = (detail: string): never => {
    throw new SavesFormatError('damaged', `The file of saves is damaged: ${detail}.`);
  };
  if (bytes.length > MAX_SAVES_FILE) {
    throw new SavesFormatError('damaged', 'The file is larger than any file of saves that Ramona writes. It was not read.');
  }
  let entries: ZipEntry[];
  try {
    entries = readStoredZip(bytes, entryLimit);
  } catch (error) {
    if (error instanceof ZipFormatError) throw new SavesFormatError('damaged', error.message);
    throw error;
  }
  const files = new Map(entries.map((entry) => [entry.name, entry.data]));
  const manifestBytes = files.get(MANIFEST_NAME);
  if (manifestBytes === undefined) {
    throw new SavesFormatError('damaged', 'This is not a file of saves: it has no list of contents.');
  }
  let manifest: unknown;
  try {
    manifest = JSON.parse(new TextDecoder('utf-8', { fatal: true }).decode(manifestBytes));
  } catch {
    damaged('its list of contents cannot be read');
  }
  if (!isObject(manifest) || manifest['format'] !== SAVES_FORMAT) {
    throw new SavesFormatError('damaged', 'This is not a file of saves: its list of contents is of another kind.');
  }
  // The version comes before everything else: a later version may lay the rest out differently.
  const version = manifest['version'];
  if (typeof version !== 'number' || !Number.isInteger(version) || version < 1) damaged('it does not say which version of the format it has');
  if (version !== SAVES_VERSION) {
    throw new SavesFormatError(
      'newer',
      `This file of saves has version ${String(version)} of the format, and this version of Ramona reads version ${SAVES_VERSION}. Update Ramona and import the file again.`,
    );
  }

  const text = (record: Json, key: string, what: string, most = MAX_NAME): string => {
    const value = record[key];
    if (typeof value !== 'string' || value.length > most) return damaged(`${what} has no ${key}`);
    return value;
  };
  const whole = (record: Json, key: string, what: string, least: number, most: number): number => {
    const value = record[key];
    if (typeof value !== 'number' || !Number.isInteger(value) || value < least || value > most) return damaged(`${what} has no ${key}`);
    return value;
  };
  const hex = (record: Json, key: string, what: string, digits: number): string => {
    const value = text(record, key, what);
    if (value.length !== digits || !/^[0-9a-f]+$/.test(value)) return damaged(`${what} has no ${key}`);
    return value;
  };
  const time = (record: Json, key: string, what: string): string => {
    const value = text(record, key, what, 40);
    if (Number.isNaN(Date.parse(value))) return damaged(`${what} has no ${key}`);
    return value;
  };
  const list = (record: Json, key: string, what: string, most: number): Json[] => {
    const value = record[key];
    if (!Array.isArray(value) || value.length > most || !value.every(isObject)) return damaged(`${what} has no list of ${key}`);
    return value as Json[];
  };

  // Every file is used once, and every file is used.
  const used = new Set<string>([MANIFEST_NAME, README_NAME]);
  const take = (record: Json, key: string, what: string, ending: string): Uint8Array => {
    const name = text(record, key, what);
    if (!validEntryName(name) || !name.endsWith(ending)) return damaged(`${what} names a file that cannot be its ${key}`);
    const data = files.get(name);
    if (data === undefined) return damaged(`${name} is missing`);
    if (used.has(name)) return damaged(`${name} is used twice`);
    used.add(name);
    return data;
  };
  const takeOptional = (record: Json, key: string, what: string, ending: string): Uint8Array | null =>
    record[key] === null || record[key] === undefined ? null : take(record, key, what, ending);

  const games = list(manifest, 'games', 'the file', MAX_GAMES).map((game, gameIndex): SavedGame => {
    const what = `game ${gameIndex + 1}`;
    const title = game['title'] === null ? null : text(game, 'title', what);
    const keys = new Set<string>();
    const disks = list(game, 'disks', what, MAX_DISKS).map((disk, diskIndex): SavedDisk => {
      const where = `disk ${diskIndex + 1} of ${what}`;
      const key = text(disk, 'key', where, 20);
      if (!/^[a-z0-9]{1,20}$/.test(key) || keys.has(key)) damaged(`${where} has no key of its own`);
      keys.add(key);
      const kind = disk['kind'];
      if (kind !== 'image' && kind !== 'save-disk') return damaged(`${where} is of a kind this version of Ramona does not know`);
      const foreign = disk['foreign'] === true;
      if (disk['foreign'] !== true && disk['foreign'] !== false) damaged(`${where} does not say whose it is`);
      const name = text(disk, 'name', where);
      const sha256 = kind === 'image' ? hex(disk, 'sha256', where, 64) : null;
      if (kind === 'save-disk' && disk['sha256'] !== null) damaged(`${where} names an image, which a save disk does not have`);
      const adf = takeOptional(disk, 'adf', where, '.adf');
      const tracksFile = takeOptional(disk, 'tracks', where, '.tracks');
      let tracks: TrackChange[] = tracksFile === null ? [] : decodeTracks(tracksFile, `${text(disk, 'tracks', where)}`);
      if (kind === 'image') {
        // A game disk is never in the file as an image: only as its changed tracks.
        if (adf !== null) damaged(`${where} is a game disk and comes with a disk image`);
      } else if (!foreign) {
        if (adf === null || adf.length !== DISK_BYTES) return damaged(`${where} is a save disk without a disk image of ${DISK_BYTES} bytes`);
        if (tracks.some((change) => change.form !== 'bit-cells')) damaged(`${where} has sectors beside its disk image`);
        // From a disk of zeroes: the sectors of the image, then what no image holds.
        tracks = [...diffImages(new Uint8Array(DISK_BYTES), adf), ...tracks];
      }
      if (foreign && (adf !== null || tracksFile !== null)) damaged(`${where} belongs to another game and comes with content`);
      return { key, name, kind, sha256, foreign, tracks };
    });

    const states = list(game, 'states', what, MAX_STATES).map((state, stateIndex): SavedState => {
      const where = `state ${stateIndex + 1} of ${what}`;
      const kind = state['kind'];
      if (kind !== 'slot' && kind !== 'quick' && kind !== 'resume') return damaged(`${where} is of a kind this version of Ramona does not know`);
      const rom = state['rom'];
      if (!isObject(rom)) return damaged(`${where} names no ROM`);
      const drives = whole(state, 'drives', where, 1, 4);
      const taken = new Set<number>();
      const stateDisks = list(state, 'disks', where, 4).map((disk) => {
        const drive = whole(disk, 'drive', where, 0, drives - 1);
        if (taken.has(drive)) damaged(`${where} has two disks in one drive`);
        taken.add(drive);
        const key = text(disk, 'key', where, 20);
        if (!keys.has(key)) damaged(`${where} names a disk that its game does not list`);
        const stamp = disk['stamp'] === null || disk['stamp'] === undefined ? null : text(disk, 'stamp', where, 12);
        if (stamp !== null && !STAMP.test(stamp)) damaged(`${where} has a stamp that is none`);
        return { drive, key, crc32: hex(disk, 'crc32', where, 8), len: whole(disk, 'len', where, 1, 0xffff_ffff), stamp };
      });
      const held: unknown = state['keys'];
      const isKey = (value: unknown): value is number => typeof value === 'number' && Number.isInteger(value) && value >= 0 && value <= 0x7f;
      if (!Array.isArray(held) || held.length > MAX_KEYS_DOWN || !held.every(isKey) || new Set(held).size !== held.length) {
        return damaged(`${where} does not say which keys were down`);
      }
      const data = take(state, 'file', where, '.state');
      if (data.length === 0) damaged(`${where} is empty`);
      const picture = takeOptional(state, 'picture', where, '.png');
      if (picture !== null && !isPictureForFile(picture)) damaged(`the picture of ${where} is not a PNG file, or is larger than a picture can be`);
      return {
        kind,
        name: text(state, 'name', where, MAX_STATE_NAME),
        createdAt: time(state, 'created', where),
        formatVersion: whole(state, 'stateVersion', where, 1, 0xffff_ffff),
        appVersion: text(state, 'app', where, MAX_SHORT_NAME),
        preset: text(state, 'preset', where, MAX_SHORT_NAME),
        drives,
        rom: {
          sha1: hex(rom, 'sha1', `the ROM of ${where}`, 40),
          crc32: hex(rom, 'crc32', `the ROM of ${where}`, 8),
          len: whole(rom, 'len', `the ROM of ${where}`, 1, 0xffff_ffff),
          name: text(rom, 'name', `the ROM of ${where}`),
        },
        disks: stateDisks,
        keys: held,
        data,
        picture,
      };
    });
    if (states.filter((state) => state.kind === 'quick').length > 1 || states.filter((state) => state.kind === 'resume').length > 1) {
      damaged(`${what} has more than one quick save or resume point`);
    }
    return { title, disks, states };
  });

  for (const name of files.keys()) {
    if (!used.has(name)) damaged(`it holds the file ${name}, which its list of contents does not name`);
  }
  return { appVersion: text(manifest, 'app', 'the file', MAX_SHORT_NAME), createdAt: time(manifest, 'created', 'the file'), games };
}
