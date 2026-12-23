// The one database in which Ramona keeps what belongs to the user: ROMs,
// games with their disks, what machines wrote to those disks, saved states
// of machines, and small settings (IndexedDB; constraint A6 in PRD
// section 9).
//
// Layout of the database `ramona`, version 4:
//
// | Store | Key | Holds | Since |
// |---|---|---|---|
// | `rom-meta` | `sha1` | one record per stored ROM | 1 |
// | `rom-data` | SHA-1 | the bytes of each ROM | 1 |
// | `settings` | a name | small named values | 1 |
// | `disk-meta` | `sha256` | one record per stored disk image | 2 |
// | `disk-data` | SHA-256 | the bytes of each disk image, as imported | 2 |
// | `games` | `id` | one record per library entry, with its list of disks | 2 |
// | `disk-changes` | `[disk id, track]` | one changed track of one disk of one game | 2 |
// | `disk-changes-meta` | `diskId` | how much is stored for that disk | 2 |
// | `states` | `id` | one record per saved state: slot, quick save or resume point | 3 |
// | `state-data` | the state's `id` | the bytes of each saved state | 3 |
// | `state-pictures` | the state's `id` | the small picture of each saved state, a PNG file | 3 |
// | `load-undo` | `last` | the machine and the disks as they were before the last load of a state | 3 |
// | `waiting-saves` | `id` | imported saves whose game is not in the library | 3 |
// | `game-pictures` | the game's `id` | the picture the user chose for a game, a PNG or JPEG file | 4 |
//
// `rom-store.ts`, `library-store.ts` and `saves-store.ts` describe the
// records. Bytes are
// kept apart from what describes them, so that listing never loads them.
//
// A newer version of Ramona adds its step to `upgrade` and leaves existing
// stores and records as they are (requirement UPD-2). An upgrade runs in
// one transaction of the browser: if it fails, the database stays at the
// version it had.

import { tellOtherTabs } from './tabs.ts';

export const DATABASE_NAME = 'ramona';
export const DATABASE_VERSION = 4;

export const STORES = {
  romMeta: 'rom-meta',
  romData: 'rom-data',
  settings: 'settings',
  diskMeta: 'disk-meta',
  diskData: 'disk-data',
  games: 'games',
  changes: 'disk-changes',
  changesMeta: 'disk-changes-meta',
  states: 'states',
  stateData: 'state-data',
  statePictures: 'state-pictures',
  loadUndo: 'load-undo',
  waitingSaves: 'waiting-saves',
  gamePictures: 'game-pictures',
} as const;

/** Brings a database from `oldVersion` to {@link DATABASE_VERSION}. Each step only adds. */
export function upgrade(database: IDBDatabase, oldVersion: number): void {
  const has = (name: string): boolean => database.objectStoreNames.contains(name);
  if (oldVersion < 1) {
    if (!has(STORES.romMeta)) database.createObjectStore(STORES.romMeta, { keyPath: 'sha1' });
    if (!has(STORES.romData)) database.createObjectStore(STORES.romData);
    if (!has(STORES.settings)) database.createObjectStore(STORES.settings);
  }
  if (oldVersion < 2) {
    if (!has(STORES.diskMeta)) database.createObjectStore(STORES.diskMeta, { keyPath: 'sha256' });
    if (!has(STORES.diskData)) database.createObjectStore(STORES.diskData);
    if (!has(STORES.games)) database.createObjectStore(STORES.games, { keyPath: 'id' });
    if (!has(STORES.changes)) database.createObjectStore(STORES.changes);
    if (!has(STORES.changesMeta)) database.createObjectStore(STORES.changesMeta, { keyPath: 'diskId' });
  }
  if (oldVersion < 3) {
    if (!has(STORES.states)) database.createObjectStore(STORES.states, { keyPath: 'id' });
    if (!has(STORES.stateData)) database.createObjectStore(STORES.stateData);
    if (!has(STORES.statePictures)) database.createObjectStore(STORES.statePictures);
    if (!has(STORES.loadUndo)) database.createObjectStore(STORES.loadUndo);
    if (!has(STORES.waitingSaves)) database.createObjectStore(STORES.waitingSaves, { keyPath: 'id' });
  }
  if (oldVersion < 4) {
    if (!has(STORES.gamePictures)) database.createObjectStore(STORES.gamePictures);
  }
}

/** The result of a request, as a promise. */
export function request<T>(source: IDBRequest<T>): Promise<T> {
  return new Promise((resolve, reject) => {
    source.onsuccess = () => resolve(source.result);
    source.onerror = () => reject(source.error ?? new Error('The browser’s storage reported an error.'));
  });
}

/** Resolves when a transaction is complete: only then is what it wrote stored. Other tabs are told then. */
export function finished(transaction: IDBTransaction): Promise<void> {
  return new Promise((resolve, reject) => {
    transaction.oncomplete = () => {
      if (transaction.mode === 'readwrite') tellOtherTabs(transaction.db.name, Array.from(transaction.objectStoreNames));
      resolve();
    };
    transaction.onabort = () => reject(transaction.error ?? new Error('The browser’s storage gave up on a change.'));
    transaction.onerror = () => reject(transaction.error ?? new Error('The browser’s storage reported an error.'));
  });
}

/** Gives a transaction up, so that nothing of it is stored, and says why. `done` is what {@link finished} gave for it. */
export function giveUp(transaction: IDBTransaction, done: Promise<void>, reason: string): never {
  done.catch(() => undefined);
  transaction.abort();
  throw new Error(reason);
}

/** Opens the database, creating or upgrading it as needed. */
export function openDatabase(name: string = DATABASE_NAME): Promise<IDBDatabase> {
  return new Promise((resolve, reject) => {
    let opening: IDBOpenDBRequest;
    try {
      opening = indexedDB.open(name, DATABASE_VERSION);
    } catch (error) {
      reject(error instanceof Error ? error : new Error(String(error)));
      return;
    }
    opening.onupgradeneeded = (event) => upgrade(opening.result, event.oldVersion);
    opening.onsuccess = () => {
      const database = opening.result;
      // Another tab with a newer version of Ramona wants to change the
      // layout: step aside instead of blocking it.
      database.onversionchange = () => database.close();
      resolve(database);
    };
    opening.onerror = () => {
      const error = opening.error;
      // The database was made by a newer version of Ramona than this one.
      if (error?.name === 'VersionError') {
        reject(new Error('This browser holds data of a newer version of Ramona. Reload the page to get that version.'));
        return;
      }
      reject(error ?? new Error('The browser’s storage could not be opened.'));
    };
    opening.onblocked = () => reject(new Error('Another tab is using an older version of Ramona. Close it and reload.'));
  });
}
