// What a machine changed on a disk, track by track (requirement DISK-3: the
// imported image is never changed; changes are stored beside it).
//
// A changed track is kept in one of two forms:
//
// - `sectors`: the data of a standard track as a disk image holds it,
//   eleven sectors of 512 bytes. An ADF file can take it.
// - `bit-cells`: the track exactly as it lies on the disk, for a track that
//   is no standard track: a game's own format, or a track written in part.
//   No ADF file can hold it; this form is how Ramona keeps it all the same.
//
// The core hands changes over, and takes them back, as one block of bytes.
// Its layout is described in `crates/ramona-wasm/src/changes.rs`; the two
// functions here that read and write it are the other side of that file.
// Everything in this module is plain arithmetic on bytes, used by the page,
// by the machine's worker and by the unit tests alike.

/** Bytes of one sector. */
export const SECTOR_BYTES = 512;
/** Sectors of a standard track. */
export const TRACK_SECTORS = 11;
/** Bytes of one track in a disk image: 11 sectors of 512 bytes. */
export const TRACK_BYTES = TRACK_SECTORS * SECTOR_BYTES;
/** Every sector of a track, as a set of bits: bit 0 is the first sector. */
export const ALL_SECTORS = (1 << TRACK_SECTORS) - 1;
/** Tracks of a disk: 80 cylinders with two sides. */
export const DISK_TRACKS = 160;
/** Bytes of a standard double-density disk image. */
export const DISK_BYTES = DISK_TRACKS * TRACK_BYTES;

export type TrackForm = 'sectors' | 'bit-cells';

/** One changed track. */
export interface TrackChange {
  /** 0 to 159: twice the cylinder, plus the side. */
  track: number;
  form: TrackForm;
  /** For bit cells: how many there are. For sectors: 0. */
  bits: number;
  /** Sectors: {@link TRACK_BYTES} bytes. Bit cells: as many bytes as the cells need. */
  data: Uint8Array;
  /**
   * For sectors of which only some are known: which, bit 0 for the first.
   * The others are zeroes in `data` and are as in the imported image. Only
   * a file of saves has such tracks, and what was imported from one while
   * its game is not in the library ({@link changedSectors},
   * {@link completeChanges}); a machine and a disk of a game never do.
   */
  known?: number;
}

const FORM_SECTORS = 1;
const FORM_BIT_CELLS = 2;
const RECORD_HEADER = 12;

/** A block is not what the core and this module agreed on. */
export class ChangesFormatError extends Error {
  constructor(message: string) {
    super(`The changes of a disk are not in the expected form: ${message}.`);
    this.name = 'ChangesFormatError';
  }
}

/** Writes changes as the block the core reads. */
export function encodeChanges(changes: readonly TrackChange[]): Uint8Array<ArrayBuffer> {
  const length = changes.reduce((sum, change) => sum + RECORD_HEADER + change.data.length, 0);
  const block = new Uint8Array(length);
  const view = new DataView(block.buffer);
  let at = 0;
  for (const change of changes) {
    if (change.known !== undefined) throw new ChangesFormatError(`track ${change.track} is known only in part`);
    view.setUint16(at, change.track, true);
    view.setUint8(at + 2, change.form === 'sectors' ? FORM_SECTORS : FORM_BIT_CELLS);
    view.setUint32(at + 4, change.form === 'sectors' ? 0 : change.bits, true);
    view.setUint32(at + 8, change.data.length, true);
    block.set(change.data, at + RECORD_HEADER);
    at += RECORD_HEADER + change.data.length;
  }
  return block;
}

/**
 * Reads a block the core wrote. The data of each change is a copy with a
 * buffer of its own, so that it can be stored or sent on.
 */
export function decodeChanges(block: Uint8Array): TrackChange[] {
  const view = new DataView(block.buffer, block.byteOffset, block.byteLength);
  const changes: TrackChange[] = [];
  let at = 0;
  while (at < block.length) {
    if (block.length - at < RECORD_HEADER) throw new ChangesFormatError('a record is cut short');
    const track = view.getUint16(at, true);
    const form = view.getUint8(at + 2);
    const bits = view.getUint32(at + 4, true);
    const length = view.getUint32(at + 8, true);
    if (length > block.length - at - RECORD_HEADER) throw new ChangesFormatError('the data of a record is cut short');
    if (track >= DISK_TRACKS) throw new ChangesFormatError(`there is no track ${track}`);
    const data = block.slice(at + RECORD_HEADER, at + RECORD_HEADER + length);
    if (form === FORM_SECTORS) {
      if (length !== TRACK_BYTES) throw new ChangesFormatError(`a track of sectors has ${length} bytes`);
      changes.push({ track, form: 'sectors', bits: 0, data });
    } else if (form === FORM_BIT_CELLS) {
      if (length !== Math.ceil(bits / 8)) throw new ChangesFormatError(`${bits} bit cells do not fill ${length} bytes`);
      changes.push({ track, form: 'bit-cells', bits, data });
    } else {
      throw new ChangesFormatError(`the form ${form} is unknown`);
    }
    at += RECORD_HEADER + length;
  }
  return changes;
}

/** Whether two rows of bytes are the same. */
export function sameBytes(a: Uint8Array, b: Uint8Array): boolean {
  if (a.length !== b.length) return false;
  for (let index = 0; index < a.length; index += 1) {
    if (a[index] !== b[index]) return false;
  }
  return true;
}

/** The bytes of one track in a disk image, as a view of the image. */
export function trackOf(image: Uint8Array, track: number): Uint8Array {
  return image.subarray(track * TRACK_BYTES, (track + 1) * TRACK_BYTES);
}

/**
 * A changed track of sectors with only the sectors that differ from the
 * imported image: what a file of saves holds of a game's disk (decision
 * D58). Anything else comes back as it is.
 */
export function changedSectors(original: Uint8Array, change: TrackChange): TrackChange {
  if (change.form !== 'sectors' || change.known !== undefined || original.length !== DISK_BYTES) return change;
  const before = trackOf(original, change.track);
  const data = new Uint8Array(TRACK_BYTES);
  let known = 0;
  for (let sector = 0; sector < TRACK_SECTORS; sector += 1) {
    const at = sector * SECTOR_BYTES;
    const now = change.data.subarray(at, at + SECTOR_BYTES);
    if (sameBytes(before.subarray(at, at + SECTOR_BYTES), now)) continue;
    known |= 1 << sector;
    data.set(now, at);
  }
  return { ...change, data, known };
}

function completeTrack(original: Uint8Array, change: TrackChange): TrackChange {
  if (change.known === undefined) return change;
  const data = trackOf(original, change.track).slice();
  for (let sector = 0; sector < TRACK_SECTORS; sector += 1) {
    if ((change.known & (1 << sector)) === 0) continue;
    const at = sector * SECTOR_BYTES;
    data.set(change.data.subarray(at, at + SECTOR_BYTES), at);
  }
  return { track: change.track, form: change.form, bits: change.bits, data };
}

/** The other way round: whole tracks again, with the sectors that are not known from the imported image. */
export function completeChanges(original: Uint8Array, changes: readonly TrackChange[]): TrackChange[] {
  if (original.length !== DISK_BYTES) throw new ChangesFormatError(`a disk image has ${DISK_BYTES} bytes, not ${original.length}`);
  return changes.map((change) => completeTrack(original, change));
}

/** Whether a track is among them of which only some sectors are known. */
export function anyPartial(changes: readonly TrackChange[]): boolean {
  return changes.some((change) => change.known !== undefined);
}

/**
 * A disk image with changes applied: the original with every changed track
 * of sectors in its place. The original is not touched. Tracks kept as bit
 * cells cannot be part of an image; they are named in `missing`, in rising
 * order.
 *
 * Changes are taken in turn, so a later change of a track replaces an
 * earlier one, whatever their forms.
 */
export function applyChanges(
  original: Uint8Array,
  changes: readonly TrackChange[],
): { image: Uint8Array<ArrayBuffer>; missing: number[] } {
  if (original.length !== DISK_BYTES) throw new ChangesFormatError(`a disk image has ${DISK_BYTES} bytes, not ${original.length}`);
  const image = new Uint8Array(original);
  const missing = new Set<number>();
  for (const change of changes) {
    if (change.track >= DISK_TRACKS) throw new ChangesFormatError(`there is no track ${change.track}`);
    if (change.form === 'sectors') {
      if (change.data.length !== TRACK_BYTES) throw new ChangesFormatError(`a track of sectors has ${change.data.length} bytes`);
      image.set(completeTrack(original, change).data, change.track * TRACK_BYTES);
      missing.delete(change.track);
    } else {
      // Under bit cells the image shows the track as it was imported.
      image.set(trackOf(original, change.track), change.track * TRACK_BYTES);
      missing.add(change.track);
    }
  }
  return { image, missing: [...missing].sort((a, b) => a - b) };
}

/**
 * The tracks in which a changed image differs from the original, as changes
 * of sectors: applying them to the original gives the changed image.
 */
export function diffImages(original: Uint8Array, changed: Uint8Array): TrackChange[] {
  if (original.length !== DISK_BYTES || changed.length !== DISK_BYTES) {
    throw new ChangesFormatError(`a disk image has ${DISK_BYTES} bytes`);
  }
  const changes: TrackChange[] = [];
  for (let track = 0; track < DISK_TRACKS; track += 1) {
    const now = trackOf(changed, track);
    if (!sameBytes(trackOf(original, track), now)) changes.push({ track, form: 'sectors', bits: 0, data: now.slice() });
  }
  return changes;
}

/**
 * Sorts changes that arrive from a machine into what has to be stored and
 * what has to be forgotten: a track of sectors that is the same as in the
 * original image again is no change any more, and its stored record goes.
 * Of several changes to one track the last one counts.
 */
export function sortChanges(
  original: Uint8Array | null,
  incoming: readonly TrackChange[],
): { store: TrackChange[]; forget: number[] } {
  const last = new Map<number, TrackChange>();
  for (const change of incoming) last.set(change.track, change);
  const store: TrackChange[] = [];
  const forget: number[] = [];
  for (const change of [...last.values()].sort((a, b) => a.track - b.track)) {
    const unchanged =
      original !== null &&
      original.length === DISK_BYTES &&
      change.form === 'sectors' &&
      change.known === undefined &&
      sameBytes(trackOf(original, change.track), change.data);
    if (unchanged) forget.push(change.track);
    else store.push(change);
  }
  return { store, forget };
}
