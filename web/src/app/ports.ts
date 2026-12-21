// What is connected to the two controller ports of the machine (requirement
// IN-7). No browser interface is used here, so the rules are tested under
// Node; `input.ts` connects them to the page.
//
// There is one mouse and one joystick made of keys, so each of them can be
// in one port at a time. Gamepads there can be more of: with two connected
// and both ports set to take one, each port gets its own.

import { JOYSTICK, layoutKeys, type CustomKeys, type JoystickKeys, type JoystickLayout } from './joystick-layouts.ts';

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

/**
 * Connects a device to a port. If the other port has the mouse or the keys
 * that the device needs, it gets what this port had: the two change places.
 */
export function connect(settings: PortSettings, port: Port, device: PortDevice): PortSettings {
  const other: Port = port === 0 ? 1 : 0;
  const there = deviceIn(settings, other);
  const moved = conflict(device, there) ? deviceIn(settings, port) : there;
  return port === 0 ? { port1: device, port2: moved } : { port1: moved, port2: device };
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

// ---------------------------------------------------------------------------
// The buttons of a gamepad

/** What a button of the gamepad does: a switch of the joystick, a button of the mouse (requirement IN-10), or nothing. */
export type PadAction = 'fire' | 'fire2' | 'up' | 'mouse-left' | 'mouse-right' | 'none';
export const PAD_ACTIONS: readonly PadAction[] = ['fire', 'fire2', 'up', 'mouse-left', 'mouse-right', 'none'];

/**
 * The first eight buttons of the browsers' standard layout (W3C, "Gamepad",
 * section "Remapping"): four on the right side, two at the shoulders and
 * the two below those.
 */
export const PAD_BUTTONS = 8;

/**
 * The four buttons on the right fire: a joystick of the time has one button
 * (requirement IN-6), and most games know no other. The second fire button
 * (IN-8) is on the two shoulder buttons, which did nothing before: a game
 * with one button loses none of its four, and the index finger of either
 * hand reaches the second one while a thumb is on the first. The two
 * triggers below them are the left and the right button of the mouse
 * (IN-10), which the right stick moves.
 */
export const DEFAULT_PAD_ACTIONS: readonly PadAction[] = ['fire', 'fire', 'fire', 'fire', 'fire2', 'fire2', 'mouse-left', 'mouse-right'];

/** What the buttons did to begin with before there was a second fire button. */
const EARLIER_PAD_ACTIONS: readonly PadAction[] = ['fire', 'fire', 'fire', 'fire', 'none', 'none', 'none', 'none'];

/** What the triggers do in a new setup, which they did not before the mouse was on the gamepad. */
const MOUSE_TRIGGERS: Readonly<Record<number, PadAction>> = { 6: 'mouse-left', 7: 'mouse-right' };

/**
 * Reads what is stored about the buttons. `earlier` says that the settings
 * were stored before there was a second fire button, and `beforeMouse`
 * that they were stored before the gamepad had the mouse: buttons that
 * were never changed then get what a new setup has. Back then, the
 * triggers did nothing unless the user chose otherwise. What the user chose
 * stays, then and now.
 */
export function readPadActions(value: unknown, earlier = false, beforeMouse = earlier): readonly PadAction[] {
  if (earlier && JSON.stringify(value) === JSON.stringify(EARLIER_PAD_ACTIONS)) return DEFAULT_PAD_ACTIONS;
  if (!Array.isArray(value) || value.length !== PAD_BUTTONS) return DEFAULT_PAD_ACTIONS;
  if (!value.every((entry) => PAD_ACTIONS.includes(entry as PadAction))) return DEFAULT_PAD_ACTIONS;
  const actions = value as PadAction[];
  return beforeMouse ? actions.map((action, index) => (action === 'none' ? (MOUSE_TRIGGERS[index] ?? action) : action)) : actions;
}
