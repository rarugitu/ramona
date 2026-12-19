// Whether the browser keeps Ramona's data (requirement DATA-1), and how much
// space Ramona uses.

import { Observable } from './dom.ts';
import { log } from './log.ts';

export type Protection =
  /** The browser has agreed to keep the data. */
  | 'protected'
  /** It has not, and Ramona has not asked yet. */
  | 'not-asked'
  /** Ramona asked and the browser declined. */
  | 'declined'
  /** The browser has no way to ask or to tell. */
  | 'unknown';

export interface StorageState {
  protection: Protection;
  /** Bytes in use and bytes available to this address, if the browser says. */
  usage: number | null;
  quota: number | null;
  asking: boolean;
}

export const storageState = new Observable<StorageState>({
  protection: 'unknown',
  usage: null,
  quota: null,
  asking: false,
});

/**
 * Whether to recommend installing Ramona (requirement DATA-7): the data is
 * not protected, and this is not the installed app already. Alike for every
 * browser: see the seam for open question Q3 below.
 */
export function adviseInstalling(protection: Protection, installed: boolean): boolean {
  return !installed && (protection === 'not-asked' || protection === 'declined');
}

/** Whether Ramona runs as an installed app, in a window of its own. */
export function runsInstalled(): boolean {
  return typeof window.matchMedia === 'function' && window.matchMedia('(display-mode: standalone)').matches;
}

let askedInThisSession = false;

function manager(): StorageManager | null {
  return typeof navigator.storage === 'object' && navigator.storage !== null ? navigator.storage : null;
}

async function readProtection(): Promise<Protection> {
  const storage = manager();
  if (storage === null || typeof storage.persisted !== 'function') return 'unknown';
  try {
    if (await storage.persisted()) return 'protected';
  } catch {
    return 'unknown';
  }
  return askedInThisSession ? 'declined' : 'not-asked';
}

/** Reads the current protection and usage from the browser. */
export async function refreshStorageState(): Promise<void> {
  const storage = manager();
  let usage: number | null = null;
  let quota: number | null = null;
  if (storage !== null && typeof storage.estimate === 'function') {
    try {
      const estimate = await storage.estimate();
      usage = estimate.usage ?? null;
      quota = estimate.quota ?? null;
    } catch {
      // The browser does not say; the screen says so.
    }
  }
  storageState.set({ ...storageState.get(), protection: await readProtection(), usage, quota });
}

/**
 * Asks the browser to keep Ramona's data permanently.
 *
 * It is called after the first import that stored something, which is when
 * there is first something to lose, and from the button on the Storage
 * screen.
 *
 * ---------------------------------------------------------------------------
 * SEAM FOR OPEN QUESTION Q3 (`docs/PRD.md`, section 14.2, decision D33).
 *
 * How Ramona handles Safari's storage rules is not decided: the choice waits
 * for the two-week test with the page in `src/storage-test/`. The candidates
 * are to ask for "Add to Dock" before the first import, to warn only, or to
 * require the Dock. Whatever is chosen belongs here and in the callers of
 * this function: this is the one place where the app asks for protection.
 * Until then every browser is treated alike, and nothing here looks at which
 * browser it runs in.
 * ---------------------------------------------------------------------------
 */
export async function requestProtection(reason: 'first-import' | 'user'): Promise<Protection> {
  const storage = manager();
  if (storage === null || typeof storage.persist !== 'function') {
    await refreshStorageState();
    return storageState.get().protection;
  }
  storageState.set({ ...storageState.get(), asking: true });
  try {
    const granted = await storage.persist();
    askedInThisSession = true;
    log('info', `Asked the browser to protect storage (${reason}): ${granted ? 'granted' : 'declined'}`);
  } catch (error) {
    log('warning', `Asking the browser to protect storage failed: ${error instanceof Error ? error.message : String(error)}`);
  }
  storageState.set({ ...storageState.get(), asking: false });
  await refreshStorageState();
  return storageState.get().protection;
}
