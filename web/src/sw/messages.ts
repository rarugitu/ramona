// The messages between the page and the app's service worker.

/** From the page to the worker. */
export type WorkerRequest =
  /** "Which build are you, and is it stored completely?" */
  | { type: 'status' }
  /** "Your stored copy is incomplete: store it again." */
  | { type: 'repair' }
  /** "The user agreed: take over now." Sent to a waiting worker. */
  | { type: 'apply-update' };

/** From the worker to the page. */
export type WorkerMessage =
  | { type: 'status'; version: string; build: string; complete: boolean }
  | { type: 'store-failed'; build: string; reason: string };

export function isWorkerMessage(value: unknown): value is WorkerMessage {
  if (typeof value !== 'object' || value === null) return false;
  const message = value as Record<string, unknown>;
  if (message['type'] === 'status') {
    return (
      typeof message['version'] === 'string' &&
      typeof message['build'] === 'string' &&
      typeof message['complete'] === 'boolean'
    );
  }
  if (message['type'] === 'store-failed') {
    return typeof message['build'] === 'string' && typeof message['reason'] === 'string';
  }
  return false;
}
