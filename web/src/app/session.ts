// Entering and leaving a session (requirement PLAY-1).

import { machineState, stopMachine } from './emulator.ts';
import { routeHash } from './router.ts';
import { leaveFullScreen } from './screen.ts';

/**
 * "Quit to the library": the machine goes off the way it does whenever a
 * game is left, so its resume point is written first (requirement SAVE-3),
 * and the library comes into sight.
 */
export async function quitToLibrary(): Promise<void> {
  leaveFullScreen();
  await stopMachine();
  window.location.hash = routeHash('library');
}

let keyboardWanted = false;

/**
 * Notes that the keyboard is to go to the machine as soon as it runs. The
 * library asks for it when it starts or continues a game, so that the user
 * can play without clicking the picture first.
 */
export function giveKeyboardToMachine(): void {
  keyboardWanted = true;
}

/**
 * Whether the machine is to take the keyboard now. `free` says whether the
 * focus is nowhere in particular: if the user has moved it to a control in
 * the meantime it stays there, and the wish is over.
 */
export function takeKeyboardNow(free: boolean): boolean {
  if (!keyboardWanted || machineState.get().phase !== 'running') return false;
  keyboardWanted = false;
  return free;
}
