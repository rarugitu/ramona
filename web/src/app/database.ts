// The one database in which Ramona keeps what belongs to the user: ROMs,
// games with their disks, what machines wrote to those disks, and small
// settings (IndexedDB; constraint A6 in PRD section 9).
//
// Layout of the database `ramona`, version 2:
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
//
// `rom-store.ts` and `library-store.ts` describe the records. Bytes are
// kept apart from what describes them, so that listing never loads them.
//
// A newer version of Ramona adds its step to `upgrade` and leaves existing
// stores and records as they are (requirement UPD-2). An upgrade runs in
// one transaction of the browser: if it fails, the database stays at the
// version it had.

export const DATABASE_NAME = 'ramona';
export const DATABASE_VERSION = 2;

export const STORES = {
  romMeta: 'rom-meta',
  romData: 'rom-data',
  settings: 'settings',
  diskMeta: 'disk-meta',
  diskData: 'disk-data',
  games: 'games',
  changes: 'disk-changes',
  changesMeta: 'disk-changes-meta',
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
}

/** The result of a request, as a promise. */
export function request<T>(source: IDBRequest<T>): Promise<T> {
  return new Promise((resolve, reject) => {
    source.onsuccess = () => resolve(source.result);
    source.onerror = () => reject(source.error ?? new Error('The browser’s storage reported an error.'));
  });
}

/** Resolves when a transaction is complete: only then is what it wrote stored. */
export function finished(transaction: IDBTransaction): Promise<void> {
  return new Promise((resolve, reject) => {
    transaction.oncomplete = () => resolve();
    transaction.onabort = () => reject(transaction.error ?? new Error('The browser’s storage gave up on a change.'));
    transaction.onerror = () => reject(transaction.error ?? new Error('The browser’s storage reported an error.'));
  });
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
