// Which keys of the user's keyboard move the joystick (requirement IN-4):
// a few ready layouts, and one the user puts together by pressing keys. No
// browser interface is used here, so the rules are tested under Node.

/** The switches of a joystick, as the core's interface numbers them. */
export const JOYSTICK = { up: 1, down: 2, left: 4, right: 8, fire: 16, fire2: 32 } as const;

/** From the `code` of a keyboard event to the switches it closes. */
export type JoystickKeys = Readonly<Record<string, number>>;

/** Arrow keys and space bar: what a first visit starts with (requirement IN-5). */
export const JOYSTICK_KEYS: JoystickKeys = {
  ArrowUp: JOYSTICK.up,
  ArrowDown: JOYSTICK.down,
  ArrowLeft: JOYSTICK.left,
  ArrowRight: JOYSTICK.right,
  Space: JOYSTICK.fire,
};

export type JoystickLayout = 'arrows-space' | 'arrows-ctrl' | 'wasd-space' | 'numpad' | 'custom';

export const JOYSTICK_LAYOUTS: readonly JoystickLayout[] = ['arrows-space', 'arrows-ctrl', 'wasd-space', 'numpad', 'custom'];

/** The switches that every layout has a key for. The second fire button has a setting of its own, for all layouts alike (`ports.ts`). */
export type JoystickSwitch = Exclude<keyof typeof JOYSTICK, 'fire2'>;
export const JOYSTICK_SWITCHES: readonly JoystickSwitch[] = ['up', 'down', 'left', 'right', 'fire'];

/** The user's own layout: one key for each switch, by the `code` of its keyboard events. */
export type CustomKeys = Readonly<Record<JoystickSwitch, string>>;

/** What the user's own layout starts from. */
export const DEFAULT_CUSTOM_KEYS: CustomKeys = { up: 'ArrowUp', down: 'ArrowDown', left: 'ArrowLeft', right: 'ArrowRight', fire: 'Space' };

const READY: Readonly<Record<Exclude<JoystickLayout, 'custom'>, JoystickKeys>> = {
  'arrows-space': JOYSTICK_KEYS,
  'arrows-ctrl': {
    ArrowUp: JOYSTICK.up,
    ArrowDown: JOYSTICK.down,
    ArrowLeft: JOYSTICK.left,
    ArrowRight: JOYSTICK.right,
    ControlRight: JOYSTICK.fire,
  },
  'wasd-space': { KeyW: JOYSTICK.up, KeyS: JOYSTICK.down, KeyA: JOYSTICK.left, KeyD: JOYSTICK.right, Space: JOYSTICK.fire },
  // The numeric pad has keys between the directions: they are the diagonals.
  numpad: {
    Numpad7: JOYSTICK.up | JOYSTICK.left,
    Numpad8: JOYSTICK.up,
    Numpad9: JOYSTICK.up | JOYSTICK.right,
    Numpad4: JOYSTICK.left,
    Numpad6: JOYSTICK.right,
    Numpad1: JOYSTICK.down | JOYSTICK.left,
    Numpad2: JOYSTICK.down,
    Numpad3: JOYSTICK.down | JOYSTICK.right,
    Numpad0: JOYSTICK.fire,
    NumpadEnter: JOYSTICK.fire,
  },
};

/** The keys of a layout. A MacBook has no right Control key, so on a Mac right Option fires as well where that one does. */
export function layoutKeys(layout: JoystickLayout, custom: CustomKeys, mac = false): JoystickKeys {
  if (mac && layout === 'arrows-ctrl') return { ...READY[layout], AltRight: JOYSTICK.fire };
  if (layout !== 'custom') return READY[layout];
  return Object.fromEntries(JOYSTICK_SWITCHES.map((name) => [custom[name], JOYSTICK[name]]));
}

/** Whether a key can be given to the joystick. Esc ends the question for a key, and full screen. */
export function assignable(code: string): boolean {
  return code !== 'Escape' && /^[A-Za-z0-9]{1,32}$/.test(code) && code !== 'Unidentified';
}

/**
 * The user's layout with `code` as the key for `name`. A key has one
 * meaning: if it had another switch, that switch gets the key `name` had.
 */
export function assignKey(custom: CustomKeys, name: JoystickSwitch, code: string): CustomKeys {
  if (!assignable(code)) return custom;
  const other = JOYSTICK_SWITCHES.find((entry) => entry !== name && custom[entry] === code);
  return { ...custom, ...(other === undefined ? {} : { [other]: custom[name] }), [name]: code };
}

/** Reads a stored layout of the user's own: anything that is not five different keys gives the default. */
export function readCustomKeys(value: unknown): CustomKeys {
  if (typeof value !== 'object' || value === null) return DEFAULT_CUSTOM_KEYS;
  const record = value as Record<string, unknown>;
  const codes = JOYSTICK_SWITCHES.map((name) => record[name]);
  if (!codes.every((code): code is string => typeof code === 'string' && assignable(code)) || new Set(codes).size !== codes.length) return DEFAULT_CUSTOM_KEYS;
  return Object.fromEntries(JOYSTICK_SWITCHES.map((name) => [name, record[name]])) as Record<JoystickSwitch, string>;
}
