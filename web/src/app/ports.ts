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
}

/** The keys of the joystick. The key added for "up" gives way to a use the layout has for it. */
export function joystickKeysOf(settings: KeySettings): JoystickKeys {
  const layout = layoutKeys(settings.joystickLayout, settings.joystickCustom);
  return settings.joystickUpKey === null || settings.joystickUpKey in layout ? layout : { ...layout, [settings.joystickUpKey]: JOYSTICK.up };
}

// ---------------------------------------------------------------------------
// The buttons of a gamepad

/** What a button of the gamepad does. */
export type PadAction = 'fire' | 'up' | 'none';
export const PAD_ACTIONS: readonly PadAction[] = ['fire', 'up', 'none'];

/**
 * The first eight buttons of the browsers' standard layout (W3C, "Gamepad",
 * section "Remapping"): four on the right side, two at the shoulders and
 * the two below those.
 */
export const PAD_BUTTONS = 8;

/** The four buttons on the right fire: a joystick of the time has one button (requirement IN-6). */
export const DEFAULT_PAD_ACTIONS: readonly PadAction[] = ['fire', 'fire', 'fire', 'fire', 'none', 'none', 'none', 'none'];

export function readPadActions(value: unknown): readonly PadAction[] {
  if (!Array.isArray(value) || value.length !== PAD_BUTTONS) return DEFAULT_PAD_ACTIONS;
  return value.every((entry) => PAD_ACTIONS.includes(entry as PadAction)) ? (value as PadAction[]) : DEFAULT_PAD_ACTIONS;
}
