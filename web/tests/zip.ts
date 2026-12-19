// A writer for small ZIP archives, for the tests: enough of PKWARE's
// APPNOTE to make an archive that the app's own reader opens. Files are
// stored as they are, or deflated by a function the test supplies.

/** The table of CRC-32 (ISO 3309, as used by ZIP and gzip): polynomial $EDB88320, reflected. */
const CRC_TABLE = Uint32Array.from({ length: 256 }, (_, index) => {
  let value = index;
  for (let bit = 0; bit < 8; bit += 1) value = value & 1 ? 0xedb88320 ^ (value >>> 1) : value >>> 1;
  return value >>> 0;
});

export function crc32(data: Uint8Array): number {
  let crc = 0xffffffff;
  for (const byte of data) crc = (CRC_TABLE[(crc ^ byte) & 0xff] as number) ^ (crc >>> 8);
  return (crc ^ 0xffffffff) >>> 0;
}

export interface ZipFile {
  name: string;
  data: Uint8Array;
  /** Compresses the data with raw deflate. Left out: the file is stored as it is. */
  deflate?: (data: Uint8Array) => Uint8Array;
}

export function storedZip(files: readonly ZipFile[]): Uint8Array<ArrayBuffer> {
  const parts: Uint8Array[] = [];
  const directory: Uint8Array[] = [];
  let offset = 0;
  for (const file of files) {
    const name = new TextEncoder().encode(file.name);
    const body = file.deflate === undefined ? file.data : file.deflate(file.data);
    // What the local header and the directory entry share: version needed,
    // flags, method, time, date, checksum, the two sizes, the two lengths.
    const common = new DataView(new ArrayBuffer(26));
    common.setUint16(0, 20, true);
    common.setUint16(4, file.deflate === undefined ? 0 : 8, true);
    common.setUint32(10, crc32(file.data), true);
    common.setUint32(14, body.length, true);
    common.setUint32(18, file.data.length, true);
    common.setUint16(22, name.length, true);
    const shared = new Uint8Array(common.buffer);

    const local = new Uint8Array(4 + shared.length + name.length);
    new DataView(local.buffer).setUint32(0, 0x04034b50, true);
    local.set(shared, 4);
    local.set(name, 4 + shared.length);

    // Signature, version made by, the shared part, comment length, disk
    // number, two kinds of attributes, the offset of the local header.
    const entry = new Uint8Array(6 + shared.length + 14 + name.length);
    const entryView = new DataView(entry.buffer);
    entryView.setUint32(0, 0x02014b50, true);
    entryView.setUint16(4, 20, true);
    entry.set(shared, 6);
    entryView.setUint32(6 + shared.length + 10, offset, true);
    entry.set(name, 6 + shared.length + 14);

    parts.push(local, body);
    directory.push(entry);
    offset += local.length + body.length;
  }
  const directorySize = directory.reduce((sum, entry) => sum + entry.length, 0);
  const end = new DataView(new ArrayBuffer(22));
  end.setUint32(0, 0x06054b50, true);
  end.setUint16(8, files.length, true);
  end.setUint16(10, files.length, true);
  end.setUint32(12, directorySize, true);
  end.setUint32(16, offset, true);

  const archive = new Uint8Array(offset + directorySize + 22);
  let at = 0;
  for (const part of [...parts, ...directory, new Uint8Array(end.buffer)]) {
    archive.set(part, at);
    at += part.length;
  }
  return archive;
}
