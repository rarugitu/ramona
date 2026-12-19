// What a session is started and played with: the machine's configuration
// (requirement ADV-1) and the keys of the joystick (IN-4). The play settings
// hold one set of these, and every game of the library remembers its own
// (LIB-9).
//
// A value that is `null` is not chosen: the machine has what its preset has.
// What can be chosen comes from the core (`options` of `ramona_machines`), so
// a stored choice that the core does not offer is treated as not chosen.

import type { MachineOptions, VideoStandard } from '../core/rom-json.ts';
import { DEFAULT_CUSTOM_KEYS, JOYSTICK_LAYOUTS, readCustomKeys, type CustomKeys, type JoystickLayout } from './joystick-layouts.ts';

export interface SessionSettings {
  /** The machine gets a second disk drive, DF1. */
  secondDrive: boolean;
  /** A third one, DF2. The drives form a chain: it needs the second. */
  thirdDrive: boolean;
  /** A fourth one, DF3. It needs the third. */
  fourthDrive: boolean;
  /** The table's identifier of the Kickstart to use, or `null` for the machine's default. */
  kickstart: string | null;
  /** Bytes of chip memory, or `null` for the preset's. */
  chipMemory: number | null;
  /** Bytes of slow memory, or `null` for the preset's. */
  slowMemory: number | null;
  video: VideoStandard;
  /** The keys of the joystick layout move the joystick in port 2 (requirement IN-5: on to begin with). */
  joystickKeys: boolean;
  joystickLayout: JoystickLayout;
  /** The user's own layout, for `custom`. */
  joystickCustom: CustomKeys;
}

export const DEFAULT_SESSION_SETTINGS: Readonly<SessionSettings> = {
  secondDrive: false,
  thirdDrive: false,
  fourthDrive: false,
  kickstart: null,
  chipMemory: null,
  slowMemory: null,
  video: 'pal',
  joystickKeys: true,
  joystickLayout: 'arrows-space',
  joystickCustom: DEFAULT_CUSTOM_KEYS,
};

/** Reads stored settings. Each value is checked by itself; one that is missing or of the wrong kind gives its default. */
export function readSessionSettings(values: Readonly<Record<string, unknown>>): SessionSettings {
  const defaults = DEFAULT_SESSION_SETTINGS;
  const flag = (name: 'secondDrive' | 'thirdDrive' | 'fourthDrive' | 'joystickKeys'): boolean =>
    typeof values[name] === 'boolean' ? (values[name] as boolean) : defaults[name];
  const size = (value: unknown): number | null => (typeof value === 'number' && Number.isSafeInteger(value) && value >= 0 ? value : null);
  const kickstart = values['kickstart'];
  const layout = values['joystickLayout'] as JoystickLayout;
  return {
    secondDrive: flag('secondDrive'),
    thirdDrive: flag('thirdDrive'),
    fourthDrive: flag('fourthDrive'),
    kickstart: typeof kickstart === 'string' && kickstart.length <= 64 ? kickstart : null,
    chipMemory: size(values['chipMemory']),
    slowMemory: size(values['slowMemory']),
    video: values['video'] === 'ntsc' ? 'ntsc' : 'pal',
    joystickKeys: flag('joystickKeys'),
    joystickLayout: JOYSTICK_LAYOUTS.includes(layout) ? layout : defaults.joystickLayout,
    joystickCustom: readCustomKeys(values['joystickCustom']),
  };
}

/** The session's part of a larger set of settings, such as the play settings. */
export function sessionPart(settings: SessionSettings): SessionSettings {
  const part: Record<string, unknown> = {};
  for (const name of Object.keys(DEFAULT_SESSION_SETTINGS)) part[name] = settings[name as keyof SessionSettings];
  return part as unknown as SessionSettings;
}

export function sameSession(a: SessionSettings, b: SessionSettings): boolean {
  return JSON.stringify(sessionPart(a)) === JSON.stringify(sessionPart(b));
}

/** How many drives the machine gets. */
export function driveCount(settings: Pick<SessionSettings, 'secondDrive' | 'thirdDrive' | 'fourthDrive'>): number {
  if (!settings.secondDrive) return 1;
  if (!settings.thirdDrive) return 2;
  return settings.fourthDrive ? 4 : 3;
}

/** The switches for a number of drives. */
export function drivesOf(count: number): Pick<SessionSettings, 'secondDrive' | 'thirdDrive' | 'fourthDrive'> {
  return { secondDrive: count >= 2, thirdDrive: count >= 3, fourthDrive: count >= 4 };
}

/** What is asked of the core about the machine; `null` leaves it to the preset. */
export interface MachineChoice {
  chipMemory: number | null;
  slowMemory: number | null;
  video: VideoStandard | null;
}

/** The machine to ask the core for: what the user chose, as far as the machine offers it. */
export function machineChoice(settings: SessionSettings, options: MachineOptions | null): MachineChoice {
  if (options === null) return { chipMemory: null, slowMemory: null, video: null };
  return {
    chipMemory: settings.chipMemory !== null && options.chipMemory.includes(settings.chipMemory) ? settings.chipMemory : null,
    slowMemory: settings.slowMemory !== null && options.slowMemory.includes(settings.slowMemory) ? settings.slowMemory : null,
    video: options.video.includes(settings.video) ? settings.video : null,
  };
}
