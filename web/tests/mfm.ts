// A standard AmigaDOS floppy track as the words a program hands to the disk
// controller, for the test ROM that writes one. Written for the tests, from
// the manuals; the core has its own encoder (`crates/ramona-disk/src/mfm.rs`,
// which also explains the sources at length), and a test that lets the
// machine write these words and then reads sectors back from the core
// checks one against the other.
//
// Sources:
//
// - "Amiga ROM Kernel Reference Manual: Devices" (third edition), appendix C
//   "Floppy Boot Process and Physical Layout": the layout of a sector (two
//   null bytes, two sync words $4489, four bytes of format, track, sector
//   and sectors until the gap, 16 bytes of label, two checksums, 512 bytes
//   of data), and the rule that a longword or block is encoded as all its
//   odd bits followed by all its even bits.
// - "Amiga Hardware Reference Manual" (third edition), chapter 8: the MFM
//   rule. A 1 is written as 01; a 0 as 10 after a 0 and as 00 after a 1.
// - "Amiga Disk Drives Inside and Out" (Abacus, 1989), section 9.3.3: a
//   checksum is the exclusive-or of the encoded longwords of its area, with
//   the clock bits masked out ($55555555).

/** Bytes of one track in a disk image: 11 sectors of 512 bytes. */
export const TRACK_DATA_BYTES = 11 * 512;
/** Words of one encoded sector: 544 bytes, each of which becomes a word. */
export const SECTOR_WORDS = 544;

const SYNC = 0x4489;

/** The data bits of a track in the order in which they are recorded, with the places of the sync words. */
class Bits {
  /** 0 or 1 for a data bit; -1 for a sync word, which stands for 8 bits. */
  readonly items: number[] = [];

  byte(value: number): void {
    for (let bit = 7; bit >= 0; bit -= 1) this.items.push((value >> bit) & 1);
  }

  sync(): void {
    this.items.push(-1);
  }

  /** A longword or a block: first the odd-numbered bits of all its bytes, then the even-numbered ones. */
  block(bytes: readonly number[]): void {
    for (const first of [7, 6]) {
      for (const value of bytes) {
        for (let bit = first; bit >= 0; bit -= 2) this.items.push((value >> bit) & 1);
      }
    }
  }
}

function longBytes(value: number): number[] {
  return [(value >>> 24) & 0xff, (value >>> 16) & 0xff, (value >>> 8) & 0xff, value & 0xff];
}

/** The checksum of an area, worked out on the bytes before encoding. */
function checksum(bytes: readonly number[]): number {
  let sum = 0;
  for (let at = 0; at < bytes.length; at += 4) {
    const long = (((bytes[at] ?? 0) << 24) | ((bytes[at + 1] ?? 0) << 16) | ((bytes[at + 2] ?? 0) << 8) | (bytes[at + 3] ?? 0)) >>> 0;
    sum ^= ((long >>> 1) ^ long) & 0x5555_5555;
  }
  return sum >>> 0;
}

/**
 * The words of a standard track: `gapBytes` null bytes, the eleven sectors
 * of `data` with the headers of track `track`, and `gapBytes` null bytes
 * again.
 */
export function standardTrackWords(data: Uint8Array, track: number, gapBytes: number): number[] {
  if (data.length !== TRACK_DATA_BYTES) throw new Error(`a track holds ${TRACK_DATA_BYTES} bytes`);
  const bits = new Bits();
  for (let index = 0; index < gapBytes; index += 1) bits.byte(0);
  for (let sector = 0; sector < 11; sector += 1) {
    const info = [0xff, track, sector, 11 - sector];
    const label = new Array<number>(16).fill(0);
    const content = Array.from(data.subarray(sector * 512, (sector + 1) * 512));
    bits.byte(0);
    bits.byte(0);
    bits.sync();
    bits.sync();
    bits.block(info);
    bits.block(label);
    bits.block(longBytes(checksum([...info, ...label])));
    bits.block(longBytes(checksum(content)));
    bits.block(content);
  }
  for (let index = 0; index < gapBytes; index += 1) bits.byte(0);

  // The MFM rule: a clock cell in front of every data cell, set only between two zeros.
  const cells: number[] = [];
  let previous = 0;
  for (const item of bits.items) {
    if (item < 0) {
      for (let bit = 15; bit >= 0; bit -= 1) cells.push((SYNC >> bit) & 1);
      previous = 1;
      continue;
    }
    cells.push(previous === 0 && item === 0 ? 1 : 0, item);
    previous = item;
  }
  const words: number[] = [];
  for (let at = 0; at < cells.length; at += 16) {
    let word = 0;
    for (let bit = 0; bit < 16; bit += 1) word = (word << 1) | (cells[at + bit] ?? 0);
    words.push(word);
  }
  return words;
}
