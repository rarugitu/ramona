// What is connected to the two controller ports of the machine (requirement
// IN-7). No browser interface is used here, so the rules are tested under
// Node; `input.ts` connects them to the page.
//
// There is one mouse and one joystick made of keys, so each of them can be
// in one port at a time. Gamepads there can be more of: with two connected
// and both ports set to take one, each port gets its own.

import { assignable, DEFAULT_CUSTOM_KEYS, JOYSTICK, JOYSTICK_LAYOUTS, layoutKeys, readCustomKeys, type CustomKeys, type JoystickKeys, type JoystickLayout } from './joystick-layouts.ts';
import type { PadBindings } from './pad-bindings.ts';

/**
 * - `mouse`: the user's mouse;
 * - `joystick`: a joystick, moved by the joystick keys and by a gamepad alike;
 * - `keys`: a joystick, moved by the joystick keys only;
 * - `gamepad`: a joystick, moved by a gamepad only;
 * - `none`: nothing.
 */
export type PortDevice = 'mouse' | 'joystick' | 'keys' | 'gamepad' | 'none';
export const PORT_DEVICES: readonly PortDevice[] = ['mouse', 'joystick', 'keys', 'gamepad', 'none'];

/** The controller ports as the core counts them: 0 is the port marked 1, where the mouse usually is. */
export type Port = 0 | 1;
export const PORTS: readonly Port[] = [0, 1];

export interface PortSettings {
  /** The port marked 1. */
  port1: PortDevice;
  /** The port marked 2. */
  port2: PortDevice;
}

/** Requirement IN-5: mouse in port 1, joystick in port 2, both active at once. */
export const DEFAULT_PORTS: Readonly<PortSettings> = { port1: 'mouse', port2: 'joystick' };

export function deviceIn(settings: PortSettings, port: Port): PortDevice {
  return port === 0 ? settings.port1 : settings.port2;
}

export function usesKeys(device: PortDevice): boolean {
  return device === 'keys' || device === 'joystick';
}

export function usesGamepad(device: PortDevice): boolean {
  return device === 'gamepad' || device === 'joystick';
}

/** Whether two devices need the same thing: the one mouse, or the one set of joystick keys. */
function conflict(a: PortDevice, b: PortDevice): boolean {
  return (a === 'mouse' && b === 'mouse') || (usesKeys(a) && usesKeys(b));
}

/** The ports with the control profile that the joystick in each of them has (requirement IN-12). */
export interface PortChoices extends PortSettings {
  /** The profile in the port marked 1, or `null`: the default for what is played with. */
  profile1: string | null;
  profile2: string | null;
}

export function profileIn(settings: PortChoices, port: Port): string | null {
  return port === 0 ? settings.profile1 : settings.profile2;
}

/**
 * Connects a device to a port. There is one mouse: if the other port has
 * it, that port gets what this one had, with its profile. And there is one
 * set of joystick keys: if the other port has them, it keeps its gamepad only.
 */
export function connect(settings: PortChoices, port: Port, device: PortDevice, profile: string | null = profileIn(settings, port)): PortChoices {
  const other: Port = port === 0 ? 1 : 0;
  let there = { device: deviceIn(settings, other), profile: profileIn(settings, other) };
  if (device === 'mouse' && there.device === 'mouse') there = { device: deviceIn(settings, port), profile: profileIn(settings, port) };
  else if (conflict(device, there.device)) there = { ...there, device: 'gamepad' };
  const [first, second] = port === 0 ? [{ device, profile }, there] : [there, { device, profile }];
  return { port1: first.device, profile1: first.profile, port2: second.device, profile2: second.profile };
}

/** Puts a joystick with this profile into a port. It is played as before, or with all that the other port leaves. */
export function connectProfile(settings: PortChoices, port: Port, profile: string | null): PortChoices {
  const now = deviceIn(settings, port);
  const other = deviceIn(settings, port === 0 ? 1 : 0);
  const device = usesKeys(now) || usesGamepad(now) ? now : usesKeys(other) ? 'gamepad' : 'joystick';
  return connect(settings, port, device, profile);
}

/** Reads stored settings. A pair that cannot be, or a value that is none, gives the defaults. */
export function readPorts(values: Readonly<Record<string, unknown>>): PortSettings {
  const read = (value: unknown, usual: PortDevice): PortDevice => (PORT_DEVICES.includes(value as PortDevice) ? (value as PortDevice) : usual);
  const ports = { port1: read(values['port1'], DEFAULT_PORTS.port1), port2: read(values['port2'], DEFAULT_PORTS.port2) };
  return conflict(ports.port1, ports.port2) ? { ...DEFAULT_PORTS } : ports;
}

/** The port the mouse is in, or `null`. */
export function mousePort(settings: PortSettings): Port | null {
  return PORTS.find((port) => deviceIn(settings, port) === 'mouse') ?? null;
}

/** The port whose joystick the keys move, or `null`. */
export function keysPort(settings: PortSettings): Port | null {
  return PORTS.find((port) => usesKeys(deviceIn(settings, port))) ?? null;
}

/** The ports that take a gamepad, the one that gets the first gamepad in front. */
export function gamepadPorts(settings: PortSettings): Port[] {
  const takers = PORTS.filter((port) => usesGamepad(deviceIn(settings, port)));
  // A port that has nothing but the gamepad comes first; otherwise port 2,
  // the port of the joystick in a game for one.
  return takers.sort((a, b) => Number(deviceIn(settings, b) === 'gamepad') - Number(deviceIn(settings, a) === 'gamepad') || b - a);
}

// ---------------------------------------------------------------------------
// The joystick keys

/** What decides which keys move the joystick. */
export interface KeySettings {
  joystickLayout: JoystickLayout;
  joystickCustom: CustomKeys;
  /** One more key for "up", by the `code` of its keyboard events, or `null`. */
  joystickUpKey: string | null;
  /** The key for the second fire button (requirement IN-8), or `null`. */
  joystickFire2Key: string | null;
}

/**
 * The key of the second fire button to begin with. The Amiga keyboard has no
 * End key and the core's table has no use for it, so a game with one fire
 * button loses nothing by it: every key it can ask for still arrives.
 */
export const DEFAULT_FIRE2_KEY = 'End';

/**
 * The keys of the joystick. A key has one meaning: what the layout uses it
 * for comes first, then "up", then the second fire button.
 */
export function joystickKeysOf(settings: KeySettings, mac = false): JoystickKeys {
  const keys: Record<string, number> = { ...layoutKeys(settings.joystickLayout, settings.joystickCustom, mac) };
  if (settings.joystickUpKey !== null) keys[settings.joystickUpKey] ??= JOYSTICK.up;
  if (settings.joystickFire2Key !== null) keys[settings.joystickFire2Key] ??= JOYSTICK.fire2;
  return keys;
}

/** Requirement IN-4: what the keys are to begin with. */
export const DEFAULT_KEYS: KeySettings = {
  joystickLayout: 'arrows-space',
  joystickCustom: DEFAULT_CUSTOM_KEYS,
  joystickUpKey: null,
  joystickFire2Key: DEFAULT_FIRE2_KEY,
};

/** The keys alone, out of a larger set of settings. */
export function keySettingsOf(settings: KeySettings): KeySettings {
  const { joystickLayout, joystickCustom, joystickUpKey, joystickFire2Key } = settings;
  return { joystickLayout, joystickCustom, joystickUpKey, joystickFire2Key };
}

/** Reads stored keys. Each value is checked by itself. */
export function readKeySettings(values: Readonly<Record<string, unknown>>): KeySettings {
  const layout = values['joystickLayout'] as JoystickLayout;
  const upKey = values['joystickUpKey'];
  const fire2Key = values['joystickFire2Key'];
  return {
    joystickLayout: JOYSTICK_LAYOUTS.includes(layout) ? layout : DEFAULT_KEYS.joystickLayout,
    joystickCustom: readCustomKeys(values['joystickCustom']),
    joystickUpKey: typeof upKey === 'string' && assignable(upKey) ? upKey : null,
    joystickFire2Key: fire2Key === null || (typeof fire2Key === 'string' && assignable(fire2Key)) ? fire2Key : DEFAULT_KEYS.joystickFire2Key,
  };
}

// ---------------------------------------------------------------------------
// The buttons of a gamepad, as versions before the control profiles stored them

/** What a button could do then. */
type EarlierAction = 'fire' | 'fire2' | 'up' | 'mouse-left' | 'mouse-right' | 'none';
const EARLIER_ACTIONS: readonly EarlierAction[] = ['fire', 'fire2', 'up', 'mouse-left', 'mouse-right', 'none'];
/** How many buttons could be assigned: the first eight of the browsers' standard layout. */
const EARLIER_BUTTONS = 8;

/** What they did unless the user chose otherwise. */
const USUAL_ACTIONS: readonly EarlierAction[] = ['fire', 'fire', 'fire', 'fire', 'fire2', 'fire2', 'mouse-left', 'mouse-right'];

/** What they did before there was a second fire button. */
const FIRST_ACTIONS: readonly EarlierAction[] = ['fire', 'fire', 'fire', 'fire', 'none', 'none', 'none', 'none'];

/** What the triggers got when the mouse came to the gamepad (requirement IN-10): they did nothing before. */
const MOUSE_TRIGGERS: Readonly<Record<number, EarlierAction>> = { 6: 'mouse-left', 7: 'mouse-right' };

/**
 * What the user had changed about a gamepad in a version before the control
 * profiles (requirement IN-12), as changes of the standard profile. Settings
 * from before the second fire button, and from before the gamepad had the
 * mouse, are told by the values they lack: buttons that were never changed
 * then do what they do in the standard profile. What the user chose stays.
 */
export function readEarlierPad(values: Readonly<Record<string, unknown>>): PadBindings {
  const beforeSecondFire = values['joystickFire2Key'] === undefined;
  const beforeMouse = values['padMouse'] === undefined;
  const stick: PadBindings = values['padMouse'] === false ? { right: 'none' } : {};
  const stored = values['padActions'];
  if (beforeSecondFire && JSON.stringify(stored) === JSON.stringify(FIRST_ACTIONS)) return stick;
  if (!Array.isArray(stored) || stored.length !== EARLIER_BUTTONS || !stored.every((entry) => EARLIER_ACTIONS.includes(entry as EarlierAction))) return stick;
  const actions = (stored as EarlierAction[]).map((action, index) => (beforeMouse && action === 'none' ? (MOUSE_TRIGGERS[index] ?? action) : action));
  return { ...stick, ...Object.fromEntries(actions.flatMap((action, index) => (action === USUAL_ACTIONS[index] ? [] : [[`b${index}`, action]]))) };
}
