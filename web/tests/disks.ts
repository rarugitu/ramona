// Made-up disk images for the tests. No Workbench disk, no game and no
// other copyrighted disk is used anywhere in this repository: these are
// bytes from a formula, with the few fields of AmigaDOS filled in that the
// library reads.

/** Bytes of a standard double-density disk image. */
export const DISK_SIZE = 901_120;
/** Bytes of one track in an image. */
export const TRACK_SIZE = 11 * 512;

/** Bytes from a fixed formula, the same on every run (the generator of `tests/unit/helpers.ts`). */
export function diskBytes(seed: number): Uint8Array<ArrayBuffer> {
  const bytes = new Uint8Array(DISK_SIZE);
  let state = seed >>> 0;
  for (let index = 0; index < bytes.length; index += 1) {
    state = (Math.imul(state, 1664525) + 1013904223) >>> 0;
    bytes[index] = state >>> 24;
  }
  return bytes;
}

/**
 * A disk image that carries a volume name where AmigaDOS keeps it. Only
 * what the library looks at is there: the letters `DOS` and a zero at the
 * start of the boot block, and the root block in the middle of the disk
 * (block 880) with the type 2 in its first word, the secondary type 1 in
 * its last, the name as a length byte and up to 30 characters from the
 * word 20 from the end, and in word 5 the checksum that makes the words of
 * the block add up to zero. The layout is the one that
 * `crates/ramona-disk/src/amigados.rs` reads, from the sources named there
 * ("The AmigaDOS Manual", third edition, chapter 9). Everything else is
 * zero: the disk is not bootable and holds no files.
 */
export function namedDisk(volume: string, seed = 0): Uint8Array<ArrayBuffer> {
  const image = new Uint8Array(DISK_SIZE);
  const view = new DataView(image.buffer);
  image.set([0x44, 0x4f, 0x53, 0x00]);
  const root = 880 * 512;
  view.setUint32(root, 2);
  view.setUint32(root + 508, 1);
  const name = new TextEncoder().encode(volume).subarray(0, 30);
  image[root + 432] = name.length;
  image.set(name, root + 433);
  let sum = 0;
  for (let at = 0; at < 512; at += 4) sum = (sum + view.getUint32(root + at)) >>> 0;
  view.setUint32(root + 20, (-sum) >>> 0);
  // Something that tells two disks with the same name apart, outside the two blocks.
  view.setUint32(2 * 512, seed);
  return image;
}

/** A file that starts like a DMS archive: the four letters such files begin with, and bytes from a formula. */
export function dmsLikeBytes(): Uint8Array<ArrayBuffer> {
  const bytes = diskBytes(99).slice(0, 4096);
  bytes.set(new TextEncoder().encode('DMS!'));
  return bytes;
}
