// Control profiles (requirement IN-12, decision D73): sets of assignments
// under a name, which several games can use. Ramona brings a few
// (`pad-bindings.ts`), and the user keeps their own here.
//
// # What decides what a control does
//
// A joystick in a port has a profile (`profile1` and `profile2` of the
// settings of a session, and so of every game of the library), or the
// default for what it is played with: the keyboard, or a kind of gamepad. A
// profile holds all there is to say: what each part of a gamepad does, which
// keys of the keyboard are the joystick, and which keys stand for other keys
// of the Amiga. A change of a profile reaches every game that uses it.
//
// Before there were profiles, each game kept its own keys and buttons. Those
// that a user changed then still count, where no profile is chosen.
//
// A profile can name the joystick of a port outright (IN-13). The other port
// then has a joystick, whatever else is chosen for it.
//
// # Where they are kept
//
// In `localStorage`, for the same reasons as the play settings
// (`play-settings.ts`), under a key of their own and with the same rule: a
// text from a newer version of Ramona is left alone.

import { Observable } from './dom.ts';
import type { PadFamily, PadSummary } from './gamepad.ts';
import { namedPorts, readBindings, READY_PROFILE_IDS, READY_PROFILES, STANDARD, type PadBindings, type ReadyProfile } from './pad-bindings.ts';
import {
  DEFAULT_KEYS,
  deviceIn,
  gamepadPorts,
  keySettingsOf,
  keysPort,
  PORTS,
  profileIn,
  readKeySettings,
  usesGamepad,
  usesKeys,
  type KeySettings,
  type Port,
  type PortSettings,
} from './ports.ts';
import { readKeyMap, type KeyMap } from './key-map.ts';
import type { SessionSettings } from './session-settings.ts';

export interface ControlProfile {
  id: string;
  /** The name the user gave it. Ramona's own have theirs in `texts.ts`. */
  name: string;
  bindings: PadBindings;
  /** The keys of the keyboard that are the joystick. */
  keys: KeySettings;
  /** Keys of the keyboard that stand for another key of the Amiga than the one in their place. */
  keyMap: KeyMap;
}

/** What a joystick is played with, as far as it has a default of its own. */
export type ProfileKind = 'keyboard' | PadFamily;

export interface ProfileSet {
  /** The user's own. */
  own: readonly ControlProfile[];
  /** The profile for each of these where none is chosen. */
  defaults: Readonly<Record<ProfileKind, string>>;
}

export const DEFAULT_PROFILES: ProfileSet = { own: [], defaults: { keyboard: 'standard', playstation: 'standard', other: 'standard' } };
export const PROFILE_KINDS: readonly ProfileKind[] = ['keyboard', 'playstation', 'other'];

export const MAX_PROFILES = 100;
export const MAX_PROFILE_NAME = 40;

export function isReady(id: string): id is ReadyProfile {
  return (READY_PROFILE_IDS as readonly string[]).includes(id);
}

function ready(id: ReadyProfile): ControlProfile {
  return { id, name: '', bindings: READY_PROFILES[id], keys: DEFAULT_KEYS, keyMap: {} };
}

/** The profile with this identifier, or `null` if there is none, such as one that was deleted. */
export function findProfile(set: ProfileSet, id: string | null): ControlProfile | null {
  if (id === null) return null;
  return isReady(id) ? ready(id) : (set.own.find((profile) => profile.id === id) ?? null);
}

/** The profile that is chosen for a port, or `null`. */
export function chosenProfile(settings: SessionSettings, set: ProfileSet, port: Port): ControlProfile | null {
  return findProfile(set, profileIn(settings, port));
}

/** The profile for something that is played with where none is chosen. */
export function defaultProfile(set: ProfileSet, kind: ProfileKind): ControlProfile {
  return findProfile(set, set.defaults[kind]) ?? ready('standard');
}

/** The keys were changed before there were profiles. */
function ownKeys(settings: KeySettings): boolean {
  return JSON.stringify(keySettingsOf(settings)) !== JSON.stringify(DEFAULT_KEYS);
}

/** Whether these settings have keys or buttons of their own from before there were profiles. */
export function hasOwnControls(settings: SessionSettings): boolean {
  return ownKeys(settings) || Object.keys(settings.padChanges).length > 0;
}

/** What a gamepad in a port does; `null` for one that is in no port. */
export function bindingsIn(settings: SessionSettings, set: ProfileSet, port: Port | null, family: PadFamily): PadBindings {
  const chosen = port === null ? null : chosenProfile(settings, set, port);
  return chosen?.bindings ?? { ...defaultProfile(set, family).bindings, ...settings.padChanges };
}

/** The keyboard as it is with these ports. */
function keyboardWith(settings: SessionSettings, set: ProfileSet, ports: PortSettings): Pick<ControlProfile, 'keys' | 'keyMap'> {
  // Of the joystick that has the keys; or else of one that has none, for the other keys it stands for.
  const port = keysPort(ports) ?? [...PORTS].reverse().find((candidate) => usesGamepad(deviceIn(ports, candidate))) ?? null;
  const chosen = port === null ? null : chosenProfile(settings, set, port);
  if (chosen !== null) return chosen;
  const { keys, keyMap } = defaultProfile(set, 'keyboard');
  return { keys: ownKeys(settings) ? keySettingsOf(settings) : keys, keyMap };
}

/** Everything about the controls that depends on settings, profiles and gamepads together. */
export interface ActiveControls {
  /** What is in the ports: what was chosen, with a joystick where a profile in the other port asks for one. */
  ports: PortSettings;
  /** The port that has a joystick only because of the profile in the other one, or `null`. */
  forced: Port | null;
  /** The ports that take a gamepad, the one that gets the first gamepad in front. */
  takers: readonly Port[];
  keys: KeySettings;
  keyMap: KeyMap;
  /** What a gamepad does, by its port and its kind. */
  bindings: readonly [Readonly<Record<PadFamily, PadBindings>>, Readonly<Record<PadFamily, PadBindings>>];
  /** The same for a gamepad that is in no port: it can still have the mouse, and keys. */
  loose: Readonly<Record<PadFamily, PadBindings>>;
}

export function resolveControls(settings: SessionSettings, set: ProfileSet, families: readonly PadFamily[]): ActiveControls {
  const both = (port: Port | null): Record<PadFamily, PadBindings> => ({
    playstation: bindingsIn(settings, set, port, 'playstation'),
    other: bindingsIn(settings, set, port, 'other'),
  });
  const bindings = [both(0), both(1)] as const;
  /** Whether the profile in `port` has something for the joystick in the other one. */
  const splits = (port: Port): boolean => {
    if (!usesGamepad(deviceIn(settings, port))) return false;
    // A chosen profile counts whether or not a gamepad is there, so that the settings say what will be.
    const kinds: readonly PadFamily[] = chosenProfile(settings, set, port) === null ? families : ['other'];
    return kinds.some((family) => namedPorts(bindings[port][family]).some((named) => named !== port));
  };
  const from = PORTS.find(splits) ?? null;
  const other = from === null ? null : from === 0 ? 1 : 0;
  const forced = other !== null && !usesGamepad(deviceIn(settings, other)) ? other : null;
  const device = (port: Port) => {
    const chosen = deviceIn(settings, port);
    return port !== forced ? chosen : usesKeys(chosen) ? 'joystick' : 'gamepad';
  };
  const ports: PortSettings = { port1: device(0), port2: device(1) };
  const takers = gamepadPorts(ports);
  if (from !== null) takers.sort((a, b) => Number(b === from) - Number(a === from));
  const { keys, keyMap } = keyboardWith(settings, set, ports);
  return { ports, forced, takers, keys, keyMap, bindings, loose: both(null) };
}

/** The kind of gamepad whose assignments are shown: that of the gamepads that are connected. */
export function shownFamily(pads: Pick<PadSummary, 'playstation'>): PadFamily {
  return pads.playstation ? 'playstation' : 'other';
}

// ---------------------------------------------------------------------------
// Changing them. Each of these answers a new set.

/** A name as it is stored: without space around it, and not too long. */
export function cleanProfileName(name: string): string {
  return [...name.replace(/\s+/g, ' ').trim()].slice(0, MAX_PROFILE_NAME).join('').trim();
}

/** Whether another profile of the user's has this name. */
export function nameTaken(set: ProfileSet, name: string, except: string | null = null): boolean {
  return set.own.some((profile) => profile.id !== except && profile.name.toLowerCase() === name.toLowerCase());
}

/** A name that no profile of the user's has: `name`, or with a number behind it. */
export function freeName(set: ProfileSet, name: string): string {
  const base = cleanProfileName(name);
  for (let number = 1; ; number += 1) {
    const tail = number === 1 ? '' : ` ${number}`;
    const candidate = `${[...base].slice(0, MAX_PROFILE_NAME - tail.length).join('').trim()}${tail}`;
    if (!nameTaken(set, candidate)) return candidate;
  }
}

/** A new profile of the user's that starts as another one is. */
export function copyOf(from: ControlProfile, name: string): ControlProfile {
  return { ...from, id: newProfileId(), name };
}

/** The controls that a session has of its own from before there were profiles, as a profile. */
export function ownControlsAsProfile(settings: SessionSettings, set: ProfileSet, family: PadFamily, name: string): ControlProfile {
  const { keys, keyMap } = keyboardWith({ ...settings, profile1: null, profile2: null }, set, settings);
  return { id: newProfileId(), name, bindings: bindingsIn(settings, set, null, family), keys, keyMap };
}

export function withProfile(set: ProfileSet, profile: ControlProfile): ProfileSet {
  const there = set.own.some((entry) => entry.id === profile.id);
  return { ...set, own: there ? set.own.map((entry) => (entry.id === profile.id ? profile : entry)) : [...set.own, profile] };
}

/** Without a profile. What had it as a default gets the standard one. */
export function withoutProfile(set: ProfileSet, id: string): ProfileSet {
  const kept = (kind: ProfileKind): string => (set.defaults[kind] === id ? 'standard' : set.defaults[kind]);
  return { own: set.own.filter((profile) => profile.id !== id), defaults: { keyboard: kept('keyboard'), playstation: kept('playstation'), other: kept('other') } };
}

export function withDefault(set: ProfileSet, kind: ProfileKind, id: string): ProfileSet {
  return { ...set, defaults: { ...set.defaults, [kind]: id } };
}

// ---------------------------------------------------------------------------
// Storage

/** The layout of the stored text. Raised when a later version changes what a value means. */
export const PROFILES_VERSION = 1;
/** The key in `localStorage`. */
export const PROFILES_KEY = 'ramona.control-profiles';

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === 'object' && value !== null && !Array.isArray(value);
}

/** Reads a stored text. A profile that cannot be understood is left out; `newer` says that the text must not be overwritten. */
export function readProfiles(text: string | null): { set: ProfileSet; newer: boolean } {
  const nothing = { set: DEFAULT_PROFILES, newer: false };
  if (text === null) return nothing;
  let stored: unknown;
  try {
    stored = JSON.parse(text);
  } catch {
    return nothing;
  }
  if (!isRecord(stored) || !Number.isInteger(stored['version']) || (stored['version'] as number) < 1) return nothing;
  if ((stored['version'] as number) > PROFILES_VERSION) return { set: DEFAULT_PROFILES, newer: true };
  const own: ControlProfile[] = [];
  for (const entry of Array.isArray(stored['profiles']) ? (stored['profiles'] as unknown[]) : []) {
    if (!isRecord(entry) || own.length >= MAX_PROFILES) continue;
    const { id, name } = entry;
    if (typeof id !== 'string' || !/^own-[\w-]{1,64}$/.test(id) || own.some((profile) => profile.id === id)) continue;
    if (typeof name !== 'string' || cleanProfileName(name) === '') continue;
    // What a later version added to the gamepad does here what it does in the standard profile.
    const bindings = { ...STANDARD, ...readBindings(entry['bindings']) };
    own.push({ id, name: cleanProfileName(name), bindings, keys: isRecord(entry['keys']) ? readKeySettings(entry['keys']) : DEFAULT_KEYS, keyMap: readKeyMap(entry['keyMap']) });
  }
  const defaults = isRecord(stored['defaults']) ? stored['defaults'] : {};
  const known = (kind: ProfileKind): string => {
    const id = defaults[kind];
    return typeof id === 'string' && (isReady(id) || own.some((profile) => profile.id === id)) ? id : 'standard';
  };
  return { set: { own, defaults: { keyboard: known('keyboard'), playstation: known('playstation'), other: known('other') } }, newer: false };
}

export function writeProfiles(set: ProfileSet): string {
  return JSON.stringify({ version: PROFILES_VERSION, profiles: set.own, defaults: set.defaults });
}

function readStored(): { set: ProfileSet; newer: boolean; readable: boolean } {
  try {
    if (typeof localStorage !== 'object' || localStorage === null) return { set: DEFAULT_PROFILES, newer: false, readable: false };
    return { ...readProfiles(localStorage.getItem(PROFILES_KEY)), readable: true };
  } catch {
    // Closed to this page.
    return { set: DEFAULT_PROFILES, newer: false, readable: false };
  }
}

const found = readStored();
let keeping = found.readable && !found.newer;

export const controlProfiles = new Observable<ProfileSet>(found.set);

/** Changes the profiles. Answers whether the change is stored for the next visit. */
export function changeProfiles(change: (set: ProfileSet) => ProfileSet): boolean {
  const next = change(controlProfiles.get());
  let stored = false;
  if (keeping) {
    try {
      localStorage.setItem(PROFILES_KEY, writeProfiles(next));
      stored = true;
    } catch {
      // Full, or closed to this page: the profiles hold for this visit.
    }
  }
  controlProfiles.set(next);
  return stored;
}

// Another window of Ramona changed them: without this, the next change here would undo that one.
if (typeof window === 'object' && typeof window.addEventListener === 'function') {
  window.addEventListener('storage', (event) => {
    if (event.key !== PROFILES_KEY && event.key !== null) return;
    const now = readStored();
    keeping = now.readable && !now.newer;
    if (!now.newer) controlProfiles.set(now.set);
  });
}

/** An identifier for a new profile. */
export function newProfileId(): string {
  const bytes = crypto.getRandomValues(new Uint8Array(12));
  return `own-${[...bytes].map((byte) => byte.toString(16).padStart(2, '0')).join('')}`;
}
