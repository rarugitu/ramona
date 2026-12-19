// CRC-32 as ZIP files and gzip use it, and as the core uses it to name a ROM
// or a disk image in a saved state (`ImageId` in `crates/ramona-core`):
// ISO 3309, polynomial $EDB88320 in its reflected form, start value and
// final inversion of all ones. RFC 1952, section 8, describes it.
//
// Plain arithmetic on bytes: used by the page and by the unit tests.

const TABLE = new Uint32Array(256);
for (let index = 0; index < 256; index += 1) {
  let value = index;
  for (let bit = 0; bit < 8; bit += 1) value = (value & 1) !== 0 ? 0xedb88320 ^ (value >>> 1) : value >>> 1;
  TABLE[index] = value >>> 0;
}

/**
 * The CRC-32 of `data`. To go on with more bytes, pass the result so far as
 * `before`: `crc32(b, crc32(a))` is the checksum of `a` followed by `b`.
 */
export function crc32(data: Uint8Array, before = 0): number {
  let crc = ~before >>> 0;
  for (let index = 0; index < data.length; index += 1) {
    crc = (TABLE[(crc ^ (data[index] as number)) & 0xff] as number) ^ (crc >>> 8);
  }
  return ~crc >>> 0;
}

/** A CRC-32 as the core writes it in its JSON documents: eight small hexadecimal digits. */
export function crc32Hex(data: Uint8Array): string {
  return crc32(data).toString(16).padStart(8, '0');
}
