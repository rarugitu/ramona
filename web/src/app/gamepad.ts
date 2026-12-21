// A gamepad as a joystick (requirements IN-6 and IN-7). The rules, tested
// under Node with made-up gamepads; `input.ts` reads the browser's.
//
// Only gamepads that the browser knows how to lay out are used: those whose
// `mapping` is "standard" (W3C, "Gamepad", section "Remapping"). There,
// buttons 12 to 15 are the directional pad (up, down, left, right), buttons
// 0 to 3 the four on the right side, axes 0 and 1 the left stick and axes 2
// and 3 the right one (right and down are positive), and button 9 is the one
// to the right of the middle, which starts or opens a menu. Any of the four
// buttons on the right is the fire button to begin with, the two at the
// shoulders are the second one, and the two below those are the buttons of
// the mouse; what each button does can be changed (`ports.ts`).
//
// # Ramona itself (requirement IN-9)
//
// The start button opens the overlay over the picture and leads back from
// it, as Control+Alt+O does. While the overlay has the focus, the gamepads
// work it and not the machine: the directional pad and the left stick move
// from one control to the next, the lower of the four buttons presses one,
// and the right one leads back, as Esc does. A press belongs to whoever had
// the gamepads when it began: one that began in the overlay never reaches
// the machine, not even when it is still held after the overlay is left, and
// one that began in the game does nothing in the overlay.
//
// # The mouse (requirement IN-10)
//
// The right stick moves the mouse, at a speed that grows with how far it is
// pushed: slowly for aiming, quickly across the screen.

import { JOYSTICK } from './joystick-layouts.ts';
import { MOUSE_BUTTON } from './input-map.ts';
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

/** The buttons of the standard layout that Ramona itself uses. */
export const PAD_BUTTON = { lower: 0, right: 1, start: 9, up: 12, down: 13, left: 14, rightward: 15 } as const;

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
    if (action === 'none' || action === 'mouse-left' || action === 'mouse-right' || !pressed(index)) return;
    // "Up" on a button is for jumping: it wins over a direction that is held down.
    bits = action === 'up' ? (bits & ~JOYSTICK.down) | JOYSTICK.up : bits | JOYSTICK[action];
  });
  return bits;
}

/** How far the right stick has to be pushed to move the mouse, from 0 to 1. */
export const MOUSE_DEAD_ZONE = 0.15;

/**
 * Mouse counts per second with the right stick pushed all the way: across
 * the 320 low-resolution pixels of a usual picture in two thirds of a
 * second. A choice, like the scale of the user's own mouse (`input-map.ts`).
 */
export const MOUSE_SPEED = 480;

/** The longest time one reading counts for: after a pause in the readings the mouse must not jump. */
const MOUSE_MOST_MS = 100;

/**
 * The mouse counts that the right stick at `x` and `y` makes in `ms`
 * milliseconds. Past the dead zone, the speed grows with the square of the
 * distance: small movements stay fine.
 */
export function stickMouseCounts(x: number, y: number, ms: number): { dx: number; dy: number } {
  const distance = Math.hypot(x, y);
  if (!(distance > MOUSE_DEAD_ZONE) || !(ms > 0)) return { dx: 0, dy: 0 };
  const pushed = Math.min(1, (distance - MOUSE_DEAD_ZONE) / (1 - MOUSE_DEAD_ZONE));
  const counts = (MOUSE_SPEED * pushed * pushed * Math.min(ms, MOUSE_MOST_MS)) / 1000;
  return { dx: (counts * x) / distance, dy: (counts * y) / distance };
}

/**
 * What the gamepads do to the mouse: the right stick that is pushed
 * furthest, and the buttons of the mouse that are held on any of them.
 */
export function readPadMouse(pads: readonly (PadLike | null)[], actions: readonly PadAction[] = DEFAULT_PAD_ACTIONS): { x: number; y: number; buttons: number } {
  let x = 0;
  let y = 0;
  let buttons = 0;
  for (const pad of pads) {
    if (pad === null || !isUsable(pad)) continue;
    const padX = pad.axes[2] ?? 0;
    const padY = pad.axes[3] ?? 0;
    if (Math.hypot(padX, padY) > Math.hypot(x, y)) {
      x = padX;
      y = padY;
    }
    actions.forEach((action, index) => {
      if (pad.buttons[index]?.pressed !== true) return;
      if (action === 'mouse-left') buttons |= MOUSE_BUTTON.left;
      else if (action === 'mouse-right') buttons |= MOUSE_BUTTON.right;
    });
  }
  return { x, y, buttons };
}

/** Which controllers a gamepad is one of, for the names of its buttons (requirement IN-11). */
export type PadFamily = 'playstation' | 'other';

/**
 * Sony's vendor number in the USB-IF's list, 054C, where Chrome ("Vendor:
 * 054c") and Firefox (at the start) put it in a gamepad's name, or the names
 * of Sony's controllers.
 */
const PLAYSTATION = /vendor:\s*054c\b|^054c-|dualsense|dualshock|playstation/i;

export function padFamily(id: string): PadFamily {
  return PLAYSTATION.test(id) ? 'playstation' : 'other';
}

/** What Ramona is asked to do by a gamepad: open or leave the overlay, move in it, press, or go back. */
export type PadCommand = 'menu' | 'up' | 'down' | 'left' | 'right' | 'press' | 'back';
type Direction = 'up' | 'down' | 'left' | 'right';

/** How long a direction is held in the overlay before it repeats, and then how often, in milliseconds. */
export const REPEAT_DELAY_MS = 400;
export const REPEAT_EVERY_MS = 120;

/** How far the left stick has to be pushed to move in the overlay: further than for the joystick, so that it does not wander. */
export const MENU_STICK = 0.5;

const DIRECTION_BUTTONS: readonly [Direction, number][] = [
  ['up', PAD_BUTTON.up],
  ['down', PAD_BUTTON.down],
  ['left', PAD_BUTTON.left],
  ['right', PAD_BUTTON.rightward],
];

/** Who a press belongs to: Ramona's overlay, or the machine. */
type Owner = 'menu' | 'machine';

interface PadState {
  /** The owner of each button that is held. */
  buttons: Map<number, Owner>;
  /** The owner of each stick while it is pushed: the left one, then the right one. */
  sticks: [Owner | null, Owner | null];
}

/** The direction of a stick, pushed at least `limit` from its centre, or `null`. */
function stickDirection(x: number, y: number, limit: number): Direction | null {
  if (Math.hypot(x, y) < limit) return null;
  if (Math.abs(x) > Math.abs(y)) return x > 0 ? 'right' : 'left';
  return y > 0 ? 'down' : 'up';
}

/**
 * The gamepads as Ramona's overlay and the machine share them (requirement
 * IN-9): see the top of this file.
 */
export class PadMenu {
  readonly #pads = new Map<number, PadState>();
  #held: { direction: Direction; since: number; last: number } | null = null;

  /**
   * Takes one reading of the gamepads. `open`: the overlay has the focus.
   * Answers what is asked of Ramona, and the gamepads as the machine is to
   * see them: without the presses that are not its own.
   */
  read(pads: readonly (PadLike | null)[], open: boolean, now: number): { commands: PadCommand[]; forMachine: (PadLike | null)[] } {
    const commands: PadCommand[] = [];
    const seen = new Set<number>();
    let direction: Direction | null = null;
    const forMachine = pads.map((pad, place): PadLike | null => {
      if (pad === null || !isUsable(pad)) return pad;
      const number = pad.index ?? place;
      seen.add(number);
      const state = this.#pads.get(number) ?? { buttons: new Map<number, Owner>(), sticks: [null, null] };
      this.#pads.set(number, state);
      const owner: Owner = open ? 'menu' : 'machine';
      const buttons = pad.buttons.map((button, index) => {
        if (button.pressed !== true) {
          state.buttons.delete(index);
          return { pressed: false };
        }
        let mine = state.buttons.get(index);
        if (mine === undefined) {
          // A new press. The start button is always Ramona's.
          mine = index === PAD_BUTTON.start ? 'menu' : owner;
          state.buttons.set(index, mine);
          if (index === PAD_BUTTON.start) commands.push('menu');
          else if (mine === 'menu' && index === PAD_BUTTON.lower) commands.push('press');
          else if (mine === 'menu' && index === PAD_BUTTON.right) commands.push('back');
        }
        return { pressed: mine === 'machine' && !open };
      });
      const sticks = [0, 1].map((stick) => {
        const x = pad.axes[stick * 2] ?? 0;
        const y = pad.axes[stick * 2 + 1] ?? 0;
        // A stick belongs to whoever had the gamepads when it left its centre.
        const centred = Math.hypot(x, y) < Math.min(DEAD_ZONE, MOUSE_DEAD_ZONE);
        if (centred) state.sticks[stick] = null;
        else state.sticks[stick] ??= owner;
        return { x, y, mine: state.sticks[stick] };
      });
      if (open) {
        for (const [name, button] of DIRECTION_BUTTONS) if (state.buttons.get(button) === 'menu') direction ??= name;
        const left = sticks[0];
        if (left !== undefined && left.mine === 'menu') direction ??= stickDirection(left.x, left.y, MENU_STICK);
      }
      const axes = pad.axes.map((value, index) => {
        const stick = sticks[index >> 1];
        return stick !== undefined && stick.mine === 'machine' && !open ? value : 0;
      });
      // Made anew: the browser's gamepad has its values on its prototype, which a copy would lose.
      return { id: pad.id, index: number, connected: pad.connected, mapping: pad.mapping, buttons, axes };
    });
    for (const number of [...this.#pads.keys()]) if (!seen.has(number)) this.#pads.delete(number);

    // A direction moves once at once, and again and again while it is held.
    if (direction === null) this.#held = null;
    else if (this.#held === null || this.#held.direction !== direction) {
      this.#held = { direction, since: now, last: now };
      commands.push(direction);
    } else if (now - this.#held.since >= REPEAT_DELAY_MS && now - this.#held.last >= REPEAT_EVERY_MS) {
      this.#held.last = now;
      commands.push(direction);
    }
    return { commands, forMachine };
  }
}

/** What is connected, for the interface. */
export interface PadSummary {
  /** Gamepads that work as the joystick. */
  usable: string[];
  /** The port each of those plays in, or `null` for one that has none. */
  ports: (Port | null)[];
  /** Gamepads whose layout the browser does not know. */
  unknown: string[];
  /** Every gamepad that works is a PlayStation controller, so its buttons are named as it names them (requirement IN-11). */
  playstation: boolean;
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
  const summary: PadSummary = { usable: [], ports: [], unknown: [], playstation: false };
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
  summary.playstation = usable.length > 0 && usable.every(({ pad }) => padFamily(pad.id) === 'playstation');
  return { bits, summary, owners };
}
