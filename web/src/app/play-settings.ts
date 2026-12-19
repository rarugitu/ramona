// What the user has chosen for playing: the machine to start, sound,
// controls and picture. Kept for as long as the page is open.
//
// SEAM: these are not stored yet. Keeping them across visits belongs with
// the per-game settings of a later version (requirements LIB-6 and IN-7),
// which will decide where they live; until then every visit starts from the
// defaults below.

import { Observable } from './dom.ts';

/**
 * How the picture is fitted into the space it has:
 * - `sharp`: as large as fits, in the right proportions, with hard-edged pixels;
 * - `smooth`: the same size, with pixels blended into each other;
 * - `whole`: every pixel of the machine a whole number of the display's
 *   pixels wide and high, which makes the picture smaller and a little
 *   narrower than a monitor would show it.
 */
export type Scaling = 'sharp' | 'smooth' | 'whole';

export const SCALINGS: readonly Scaling[] = ['sharp', 'smooth', 'whole'];

export interface PlaySettings {
  /** The machine preset to start. */
  preset: string;
  /** Whether the machine gets a second disk drive, DF1. */
  secondDrive: boolean;
  /** From 0 to 1. */
  volume: number;
  muted: boolean;
  /** Arrow keys and space bar are the joystick in port 2 (requirement IN-5: on to begin with). */
  joystickKeys: boolean;
  scaling: Scaling;
  /** Requirement PLAY-5: the session pauses while the tab or window is hidden. */
  pauseWhenHidden: boolean;
}

export const playSettings = new Observable<PlaySettings>({
  preset: 'a500',
  secondDrive: false,
  volume: 0.8,
  muted: false,
  joystickKeys: true,
  scaling: 'sharp',
  pauseWhenHidden: true,
});

export function changePlaySettings(change: Partial<PlaySettings>): void {
  playSettings.set({ ...playSettings.get(), ...change });
}
