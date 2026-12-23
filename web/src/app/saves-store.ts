// Saved states in the browser's storage. The database itself is described
// in `database.ts`; this file owns five of its stores:
//
// - `states`: one {@link StateRecord} per saved state, keyed by its `id`:
//   a slot, the quick save of a game, or its resume point.
// - `state-data`: the bytes of each state, under the same key.
// - `state-pictures`: the small picture of each state, a PNG file, under
//   the same key. A state without a picture has no entry.
// - `load-undo`: one {@link UndoRecord} under the key `last`: the machine
//   as it was just before the last load of a state, and what the library
//   held for the disks that the load changed.
// - `waiting-saves`: one {@link WaitingSave} per imported save whose game
//   is not in the library (requirement DATA-5).
//
// Every operation is one transaction, so it happens completely or not at
// all, and a write that is interrupted leaves what was there before
// (requirement DATA-2): a resume point that is being replaced when the tab
// is ended is still the earlier one afterwards. A load and an import also
// write to the stores of the library (`library-store.ts`), in the same
// transaction as their own records.

import type { TrackChange, TrackForm } from '../emu/disk-changes.ts';
import { finished, giveUp, request, STORES } from './database.ts';
import type { GameDisk, StoredDisk, StoredGame } from './library-model.ts';
import { fromStored, toStored, type ChangeSummary, type StoredTrack } from './library-store.ts';
import { texts } from './texts.ts';
import { reconcileDisk, WAITING_OWNER, type StateRecord, type WaitingSave } from './saves-model.ts';

/** The key of the one record in `load-undo`. */
const UNDO_KEY = 'last';

/** A track as the undo record keeps it. */
export interface UndoTrack {
  track: number;
  form: TrackForm;
  bits: number;
  data: ArrayBuffer;
}

/** What "Undo load" brings back (requirement SAVE-7). */
export interface UndoRecord {
  /** Whose session the load was in: the `id` of a game, or `machine`. */
  owner: string;
  /** When the load happened, as an ISO 8601 time. */
  createdAt: string;
  /** The name of the state that was loaded, to say what is being undone. */
  loaded: string;
  /** The machine as it was just before the load, or `null` if it was off. */
  state: { record: StateRecord; data: ArrayBuffer; picture: ArrayBuffer | null } | null;
  /** For each disk whose stored changes the load replaced: what was stored before. */
  disks: { diskId: string; sha256: string; name: string; tracks: UndoTrack[] }[];
}

/** A state with its bytes and its picture. */
export interface StoredState {
  record: StateRecord;
  data: Uint8Array;
  picture: Uint8Array | null;
}

/** What a load has to bring in line: the tracks a disk holds after it. */
export interface LoadedTracks {
  diskId: string;
  sha256: string;
  name: string;
  /** Every track that differs from the imported image, and no other. */
  tracks: readonly TrackChange[];
}

/** What a load did to the stored changes of a disk. */
export interface ChangedDisk {
  diskId: string;
  name: string;
  /** How many tracks differ between what was stored and what the state carries. */
  differing: number;
  /** What is stored for the disk now, or `null` if nothing is. */
  summary: ChangeSummary | null;
}

/** A disk that a game of the library gets. */
export interface NewDisk {
  gameId: string;
  disk: GameDisk;
}

/** Everything an import of saves writes, in one step. */
export interface ImportWrite {
  /** Disks that games get. */
  disks: readonly NewDisk[];
  /** Disks that must have nothing stored for them: they take tracks of their own. */
  empty: readonly string[];
  /** The image all blank disks share, if a save disk was added: stored unless it is there. */
  blank: { disk: StoredDisk; data: Uint8Array } | null;
  /** Tracks to store under the identity of a disk that has none. */
  changes: readonly LoadedTracks[];
  states: readonly StoredState[];
  waiting: readonly WaitingSave[];
}

function ownBuffer(data: Uint8Array): ArrayBuffer {
  return data.slice().buffer;
}

function tracksOf(diskId: string): IDBKeyRange {
  return IDBKeyRange.bound([diskId, 0], [diskId, Number.MAX_SAFE_INTEGER]);
}

/** Replaces everything stored for a disk by `tracks`, inside a transaction. Returns what is stored then. */
function putTracks(transaction: IDBTransaction, diskId: string, sha256: string, tracks: readonly TrackChange[], mark: Pick<ChangeSummary, 'updatedAt' | 'imported'>): ChangeSummary | null {
  const store = transaction.objectStore(STORES.changes);
  const meta = transaction.objectStore(STORES.changesMeta);
  store.delete(tracksOf(diskId));
  const summary: ChangeSummary = { diskId, sha256, tracks: 0, bitCellTracks: 0, bytes: 0, ...mark };
  for (const change of tracks) {
    const record = toStored(change);
    store.put(record, [diskId, change.track]);
    summary.tracks += 1;
    summary.bytes += record.data.byteLength;
    if (record.form === 'bit-cells') summary.bitCellTracks += 1;
  }
  if (summary.tracks === 0) {
    meta.delete(diskId);
    return null;
  }
  meta.put(summary);
  return summary;
}

async function readTracks(transaction: IDBTransaction, diskId: string): Promise<TrackChange[]> {
  const store = transaction.objectStore(STORES.changes);
  const [keys, values] = await Promise.all([request(store.getAllKeys(tracksOf(diskId))), request(store.getAll(tracksOf(diskId)))]);
  return (values as StoredTrack[]).map((value, index): TrackChange => {
    const key = keys[index] as [string, number];
    return fromStored(key[1], value);
  });
}

export class SaveStore {
  readonly #database: IDBDatabase;

  constructor(database: IDBDatabase) {
    this.#database = database;
  }

  /** Every stored state without bytes and pictures, what waits for its game, and what "Undo load" would bring back: all of one moment. */
  async list(): Promise<{ states: StateRecord[]; waiting: WaitingSave[]; undo: UndoRecord | null }> {
    const transaction = this.#database.transaction([STORES.states, STORES.waitingSaves, STORES.loadUndo], 'readonly');
    const [states, waiting, undo] = await Promise.all([
      request(transaction.objectStore(STORES.states).getAll()) as Promise<StateRecord[]>,
      request(transaction.objectStore(STORES.waitingSaves).getAll()) as Promise<WaitingSave[]>,
      request(transaction.objectStore(STORES.loadUndo).get(UNDO_KEY)) as Promise<UndoRecord | undefined>,
    ]);
    return { states, waiting, undo: undo ?? null };
  }

  /**
   * Stores a state under its `id`, in place of one that is there: after it
   * the new state is stored completely or, if the step is interrupted, the
   * old one is still there, with its own bytes and picture.
   */
  async put(state: StoredState): Promise<void> {
    const transaction = this.#database.transaction([STORES.states, STORES.stateData, STORES.statePictures], 'readwrite');
    const done = finished(transaction);
    this.#write(transaction, state);
    await done;
  }

  #write(transaction: IDBTransaction, state: StoredState): void {
    const id = state.record.id;
    transaction.objectStore(STORES.states).put(state.record);
    transaction.objectStore(STORES.stateData).put(ownBuffer(state.data), id);
    if (state.picture === null) transaction.objectStore(STORES.statePictures).delete(id);
    else transaction.objectStore(STORES.statePictures).put(ownBuffer(state.picture), id);
  }

  /** The bytes of a state, or `null` if there is none with this `id`. */
  async data(id: string): Promise<Uint8Array<ArrayBuffer> | null> {
    const transaction = this.#database.transaction(STORES.stateData, 'readonly');
    const buffer = (await request(transaction.objectStore(STORES.stateData).get(id))) as ArrayBuffer | undefined;
    return buffer === undefined ? null : new Uint8Array(buffer);
  }

  /** The picture of a state as a PNG file, or `null`. */
  async picture(id: string): Promise<Uint8Array<ArrayBuffer> | null> {
    const transaction = this.#database.transaction(STORES.statePictures, 'readonly');
    const buffer = (await request(transaction.objectStore(STORES.statePictures).get(id))) as ArrayBuffer | undefined;
    return buffer === undefined ? null : new Uint8Array(buffer);
  }

  /** Changes records that are stored; one that is gone meanwhile is left out. Returns the changed records. */
  async change(ids: readonly string[], change: (record: StateRecord) => StateRecord): Promise<StateRecord[]> {
    const transaction = this.#database.transaction(STORES.states, 'readwrite');
    const done = finished(transaction);
    const store = transaction.objectStore(STORES.states);
    const changed: StateRecord[] = [];
    for (const id of ids) {
      const record = (await request(store.get(id))) as StateRecord | undefined;
      if (record === undefined) continue;
      const next = { ...change(record), id };
      store.put(next);
      changed.push(next);
    }
    await done;
    return changed;
  }

  /** Deletes states with their bytes and pictures. */
  async delete(ids: readonly string[]): Promise<void> {
    const transaction = this.#database.transaction([STORES.states, STORES.stateData, STORES.statePictures], 'readwrite');
    const done = finished(transaction);
    for (const id of ids) {
      for (const name of [STORES.states, STORES.stateData, STORES.statePictures]) transaction.objectStore(name).delete(id);
    }
    await done;
  }

  /** Deletes every state, the record for "Undo load", and the states that wait for their game. */
  async deleteAll(): Promise<void> {
    const names = [STORES.states, STORES.stateData, STORES.statePictures, STORES.loadUndo, STORES.waitingSaves];
    const transaction = this.#database.transaction(names, 'readwrite');
    const done = finished(transaction);
    for (const name of [STORES.states, STORES.stateData, STORES.statePictures, STORES.loadUndo]) transaction.objectStore(name).clear();
    const waiting = transaction.objectStore(STORES.waitingSaves);
    for (const entry of (await request(waiting.getAll())) as WaitingSave[]) {
      if (entry.kind === 'state') waiting.delete(entry.id);
    }
    await done;
  }

  // ----- Undo load -----

  async undo(): Promise<UndoRecord | null> {
    const transaction = this.#database.transaction(STORES.loadUndo, 'readonly');
    return ((await request(transaction.objectStore(STORES.loadUndo).get(UNDO_KEY))) as UndoRecord | undefined) ?? null;
  }

  async clearUndo(): Promise<void> {
    const transaction = this.#database.transaction(STORES.loadUndo, 'readwrite');
    const done = finished(transaction);
    transaction.objectStore(STORES.loadUndo).delete(UNDO_KEY);
    await done;
  }

  /**
   * After a load: brings the stored changes of the disks in line with the
   * tracks the loaded state carries, and keeps what they replace (the rule
   * is at the top of `saves-model.ts`). One transaction: either every disk
   * is in line and the record for "Undo load" holds what was there, or
   * nothing has changed.
   *
   * `before` is the record for "Undo load" without its disks, or `null` if
   * this load is not to be undone. The record is written if it holds a
   * machine or a disk; otherwise an older one goes, because it would undo
   * something else.
   */
  async applyLoad(
    disks: readonly LoadedTracks[],
    before: Omit<UndoRecord, 'disks'> | null,
    now: Date = new Date(),
  ): Promise<{ changed: ChangedDisk[]; undo: UndoRecord | null }> {
    const transaction = this.#database.transaction([STORES.changes, STORES.changesMeta, STORES.loadUndo], 'readwrite');
    const done = finished(transaction);
    const changed: ChangedDisk[] = [];
    const kept: UndoRecord['disks'] = [];
    for (const disk of disks) {
      const stored = await readTracks(transaction, disk.diskId);
      const result = reconcileDisk(null, stored, disk.tracks);
      if (!result.replace) continue;
      kept.push({
        diskId: disk.diskId,
        sha256: disk.sha256,
        name: disk.name,
        tracks: stored.map((change) => ({ track: change.track, form: change.form, bits: change.bits, data: ownBuffer(change.data) })),
      });
      const summary = putTracks(transaction, disk.diskId, disk.sha256, result.tracks, { updatedAt: now.toISOString() });
      changed.push({ diskId: disk.diskId, name: disk.name, differing: result.differing, summary });
    }
    const undo: UndoRecord | null = before !== null && (before.state !== null || kept.length > 0) ? { ...before, disks: kept } : null;
    const store = transaction.objectStore(STORES.loadUndo);
    if (undo === null) store.delete(UNDO_KEY);
    else store.put(undo, UNDO_KEY);
    await done;
    return { changed, undo };
  }

  // ----- Import, and saves that wait for their game -----

  /**
   * Writes everything an import of saves brings, in one transaction: all
   * of it is stored, or none of it (requirement DATA-5: a file is never
   * applied in part).
   */
  async applyImport(write: ImportWrite, now: Date = new Date()): Promise<void> {
    const names = [
      STORES.games,
      STORES.diskMeta,
      STORES.diskData,
      STORES.changes,
      STORES.changesMeta,
      STORES.states,
      STORES.stateData,
      STORES.statePictures,
      STORES.waitingSaves,
    ];
    const transaction = this.#database.transaction(names, 'readwrite');
    const done = finished(transaction);
    await this.#putBlank(transaction, write.blank);
    // The import was worked out from what this page had read: if another tab has changed that since, it is off.
    const changed = await Promise.all(write.empty.map((diskId) => request(transaction.objectStore(STORES.changesMeta).getKey(diskId))));
    if (!(await this.#addDisks(transaction, write.disks)) || changed.some((key) => key !== undefined)) return giveUp(transaction, done, texts.saves.changedMeanwhile);
    for (const disk of write.changes) putTracks(transaction, disk.diskId, disk.sha256, disk.tracks, { updatedAt: now.toISOString(), imported: true });
    for (const state of write.states) this.#write(transaction, state);
    for (const entry of write.waiting) transaction.objectStore(STORES.waitingSaves).put(entry);
    await done;
  }

  /** Gives games disks, as the games are stored now. A disk that is there already stays as it is. `false`: a game is gone. */
  async #addDisks(transaction: IDBTransaction, disks: readonly NewDisk[]): Promise<boolean> {
    const store = transaction.objectStore(STORES.games);
    for (const { gameId, disk } of disks) {
      const game = (await request(store.get(gameId))) as StoredGame | undefined;
      if (game === undefined) return false;
      if (!game.disks.some((own) => own.id === disk.id)) store.put({ ...game, disks: [...game.disks, disk] });
    }
    return true;
  }

  async #putBlank(transaction: IDBTransaction, blank: ImportWrite['blank']): Promise<void> {
    if (blank === null) return;
    const meta = transaction.objectStore(STORES.diskMeta);
    if ((await request(meta.getKey(blank.disk.sha256))) !== undefined) return;
    meta.put(blank.disk);
    transaction.objectStore(STORES.diskData).put(ownBuffer(blank.data), blank.disk.sha256);
  }

  /**
   * Hands waiting saves to their games, in one transaction: games get
   * disks, states get their owner and the identities of their disks, and
   * the records of what waited go. `changes` are tracks that waited with
   * only some of their sectors and are whole now: in the same transaction,
   * so that a game never has a disk with a track in part.
   */
  async settleWaiting(change: {
    disks: readonly NewDisk[];
    blank: ImportWrite['blank'];
    changes: readonly LoadedTracks[];
    states: readonly StateRecord[];
    done: readonly string[];
  }, now: Date = new Date()): Promise<void> {
    const names = [STORES.games, STORES.diskMeta, STORES.diskData, STORES.changes, STORES.changesMeta, STORES.states, STORES.waitingSaves];
    const transaction = this.#database.transaction(names, 'readwrite');
    const done = finished(transaction);
    await this.#putBlank(transaction, change.blank);
    if (!(await this.#addDisks(transaction, change.disks))) return giveUp(transaction, done, texts.saves.changedMeanwhile);
    for (const disk of change.changes) {
      // The same tracks, whole now: what is known of them stays.
      const before = (await request(transaction.objectStore(STORES.changesMeta).get(disk.diskId))) as ChangeSummary | undefined;
      putTracks(transaction, disk.diskId, disk.sha256, disk.tracks, { updatedAt: before?.updatedAt ?? now.toISOString(), imported: before?.imported ?? true });
    }
    const states = transaction.objectStore(STORES.states);
    for (const record of change.states) {
      // Only if the state is still there: it may have been deleted meanwhile.
      if ((await request(states.getKey(record.id))) !== undefined) states.put(record);
    }
    for (const id of change.done) transaction.objectStore(STORES.waitingSaves).delete(id);
    await done;
  }

  /** Forgets waiting saves, with the states and the tracks that waited. */
  async deleteWaiting(entries: readonly WaitingSave[]): Promise<void> {
    const names = [STORES.waitingSaves, STORES.states, STORES.stateData, STORES.statePictures, STORES.changes, STORES.changesMeta];
    const transaction = this.#database.transaction(names, 'readwrite');
    const done = finished(transaction);
    for (const entry of entries) {
      transaction.objectStore(STORES.waitingSaves).delete(entry.id);
      if (entry.stateId !== null) {
        for (const name of [STORES.states, STORES.stateData, STORES.statePictures]) transaction.objectStore(name).delete(entry.stateId);
      }
      if (entry.diskId !== null) {
        transaction.objectStore(STORES.changes).delete(tracksOf(entry.diskId));
        transaction.objectStore(STORES.changesMeta).delete(entry.diskId);
      }
    }
    await done;
  }
}

/** The owner of a state that waits under the waiting record `id`. */
export function waitingOwner(id: string): string {
  return `${WAITING_OWNER}${id}`;
}
