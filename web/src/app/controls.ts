// How the current game is controlled (requirement PLAY-8), worked out from
// the active settings: what is in each controller port, which keys and
// buttons move it, and how the special keys of the Amiga are reached. Plain
// data without a browser interface, tested under Node; the overlay shows it.

import { JOYSTICK, JOYSTICK_SWITCHES } from './joystick-layouts.ts';
import { keyName } from './keyboard-layout.ts';
import { PAD_BUTTON, type PadSummary } from './gamepad.ts';
import { deviceIn, joystickKeysOf, keysPort, PORTS, usesGamepad, usesKeys, type PadAction, type Port, type PortDevice } from './ports.ts';
import type { SessionSettings } from './session-settings.ts';
import { texts } from './texts.ts';

const t = texts.controls;

/** What a line of the panel says: what it does on the Amiga, and what the user does for it. */
export interface ControlRow {
  does: string;
  with: string;
}

export interface PortControls {
  port: Port;
  device: PortDevice;
  heading: string;
  rows: ControlRow[];
  /** Something to know about this port, such as that its gamepad is not connected. */
  note: string | null;
}

/** The keys that close exactly these switches. */
function keysFor(settings: SessionSettings, bits: number, mac: boolean): string[] {
  return Object.entries(joystickKeysOf(settings, mac)).flatMap(([code, closes]) => (closes === bits ? [keyName(code, mac)] : []));
}

const DIAGONALS = [JOYSTICK.up | JOYSTICK.left, JOYSTICK.up | JOYSTICK.right, JOYSTICK.down | JOYSTICK.left, JOYSTICK.down | JOYSTICK.right];

/** The names of the buttons of the standard layout: as a PlayStation controller has them, if every gamepad there is is one (requirement IN-11). */
export function padButtonNames(pads: Pick<PadSummary, 'playstation'>): readonly string[] {
  return pads.playstation ? t.padButtonPlayStation : t.padButton;
}

/** The buttons that do `action`, by their names. */
function padButtonsFor(settings: SessionSettings, pads: PadSummary, action: PadAction): string[] {
  const names = padButtonNames(pads);
  return settings.padActions.flatMap((does, index) => (does === action ? [names[index] ?? ''] : []));
}

function joystickRows(settings: SessionSettings, device: PortDevice, pads: PadSummary, mac: boolean): ControlRow[] {
  const keys = usesKeys(device) && settings.joystickKeys;
  const pad = usesGamepad(device);
  const rows: ControlRow[] = [];
  const row = (does: string, ways: readonly string[]): void => {
    if (ways.length > 0) rows.push({ does, with: ways.join(t.or) });
  };
  const buttons = (action: PadAction): string[] => (pad ? padButtonsFor(settings, pads, action) : []);
  if (pad) row(t.directions, [t.padDirections]);
  for (const name of [...JOYSTICK_SWITCHES, 'fire2'] as const) {
    const ways = keys ? keysFor(settings, JOYSTICK[name], mac) : [];
    if (name === 'fire' || name === 'fire2' || name === 'up') ways.push(...buttons(name));
    row(texts.setup.switchName[name], ways);
  }
  if (keys) row(t.diagonals, DIAGONALS.flatMap((bits) => keysFor(settings, bits, mac)));
  return rows;
}

/** The two ports, port 1 first. `pads` says which gamepads are connected. */
export function describePorts(settings: SessionSettings, pads: PadSummary, mac: boolean): PortControls[] {
  return PORTS.map((port): PortControls => {
    const device = deviceIn(settings, port);
    const heading = t.portHeading(port + 1, t.device[device]);
    if (device === 'none') return { port, device, heading, rows: [], note: null };
    if (device === 'mouse') {
      // Requirement IN-10: a gamepad that is there moves the mouse and presses its buttons as well.
      const pad = pads.usable.length > 0;
      const [pointer, left, right] = t.mouse;
      const ways = [
        [pointer[1], ...(pad && settings.padMouse ? [t.padStick] : [])],
        [left[1], ...(pad ? padButtonsFor(settings, pads, 'mouse-left') : [])],
        [right[1], ...(pad ? padButtonsFor(settings, pads, 'mouse-right') : [])],
      ];
      return { port, device, heading, rows: t.mouse.map(([does], index) => ({ does, with: (ways[index] ?? []).join(t.or) })), note: t.mouseNote };
    }
    const playing = pads.usable.filter((_, index) => pads.ports[index] === port);
    const notes = [
      usesKeys(device) && !settings.joystickKeys ? t.keysOff : null,
      usesGamepad(device) ? (playing.length > 0 ? t.padHere(playing) : t.padMissing) : null,
    ].filter((note) => note !== null);
    return { port, device, heading, rows: joystickRows(settings, device, pads, mac), note: notes.length === 0 ? null : notes.join(' ') };
  });
}

/** How a gamepad works the overlay (requirement IN-9), while one is connected; otherwise `null`. */
export function describePadMenu(pads: PadSummary): ControlRow[] | null {
  if (pads.usable.length === 0) return null;
  const names = padButtonNames(pads);
  const start = pads.playstation ? t.padStartPlayStation : t.padStart;
  return t.padMenu(start, names[PAD_BUTTON.lower] ?? '', names[PAD_BUTTON.right] ?? '').map(([does, how]) => ({ does, with: how }));
}

/** The keys of the Amiga that other keyboards do not have, or that the browser may keep for itself. */
export function describeSpecialKeys(mac: boolean): ControlRow[] {
  return t.special(mac).map(([does, how]) => ({ does, with: how }));
}

/** Whether keys of the user's keyboard are taken from the Amiga keyboard at the moment. */
export function keysAreJoystick(settings: SessionSettings): boolean {
  return settings.joystickKeys && keysPort(settings) !== null;
}
