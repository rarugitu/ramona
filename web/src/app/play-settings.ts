// What the user has chosen for playing: the machine to start, sound,
// controls and picture. Kept across visits.
//
// # Where they are kept
//
// In the browser's `localStorage`, under one key, as a small JSON text with
// a version number. Not in the database with the ROMs and games, for two
// reasons:
//
// - It is read at once, before the first screen is built, so the app never
//   shows the defaults for a moment and then jumps to what the user chose.
//   The database answers only later.
// - A change is stored the moment it is made, without a transaction that a
//   closing page could cut off. The text is a few hundred bytes.
//
// Both kinds of storage belong to the same address and are cleared together
// by the browser, so nothing is gained or lost for protection (requirement
// DATA-1). The settings a game remembers for itself (requirement LIB-9) are
// part of the game's record in the database: see `library-model.ts`.
//
// # Versions
//
// The text carries the version of its layout. A text that is missing, is
// not JSON, or has values of the wrong kind gives the defaults for what
// cannot be used. A text from a newer version of Ramona than this one is
// left alone: this visit runs on the defaults and stores nothing, so that
// what the newer version wrote is still there when it runs again.

import { Observable } from './dom.ts';
import { DEFAULT_SESSION_SETTINGS, readSessionSettings, type SessionSettings } from './session-settings.ts';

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

export interface PlaySettings extends SessionSettings {
  /** The machine preset to start. */
  preset: string;
  /** From 0 to 1. */
  volume: number;
  muted: boolean;
  scaling: Scaling;
  /** Requirement PLAY-3: the border around the normal display window is shown as well. */
  showBorder: boolean;
  /** Requirement IN-2: the on-screen keys are shown below the picture. */
  keyStrip: boolean;
  /** Requirement PLAY-5: the session pauses while the tab or window is hidden. */
  pauseWhenHidden: boolean;
}

export const DEFAULT_PLAY_SETTINGS: Readonly<PlaySettings> = {
  ...DEFAULT_SESSION_SETTINGS,
  preset: 'a500',
  volume: 0.8,
  muted: false,
  scaling: 'sharp',
  showBorder: false,
  keyStrip: false,
  pauseWhenHidden: true,
};

/** The layout of the stored text. Raised when a later version changes what a value means. */
export const SETTINGS_VERSION = 1;
/** The key in `localStorage`. */
export const SETTINGS_KEY = 'ramona.play-settings';

export type StoredSettingsStatus =
  /** The text was read. */
  | 'read'
  /** Nothing is stored. */
  | 'missing'
  /** What is stored cannot be understood at all. */
  | 'unreadable'
  /** A newer version of Ramona wrote it: it must not be overwritten. */
  | 'newer';

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === 'object' && value !== null && !Array.isArray(value);
}

/**
 * Reads a stored text. Every value is checked by itself: one that is
 * missing or of the wrong kind falls back to its default, and the others are
 * kept. Values this version does not know are ignored.
 */
export function readStoredSettings(text: string | null): { settings: PlaySettings; status: StoredSettingsStatus } {
  const defaults = { ...DEFAULT_PLAY_SETTINGS };
  if (text === null) return { settings: defaults, status: 'missing' };
  let stored: unknown;
  try {
    stored = JSON.parse(text);
  } catch {
    return { settings: defaults, status: 'unreadable' };
  }
  if (!isRecord(stored) || !Number.isInteger(stored['version']) || (stored['version'] as number) < 1) {
    return { settings: defaults, status: 'unreadable' };
  }
  if ((stored['version'] as number) > SETTINGS_VERSION) return { settings: defaults, status: 'newer' };
  const values = isRecord(stored['values']) ? stored['values'] : {};

  const flag = (name: keyof PlaySettings): boolean =>
    typeof values[name] === 'boolean' ? (values[name] as boolean) : (defaults[name] as boolean);
  const volume = values['volume'];
  const preset = values['preset'];
  const scaling = values['scaling'];
  return {
    status: 'read',
    settings: {
      ...readSessionSettings(values),
      // The name of a preset: whether this version can start it is decided where it is used.
      preset: typeof preset === 'string' && /^[a-z0-9]{1,32}$/.test(preset) ? preset : defaults.preset,
      volume: typeof volume === 'number' && Number.isFinite(volume) ? Math.max(0, Math.min(1, volume)) : defaults.volume,
      muted: flag('muted'),
      scaling: SCALINGS.includes(scaling as Scaling) ? (scaling as Scaling) : defaults.scaling,
      showBorder: flag('showBorder'),
      keyStrip: flag('keyStrip'),
      pauseWhenHidden: flag('pauseWhenHidden'),
    },
  };
}

/** The text to store for these settings. */
export function writeStoredSettings(settings: PlaySettings): string {
  return JSON.stringify({ version: SETTINGS_VERSION, values: settings });
}

/** The part of `localStorage` that is used here. */
export interface SettingsStorage {
  getItem(key: string): string | null;
  setItem(key: string, value: string): void;
}

/** The browser's storage, or `null` where there is none or it is closed to this page. */
function browserStorage(): SettingsStorage | null {
  try {
    return typeof localStorage === 'object' && localStorage !== null ? localStorage : null;
  } catch {
    // Some browsers refuse even the question, for example with all site data blocked.
    return null;
  }
}

function loadSettings(storage: SettingsStorage | null): { settings: PlaySettings; status: StoredSettingsStatus } {
  if (storage === null) return { settings: { ...DEFAULT_PLAY_SETTINGS }, status: 'missing' };
  try {
    return readStoredSettings(storage.getItem(SETTINGS_KEY));
  } catch {
    return { settings: { ...DEFAULT_PLAY_SETTINGS }, status: 'unreadable' };
  }
}

const storage = browserStorage();
const loaded = loadSettings(storage);

/** How the stored settings were found at the start: for the diagnostics. */
export const storedSettingsStatus: StoredSettingsStatus = loaded.status;

export const playSettings = new Observable<PlaySettings>(loaded.settings);

/** Whether the settings of this visit are kept: not when a newer version's text must stay, and not without storage. */
let keeping = storage !== null && loaded.status !== 'newer';

export function changePlaySettings(change: Partial<PlaySettings>): void {
  const next = { ...playSettings.get(), ...change };
  playSettings.set(next);
  if (!keeping || storage === null) return;
  try {
    storage.setItem(SETTINGS_KEY, writeStoredSettings(next));
  } catch {
    // Full, or closed to this page: the settings hold for this visit.
    keeping = false;
  }
}

/** Whether changes of the settings are stored for the next visit. */
export function settingsAreKept(): boolean {
  return keeping;
}
