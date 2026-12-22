// What each control of a gamepad does on the Amiga (requirements IN-7, IN-12
// and IN-13). Plain rules without a browser interface, tested under Node:
// `gamepad.ts` works out from them what a gamepad does at a moment, and
// `control-profiles.ts` keeps sets of them under a name.
//
// # Controls
//
// A control is a button (`b0`, by its number in the browsers' standard
// layout: W3C, "Gamepad", section "Remapping"), or the directional pad, the
// left or the right stick as a whole (`dpad`, `left`, `right`). A whole one
// can also be taken apart (`each`): then each of its directions (`dpad-up`)
// is a button of its own. The start button is not among them: it opens the
// overlay (IN-9).
//
// # Actions
//
// `fire` is the fire button of the joystick in the port that the gamepad has
// (`ports.ts`), so that two gamepads with the same assignments play against
// each other. `port1-fire` is the one of the joystick in port 1 whichever
// port the gamepad has: with these, one gamepad is two joysticks. `key-69`
// is a key of the Amiga keyboard, by its raw key code.

import { JOYSTICK } from './joystick-layouts.ts';
import type { Port } from './ports.ts';

export type PadDirection = 'up' | 'down' | 'left' | 'right';
export const PAD_DIRECTIONS: readonly PadDirection[] = ['up', 'down', 'left', 'right'];

/** The parts of a gamepad that point somewhere. */
export type PadGroup = 'dpad' | 'left' | 'right';
export const PAD_GROUPS: readonly PadGroup[] = ['dpad', 'left', 'right'];

/** The buttons that can be assigned: all but the start button, 9, and the directional pad. */
export const PAD_BUTTONS: readonly number[] = [0, 1, 2, 3, 4, 5, 6, 7, 8, 10, 11];

export type PadControl = `b${number}` | PadGroup | `${PadGroup}-${PadDirection}` | 'mouse-speed';

/** What a whole directional pad or stick does. */
export type GroupAction = 'joystick' | 'port1' | 'port2' | 'mouse' | 'each' | 'none';
export const GROUP_ACTIONS: readonly GroupAction[] = ['joystick', 'port1', 'port2', 'mouse', 'each', 'none'];

export type JoystickSwitchName = keyof typeof JOYSTICK;
export const SWITCH_NAMES: readonly JoystickSwitchName[] = ['fire', 'fire2', 'up', 'down', 'left', 'right'];

/** What a button does. */
export type PadAction = JoystickSwitchName | `port1-${JoystickSwitchName}` | `port2-${JoystickSwitchName}` | 'mouse-left' | 'mouse-right' | `key-${number}` | 'none';

/** How fast a stick moves the mouse. */
export type MouseSpeed = 'slow' | 'normal' | 'fast';
export const MOUSE_SPEEDS: readonly MouseSpeed[] = ['slow', 'normal', 'fast'];
export const MOUSE_SPEED_FACTOR: Readonly<Record<MouseSpeed, number>> = { slow: 0.5, normal: 1, fast: 2 };

/** Every control with what it does. */
export type PadBindings = Readonly<Partial<Record<PadControl, string>>>;

export const PAD_CONTROLS: readonly PadControl[] = [
  ...PAD_GROUPS,
  ...PAD_GROUPS.flatMap((group) => PAD_DIRECTIONS.map((direction): PadControl => `${group}-${direction}`)),
  ...PAD_BUTTONS.map((button): PadControl => `b${button}`),
  'mouse-speed',
];

/** The highest raw key code of the Amiga keyboard (Amiga Hardware Reference Manual, appendix G, "Matrix Table"). */
export const LAST_KEY = 0x67;

/** The raw key code of an action, or `null` if it is no key. */
export function keyOfAction(action: string | undefined): number | null {
  const digits = /^key-(\d{1,3})$/.exec(action ?? '')?.[1];
  if (digits === undefined) return null;
  const raw = Number(digits);
  return raw <= LAST_KEY ? raw : null;
}

/** The switch of a joystick that an action closes: in the gamepad's own port, or in a certain one. */
export function switchOfAction(action: string | undefined): { name: JoystickSwitchName; port: Port | null } | null {
  const match = /^(?:port([12])-)?(\w+)$/.exec(action ?? '');
  const name = match?.[2] as JoystickSwitchName | undefined;
  if (match === null || name === undefined || !SWITCH_NAMES.includes(name)) return null;
  return { name, port: match[1] === undefined ? null : match[1] === '1' ? 0 : 1 };
}

/** Whether `action` is something that `control` can do. */
export function canDo(control: PadControl, action: unknown): action is string {
  if (typeof action !== 'string') return false;
  if (control === 'mouse-speed') return MOUSE_SPEEDS.includes(action as MouseSpeed);
  if (PAD_GROUPS.includes(control as PadGroup)) return GROUP_ACTIONS.includes(action as GroupAction);
  return action === 'none' || action === 'mouse-left' || action === 'mouse-right' || keyOfAction(action) !== null || switchOfAction(action) !== null;
}

/** Reads stored assignments: those that make sense, always in the same order, so that equal ones have equal texts. */
export function readBindings(value: unknown): PadBindings {
  if (typeof value !== 'object' || value === null) return {};
  const record = value as Record<string, unknown>;
  return Object.fromEntries(PAD_CONTROLS.flatMap((control) => (canDo(control, record[control]) ? [[control, record[control]]] : [])));
}

/** The controls that act now: the directions of a directional pad or stick only where it is taken apart. */
export function activeControls(bindings: PadBindings): PadControl[] {
  return PAD_CONTROLS.filter((control) => {
    const group = PAD_GROUPS.find((name) => control.startsWith(`${name}-`));
    return group === undefined || bindings[group] === 'each';
  });
}

/** The ports whose joystick these assignments name, whichever port the gamepad has. */
export function namedPorts(bindings: PadBindings): Port[] {
  const found = new Set<Port>();
  for (const control of activeControls(bindings)) {
    const action = bindings[control];
    if (action === 'port1') found.add(0);
    else if (action === 'port2') found.add(1);
    const port = switchOfAction(action)?.port ?? null;
    if (port !== null) found.add(port);
  }
  return [...found].sort();
}

/** Whether something here moves the joystick in the gamepad's own port. */
export function usesOwnPort(bindings: PadBindings): boolean {
  return activeControls(bindings).some((control) => bindings[control] === 'joystick' || switchOfAction(bindings[control])?.port === null);
}

// ---------------------------------------------------------------------------
// The profiles that come with Ramona

const NOTHING: PadBindings = Object.fromEntries(PAD_CONTROLS.map((control) => [control, 'none']));

/**
 * What a gamepad does unless the user chooses otherwise. The four buttons on
 * the right fire: a joystick of the time has one button (requirement IN-6),
 * and most games know no other. The second fire button (IN-8) is on the two
 * shoulder buttons: a game with one button loses none of its four, and the
 * index finger of either hand reaches the second one while a thumb is on the
 * first. The right stick moves the mouse, and the two triggers are its
 * buttons (IN-10).
 */
export const STANDARD: PadBindings = {
  ...NOTHING,
  dpad: 'joystick',
  left: 'joystick',
  right: 'mouse',
  b0: 'fire',
  b1: 'fire',
  b2: 'fire',
  b3: 'fire',
  b4: 'fire2',
  b5: 'fire2',
  b6: 'mouse-left',
  b7: 'mouse-right',
  'mouse-speed': 'normal',
};

const SPACE = 'key-64';
const F1 = 'key-80';
const LEFT_SHIFT = 'key-96';
const RIGHT_SHIFT = 'key-97';

/** By their identifiers; what they are called is in `texts.ts`. */
export const READY_PROFILES = {
  standard: STANDARD,
  /** "Up" on the lower button, where platform games of today jump. */
  platform: { ...STANDARD, b0: 'up', b3: 'fire2', b8: SPACE },
  /** Both sticks point, and the buttons under the thumb are those of the mouse. */
  mouse: { ...STANDARD, left: 'mouse', b0: 'mouse-left', b1: 'mouse-right', b8: SPACE },
  /** Games that are played on the keyboard with the two Shift keys, as pinball games are. */
  pinball: {
    ...NOTHING,
    dpad: 'each',
    left: 'each',
    right: 'mouse',
    'dpad-up': 'key-76',
    'dpad-down': 'key-77',
    'dpad-left': 'key-79',
    'dpad-right': 'key-78',
    'left-up': 'key-76',
    'left-down': 'key-77',
    'left-left': 'key-79',
    'left-right': 'key-78',
    b0: SPACE,
    b1: SPACE,
    b2: 'key-68',
    b3: F1,
    b4: LEFT_SHIFT,
    b5: RIGHT_SHIFT,
    b6: LEFT_SHIFT,
    b7: RIGHT_SHIFT,
    b8: F1,
    'mouse-speed': 'normal',
  },
  /** Requirement IN-13: one half of the gamepad for each port. */
  split: {
    ...NOTHING,
    dpad: 'port1',
    left: 'port1',
    right: 'port2',
    b0: 'port2-fire',
    b1: 'port2-fire',
    b2: 'port2-fire',
    b3: 'port2-fire',
    b4: 'port1-fire',
    b5: 'port2-fire',
    b6: 'port1-fire2',
    b7: 'port2-fire2',
    b8: SPACE,
    'mouse-speed': 'normal',
  },
} as const satisfies Record<string, PadBindings>;

export type ReadyProfile = keyof typeof READY_PROFILES;
export const READY_PROFILE_IDS = Object.keys(READY_PROFILES) as ReadyProfile[];
