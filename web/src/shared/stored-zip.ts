// A writer and a strict reader for the one kind of ZIP archive that Ramona
// makes itself: the container of a file of saves (`../app/saves-file.ts`,
// documented in `web/docs/saves-file.md`).
//
// The archive is a plain ZIP file as PKWARE's APPNOTE describes it, so that
// any system tool opens it, and it is the simplest one there is: every
// entry is stored as it is (method 0), one after the other from the start
// of the file, followed by the central directory and the end record. There
// is no compression, no encryption, no ZIP64, no data descriptor, no extra
// field and no comment.
//
// The reader accepts exactly that and nothing else. It is given bytes that
// came from anywhere (PRD section 7.3), so it checks every size and offset
// against the length of the file before it uses them, compares the two
// descriptions of each entry, checks each checksum, and refuses what it
// does not know. An archive that some other tool repacked is refused with
// a sentence that says so. Nothing here decompresses anything: there is no
// decompressor to attack.
//
// Plain arithmetic on bytes: used by the page and by the unit tests.

import { crc32 } from './crc32.ts';

const LOCAL_SIGNATURE = 0x04034b50;
const CENTRAL_SIGNATURE = 0x02014b50;
const END_SIGNATURE = 0x06054b50;
const LOCAL_HEADER = 30;
const CENTRAL_HEADER = 46;
const END_RECORD = 22;
/** Bit 11 of the flags: the name is UTF-8. */
const FLAG_UTF8 = 0x0800;
/** The version of the ZIP format an archive of stored files needs: 1.0. */
const VERSION_NEEDED = 10;

/** The most entries an archive may have. */
export const MAX_ENTRIES = 20_000;
/** The most bytes the name of an entry may have. */
export const MAX_NAME_BYTES = 200;

export interface ZipEntry {
  /** Forward slashes between folders, no leading slash. */
  name: string;
  data: Uint8Array;
}

/** An archive is not one that this module wrote. */
export class ZipFormatError extends Error {
  constructor(message: string) {
    super(message);
    this.name = 'ZipFormatError';
  }
}

/** Whether a name is one this module writes and reads: a relative path of plain parts. */
export function validEntryName(name: string): boolean {
  if (name === '' || name.startsWith('/') || name.endsWith('/') || name.includes('\\')) return false;
  // No control characters: a name is shown to people and used as a key.
  for (const character of name) {
    const code = character.codePointAt(0) ?? 0;
    if (code < 0x20 || code === 0x7f) return false;
  }
  return name.split('/').every((part) => part !== '' && part !== '.' && part !== '..');
}

/** A moment as the two 16-bit numbers of MS-DOS that a ZIP file keeps: time, then date. */
function dosTime(when: Date): [number, number] {
  const year = Math.min(Math.max(when.getUTCFullYear(), 1980), 2107);
  const time = (when.getUTCHours() << 11) | (when.getUTCMinutes() << 5) | (when.getUTCSeconds() >> 1);
  const date = ((year - 1980) << 9) | ((when.getUTCMonth() + 1) << 5) | when.getUTCDate();
  return [time, date];
}

/**
 * Writes an archive of stored entries, in the order given. `when` is the
 * time written beside each entry, in UTC.
 */
export function writeStoredZip(entries: readonly ZipEntry[], when: Date): Uint8Array<ArrayBuffer> {
  if (entries.length > MAX_ENTRIES) throw new ZipFormatError(`An archive holds at most ${MAX_ENTRIES} files.`);
  const names = entries.map((entry) => new TextEncoder().encode(entry.name));
  const seen = new Set<string>();
  let dataSize = 0;
  let directorySize = 0;
  entries.forEach((entry, index) => {
    const name = names[index] as Uint8Array;
    if (!validEntryName(entry.name) || name.length > MAX_NAME_BYTES) throw new ZipFormatError(`"${entry.name}" cannot be the name of a file in an archive.`);
    if (seen.has(entry.name)) throw new ZipFormatError(`"${entry.name}" is in the archive twice.`);
    seen.add(entry.name);
    dataSize += LOCAL_HEADER + name.length + entry.data.length;
    directorySize += CENTRAL_HEADER + name.length;
  });
  const total = dataSize + directorySize + END_RECORD;
  // Offsets and sizes are 32-bit numbers in this kind of archive.
  if (total > 0xffff_ffff) throw new ZipFormatError('The archive would be larger than 4 GB.');

  const archive = new Uint8Array(total);
  const view = new DataView(archive.buffer);
  const [time, date] = dosTime(when);
  let at = 0;
  let directoryAt = dataSize;
  entries.forEach((entry, index) => {
    const name = names[index] as Uint8Array;
    const checksum = crc32(entry.data);
    view.setUint32(at, LOCAL_SIGNATURE, true);
    view.setUint16(at + 4, VERSION_NEEDED, true);
    view.setUint16(at + 6, FLAG_UTF8, true);
    view.setUint16(at + 8, 0, true);
    view.setUint16(at + 10, time, true);
    view.setUint16(at + 12, date, true);
    view.setUint32(at + 14, checksum, true);
    view.setUint32(at + 18, entry.data.length, true);
    view.setUint32(at + 22, entry.data.length, true);
    view.setUint16(at + 26, name.length, true);
    view.setUint16(at + 28, 0, true);
    archive.set(name, at + LOCAL_HEADER);
    archive.set(entry.data, at + LOCAL_HEADER + name.length);

    view.setUint32(directoryAt, CENTRAL_SIGNATURE, true);
    view.setUint16(directoryAt + 4, VERSION_NEEDED, true);
    view.setUint16(directoryAt + 6, VERSION_NEEDED, true);
    view.setUint16(directoryAt + 8, FLAG_UTF8, true);
    view.setUint16(directoryAt + 10, 0, true);
    view.setUint16(directoryAt + 12, time, true);
    view.setUint16(directoryAt + 14, date, true);
    view.setUint32(directoryAt + 16, checksum, true);
    view.setUint32(directoryAt + 20, entry.data.length, true);
    view.setUint32(directoryAt + 24, entry.data.length, true);
    view.setUint16(directoryAt + 28, name.length, true);
    // Extra field, comment, disk number, the two kinds of attributes: none.
    view.setUint32(directoryAt + 42, at, true);
    archive.set(name, directoryAt + CENTRAL_HEADER);

    at += LOCAL_HEADER + name.length + entry.data.length;
    directoryAt += CENTRAL_HEADER + name.length;
  });
  view.setUint32(directoryAt, END_SIGNATURE, true);
  view.setUint16(directoryAt + 8, entries.length, true);
  view.setUint16(directoryAt + 10, entries.length, true);
  view.setUint32(directoryAt + 12, directorySize, true);
  view.setUint32(directoryAt + 16, dataSize, true);
  return archive;
}

/**
 * Reads an archive that {@link writeStoredZip} wrote. The data of each
 * entry is a view of `archive`, not a copy. `maxEntryBytes` says how large
 * an entry of a given name may be, or `null` for a name that has no place
 * in the archive; an entry over its limit is refused before its bytes are
 * looked at.
 *
 * @throws ZipFormatError for anything else, with a sentence for the user.
 */
export function readStoredZip(archive: Uint8Array, maxEntryBytes: (name: string) => number | null): ZipEntry[] {
  const refuse = (detail: string): never => {
    throw new ZipFormatError(`This is not a file that Ramona wrote, or it is damaged: ${detail}.`);
  };
  const length = archive.length;
  if (length < END_RECORD) refuse('it is too short');
  const view = new DataView(archive.buffer, archive.byteOffset, length);
  const end = length - END_RECORD;
  if (view.getUint32(end, true) !== END_SIGNATURE) refuse('it does not end as an archive of Ramona does');
  const count = view.getUint16(end + 10, true);
  if (view.getUint16(end + 4, true) !== 0 || view.getUint16(end + 6, true) !== 0 || view.getUint16(end + 8, true) !== count) {
    refuse('it is one part of an archive in several parts');
  }
  if (view.getUint16(end + 20, true) !== 0) refuse('it carries a comment');
  if (count > MAX_ENTRIES) refuse(`it holds more than ${MAX_ENTRIES} files`);
  const directorySize = view.getUint32(end + 12, true);
  const directoryAt = view.getUint32(end + 16, true);
  // The directory ends exactly where the end record begins.
  if (directoryAt > end || directorySize !== end - directoryAt) refuse('its directory is not where it should be');
  if (count * CENTRAL_HEADER > directorySize) refuse('its directory is too short for its files');

  const decoder = new TextDecoder('utf-8', { fatal: true });
  const entries: ZipEntry[] = [];
  const seen = new Set<string>();
  let at = directoryAt;
  /** Where the next entry's local header has to begin: right behind the one before. */
  let expected = 0;
  for (let index = 0; index < count; index += 1) {
    if (end - at < CENTRAL_HEADER) refuse('its directory is cut short');
    if (view.getUint32(at, true) !== CENTRAL_SIGNATURE) refuse('its directory holds something else');
    const flags = view.getUint16(at + 8, true);
    const method = view.getUint16(at + 10, true);
    const checksum = view.getUint32(at + 16, true);
    const packed = view.getUint32(at + 20, true);
    const size = view.getUint32(at + 24, true);
    const nameLength = view.getUint16(at + 28, true);
    const extraLength = view.getUint16(at + 30, true);
    const commentLength = view.getUint16(at + 32, true);
    const offset = view.getUint32(at + 42, true);
    if ((flags & 1) !== 0) refuse('it is encrypted');
    if (method !== 0 || packed !== size) refuse('a file in it is compressed; Ramona stores its files as they are');
    if ((flags & ~FLAG_UTF8) !== 0) refuse('a file in it is written in a way Ramona does not use');
    if (extraLength !== 0 || commentLength !== 0 || view.getUint16(at + 34, true) !== 0) refuse('its directory carries more than Ramona writes');
    if (nameLength === 0 || nameLength > MAX_NAME_BYTES) refuse('the name of a file in it is too long or missing');
    if (end - at - CENTRAL_HEADER < nameLength) refuse('its directory is cut short');
    const nameBytes = archive.subarray(at + CENTRAL_HEADER, at + CENTRAL_HEADER + nameLength);
    let name = '';
    try {
      name = decoder.decode(nameBytes);
    } catch {
      refuse('the name of a file in it is not text');
    }
    if (!validEntryName(name)) refuse('the name of a file in it is not one Ramona writes');
    if (seen.has(name)) refuse(`the file ${name} is in it twice`);
    seen.add(name);
    const limit = maxEntryBytes(name);
    if (limit === null) refuse(`it holds the file ${name}, which does not belong in it`);
    else if (size > limit) refuse(`the file ${name} is larger than it can be`);

    // The local header says the same again, and the data follows it.
    if (offset !== expected) refuse('its files do not follow one another');
    if (directoryAt - offset < LOCAL_HEADER + nameLength) refuse('a file in it is cut short');
    if (view.getUint32(offset, true) !== LOCAL_SIGNATURE) refuse('a file in it does not start as it should');
    const sameHeader =
      view.getUint16(offset + 6, true) === flags &&
      view.getUint16(offset + 8, true) === method &&
      view.getUint32(offset + 14, true) === checksum &&
      view.getUint32(offset + 18, true) === packed &&
      view.getUint32(offset + 22, true) === size &&
      view.getUint16(offset + 26, true) === nameLength &&
      view.getUint16(offset + 28, true) === 0;
    if (!sameHeader) refuse(`the file ${name} is described in two ways`);
    const localName = archive.subarray(offset + LOCAL_HEADER, offset + LOCAL_HEADER + nameLength);
    if (!localName.every((byte, position) => byte === nameBytes[position])) refuse(`the file ${name} is named in two ways`);
    const dataAt = offset + LOCAL_HEADER + nameLength;
    if (directoryAt - dataAt < size) refuse(`the file ${name} is cut short`);
    const data = archive.subarray(dataAt, dataAt + size);
    if (crc32(data) !== checksum) refuse(`the file ${name} does not have the checksum it should`);
    entries.push({ name, data });
    expected = dataAt + size;
    at += CENTRAL_HEADER + nameLength;
  }
  if (at !== end) refuse('its directory holds more than its files');
  if (expected !== directoryAt) refuse('it holds more than its directory lists');
  return entries;
}
