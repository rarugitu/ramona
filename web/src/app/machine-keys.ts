// Keys that reach the machine by other ways than the user's keyboard: the
// on-screen key strip, and Ramona's shortcuts for keys that the browser or
// the operating system keeps (requirement IN-2). The rules are in
// `key-strip.ts`.

import { Observable } from './dom.ts';
import { machineState, sendKey } from './emulator.ts';
import { StickyKeys, type KeyChange } from './key-strip.ts';

/** How long a key of the strip stays down: five fields, so that a program that looks once per field sees it. */
const PRESS_MS = 100;
/** How long the three keys of the keyboard reset stay down. */
const RESET_MS = 300;

const sticky = new StickyKeys();

/** The sticky keys that are down in the machine, by raw key code. */
export const latchedKeys = new Observable<readonly number[]>([]);

function apply(changes: readonly KeyChange[]): void {
  for (const change of changes) sendKey(change.raw, change.down);
  if (sticky.latched.join() !== latchedKeys.get().join()) latchedKeys.set(sticky.latched);
}

function machineIsOn(): boolean {
  const phase = machineState.get().phase;
  return phase === 'running' || phase === 'paused';
}

export function toggleSticky(raw: number): void {
  if (machineIsOn()) apply(sticky.toggle(raw));
}

/** Presses a key and lets it go. */
export function pressKey(raw: number): void {
  if (!machineIsOn()) return;
  apply(sticky.press(raw));
  setTimeout(() => apply(sticky.release(raw)), PRESS_MS);
}

/** Ctrl and both Amiga keys: the keyboard's own reset. */
export function keyboardReset(): void {
  if (!machineIsOn()) return;
  apply(sticky.pressReset());
  setTimeout(() => apply(sticky.releaseReset()), RESET_MS);
}

/** A key of the user's keyboard went up in the machine: sticky keys were meant for it. */
export function noteKeyUp(raw: number): void {
  if (sticky.latched.length > 0) apply(sticky.release(raw, false));
}

machineState.watch(() => {
  if (machineIsOn()) return;
  sticky.forget();
  if (latchedKeys.get().length > 0) latchedKeys.set([]);
});
