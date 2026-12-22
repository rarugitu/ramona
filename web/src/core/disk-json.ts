// Reading what the core says about a file that was offered to the game
// library, and about a disk that was to be formatted: the JSON documents of
// `ramona_disk_inspect` and `ramona_disk_format`. The other side is
// `inspect_json` and `format_json` in `crates/ramona-wasm/src/session.rs`.

import { CoreFormatError, isRecord, parseJson, readSize, readString } from './rom-json.ts';

/** A disk image found in a file. */
export interface InspectedImage {
  /** The name of the file, or the path of the image inside a ZIP archive; a compressed image has the ending of the plain one. */
  name: string;
  /** `plain`, `gzip` or `zip`. */
  packing: string;
  size: number;
  /** The volume name of an AmigaDOS disk, or `null`: many game disks have none. */
  volume: string | null;
  /** The disk starts with the characters `DOS`. */
  dos: boolean;
  /** Its boot block also has a correct checksum: Kickstart would start it. */
  bootable: boolean;
}

/** The groups the core's reasons fall into. */
export const SKIP_KINDS = ['empty', 'not-a-disk-image', 'wrong-size', 'unsupported', 'damaged', 'too-large', 'missing'] as const;
export type SkipKind = (typeof SKIP_KINDS)[number];

/** Something in a file that is no disk image Ramona reads. */
export interface InspectedSkip {
  name: string;
  /** The group of the reason; `other` for one this version of the shell does not know. */
  kind: SkipKind | 'other';
  /** For `unsupported`: which format, such as `dms`. Otherwise `null`. */
  format: string | null;
  /** The core's reason in one sentence. */
  reason: string;
}

/** What an RP9 package says about its title (requirement LIB-17), in the words of its manifest. */
export interface InspectedPackage {
  title: string | null;
  /** The model of the machine, such as `a-1200`. */
  system: string | null;
  /** The version of the Kickstart, such as `310`. */
  rom: string | null;
  video: string | null;
}

export interface Inspection {
  images: InspectedImage[];
  skipped: InspectedSkip[];
  /** Only for an RP9 package. The images are then in the order in which its title uses them. */
  package?: InspectedPackage;
}

function readOptional(record: Record<string, unknown>, key: string): string | null {
  return record[key] === null ? null : readString(record, key);
}

/** Reads the answer of `ramona_disk_inspect`. */
export function parseInspection(json: string): Inspection {
  const value = parseJson(json);
  if (!isRecord(value)) throw new CoreFormatError('the answer about a file is not an object');
  const images = value['images'];
  const skipped = value['skipped'];
  if (!Array.isArray(images)) throw new CoreFormatError('"images" is not a list');
  if (!Array.isArray(skipped)) throw new CoreFormatError('"skipped" is not a list');
  const about = value['package'];
  if (about !== undefined && !isRecord(about)) throw new CoreFormatError('"package" is not an object');
  return {
    images: images.map((item: unknown): InspectedImage => {
      if (!isRecord(item)) throw new CoreFormatError('a disk image is not an object');
      return {
        name: readString(item, 'name'),
        packing: readString(item, 'packing'),
        size: readSize(item, 'size'),
        volume: readOptional(item, 'volume'),
        dos: item['dos'] === true,
        bootable: item['bootable'] === true,
      };
    }),
    skipped: skipped.map((item: unknown): InspectedSkip => {
      if (!isRecord(item)) throw new CoreFormatError('a skipped file is not an object');
      const kind = readString(item, 'kind');
      return {
        name: readString(item, 'name'),
        kind: (SKIP_KINDS as readonly string[]).includes(kind) ? (kind as SkipKind) : 'other',
        format: readOptional(item, 'format'),
        reason: readString(item, 'reason'),
      };
    }),
    ...(about === undefined
      ? {}
      : { package: { title: readOptional(about, 'title'), system: readOptional(about, 'system'), rom: readOptional(about, 'rom'), video: readOptional(about, 'video') } }),
  };
}

/** Reads the answer of `ramona_disk_format`: `null` if the disk was made, and otherwise what is wrong with its name, as a sentence. */
export function parseFormatAnswer(json: string): string | null {
  const value = parseJson(json);
  if (!isRecord(value)) throw new CoreFormatError('the answer about a formatted disk is not an object');
  if (value['ok'] === true) return null;
  const message = readString(value, 'message');
  return `${message.slice(0, 1).toUpperCase()}${message.slice(1)}.`;
}
