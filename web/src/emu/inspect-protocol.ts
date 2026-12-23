// The messages between the page and the worker that reads imported files.

/** What the core found in a file: see `Core.inspectDisks`. */
export interface InspectedFile {
  json: string;
  images: Uint8Array<ArrayBuffer>[];
  picture: Uint8Array<ArrayBuffer> | null;
}

export interface ToInspector {
  id: number;
  coreUrl: string;
  name: string;
  data: Uint8Array;
}

export type FromInspector = { id: number; ok: true } & InspectedFile | { id: number; ok: false; reason: string };
