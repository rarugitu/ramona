// The page's side of offline use: registers the service worker and follows
// what it does, so that the app can say whether it is ready for offline use
// (requirement OFF-2) and whether a newer version is waiting (UPD-1).

import { isWorkerMessage, type WorkerMessage, type WorkerRequest } from '../sw/messages.ts';
import { buildId } from './build-info.ts';
import { Observable } from './dom.ts';
import { log } from './log.ts';
import { texts } from './texts.ts';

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
  // with the new version. This cannot happen during a first visit, where no
  // worker controlled the page before.
  const controlledAtStart = navigator.serviceWorker.controller !== null;
  navigator.serviceWorker.addEventListener('controllerchange', () => {
    if (controlledAtStart && updateRequested) window.location.reload();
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
}

let updateRequested = false;

/** The user agreed to restart with the newer version that is waiting. */
export function applyUpdate(): void {
  const waiting = registration?.waiting;
  if (waiting == null) return;
  updateRequested = true;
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
