// Turning what the user picked or dropped into a flat list of files.
//
// A drop can contain folders. Browsers expose them through the entry
// interface (`webkitGetAsEntry`), which Safari and Chrome both have. Where
// it is missing, the plain list of dropped files is used instead: then only
// files, not folders, can be read (iPad readiness rule 3 in PRD section 7.1).

import { MAX_IMPORT_FILES, type CandidateFile } from './rom-import.ts';

/** How deep folders are followed. Amiga Forever's `rom` folder is flat. */
export const MAX_FOLDER_DEPTH = 8;

/** The part of a file-system entry that the walk needs. */
export interface EntryLike {
  readonly isFile: boolean;
  readonly isDirectory: boolean;
  readonly name: string;
}

export interface FileEntryLike extends EntryLike {
  file(success: (file: File) => void, failure?: (error: unknown) => void): void;
}

export interface DirectoryEntryLike extends EntryLike {
  createReader(): {
    readEntries(success: (entries: EntryLike[]) => void, failure?: (error: unknown) => void): void;
  };
}

export interface CollectedFiles {
  files: CandidateFile[];
  /** There were more files than the limit; the rest were not collected. */
  truncated: boolean;
}

export function candidateFromFile(file: File, name: string = file.name): CandidateFile {
  return {
    name,
    size: file.size,
    read: async () => new Uint8Array(await file.arrayBuffer()),
  };
}

function readAllEntries(directory: DirectoryEntryLike): Promise<EntryLike[]> {
  const reader = directory.createReader();
  const all: EntryLike[] = [];
  return new Promise((resolve, reject) => {
    // A reader hands out its entries in portions, and an empty portion
    // marks the end.
    const next = (): void => {
      reader.readEntries((portion) => {
        if (portion.length === 0) {
          resolve(all);
          return;
        }
        all.push(...portion);
        next();
      }, reject);
    };
    next();
  });
}

function fileOf(entry: FileEntryLike): Promise<File> {
  return new Promise((resolve, reject) => {
    entry.file(resolve, reject);
  });
}

/**
 * Walks entries and the folders below them, and collects the files in
 * name order. An entry that cannot be read becomes a file whose `read`
 * fails, so that it still appears in the import report.
 */
export async function walkEntries(
  entries: readonly EntryLike[],
  limit: number = MAX_IMPORT_FILES,
  maxDepth: number = MAX_FOLDER_DEPTH,
): Promise<CollectedFiles> {
  const files: CandidateFile[] = [];
  let truncated = false;

  const visit = async (entry: EntryLike, path: string, depth: number): Promise<void> => {
    if (truncated) return;
    const name = path === '' ? entry.name : `${path}/${entry.name}`;
    if (entry.isFile) {
      if (files.length >= limit) {
        truncated = true;
        return;
      }
      try {
        files.push(candidateFromFile(await fileOf(entry as FileEntryLike), name));
      } catch {
        files.push(unreadable(name));
      }
      return;
    }
    if (entry.isDirectory) {
      if (depth >= maxDepth) return;
      let children: EntryLike[];
      try {
        children = await readAllEntries(entry as DirectoryEntryLike);
      } catch {
        files.push(unreadable(name));
        return;
      }
      children.sort((a, b) => a.name.localeCompare(b.name));
      for (const child of children) await visit(child, name, depth + 1);
    }
  };

  for (const entry of entries) await visit(entry, '', 0);
  return { files, truncated };
}

function unreadable(name: string): CandidateFile {
  return {
    name,
    size: 0,
    read: () => Promise.reject(new Error('unreadable')),
  };
}

/**
 * Collects the files of a drop. The entries have to be taken from the event
 * before anything asynchronous happens, because the browser empties the
 * transfer once the event handler returns; this function does that in its
 * first, synchronous part.
 */
export function collectDroppedFiles(transfer: DataTransfer): Promise<CollectedFiles> {
  const entries: EntryLike[] = [];
  const loose: File[] = [];
  let entriesWork = true;

  for (const item of Array.from(transfer.items)) {
    if (item.kind !== 'file') continue;
    const entry = typeof item.webkitGetAsEntry === 'function' ? item.webkitGetAsEntry() : null;
    const file = item.getAsFile();
    if (entry !== null) {
      // For a plain file the browser hands over the file itself, here and
      // now; asking the entry for it later is a detour that can fail. The
      // entry is needed for what only it can do: listing a folder.
      entries.push(entry.isFile && file !== null ? droppedFile(file) : (entry as unknown as EntryLike));
      continue;
    }
    entriesWork = false;
    if (file !== null) loose.push(file);
  }

  if (entries.length > 0 && entriesWork) return walkEntries(entries);

  // Fallback: the plain list of files.
  const files = loose.length > 0 ? loose : Array.from(transfer.files);
  return Promise.resolve(collectPickedFiles(files));
}

const ROM_SIZES: readonly number[] = [262_144, 524_288];

/** Whether a file is named or sized like a Kickstart. What it is in truth is found out by its content. */
export function looksLikeRom(file: { readonly name: string; readonly size: number }): boolean {
  if (/\.rom$/i.test(file.name)) return true;
  return ROM_SIZES.includes(file.size) && !/\.(adf|adz|gz|zip|dms|ipf|rp9)$/i.test(file.name);
}

/**
 * Sorts files that were added where games are expected (requirement ROM-2:
 * ROMs can be dropped anywhere). With ROMs and no disk among them, as in a
 * folder of ROMs, everything goes to the ROM import, which reports the other
 * files too.
 */
export function sortFiles({ files, truncated }: CollectedFiles): { roms: CollectedFiles; games: CollectedFiles } {
  const roms = files.filter(looksLikeRom);
  const rest = files.filter((file) => !looksLikeRom(file));
  const disks = rest.some((file) => /\.(adf|adz|gz|zip|dms|ipf|rp9)$/i.test(file.name) || file.size === 901_120);
  if (roms.length > 0 && !disks) return { roms: { files, truncated }, games: { files: [], truncated: false } };
  return { roms: { files: roms, truncated: false }, games: { files: rest, truncated } };
}

/** A dropped file in the shape of an entry, so that it takes its place in the walk. */
function droppedFile(file: File): FileEntryLike {
  return { isFile: true, isDirectory: false, name: file.name, file: (success) => success(file) };
}

/** Files from a file picker. A folder picker supplies each file's path inside the folder. */
export function collectPickedFiles(picked: Iterable<File>): CollectedFiles {
  const all = Array.from(picked);
  const files = all.slice(0, MAX_IMPORT_FILES).map((file) => {
    const path = file.webkitRelativePath;
    return candidateFromFile(file, path !== undefined && path !== '' ? path : file.name);
  });
  return { files, truncated: all.length > MAX_IMPORT_FILES };
}
