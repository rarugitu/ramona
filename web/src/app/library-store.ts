// The game library in the browser's storage: the disk images as they were
// imported, the games that use them, and what machines wrote to their disks.
// The database itself is described in `database.ts`; this file owns six of
// its stores:
//
// - `disk-meta`: one record per stored disk image ({@link StoredDisk}),
//   keyed by the SHA-256 of the plain image.
// - `disk-data`: the bytes of each image, under the same key. An image is
//   written once and never changed afterwards (requirement DISK-3).
//   Identical images have the same key and are stored once (LIB-2).
// - `games`: one record per library entry ({@link StoredGame}), keyed by its
//   `id`. A game names its disks by their SHA-256.
// - `disk-changes`: the tracks a machine wrote to one disk of one game. The
//   key is `[disk id, track]`, where the disk id is the `id` of the
//   {@link GameDisk}; the value is a {@link StoredTrack}.
// - `disk-changes-meta`: one {@link ChangeSummary} per disk that has
//   changes, keyed by `diskId`, so that the screens can say what is stored
//   without loading it.
// - `game-pictures`: the bytes of the picture the user chose for a game,
//   keyed by the game's `id`. The game's record says that there is one.
//
// Every operation is one transaction, so it happens completely or not at
// all, and a write that is interrupted leaves what was there before
// (requirement DATA-2). Listing never loads the bytes of an image
// (constraint A6 in PRD section 9).

import type { TrackChange, TrackForm } from '../emu/disk-changes.ts';
import { finished, request, STORES } from './database.ts';
import { readGameSettings, type StoredDisk, type StoredGame } from './library-model.ts';

/** One changed track as it is stored. */
export interface StoredTrack {
  form: TrackForm;
  /** For bit cells: how many there are. For sectors: 0. */
  bits: number;
  data: ArrayBuffer;
  /** For a track from a file of saves whose game is not in the library: which sectors are known (`TrackChange.known`). */
  known?: number;
}

/** A track as it is stored. */
export function toStored(change: TrackChange): StoredTrack {
  return { form: change.form, bits: change.bits, data: ownBuffer(change.data), ...(change.known === undefined ? {} : { known: change.known }) };
}

/** A stored track as a change. */
export function fromStored(track: number, value: StoredTrack): TrackChange {
  return { track, form: value.form, bits: value.bits, data: new Uint8Array(value.data), ...(value.known === undefined ? {} : { known: value.known }) };
}

/** How much is stored for one disk of one game. */
export interface ChangeSummary {
  /** The `id` of the game's disk. */
  diskId: string;
  /** The image the changes belong to. */
  sha256: string;
  /** How many tracks are stored. */
  tracks: number;
  /** How many of them are kept as bit cells, because they are no standard tracks. */
  bitCellTracks: number;
  bytes: number;
  /** When the last change was stored, as an ISO 8601 time. */
  updatedAt: string;
}

/** A copy of exactly these bytes with a buffer of its own: a view may show a part of a larger buffer. */
function ownBuffer(data: Uint8Array): ArrayBuffer {
  return data.slice().buffer;
}

/** Every key of the changes of one disk. */
function tracksOf(diskId: string): IDBKeyRange {
  return IDBKeyRange.bound([diskId, 0], [diskId, Number.MAX_SAFE_INTEGER]);
}

export class LibraryStore {
  readonly #database: IDBDatabase;

  constructor(database: IDBDatabase) {
    this.#database = database;
  }

  // ----- Disk images -----

  /** The stored disk images, without their bytes. */
  async listDisks(): Promise<StoredDisk[]> {
    const transaction = this.#database.transaction(STORES.diskMeta, 'readonly');
    return (await request(transaction.objectStore(STORES.diskMeta).getAll())) as StoredDisk[];
  }

  /** Stores a disk image, unless an identical one is stored already. */
  async putDisk(disk: StoredDisk, data: Uint8Array): Promise<'added' | 'already-stored'> {
    const transaction = this.#database.transaction([STORES.diskMeta, STORES.diskData], 'readwrite');
    const done = finished(transaction);
    const meta = transaction.objectStore(STORES.diskMeta);
    const existing = await request(meta.getKey(disk.sha256));
    if (existing !== undefined) {
      await done;
      return 'already-stored';
    }
    meta.put(disk);
    transaction.objectStore(STORES.diskData).put(ownBuffer(data), disk.sha256);
    await done;
    return 'added';
  }

  /** The bytes of a stored disk image as it was imported, or `null` if there is none with this checksum. */
  async diskBytes(sha256: string): Promise<Uint8Array<ArrayBuffer> | null> {
    const transaction = this.#database.transaction(STORES.diskData, 'readonly');
    const buffer = (await request(transaction.objectStore(STORES.diskData).get(sha256))) as ArrayBuffer | undefined;
    return buffer === undefined ? null : new Uint8Array(buffer);
  }

  // ----- Games -----

  async listGames(): Promise<StoredGame[]> {
    const transaction = this.#database.transaction(STORES.games, 'readonly');
    const games = (await request(transaction.objectStore(STORES.games).getAll())) as StoredGame[];
    return games.map((game) => ({ ...game, settings: readGameSettings({ ...game.settings }) }));
  }

  /**
   * Writes and removes games in one step, and then removes every disk image
   * that no game uses any more, and, for the disks named in `forget`, what
   * was written to them. `pictures` sets the chosen pictures of games, or
   * takes them away (`null`); a game that goes takes its picture along.
   * Returns the checksums of the images that went.
   */
  async changeGames(change: {
    put?: readonly StoredGame[];
    remove?: readonly string[];
    forget?: readonly string[];
    pictures?: readonly (readonly [gameId: string, data: Uint8Array | null])[];
  }): Promise<string[]> {
    const names = [STORES.games, STORES.diskMeta, STORES.diskData, STORES.changes, STORES.changesMeta, STORES.gamePictures];
    const transaction = this.#database.transaction(names, 'readwrite');
    const done = finished(transaction);
    const games = transaction.objectStore(STORES.games);
    for (const game of change.put ?? []) games.put(game);
    for (const id of change.remove ?? []) {
      games.delete(id);
      transaction.objectStore(STORES.gamePictures).delete(id);
    }
    for (const [gameId, data] of change.pictures ?? []) {
      if (data === null) transaction.objectStore(STORES.gamePictures).delete(gameId);
      else transaction.objectStore(STORES.gamePictures).put(ownBuffer(data), gameId);
    }
    for (const diskId of change.forget ?? []) {
      transaction.objectStore(STORES.changes).delete(tracksOf(diskId));
      transaction.objectStore(STORES.changesMeta).delete(diskId);
    }
    // Read back inside the same transaction: it sees what was just written.
    const left = (await request(games.getAll())) as StoredGame[];
    const used = new Set(left.flatMap((game) => game.disks.map((disk) => disk.sha256)));
    const stored = (await request(transaction.objectStore(STORES.diskMeta).getAllKeys())) as string[];
    const unused = stored.filter((sha256) => !used.has(sha256));
    for (const sha256 of unused) {
      transaction.objectStore(STORES.diskMeta).delete(sha256);
      transaction.objectStore(STORES.diskData).delete(sha256);
    }
    await done;
    return unused;
  }

  /** Removes every game and every disk image. What was written to their disks stays unless `withChanges` is set. */
  async deleteAllGames(withChanges: boolean): Promise<void> {
    const names = [STORES.games, STORES.diskMeta, STORES.diskData, STORES.changes, STORES.changesMeta, STORES.gamePictures];
    const transaction = this.#database.transaction(names, 'readwrite');
    const done = finished(transaction);
    for (const name of [STORES.games, STORES.diskMeta, STORES.diskData, STORES.gamePictures]) transaction.objectStore(name).clear();
    if (withChanges) for (const name of [STORES.changes, STORES.changesMeta]) transaction.objectStore(name).clear();
    await done;
  }

  /** The bytes of the picture the user chose for a game, or `null`. */
  async gamePicture(gameId: string): Promise<Uint8Array<ArrayBuffer> | null> {
    const transaction = this.#database.transaction(STORES.gamePictures, 'readonly');
    const buffer = (await request(transaction.objectStore(STORES.gamePictures).get(gameId))) as ArrayBuffer | undefined;
    return buffer === undefined ? null : new Uint8Array(buffer);
  }

  // ----- What machines wrote -----

  /** What is stored for each disk that has changes. */
  async listChanges(): Promise<ChangeSummary[]> {
    const transaction = this.#database.transaction(STORES.changesMeta, 'readonly');
    return (await request(transaction.objectStore(STORES.changesMeta).getAll())) as ChangeSummary[];
  }

  /** The stored tracks of one disk, in rising order. */
  async changesOf(diskId: string): Promise<TrackChange[]> {
    const transaction = this.#database.transaction(STORES.changes, 'readonly');
    const store = transaction.objectStore(STORES.changes);
    const [keys, values] = await Promise.all([request(store.getAllKeys(tracksOf(diskId))), request(store.getAll(tracksOf(diskId)))]);
    return (values as StoredTrack[]).map((value, index): TrackChange => {
      const key = keys[index] as [string, number];
      return fromStored(key[1], value);
    });
  }

  /**
   * Stores changed tracks of a disk and forgets others, in one step: after
   * it the disk has all of them or, if the step is interrupted, what it had
   * before. Returns what is stored for the disk now, or `null` if nothing is.
   */
  async storeChanges(
    diskId: string,
    sha256: string,
    store: readonly TrackChange[],
    forget: readonly number[] = [],
    now: Date = new Date(),
  ): Promise<ChangeSummary | null> {
    const transaction = this.#database.transaction([STORES.changes, STORES.changesMeta], 'readwrite');
    const done = finished(transaction);
    const tracks = transaction.objectStore(STORES.changes);
    const meta = transaction.objectStore(STORES.changesMeta);
    const before = (await request(meta.get(diskId))) as ChangeSummary | undefined;
    const summary: ChangeSummary = before ?? { diskId, sha256, tracks: 0, bitCellTracks: 0, bytes: 0, updatedAt: now.toISOString() };

    const touched = [...new Set([...store.map((change) => change.track), ...forget])];
    const old = (await Promise.all(touched.map((track) => request(tracks.get([diskId, track]))))) as (StoredTrack | undefined)[];
    for (const record of old) {
      if (record === undefined) continue;
      summary.tracks -= 1;
      summary.bytes -= record.data.byteLength;
      if (record.form === 'bit-cells') summary.bitCellTracks -= 1;
    }
    for (const track of forget) tracks.delete([diskId, track]);
    // In turn: of two changes to one track, the later one is what stays.
    const last = new Map(store.map((change) => [change.track, change]));
    for (const change of last.values()) {
      const record = toStored(change);
      tracks.put(record, [diskId, change.track]);
      summary.tracks += 1;
      summary.bytes += record.data.byteLength;
      if (record.form === 'bit-cells') summary.bitCellTracks += 1;
    }
    summary.updatedAt = now.toISOString();
    if (summary.tracks <= 0) meta.delete(diskId);
    else meta.put(summary);
    await done;
    return summary.tracks <= 0 ? null : summary;
  }

  /** Forgets everything that was written to these disks: they are the imported images again. */
  async deleteChanges(diskIds: readonly string[]): Promise<void> {
    const transaction = this.#database.transaction([STORES.changes, STORES.changesMeta], 'readwrite');
    const done = finished(transaction);
    for (const diskId of diskIds) {
      transaction.objectStore(STORES.changes).delete(tracksOf(diskId));
      transaction.objectStore(STORES.changesMeta).delete(diskId);
    }
    await done;
  }

  async deleteAllChanges(): Promise<void> {
    const transaction = this.#database.transaction([STORES.changes, STORES.changesMeta], 'readwrite');
    const done = finished(transaction);
    transaction.objectStore(STORES.changes).clear();
    transaction.objectStore(STORES.changesMeta).clear();
    await done;
  }
}
