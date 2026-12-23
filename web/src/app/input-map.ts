// What the keys of the user's keyboard do while the emulated machine has
// the keyboard: which go to the Amiga keyboard, which move the joystick,
// and which belong to Ramona itself. No browser interface is used here, so
// the rules are tested under Node; `input.ts` connects them to the page.
//
// # The Amiga keyboard
//
// Which key of the user's keyboard is which Amiga key is the core's table
// (`ramona_key_map`, by key position: requirement IN-1). This module has no
// table of Amiga keys of its own.
//
// # The joystick
//
// While "joystick keys" are on, the keys of the chosen layout (see
// `joystick-layouts.ts`: the arrow keys and the space bar to begin with) are
// a joystick, in controller port 2 unless the user changed that (see
// `ports.ts`), and do not reach the Amiga keyboard. This
// is on to begin with (requirement IN-5: "mouse in port 1, joystick in port
// 2, both active at once"); with it off, they are keys of the Amiga again.
//
// # Ramona's own shortcuts
//
// Control and Alt (Option on a Mac) together with another key. That key is
// never sent to the machine. Control and Alt themselves are, as the Amiga's
// Ctrl and Alt keys: by themselves they do nothing there.
//
// Some shortcuts stand for an Amiga key that the browser or the operating
// system may keep for itself (requirement IN-2): the function keys, Help,
// the two Amiga keys, the keyboard reset and Esc. Before one of those, Control
// and Alt go up in the machine, so that it sees the key alone.
//
// # Esc
//
// Esc is a key of the Amiga, and in many games it ends the game. It is also
// the browser's key to give the mouse back and to leave full screen, and
// browsers differ in whether the page hears of it then. So while the machine
// has the mouse or the picture fills the screen, Esc is not sent to the
// machine, nor just after that: a second press, to be sure, must not end the
// game either (`EscapeGuard`).

import { isMac } from './keyboard-layout.ts';
import { JOYSTICK_KEYS, type JoystickKeys } from './joystick-layouts.ts';

export { JOYSTICK, JOYSTICK_KEYS } from './joystick-layouts.ts';

/** What Ramona itself does. */
export type AppShortcut = 'release' | 'pause' | 'fullscreen' | 'joystick' | 'mute' | 'disk' | 'quick-save' | 'quick-load' | 'undo-load' | 'overlay' | 'key-strip' | 'speed';
type FunctionKey = 'f1' | 'f2' | 'f3' | 'f4' | 'f5' | 'f6' | 'f7' | 'f8' | 'f9' | 'f10';
/** An Amiga key, or the keyboard's reset, by another way. */
export type MachineKey = 'escape' | 'help' | 'left-amiga' | 'right-amiga' | 'keyboard-reset' | FunctionKey;
export type Shortcut = AppShortcut | MachineKey;

/** The shortcuts that stand for keys of the machine: Control and Alt with one of these keys. */
export const MACHINE_KEY_SHORTCUTS: Readonly<Record<string, MachineKey>> = {
  Digit1: 'f1',
  Digit2: 'f2',
  Digit3: 'f3',
  Digit4: 'f4',
  Digit5: 'f5',
  Digit6: 'f6',
  Digit7: 'f7',
  Digit8: 'f8',
  Digit9: 'f9',
  Digit0: 'f10',
  KeyH: 'help',
  // X for "exit".
  KeyX: 'escape',
  // Side by side, the left one for the left key.
  Comma: 'left-amiga',
  Period: 'right-amiga',
  // B for "boot".
  KeyB: 'keyboard-reset',
};

/** Ramona's own shortcuts: Control and Alt with one of these keys. */
export const SHORTCUT_KEYS: Readonly<Record<string, AppShortcut>> = {
  KeyK: 'release',
  KeyP: 'pause',
  KeyF: 'fullscreen',
  KeyJ: 'joystick',
  KeyM: 'mute',
  KeyD: 'disk',
  // S for "save", R for "restore", U for "undo". L is left alone: with
  // Control and Alt it locks the screen on some desktops.
  KeyS: 'quick-save',
  KeyR: 'quick-load',
  KeyU: 'undo-load',
  KeyO: 'overlay',
  // E for "extra keys".
  KeyE: 'key-strip',
  // T for "tempo", a word of both languages (decision D69). Some Linux
  // desktops open a terminal with it; the Speed button is there as well.
  KeyT: 'speed',
};

/**
 * Tells the AltGr key, which types characters, from Control and Alt.
 * Windows reports AltGr as both of them. A browser names it as well, by the
 * modifier `AltGraph`, but some say that of Control and Alt too, or of the
 * Option key of a Mac. What settles it is which Alt key is down: the
 * shortcuts are meant for the left one, and AltGr is the right one.
 */
export class AltGrWatch {
  #left = false;
  #mac: boolean;

  constructor(mac: boolean) {
    this.#mac = mac;
  }

  /** To be told of every key that goes down or up. */
  key(code: string, down: boolean): void {
    if (code === 'AltLeft') this.#left = down;
  }

  /** The page lost the keyboard: what is let go now is not reported. */
  forget(): void {
    this.#left = false;
  }

  /** Whether this key press types a character with AltGr. */
  types(event: KeyLike): boolean {
    return !this.#mac && !this.#left && event.getModifierState?.('AltGraph') === true;
  }
}

/** The watch of this page; `input.ts` tells it of the keys. */
export const altGr = new AltGrWatch(isMac());

/** The shortcut of a keyboard event, or `null`. */
export function shortcutOf(event: KeyLike, watch: AltGrWatch = altGr): Shortcut | null {
  if (!event.ctrlKey || !event.altKey || watch.types(event)) return null;
  return SHORTCUT_KEYS[event.code] ?? MACHINE_KEY_SHORTCUTS[event.code] ?? null;
}

/** The part of a keyboard event that matters here. */
export interface KeyLike {
  code: string;
  ctrlKey: boolean;
  altKey: boolean;
  repeat?: boolean;
  getModifierState?(key: string): boolean;
}

export type KeyEffect =
  | { type: 'key'; raw: number; down: boolean }
  | { type: 'joystick'; bits: number }
  | { type: 'shortcut'; action: Shortcut };

export interface KeyResult {
  /** The key is the machine's or Ramona's: the browser must not act on it as well. */
  handled: boolean;
  effects: KeyEffect[];
}

const NOT_OURS: KeyResult = { handled: false, effects: [] };
const NOTHING: KeyResult = { handled: true, effects: [] };

/** The raw key code of Caps Lock (HRM Appendix G). */
const CAPS_LOCK = 0x62;

/** Control and Alt: held for a shortcut, they go up in the machine before it gets a key. */
const SHORTCUT_MODIFIERS = /^(Control|Alt)(Left|Right)$/;

/** Keys whose release a Mac reports even while a Command key is held. */
const MODIFIERS = /^(Shift|Control|Alt|Meta)(Left|Right)$/;

export interface KeyboardOptions {
  /** Whether the keys of the joystick layout are the joystick to begin with. */
  joystickKeys?: boolean;
  /** The joystick layout to begin with: arrow keys and space bar if nothing is said. */
  layout?: JoystickKeys;
  /**
   * A Mac reports Caps Lock differently from everyone else: a key-down when
   * the lock goes on and a key-up when it goes off, each for a full press of
   * the key. With this set, each of the two counts as one press.
   */
  capsLockPerEvent?: boolean;
}

/** How long after it was last of use to the browser Esc stays away from the machine, in milliseconds. */
export const ESCAPE_GRACE = 1000;

/** Decides whether a press of Esc is meant for the browser, and not for the machine. Times are in milliseconds. */
export class EscapeGuard {
  #until = -Infinity;

  /** The mouse was given back, or full screen was left. */
  left(now: number): void {
    this.#until = now + ESCAPE_GRACE;
  }

  /** Esc goes down. `inUse`: the machine has the mouse, or the picture fills the screen. */
  keeps(inUse: boolean, now: number): boolean {
    if (!inUse && now >= this.#until) return false;
    this.#until = now + ESCAPE_GRACE;
    return true;
  }
}

/** Which keys are down in the machine, and what each keyboard event changes about that. */
export class KeyboardInput {
  #codes: ReadonlyMap<string, number | null>;
  readonly #capsLockPerEvent: boolean;
  /** The keys that are down in the machine: the event's `code`, and the raw key code sent for it. */
  readonly #held = new Map<string, number>();
  /** The keys of the joystick that are down, and the switches each one closes. */
  readonly #stickHeld = new Map<string, number>();
  #layout: JoystickKeys;
  #joystickKeys: boolean;

  /** `codes` is the core's table, with the changes of a control profile: from the `code` of a keyboard event to a raw key code, or to `null` for a key that does nothing. */
  constructor(codes: ReadonlyMap<string, number | null>, options: KeyboardOptions = {}) {
    this.#codes = codes;
    this.#joystickKeys = options.joystickKeys ?? true;
    this.#layout = options.layout ?? JOYSTICK_KEYS;
    this.#capsLockPerEvent = options.capsLockPerEvent ?? false;
  }

  get joystickKeys(): boolean {
    return this.#joystickKeys;
  }

  /** The joystick switches that are closed now. */
  get stick(): number {
    let bits = 0;
    for (const held of this.#stickHeld.values()) bits |= held;
    return bits;
  }

  /** How many keys are down in the machine. */
  get heldKeys(): number {
    return this.#held.size;
  }

  /** Turns joystick keys on or off, and changes their layout. Whatever those keys were holding is let go. */
  setJoystickKeys(on: boolean, layout: JoystickKeys = this.#layout): KeyEffect[] {
    const same = JSON.stringify(layout) === JSON.stringify(this.#layout);
    if (on === this.#joystickKeys && same) return [];
    this.#joystickKeys = on;
    this.#layout = layout;
    const effects: KeyEffect[] = [];
    if (this.#stickHeld.size > 0) {
      this.#stickHeld.clear();
      effects.push({ type: 'joystick', bits: 0 });
    }
    for (const code of Object.keys(layout)) {
      const raw = this.#held.get(code);
      if (raw === undefined) continue;
      this.#held.delete(code);
      effects.push({ type: 'key', raw, down: false });
    }
    return effects;
  }

  /** Changes what the keys stand for. A key that is down and now stands for another one is let go. */
  setCodes(codes: ReadonlyMap<string, number | null>): KeyEffect[] {
    this.#codes = codes;
    const effects: KeyEffect[] = [];
    for (const [code, raw] of [...this.#held]) {
      if (codes.get(code) === raw) continue;
      this.#held.delete(code);
      effects.push({ type: 'key', raw, down: false });
    }
    return effects;
  }

  #capsLock(): KeyResult {
    // One press of the key. The Amiga's keyboard works the lock out itself
    // and tells the computer only when its light changes.
    return {
      handled: true,
      effects: [
        { type: 'key', raw: CAPS_LOCK, down: true },
        { type: 'key', raw: CAPS_LOCK, down: false },
      ],
    };
  }

  down(event: KeyLike): KeyResult {
    const shortcut = shortcutOf(event);
    if (shortcut !== null) {
      if (event.repeat === true) return NOTHING;
      const effects: KeyEffect[] = [];
      if (event.code in MACHINE_KEY_SHORTCUTS) {
        for (const [code, raw] of [...this.#held]) {
          if (!SHORTCUT_MODIFIERS.test(code)) continue;
          this.#held.delete(code);
          effects.push({ type: 'key', raw, down: false });
        }
      }
      return { handled: true, effects: [...effects, { type: 'shortcut', action: shortcut }] };
    }
    const switchBits = this.#joystickKeys ? this.#layout[event.code] : undefined;
    if (switchBits !== undefined) {
      if (this.#stickHeld.has(event.code)) return NOTHING;
      const before = this.stick;
      this.#stickHeld.set(event.code, switchBits);
      return this.stick === before ? NOTHING : { handled: true, effects: [{ type: 'joystick', bits: this.stick }] };
    }
    const raw = this.#codes.get(event.code);
    if (raw === undefined) return NOT_OURS;
    if (raw === null) return NOTHING;
    if (raw === CAPS_LOCK) return event.repeat === true ? NOTHING : this.#capsLock();
    // The browser repeats a key that is held; the Amiga does that itself.
    if (this.#held.has(event.code)) return NOTHING;
    // A Control or Alt that a shortcut has let go of stays up until it is pressed again.
    if (event.repeat === true && SHORTCUT_MODIFIERS.test(event.code)) return NOTHING;
    this.#held.set(event.code, raw);
    return { handled: true, effects: [{ type: 'key', raw, down: true }] };
  }

  up(event: KeyLike): KeyResult {
    const effects: KeyEffect[] = [];
    let handled = false;

    const before = this.stick;
    if (this.#stickHeld.delete(event.code)) {
      if (this.stick !== before) effects.push({ type: 'joystick', bits: this.stick });
      handled = true;
    }
    const raw = this.#held.get(event.code);
    if (raw !== undefined) {
      this.#held.delete(event.code);
      effects.push({ type: 'key', raw, down: false });
      handled = true;
    } else if (this.#codes.get(event.code) === CAPS_LOCK) {
      return this.#capsLockPerEvent ? this.#capsLock() : NOTHING;
    } else if (this.#codes.has(event.code) || event.code in SHORTCUT_KEYS || event.code in this.#layout) {
      handled = true;
    }

    if (event.code === 'MetaLeft' || event.code === 'MetaRight') {
      // A Mac does not report the release of other keys while a Command key
      // is held. When Command goes up, they are taken to be up as well:
      // better a key let go too early than one stuck down.
      for (const [code, held] of [...this.#held]) {
        if (MODIFIERS.test(code)) continue;
        this.#held.delete(code);
        effects.push({ type: 'key', raw: held, down: false });
      }
    }
    return handled ? { handled, effects } : NOT_OURS;
  }

  /** Lets go of everything: when the machine loses the keyboard. */
  releaseAll(): KeyEffect[] {
    const effects: KeyEffect[] = [];
    for (const raw of this.#held.values()) effects.push({ type: 'key', raw, down: false });
    this.#held.clear();
    if (this.#stickHeld.size > 0) {
      this.#stickHeld.clear();
      effects.push({ type: 'joystick', bits: 0 });
    }
    return effects;
  }
}

// ---------------------------------------------------------------------------
// The mouse

/** The buttons of the mouse, as the core's interface numbers them. */
export const MOUSE_BUTTON = { left: 1, right: 2, middle: 4 } as const;

/**
 * The core's button bits from the `buttons` of a pointer event. The two
 * count the same way for the first three buttons: 1 the main button, 2 the
 * secondary one, 4 the wheel.
 */
export function mouseButtonBits(buttons: number): number {
  return buttons & (MOUSE_BUTTON.left | MOUSE_BUTTON.right | MOUSE_BUTTON.middle);
}

/** The width of the whole picture in low-resolution pixels: half of the frame's 736. */
export const LOW_RES_WIDTH = 368;

/**
 * Mouse counts for a movement of the host's pointer.
 *
 * The scale is a choice, not a fact about hardware: a movement across the
 * whole width of the displayed picture makes as many counts as the picture
 * has low-resolution pixels (`lowResWidth`), and the same along its height
 * in lines (`frameHeight`). Both are those of the part that is shown: see
 * `picture-area.ts`. With
 * the operating system's slowest pointer setting, the Amiga's pointer then
 * follows the hand about one to one. Fractions are kept: they add up in the
 * worker.
 */
export function mouseCounts(
  movementX: number,
  movementY: number,
  shownWidth: number,
  shownHeight: number,
  frameHeight: number,
  lowResWidth: number = LOW_RES_WIDTH,
): { dx: number; dy: number } {
  if (!(shownWidth > 0) || !(shownHeight > 0)) return { dx: 0, dy: 0 };
  return {
    dx: (movementX * lowResWidth) / shownWidth,
    dy: (movementY * frameHeight) / shownHeight,
  };
}
