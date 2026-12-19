// Leaving a session (requirement PLAY-1).

import { stopMachine } from './emulator.ts';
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
