// When Ramona looks for a newer version of itself, and what it says about
// one that is stored (requirement UPD-1). The rules, tested under Node;
// `offline.ts` carries them out.

/** How often a page that stays open looks for a newer version. */
export const CHECK_EVERY_MS = 60 * 60 * 1000;
/** Coming back to the page, or to the network, looks again after this long. */
export const CHECK_AGAIN_MS = 10 * 60 * 1000;

export type CheckReason = 'timer' | 'returned' | 'online';

/** Whether to look now. `last` is when Ramona looked last; opening the page counts, as the browser looks then. */
export function checkDue(reason: CheckReason, now: number, last: number, online: boolean, visible: boolean): boolean {
  if (!online || !visible) return false;
  return now - last >= (reason === 'timer' ? CHECK_EVERY_MS : CHECK_AGAIN_MS);
}

export type UpdateNotice =
  /** No newer version is stored. */
  | 'none'
  /** One is stored and can start now. */
  | 'ready'
  /** One is stored, and a machine is on: it has to wait. */
  | 'machine-on'
  /** The user agreed, and the new version is about to start. */
  | 'applying';

export function updateNotice(waiting: boolean, machineOn: boolean, requested: boolean): UpdateNotice {
  if (!waiting) return 'none';
  // Never during a running game, whatever was asked before.
  if (machineOn) return 'machine-on';
  return requested ? 'applying' : 'ready';
}
