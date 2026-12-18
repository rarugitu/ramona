// The ROMs and settings that Ramona keeps in the browser (IndexedDB).
//
// Layout of the database `ramona`, version 1:
//
// - `rom-meta`: one record per stored ROM, keyed by the SHA-1 of the file.
// - `rom-data`: the bytes of each ROM, under the same key. Kept apart so
//   that listing ROMs never loads them (constraint A6 in PRD section 9).
// - `settings`: small named values.
//
// A ROM is written to `rom-meta` and `rom-data` in one transaction, so it is
// stored completely or not at all (requirement DATA-2). Identical files have
// the same key and are stored once. ROMs leave this store only by being
// deleted: nothing exports them (requirement ROM-8).

import type { KnownRom } from '../core/rom-json.ts';

export const DATABASE_NAME = 'ramona';
const DATABASE_VERSION = 1;
const META = 'rom-meta';
const DATA = 'rom-data';
const SETTINGS = 'settings';

/** What is remembered about a stored ROM. The table entry is a copy from the time of the import. */
export interface StoredRom {
  sha1: string;
  rom: KnownRom;
  /** Size of the stored file in bytes. */
  size: number;
  /** When it was imported, as an ISO 8601 time. */
  addedAt: string;
}

function request<T>(source: IDBRequest<T>): Promise<T> {
  return new Promise((resolve, reject) => {
    source.onsuccess = () => resolve(source.result);
    source.onerror = () => reject(source.error ?? new Error('The browser’s storage reported an error.'));
  });
}

function finished(transaction: IDBTransaction): Promise<void> {
  return new Promise((resolve, reject) => {
    transaction.oncomplete = () => resolve();
    transaction.onabort = () => reject(transaction.error ?? new Error('The browser’s storage gave up on a change.'));
    transaction.onerror = () => reject(transaction.error ?? new Error('The browser’s storage reported an error.'));
  });
}

export class RomStore {
  readonly #database: IDBDatabase;

  private constructor(database: IDBDatabase) {
    this.#database = database;
    // Another tab with a newer version of Ramona wants to change the layout:
    // step aside instead of blocking it.
    database.onversionchange = () => database.close();
  }

  static open(name: string = DATABASE_NAME): Promise<RomStore> {
    return new Promise((resolve, reject) => {
      let opening: IDBOpenDBRequest;
      try {
        opening = indexedDB.open(name, DATABASE_VERSION);
      } catch (error) {
        reject(error instanceof Error ? error : new Error(String(error)));
        return;
      }
      opening.onupgradeneeded = () => {
        const database = opening.result;
        // Version 1 is the first layout. Later versions add their steps here
        // and must leave existing records intact (requirement UPD-2).
        if (!database.objectStoreNames.contains(META)) database.createObjectStore(META, { keyPath: 'sha1' });
        if (!database.objectStoreNames.contains(DATA)) database.createObjectStore(DATA);
        if (!database.objectStoreNames.contains(SETTINGS)) database.createObjectStore(SETTINGS);
      };
      opening.onsuccess = () => resolve(new RomStore(opening.result));
      opening.onerror = () => reject(opening.error ?? new Error('The browser’s storage could not be opened.'));
      opening.onblocked = () => reject(new Error('Another tab is using an older version of Ramona. Close it and reload.'));
    });
  }

  close(): void {
    this.#database.close();
  }

  /** The stored ROMs, without their bytes, in the order of their names. */
  async list(): Promise<StoredRom[]> {
    const transaction = this.#database.transaction(META, 'readonly');
    const all = (await request(transaction.objectStore(META).getAll())) as StoredRom[];
    return all.sort((a, b) => a.rom.name.localeCompare(b.rom.name));
  }

  /** Stores a ROM, unless an identical file is stored already. */
  async put(rom: KnownRom, data: Uint8Array, sha1: string, now: Date = new Date()): Promise<'added' | 'already-stored'> {
    const transaction = this.#database.transaction([META, DATA], 'readwrite');
    const done = finished(transaction);
    const meta = transaction.objectStore(META);
    const existing = await request(meta.getKey(sha1));
    if (existing !== undefined) {
      await done;
      return 'already-stored';
    }
    const record: StoredRom = { sha1, rom, size: data.length, addedAt: now.toISOString() };
    meta.put(record);
    // A copy with exactly these bytes: the caller's array may be a view of a
    // larger buffer.
    transaction.objectStore(DATA).put(data.slice().buffer, sha1);
    await done;
    return 'added';
  }

  /** The bytes of a stored ROM, or `null` if there is none with this checksum. */
  async bytes(sha1: string): Promise<Uint8Array | null> {
    const transaction = this.#database.transaction(DATA, 'readonly');
    const buffer = (await request(transaction.objectStore(DATA).get(sha1))) as ArrayBuffer | undefined;
    return buffer === undefined ? null : new Uint8Array(buffer);
  }

  async delete(sha1: string): Promise<void> {
    const transaction = this.#database.transaction([META, DATA], 'readwrite');
    const done = finished(transaction);
    transaction.objectStore(META).delete(sha1);
    transaction.objectStore(DATA).delete(sha1);
    await done;
  }

  async getSetting(name: string): Promise<unknown> {
    const transaction = this.#database.transaction(SETTINGS, 'readonly');
    return request(transaction.objectStore(SETTINGS).get(name));
  }

  async setSetting(name: string, value: unknown): Promise<void> {
    const transaction = this.#database.transaction(SETTINGS, 'readwrite');
    const done = finished(transaction);
    transaction.objectStore(SETTINGS).put(value, name);
    await done;
  }

  /** Every setting, for the diagnostics text. */
  async allSettings(): Promise<Record<string, unknown>> {
    const transaction = this.#database.transaction(SETTINGS, 'readonly');
    const store = transaction.objectStore(SETTINGS);
    const [keys, values] = await Promise.all([request(store.getAllKeys()), request(store.getAll())]);
    const settings: Record<string, unknown> = {};
    keys.forEach((key, index) => {
      settings[String(key)] = values[index];
    });
    return settings;
  }
}
