// The page's side of offline use: registers the service worker and follows
// what it does, so that the app can say whether it is ready for offline use
// (requirement OFF-2) and whether a newer version is waiting (UPD-1).

import { isWorkerMessage, type WorkerMessage, type WorkerRequest } from '../sw/messages.ts';
import { buildId } from './build-info.ts';
import { Observable } from './dom.ts';
import { machineState } from './emulator.ts';
import { log } from './log.ts';
import { texts } from './texts.ts';
import { checkDue, CHECK_AGAIN_MS, updateNotice, type CheckReason, type UpdateNotice } from './update-state.ts';

export type OfflineState =
  /** Service workers are not available here. */
  | { status: 'unsupported' }
  /** The app is being stored. */
  | { status: 'storing' }
  /** This version is stored completely. `updateWaiting`: a newer one is stored as well and starts next time. */
  | { status: 'ready'; updateWaiting: boolean }
  /** A complete copy is stored, but of another version than the one running. */
  | { status: 'other-version' }
  /** Storing failed. */
  | { status: 'failed'; reason: string };

export const offlineState = new Observable<OfflineState>({ status: 'storing' });

const ANSWER_TIMEOUT_MS = 10_000;
let registration: ServiceWorkerRegistration | null = null;
let failureReason: string | null = null;
let repairing = false;
/** The worker of the newer version that was waiting last. */
let lastWaiting: ServiceWorker | null = null;
/** How many newer versions have been stored since the page was opened: one may follow another. */
export const newerVersions = new Observable<number>(0);

function ask(worker: ServiceWorker, request: WorkerRequest, timeout = ANSWER_TIMEOUT_MS): Promise<WorkerMessage | null> {
  return new Promise((resolve) => {
    const channel = new MessageChannel();
    const timer = setTimeout(() => resolve(null), timeout);
    channel.port1.onmessage = (event) => {
      clearTimeout(timer);
      resolve(isWorkerMessage(event.data) ? event.data : null);
    };
    worker.postMessage(request, [channel.port2]);
  });
}

function set(state: OfflineState): void {
  const previous = offlineState.get();
  if (JSON.stringify(previous) === JSON.stringify(state)) return;
  log(state.status === 'failed' ? 'error' : 'info', `Offline copy: ${describeOfflineState(state)}`);
  offlineState.set(state);
}

export function describeOfflineState(state: OfflineState): string {
  switch (state.status) {
    case 'unsupported':
      return 'not available';
    case 'storing':
      return 'being stored';
    case 'ready':
      return state.updateWaiting ? 'ready; a newer version is waiting' : 'ready';
    case 'other-version':
      return 'ready, but of another version';
    case 'failed':
      return `failed: ${state.reason}`;
  }
}

let refreshing: Promise<void> = Promise.resolve();

/**
 * Looks at the registration and works out the state to show. Calls are
 * carried out one after another, because several events can ask at once.
 */
function refresh(): Promise<void> {
  refreshing = refreshing.then(inspect, inspect);
  return refreshing;
}

async function inspect(): Promise<void> {
  const current = registration;
  if (current === null) return;
  const active = current.active;

  if (active === null) {
    // First visit: the worker is still fetching and checking the files.
    if (current.installing !== null || current.waiting !== null) set({ status: 'storing' });
    else if (failureReason !== null) set({ status: 'failed', reason: failureReason });
    return;
  }

  const answer = await ask(active, { type: 'status' });
  if (answer === null || answer.type !== 'status') {
    set({ status: 'failed', reason: texts.offline.reasonNoAnswer });
    return;
  }
  if (!answer.complete) {
    // The registration is there, but the stored files are not: the browser
    // or the user cleared them. Ask the worker to store them again, once.
    if (repairing) {
      set({ status: 'failed', reason: failureReason ?? texts.offline.reasonInstall });
      return;
    }
    repairing = true;
    set({ status: 'storing' });
    await ask(active, { type: 'repair' }, 60_000);
    await inspect();
    return;
  }
  repairing = false;
  if (current.waiting !== null && current.waiting !== lastWaiting) {
    lastWaiting = current.waiting;
    newerVersions.set(newerVersions.get() + 1);
  }
  if (answer.build !== buildId()) {
    set({ status: 'other-version' });
    return;
  }
  set({ status: 'ready', updateWaiting: current.waiting !== null });
}

function follow(worker: ServiceWorker | null): void {
  if (worker === null) return;
  worker.addEventListener('statechange', () => {
    if (worker.state === 'redundant' && registration?.active == null) {
      set({ status: 'failed', reason: failureReason ?? texts.offline.reasonInstall });
      return;
    }
    void refresh();
  });
}

/** Registers the service worker and starts following it. Safe to call once, at start. */
export async function startOffline(): Promise<void> {
  if (!('serviceWorker' in navigator) || !window.isSecureContext) {
    set({ status: 'unsupported' });
    return;
  }

  navigator.serviceWorker.addEventListener('message', (event) => {
    if (isWorkerMessage(event.data) && event.data.type === 'store-failed') {
      failureReason = event.data.reason;
      log('error', `Storing build ${event.data.build} failed: ${event.data.reason}`);
      // A failed update leaves the current version in place; only a failed
      // first storing is a failure for the user.
      if (registration?.active == null) set({ status: 'failed', reason: event.data.reason });
    }
  });

  // The user agreed to an update, and the new worker took over: start again
  // with the new version. Without that, as when the worker of a first visit
  // takes charge of the page, there is nothing to do.
  navigator.serviceWorker.addEventListener('controllerchange', () => {
    if (updateRequested) window.location.reload();
  });

  try {
    // Relative to the page, so the app works in any folder of any host.
    registration = await navigator.serviceWorker.register('sw.js', { scope: './', updateViaCache: 'none' });
  } catch (error) {
    const reason = error instanceof Error ? error.message : String(error);
    set({ status: 'failed', reason });
    return;
  }

  follow(registration.installing);
  follow(registration.waiting);
  registration.addEventListener('updatefound', () => {
    follow(registration?.installing ?? null);
    void refresh();
  });
  await refresh();
  followNetwork();
}

/**
 * Looks for a newer version now and then while the page stays open, when
 * it comes back into sight and when the network comes back (requirement
 * UPD-1). The browser fetches the service worker and compares it; a new
 * one stores its version beside this one and then waits.
 */
function followNetwork(): void {
  // Opening the page has just looked: the browser checks then.
  let last = Date.now();
  const look = (reason: CheckReason): void => {
    if (!checkDue(reason, Date.now(), last, navigator.onLine, document.visibilityState === 'visible')) return;
    last = Date.now();
    // With no network, or no answer, there is simply nothing new.
    registration?.update().then(
      () => log('info', 'Looked for a newer version.'),
      () => undefined,
    );
  };
  setInterval(() => look('timer'), CHECK_AGAIN_MS);
  window.addEventListener('online', () => look('online'));
  document.addEventListener('visibilitychange', () => look('returned'));
}

// ---------------------------------------------------------------------------
// Starting the newer version

let updateRequested = false;

/** What is to be said about a newer version. */
export const updateState = new Observable<UpdateNotice>('none');
/** Another window of Ramona has a machine on, so the newer version could not be started. */
export const updateBlocked = new Observable<boolean>(false);

function refreshUpdate(): void {
  const state = offlineState.get();
  const next = updateNotice(state.status === 'ready' && state.updateWaiting, machineState.get().phase !== 'off', updateRequested);
  if (next !== updateState.get()) updateState.set(next);
}

/** The name of the lock that a window holds, shared with others, while its machine is on. */
const MACHINE_LOCK = 'ramona-machine-on';

/**
 * Follows whether a machine is on: the newer version takes over every
 * window at once and removes the files of the old one, so a running game in
 * any of them has to be noticed.
 */
export function watchForUpdates(): void {
  let letGo: (() => void) | null = null;
  machineState.watch((state) => {
    const on = state.phase !== 'off';
    if (on && letGo === null && typeof navigator.locks === 'object') {
      const held = new Promise<void>((resolve) => {
        letGo = resolve;
      });
      navigator.locks.request(MACHINE_LOCK, { mode: 'shared' }, () => held).catch(() => undefined);
    } else if (!on && letGo !== null) {
      letGo();
      letGo = null;
    }
    refreshUpdate();
  });
  offlineState.watch(refreshUpdate);
}

async function machineOnElsewhere(): Promise<boolean> {
  if (typeof navigator.locks !== 'object') return false;
  try {
    return ((await navigator.locks.query()).held ?? []).some((lock) => lock.name === MACHINE_LOCK);
  } catch {
    return false;
  }
}

/** The user agreed to restart with the newer version that is waiting. Does nothing while a machine is on. */
export async function applyUpdate(): Promise<void> {
  if (machineState.get().phase !== 'off') return;
  const elsewhere = await machineOnElsewhere();
  updateBlocked.set(elsewhere);
  const waiting = registration?.waiting;
  if (elsewhere || waiting == null || machineState.get().phase !== 'off') return;
  updateRequested = true;
  refreshUpdate();
  log('info', 'Restarting with the newer version.');
  waiting.postMessage({ type: 'apply-update' } satisfies WorkerRequest);
}

/** For the diagnostics text. */
export function serviceWorkerSummary(): string {
  if (registration === null) return 'no registration';
  const part = (name: string, worker: ServiceWorker | null): string => `${name}: ${worker?.state ?? 'none'}`;
  return [
    part('active', registration.active),
    part('waiting', registration.waiting),
    part('installing', registration.installing),
    `controls this page: ${navigator.serviceWorker.controller !== null ? 'yes' : 'no'}`,
  ].join(', ');
}
