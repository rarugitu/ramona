// How large a PNG file says its picture is, without decoding it. The layout
// is that of the PNG specification (W3C): 8 bytes of signature, and then the
// chunk IHDR, which is 13 bytes long and begins with the width and the
// height as 32-bit numbers, the highest byte first.

/** The most pixels a picture of a state can have on a side. Those that Ramona makes are far smaller; a later version may make larger ones. */
export const MAX_PICTURE_SIDE = 1024;

const SIGNATURE = [0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a];
const HEADER = [0, 0, 0, 13, 0x49, 0x48, 0x44, 0x52];
const FIRST_CHUNK_END = SIGNATURE.length + HEADER.length + 13 + 4;

/** The size that a PNG file declares, or `null` if the bytes do not begin like one. */
export function pngSize(file: Uint8Array): { width: number; height: number } | null {
  if (file.length < FIRST_CHUNK_END) return null;
  if (![...SIGNATURE, ...HEADER].every((byte, index) => file[index] === byte)) return null;
  const view = new DataView(file.buffer, file.byteOffset, file.length);
  return { width: view.getUint32(16), height: view.getUint32(20) };
}
