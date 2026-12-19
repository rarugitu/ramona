// A gamepad as the joystick in port 2 (requirement IN-6). The rules, tested
// under Node with made-up gamepads; `input.ts` reads the browser's.
//
// Only gamepads that the browser knows how to lay out are used: those whose
// `mapping` is "standard" (W3C, "Gamepad", section "Remapping"). There,
// buttons 12 to 15 are the directional pad (up, down, left, right), buttons
// 0 to 3 the four on the right side, and axes 0 and 1 the left stick (right
// and down are positive). Any of the four buttons on the right is the fire
// button: a joystick of the time has one.

import { JOYSTICK } from './joystick-layouts.ts';

/** The part of the browser's `Gamepad` that is used. */
export interface PadLike {
  id: string;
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
export function padBits(pad: PadLike): number {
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
  if (pressed(0) || pressed(1) || pressed(2) || pressed(3)) bits |= JOYSTICK.fire;
  return bits;
}

/** What is connected, for the interface. */
export interface PadSummary {
  /** Gamepads that work as the joystick. */
  usable: string[];
  /** Gamepads whose layout the browser does not know. */
  unknown: string[];
}

/** A gamepad's name without the numbers that some browsers put behind it. */
export function padName(id: string): string {
  const name = id.replace(/\s*\((?=[^)]*(?:Vendor|STANDARD))[^)]*\)\s*$/i, '').replace(/^[0-9a-f]{4}-[0-9a-f]{4}-/i, '').trim();
  return name === '' ? id : name;
}

/** Reads all gamepads at once: the switches any of them closes, and what is connected. */
export function readPads(pads: readonly (PadLike | null)[]): { bits: number; summary: PadSummary } {
  const summary: PadSummary = { usable: [], unknown: [] };
  let bits = 0;
  for (const pad of pads) {
    if (pad === null || !pad.connected) continue;
    (isUsable(pad) ? summary.usable : summary.unknown).push(padName(pad.id));
    bits |= padBits(pad);
  }
  return { bits, summary };
}
