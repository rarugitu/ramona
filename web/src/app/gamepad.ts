// A gamepad as a joystick (requirements IN-6 and IN-7). The rules, tested
// under Node with made-up gamepads; `input.ts` reads the browser's.
//
// Only gamepads that the browser knows how to lay out are used: those whose
// `mapping` is "standard" (W3C, "Gamepad", section "Remapping"). There,
// buttons 12 to 15 are the directional pad (up, down, left, right), buttons
// 0 to 3 the four on the right side, and axes 0 and 1 the left stick (right
// and down are positive). Any of the four buttons on the right is the fire
// button to begin with, and the two at the shoulders are the second one; what
// each button does can be changed (`ports.ts`).

import { JOYSTICK } from './joystick-layouts.ts';
import { DEFAULT_PAD_ACTIONS, type PadAction, type Port } from './ports.ts';

/** The part of the browser's `Gamepad` that is used. */
export interface PadLike {
  id: string;
  /** The browser's number for it, which it keeps while it is connected. */
  index?: number;
  connected: boolean;
  mapping: string;
  buttons: readonly { pressed: boolean }[];
  axes: readonly number[];
}

/** How far the stick has to be moved from its centre to count, from 0 to 1. */
export const DEAD_ZONE = 0.4;

/**
 * Half of one of the eight directions: a stick that points within 22.5
 * degrees of an axis closes one switch, and two between the axes.
 */
const SECTOR = Math.sin(Math.PI / 8);

export function isUsable(pad: PadLike): boolean {
  return pad.connected && pad.mapping === 'standard';
}

/** The joystick switches that a gamepad closes. */
export function padBits(pad: PadLike, actions: readonly PadAction[] = DEFAULT_PAD_ACTIONS): number {
  if (!isUsable(pad)) return 0;
  const pressed = (index: number): boolean => pad.buttons[index]?.pressed === true;
  let bits = 0;
  if (pressed(12)) bits |= JOYSTICK.up;
  if (pressed(13)) bits |= JOYSTICK.down;
  if (pressed(14)) bits |= JOYSTICK.left;
  if (pressed(15)) bits |= JOYSTICK.right;
  if (bits === 0) {
    // The stick counts while the directional pad is not used, so the two never fight.
    const x = pad.axes[0] ?? 0;
    const y = pad.axes[1] ?? 0;
    const distance = Math.hypot(x, y);
    if (distance >= DEAD_ZONE) {
      const limit = distance * SECTOR;
      if (y < -limit) bits |= JOYSTICK.up;
      if (y > limit) bits |= JOYSTICK.down;
      if (x < -limit) bits |= JOYSTICK.left;
      if (x > limit) bits |= JOYSTICK.right;
    }
  }
  actions.forEach((action, index) => {
    if (action === 'none' || !pressed(index)) return;
    // "Up" on a button is for jumping: it wins over a direction that is held down.
    bits = action === 'up' ? (bits & ~JOYSTICK.down) | JOYSTICK.up : bits | JOYSTICK[action];
  });
  return bits;
}

/** What is connected, for the interface. */
export interface PadSummary {
  /** Gamepads that work as the joystick. */
  usable: string[];
  /** The port each of those plays in, or `null` for one that has none. */
  ports: (Port | null)[];
  /** Gamepads whose layout the browser does not know. */
  unknown: string[];
}

/** A gamepad's name without the numbers that some browsers put behind it. */
export function padName(id: string): string {
  const name = id.replace(/\s*\((?=[^)]*(?:Vendor|STANDARD))[^)]*\)\s*$/i, '').replace(/^[0-9a-f]{4}-[0-9a-f]{4}-/i, '').trim();
  return name === '' ? id : name;
}

/** How gamepads are read: which ports take one, what their buttons do, and which port each had until now. */
export interface PadRules {
  /** The ports that take a gamepad, the one that gets the first gamepad in front: see `gamepadPorts`. */
  ports: readonly Port[];
  actions?: readonly PadAction[];
  /** From the last reading: the port of each gamepad, by the browser's number for it. */
  before?: ReadonlyMap<number, Port>;
}

/**
 * Reads all gamepads at once: the switches they close in each port, and
 * what is connected. If one port takes gamepads, all of them play there. If
 * both do, the first gamepad plays in the first of `ports` and the second in
 * the other, and each stays in its port when the other is unplugged; a
 * third one has none.
 */
export function readPads(pads: readonly (PadLike | null)[], rules: PadRules): { bits: [number, number]; summary: PadSummary; owners: Map<number, Port> } {
  const summary: PadSummary = { usable: [], ports: [], unknown: [] };
  const bits: [number, number] = [0, 0];
  const owners = new Map<number, Port>();
  const usable: { pad: PadLike; number: number }[] = [];
  pads.forEach((pad, place) => {
    if (pad === null || !pad.connected) return;
    if (isUsable(pad)) usable.push({ pad, number: pad.index ?? place });
    else summary.unknown.push(padName(pad.id));
  });
  const single = rules.ports.length === 1 ? rules.ports[0] : undefined;
  if (single !== undefined) for (const { number } of usable) owners.set(number, single);
  else {
    const free = new Set(rules.ports);
    for (const { number } of usable) {
      const port = rules.before?.get(number);
      if (port === undefined || !free.delete(port)) continue;
      owners.set(number, port);
    }
    for (const { number } of usable) {
      const [port] = free;
      if (port === undefined || owners.has(number)) continue;
      free.delete(port);
      owners.set(number, port);
    }
  }
  for (const { pad, number } of usable) {
    const port = owners.get(number) ?? null;
    summary.usable.push(padName(pad.id));
    summary.ports.push(port);
    if (port !== null) bits[port] |= padBits(pad, rules.actions);
  }
  return { bits, summary, owners };
}
