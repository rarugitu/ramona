// The Safari storage test (decision D33, question Q3 and risk R3 in
// `docs/PRD.md`).
//
// On the first visit this page writes a marker into each kind of storage. On
// every visit it shows which markers are still there and how old they are,
// and adds the visit to a log kept in each kind separately. Left alone for
// two weeks in a Safari tab and in the Dock, it shows what Safari really
// clears.
//
// The page is independent of the app: its own script, its own service
// worker, no core. It never calls `persist()` by itself.

interface Visit {
  /** ISO 8601 time. */
  time: string;
  /** How the page was running: in a tab, or as an installed app. */
  mode: Mode;
}

interface PersistRequest {
  time: string;
  mode: Mode;
  /** `persisted()` before the request. */
  before: boolean | null;
  /** What `persist()` answered. */
  granted: boolean | null;
}

/** What is stored in each kind of storage. */
interface Marker {
  /** A random text, made when the marker was written: tells two storages apart. */
  id: string;
  /** ISO 8601 time of the first visit to this storage. */
  created: string;
  visits: Visit[];
  persistRequests: PersistRequest[];
}

type Mode = 'tab' | 'app';

type MarkerState =
  /** The marker was there. */
  | 'kept'
  /** There was none; it has been written now. */
  | 'new'
  /** This browser does not have this kind of storage. */
  | 'unavailable'
  /** Reading or writing failed. */
  | 'error';

interface KindResult {
  kind: StorageKind;
  state: MarkerState;
  marker: Marker | null;
  /** Something extra to show, such as the state of the large block of data. */
  note: string;
}

interface StorageKind {
  label: string;
  available(): boolean;
  read(): Promise<Marker | null>;
  write(marker: Marker): Promise<void>;
  clear(): Promise<void>;
  /** Extra data of this kind, checked on every visit and created with a new marker. */
  extra?: { check(): Promise<string>; create(): Promise<void> };
}

const NAME = 'ramona-storage-test';
const MAX_VISITS = 300;
const BLOB_BYTES = 1024 * 1024;

// ---------------------------------------------------------------------------
// The kinds of storage

function isMarker(value: unknown): value is Marker {
  if (typeof value !== 'object' || value === null) return false;
  const marker = value as Record<string, unknown>;
  return (
    typeof marker['id'] === 'string' &&
    typeof marker['created'] === 'string' &&
    Array.isArray(marker['visits']) &&
    Array.isArray(marker['persistRequests'])
  );
}

function parseMarker(text: string | null | undefined): Marker | null {
  if (text === null || text === undefined || text === '') return null;
  const value: unknown = JSON.parse(text);
  if (!isMarker(value)) throw new Error('The stored marker is damaged.');
  return value;
}

function idbRequest<T>(request: IDBRequest<T>): Promise<T> {
  return new Promise((resolve, reject) => {
    request.onsuccess = () => resolve(request.result);
    request.onerror = () => reject(request.error ?? new Error('IndexedDB error'));
  });
}

function openDatabase(): Promise<IDBDatabase> {
  return new Promise((resolve, reject) => {
    const opening = indexedDB.open(NAME, 1);
    opening.onupgradeneeded = () => opening.result.createObjectStore('markers');
    opening.onsuccess = () => resolve(opening.result);
    opening.onerror = () => reject(opening.error ?? new Error('IndexedDB could not be opened'));
    opening.onblocked = () => reject(new Error('IndexedDB is blocked by another tab'));
  });
}

async function withStore<T>(mode: IDBTransactionMode, work: (store: IDBObjectStore) => IDBRequest<T>): Promise<T> {
  const database = await openDatabase();
  try {
    const transaction = database.transaction('markers', mode);
    const done = new Promise<void>((resolve, reject) => {
      transaction.oncomplete = () => resolve();
      transaction.onabort = () => reject(transaction.error ?? new Error('IndexedDB gave up'));
    });
    const result = await idbRequest(work(transaction.objectStore('markers')));
    await done;
    return result;
  } finally {
    database.close();
  }
}

/** The content of the large block: a fixed pattern, so that damage shows. */
function blobPattern(): Uint8Array {
  const bytes = new Uint8Array(BLOB_BYTES);
  for (let index = 0; index < bytes.length; index += 1) bytes[index] = (index * 31 + (index >> 8)) & 0xff;
  return bytes;
}

const indexedDbKind: StorageKind = {
  label: 'IndexedDB',
  available: () => typeof indexedDB === 'object' && indexedDB !== null,
  read: async () => {
    const value: unknown = await withStore('readonly', (store) => store.get('marker'));
    if (value === undefined) return null;
    if (!isMarker(value)) throw new Error('The stored marker is damaged.');
    return value;
  },
  write: async (marker) => {
    await withStore('readwrite', (store) => store.put(marker, 'marker'));
  },
  clear: () =>
    new Promise((resolve, reject) => {
      const deleting = indexedDB.deleteDatabase(NAME);
      deleting.onsuccess = () => resolve();
      deleting.onerror = () => reject(deleting.error ?? new Error('IndexedDB could not be deleted'));
      deleting.onblocked = () => resolve();
    }),
  extra: {
    check: async () => {
      const value: unknown = await withStore('readonly', (store) => store.get('blob'));
      if (value === undefined) return '1 MB block: missing';
      if (!(value instanceof ArrayBuffer)) return '1 MB block: damaged';
      const stored = new Uint8Array(value);
      const expected = blobPattern();
      const intact = stored.length === expected.length && stored.every((byte, index) => byte === expected[index]);
      return intact ? '1 MB block: intact' : '1 MB block: damaged';
    },
    create: async () => {
      await withStore('readwrite', (store) => store.put(blobPattern().buffer, 'blob'));
    },
  },
};

const MARKER_CACHE = `${NAME}-marker`;
const markerUrl = (): string => new URL('marker.json', window.location.href).href;

const cacheKind: StorageKind = {
  label: 'Cache Storage',
  available: () => 'caches' in window,
  read: async () => {
    if (!(await caches.has(MARKER_CACHE))) return null;
    const cache = await caches.open(MARKER_CACHE);
    const response = await cache.match(markerUrl());
    return response === undefined ? null : parseMarker(await response.text());
  },
  write: async (marker) => {
    const cache = await caches.open(MARKER_CACHE);
    await cache.put(
      markerUrl(),
      new Response(JSON.stringify(marker), { headers: { 'Content-Type': 'application/json' } }),
    );
  },
  clear: async () => {
    await caches.delete(MARKER_CACHE);
  },
};

const OPFS_FILE = `${NAME}-marker.json`;

function writeThroughWorker(text: string): Promise<void> {
  return new Promise((resolve, reject) => {
    const worker = new Worker(new URL('opfs-worker.js', window.location.href));
    const timer = setTimeout(() => {
      worker.terminate();
      reject(new Error('The file worker did not answer'));
    }, 10_000);
    worker.onmessage = (event: MessageEvent<{ ok: boolean; error?: string }>) => {
      clearTimeout(timer);
      worker.terminate();
      if (event.data.ok) resolve();
      else reject(new Error(event.data.error ?? 'The file could not be written'));
    };
    worker.onerror = () => {
      clearTimeout(timer);
      worker.terminate();
      reject(new Error('The file worker could not start'));
    };
    worker.postMessage({ name: OPFS_FILE, text });
  });
}

const opfsKind: StorageKind = {
  label: 'Origin private file system (OPFS)',
  available: () => typeof navigator.storage?.getDirectory === 'function',
  read: async () => {
    const root = await navigator.storage.getDirectory();
    let handle: FileSystemFileHandle;
    try {
      handle = await root.getFileHandle(OPFS_FILE);
    } catch (error) {
      if (error instanceof DOMException && error.name === 'NotFoundError') return null;
      throw error;
    }
    return parseMarker(await (await handle.getFile()).text());
  },
  write: async (marker) => {
    const text = JSON.stringify(marker);
    const root = await navigator.storage.getDirectory();
    const handle = await root.getFileHandle(OPFS_FILE, { create: true });
    if (typeof handle.createWritable === 'function') {
      const writable = await handle.createWritable();
      await writable.write(text);
      await writable.close();
      return;
    }
    await writeThroughWorker(text);
  },
  clear: async () => {
    const root = await navigator.storage.getDirectory();
    try {
      await root.removeEntry(OPFS_FILE);
    } catch (error) {
      if (!(error instanceof DOMException && error.name === 'NotFoundError')) throw error;
    }
  },
};

const LOCAL_KEY = `${NAME}-marker`;

const localStorageKind: StorageKind = {
  label: 'localStorage',
  available: () => {
    try {
      return typeof window.localStorage === 'object' && window.localStorage !== null;
    } catch {
      return false;
    }
  },
  read: () => Promise.resolve(parseMarker(window.localStorage.getItem(LOCAL_KEY))),
  write: (marker) => {
    window.localStorage.setItem(LOCAL_KEY, JSON.stringify(marker));
    return Promise.resolve();
  },
  clear: () => {
    window.localStorage.removeItem(LOCAL_KEY);
    return Promise.resolve();
  },
};

const KINDS: readonly StorageKind[] = [indexedDbKind, cacheKind, opfsKind, localStorageKind];

// ---------------------------------------------------------------------------
// One visit

function runningMode(): Mode {
  const legacy = (navigator as Navigator & { standalone?: boolean }).standalone === true;
  return legacy || window.matchMedia('(display-mode: standalone)').matches ? 'app' : 'tab';
}

function randomId(): string {
  const bytes = crypto.getRandomValues(new Uint8Array(6));
  return Array.from(bytes, (byte) => byte.toString(16).padStart(2, '0')).join('');
}

function describeError(error: unknown): string {
  return error instanceof Error ? `${error.name}: ${error.message}` : String(error);
}

/** Reads the marker of one kind, creates it if it is missing, and records this visit in it. */
async function visitKind(kind: StorageKind, now: Date, mode: Mode): Promise<KindResult> {
  if (!kind.available()) return { kind, state: 'unavailable', marker: null, note: '' };
  try {
    const found = await kind.read();
    let note = '';
    if (found !== null && kind.extra !== undefined) note = await kind.extra.check();
    const marker: Marker = found ?? { id: randomId(), created: now.toISOString(), visits: [], persistRequests: [] };
    marker.visits.push({ time: now.toISOString(), mode });
    if (marker.visits.length > MAX_VISITS) marker.visits.splice(1, marker.visits.length - MAX_VISITS);
    await kind.write(marker);
    if (found === null && kind.extra !== undefined) {
      await kind.extra.create();
      note = '1 MB block: written just now';
    }
    return { kind, state: found === null ? 'new' : 'kept', marker, note };
  } catch (error) {
    return { kind, state: 'error', marker: null, note: describeError(error) };
  }
}

interface Facts {
  now: Date;
  mode: Mode;
  displayModeStandalone: boolean;
  navigatorStandalone: boolean | undefined;
  persisted: boolean | null;
  estimate: { usage: number | null; quota: number | null } | null;
  worker: string;
  results: KindResult[];
}

async function readPersisted(): Promise<boolean | null> {
  try {
    if (typeof navigator.storage?.persisted !== 'function') return null;
    return await navigator.storage.persisted();
  } catch {
    return null;
  }
}

async function readEstimate(): Promise<Facts['estimate']> {
  try {
    if (typeof navigator.storage?.estimate !== 'function') return null;
    const estimate = await navigator.storage.estimate();
    return { usage: estimate.usage ?? null, quota: estimate.quota ?? null };
  } catch {
    return null;
  }
}

/** Registers the page's service worker and says whether one was there before this visit. */
async function startWorker(): Promise<string> {
  if (!('serviceWorker' in navigator) || !window.isSecureContext) return 'not available in this browser';
  try {
    const before = await navigator.serviceWorker.getRegistration('./');
    await navigator.serviceWorker.register('sw.js', { scope: './' });
    const controlled = navigator.serviceWorker.controller !== null;
    if (before === undefined) return 'registered just now (none was registered before this visit)';
    return controlled
      ? 'kept: registered before this visit, and this page was loaded through it'
      : 'kept: registered before this visit';
  } catch (error) {
    return `could not be registered (${describeError(error)})`;
  }
}

// ---------------------------------------------------------------------------
// Showing it

function byId(id: string): HTMLElement {
  const element = document.getElementById(id);
  if (element === null) throw new Error(`The page lacks #${id}`);
  return element;
}

function setText(id: string, text: string): void {
  byId(id).textContent = text;
}

function cell(tag: 'td' | 'th', text: string, attributes: Record<string, string> = {}): HTMLElement {
  const element = document.createElement(tag);
  element.textContent = text;
  for (const [name, value] of Object.entries(attributes)) element.setAttribute(name, value);
  return element;
}

function formatAge(milliseconds: number): string {
  const minutes = Math.floor(Math.max(0, milliseconds) / 60_000);
  if (minutes < 1) return 'less than a minute';
  const plural = (count: number, unit: string): string => `${count} ${unit}${count === 1 ? '' : 's'}`;
  if (minutes < 60) return plural(minutes, 'minute');
  const hours = Math.floor(minutes / 60);
  if (hours < 24) return `${plural(hours, 'hour')} ${plural(minutes % 60, 'minute')}`;
  return `${plural(Math.floor(hours / 24), 'day')} ${plural(hours % 24, 'hour')}`;
}

function formatBytes(bytes: number | null): string {
  if (bytes === null) return 'not reported';
  if (bytes < 1024) return `${bytes} bytes`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  if (bytes < 1024 * 1024 * 1024) return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
  return `${(bytes / (1024 * 1024 * 1024)).toFixed(1)} GB`;
}

function formatTime(iso: string): string {
  const date = new Date(iso);
  return Number.isNaN(date.getTime()) ? iso : date.toLocaleString();
}

function yesNo(value: boolean | null | undefined): string {
  if (value === true) return 'yes';
  if (value === false) return 'no';
  return value === null ? 'not available in this browser' : 'not defined';
}

const MODE_TEXT: Record<Mode, string> = {
  tab: 'a tab in the browser',
  app: 'an app from the Dock or Home Screen',
};

function stateText(result: KindResult): string {
  switch (result.state) {
    case 'kept':
      return 'still there';
    case 'new':
      return 'written just now';
    case 'unavailable':
      return 'not available in this browser';
    case 'error':
      return `failed: ${result.note}`;
  }
}

/** Whether a kind that says "new" was in fact cleared: another kind still remembers earlier visits. */
function wasCleared(result: KindResult, results: readonly KindResult[]): boolean {
  return result.state === 'new' && results.some((other) => other.state === 'kept');
}

function verdict(facts: Facts): { text: string; kind: 'first' | 'kept' | 'cleared' } {
  const usable = facts.results.filter((result) => result.state === 'kept' || result.state === 'new');
  const kept = usable.filter((result) => result.state === 'kept');
  const cleared = usable.filter((result) => wasCleared(result, facts.results));
  const where = facts.mode === 'app' ? 'this app' : 'this browser';
  if (usable.length === 0) {
    return { text: 'No kind of storage could be used here.', kind: 'cleared' };
  }
  if (kept.length === 0) {
    return {
      text: `Nothing was stored in ${where} before this visit. The markers have been written now. If you have opened this page here before, that means everything was cleared in between.`,
      kind: 'first',
    };
  }
  const oldest = kept
    .map((result) => result.marker?.created ?? '')
    .sort()[0] as string;
  const age = formatAge(facts.now.getTime() - new Date(oldest).getTime());
  if (cleared.length > 0) {
    return {
      text: `Some storage was cleared: ${cleared.map((result) => result.kind.label).join(', ')} was empty, although other kinds still hold a marker written ${age} ago.`,
      kind: 'cleared',
    };
  }
  return {
    text: `Everything is still here. The markers were written ${age} ago, on ${formatTime(oldest)}.`,
    kind: 'kept',
  };
}

function persistLog(facts: Facts): PersistRequest[] {
  // Every kind holds a copy of the log; the longest surviving one is shown.
  return facts.results
    .map((result) => result.marker?.persistRequests ?? [])
    .reduce((longest, log) => (log.length > longest.length ? log : longest), [] as PersistRequest[]);
}

function describePersistRequest(request: PersistRequest): string {
  const answer = request.granted === null ? 'no answer' : request.granted ? 'granted' : 'declined';
  return `${formatTime(request.time)} in ${request.mode === 'app' ? 'the app' : 'a tab'}: ${answer} (before: ${yesNo(request.before)})`;
}

function showFacts(facts: Facts): void {
  const result = verdict(facts);
  const verdictElement = byId('verdict');
  verdictElement.textContent = result.text;
  verdictElement.dataset['verdict'] = result.kind;

  setText('fact-mode', MODE_TEXT[facts.mode]);
  setText('fact-persisted', yesNo(facts.persisted));
  const requests = persistLog(facts);
  setText(
    'fact-persist-log',
    requests.length === 0 ? 'none so far' : requests.map(describePersistRequest).join('; '),
  );
  setText(
    'fact-estimate',
    facts.estimate === null
      ? 'not available in this browser'
      : `${formatBytes(facts.estimate.usage)} used of ${formatBytes(facts.estimate.quota)}`,
  );
  setText('fact-worker', facts.worker);
  setText('fact-display-mode', yesNo(facts.displayModeStandalone));
  setText('fact-navigator-standalone', yesNo(facts.navigatorStandalone));
  setText('fact-user-agent', navigator.userAgent);
  setText('fact-time', `${facts.now.toLocaleString()} (${facts.now.toISOString()})`);

  const markerRows = facts.results.map((entry) => {
    const row = document.createElement('tr');
    const cleared = wasCleared(entry, facts.results);
    row.dataset['kind'] = entry.kind.label;
    row.dataset['state'] = entry.state;
    const marker = entry.marker;
    const state = cleared ? 'cleared: was empty, written again just now' : stateText(entry);
    const note = entry.state !== 'error' && entry.note !== '' ? ` (${entry.note})` : '';
    row.append(
      cell('th', entry.kind.label, { scope: 'row' }),
      cell('td', state + note, { 'data-state': cleared ? 'cleared' : entry.state }),
      cell('td', marker === null ? '' : formatTime(marker.created)),
      cell('td', marker === null ? '' : formatAge(facts.now.getTime() - new Date(marker.created).getTime())),
      cell('td', marker === null ? '' : String(marker.visits.length)),
      cell('td', marker?.id ?? ''),
    );
    return row;
  });
  byId('markers').querySelector('tbody')?.replaceChildren(...markerRows);

  // The visit log: one row per visit that any kind remembers, newest first.
  const withMarkers = facts.results.filter((entry) => entry.marker !== null);
  const head = document.createElement('tr');
  head.append(cell('th', 'Visit', { scope: 'col' }), cell('th', 'Running as', { scope: 'col' }));
  for (const entry of withMarkers) head.append(cell('th', entry.kind.label, { scope: 'col' }));
  byId('visits').querySelector('thead')?.replaceChildren(head);

  const visits = new Map<string, Mode>();
  for (const entry of withMarkers) {
    for (const visit of entry.marker?.visits ?? []) visits.set(visit.time, visit.mode);
  }
  const visitRows = [...visits.keys()]
    .sort()
    .reverse()
    .map((time) => {
      const row = document.createElement('tr');
      row.append(cell('th', formatTime(time), { scope: 'row' }), cell('td', visits.get(time) === 'app' ? 'app' : 'tab'));
      for (const entry of withMarkers) {
        const recorded = entry.marker?.visits.some((visit) => visit.time === time) ?? false;
        row.append(cell('td', recorded ? 'yes' : 'no', { 'data-state': recorded ? 'kept' : 'cleared' }));
      }
      return row;
    });
  byId('visits').querySelector('tbody')?.replaceChildren(...visitRows);

  (byId('results') as HTMLTextAreaElement).value = resultsText(facts);
}

/** The results as plain text, for pasting into an issue. */
function resultsText(facts: Facts): string {
  const lines = [
    'Ramona storage test results',
    `Time: ${facts.now.toISOString()}`,
    `Address: ${window.location.origin}${window.location.pathname}`,
    `Page build: ${document.querySelector('meta[name="ramona-build"]')?.getAttribute('content') ?? 'unknown'}`,
    `Running as: ${MODE_TEXT[facts.mode]}`,
    `display-mode standalone: ${yesNo(facts.displayModeStandalone)}`,
    `navigator.standalone: ${yesNo(facts.navigatorStandalone)}`,
    `User agent: ${navigator.userAgent}`,
    `persisted(): ${yesNo(facts.persisted)}`,
    `persist() requests: ${persistLog(facts).map(describePersistRequest).join('; ') || 'none so far'}`,
    `estimate(): ${
      facts.estimate === null
        ? 'not available'
        : `usage ${formatBytes(facts.estimate.usage)}, quota ${formatBytes(facts.estimate.quota)}`
    }`,
    `Service worker: ${facts.worker}`,
    `Summary: ${verdict(facts).text}`,
    '',
    'Markers:',
  ];
  for (const entry of facts.results) {
    const cleared = wasCleared(entry, facts.results);
    const state = cleared ? 'CLEARED (was empty, written again)' : stateText(entry);
    const marker = entry.marker;
    const details =
      marker === null
        ? ''
        : `; written ${marker.created}; age ${formatAge(facts.now.getTime() - new Date(marker.created).getTime())}; visits ${marker.visits.length}; id ${marker.id}`;
    const note = entry.state !== 'error' && entry.note !== '' ? `; ${entry.note}` : '';
    lines.push(`- ${entry.kind.label}: ${state}${details}${note}`);
  }
  lines.push('', 'Visit log, per kind of storage (time, running as):');
  for (const entry of facts.results) {
    if (entry.marker === null) continue;
    lines.push(`- ${entry.kind.label}:`);
    for (const visit of entry.marker.visits) lines.push(`    ${visit.time} ${visit.mode}`);
  }
  return lines.join('\n');
}

// ---------------------------------------------------------------------------
// Start

async function collectFacts(now: Date, results: KindResult[], worker: string): Promise<Facts> {
  return {
    now,
    mode: runningMode(),
    displayModeStandalone: window.matchMedia('(display-mode: standalone)').matches,
    navigatorStandalone: (navigator as Navigator & { standalone?: boolean }).standalone,
    persisted: await readPersisted(),
    estimate: await readEstimate(),
    worker,
    results,
  };
}

async function start(): Promise<void> {
  const now = new Date();
  const mode = runningMode();
  // The kinds are visited one after another, so that a failure in one
  // cannot disturb another.
  const results: KindResult[] = [];
  for (const kind of KINDS) results.push(await visitKind(kind, now, mode));
  const worker = await startWorker();
  let facts = await collectFacts(now, results, worker);
  showFacts(facts);
  document.documentElement.dataset['storageTest'] = 'done';

  byId('persist').addEventListener('click', () => {
    void (async () => {
      const resultElement = byId('persist-result');
      if (typeof navigator.storage?.persist !== 'function') {
        resultElement.textContent = 'This browser has no way to ask.';
        return;
      }
      const before = await readPersisted();
      let granted: boolean | null = null;
      try {
        granted = await navigator.storage.persist();
      } catch (error) {
        resultElement.textContent = `Asking failed: ${describeError(error)}`;
      }
      const request: PersistRequest = { time: new Date().toISOString(), mode, before, granted };
      // The request is written into every kind, like the visits.
      for (const entry of results) {
        if (entry.marker === null) continue;
        entry.marker.persistRequests.push(request);
        try {
          await entry.kind.write(entry.marker);
        } catch {
          // The table shows what each kind holds; nothing more to do here.
        }
      }
      if (granted !== null) {
        resultElement.textContent = granted
          ? 'The browser answered: granted. It says it will keep this storage.'
          : 'The browser answered: declined. This storage stays best-effort.';
      }
      facts = await collectFacts(now, results, worker);
      showFacts(facts);
    })();
  });

  byId('copy').addEventListener('click', () => {
    void (async () => {
      const area = byId('results') as HTMLTextAreaElement;
      try {
        await navigator.clipboard.writeText(area.value);
        setText('copy-result', 'Copied to the clipboard.');
      } catch {
        area.focus();
        area.select();
        setText('copy-result', 'The browser did not allow copying. The text is selected: copy it by hand.');
      }
    })();
  });

  let armed = false;
  const reset = byId('reset');
  reset.addEventListener('click', () => {
    if (!armed) {
      armed = true;
      reset.textContent = 'Press again to delete the test data';
      setTimeout(() => {
        armed = false;
        reset.textContent = 'Delete the test data stored here';
      }, 8000);
      return;
    }
    void (async () => {
      const failures: string[] = [];
      for (const kind of KINDS) {
        if (!kind.available()) continue;
        try {
          await kind.clear();
        } catch (error) {
          failures.push(`${kind.label}: ${describeError(error)}`);
        }
      }
      armed = false;
      reset.textContent = 'Delete the test data stored here';
      setText(
        'reset-result',
        failures.length === 0
          ? 'Deleted. Reload the page to write fresh markers.'
          : `Not everything could be deleted: ${failures.join('; ')}`,
      );
    })();
  });
}

start().catch((error: unknown) => {
  const element = document.getElementById('verdict');
  if (element !== null) element.textContent = `The test could not run: ${describeError(error)}`;
});
