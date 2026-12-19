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
// While "joystick keys" are on, the arrow keys are the four directions and
// the space bar is the fire button of a joystick in controller port 2, and
// those five keys do not reach the Amiga keyboard. This is on to begin with
// (requirement IN-5: "mouse in port 1, joystick in port 2, both active at
// once"); with it off, the five keys are the Amiga's cursor keys and space
// bar again.
//
// # Ramona's own shortcuts
//
// Control and Alt (Option on a Mac) together with a letter. The letter is
// never sent to the machine. Control and Alt themselves are, as the Amiga's
// Ctrl and Alt keys: by themselves they do nothing there.

/** The switches of a joystick, as the core's interface numbers them. */
export const JOYSTICK = { up: 1, down: 2, left: 4, right: 8, fire: 16 } as const;

/** The keys that move the joystick while joystick keys are on, by the `code` of their keyboard events. */
export const JOYSTICK_KEYS: Readonly<Record<string, number>> = {
  ArrowUp: JOYSTICK.up,
  ArrowDown: JOYSTICK.down,
  ArrowLeft: JOYSTICK.left,
  ArrowRight: JOYSTICK.right,
  Space: JOYSTICK.fire,
};

/** The controller port of the joystick: port 2, which the core counts as 1. */
export const JOYSTICK_PORT = 1;
/** The controller port of the mouse: port 1, which the core counts as 0. */
export const MOUSE_PORT = 0;

export type Shortcut = 'release' | 'pause' | 'fullscreen' | 'joystick' | 'mute' | 'disk' | 'quick-save' | 'quick-load' | 'undo-load';

/** Ramona's shortcuts: Control and Alt with one of these keys. */
export const SHORTCUT_KEYS: Readonly<Record<string, Shortcut>> = {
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
};

/** The part of a keyboard event that matters here. */
export interface KeyLike {
  code: string;
  ctrlKey: boolean;
  altKey: boolean;
  repeat?: boolean;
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

/** Keys whose release a Mac reports even while a Command key is held. */
const MODIFIERS = /^(Shift|Control|Alt|Meta)(Left|Right)$/;

export interface KeyboardOptions {
  /** Whether the arrow keys and the space bar are the joystick to begin with. */
  joystickKeys?: boolean;
  /**
   * A Mac reports Caps Lock differently from everyone else: a key-down when
   * the lock goes on and a key-up when it goes off, each for a full press of
   * the key. With this set, each of the two counts as one press.
   */
  capsLockPerEvent?: boolean;
}

/** Which keys are down in the machine, and what each keyboard event changes about that. */
export class KeyboardInput {
  readonly #codes: ReadonlyMap<string, number>;
  readonly #capsLockPerEvent: boolean;
  /** The keys that are down in the machine: the event's `code`, and the raw key code sent for it. */
  readonly #held = new Map<string, number>();
  #stick = 0;
  #joystickKeys: boolean;

  /** `codes` is the core's table: from the `code` of a keyboard event to a raw key code. */
  constructor(codes: ReadonlyMap<string, number>, options: KeyboardOptions = {}) {
    this.#codes = codes;
    this.#joystickKeys = options.joystickKeys ?? true;
    this.#capsLockPerEvent = options.capsLockPerEvent ?? false;
  }

  get joystickKeys(): boolean {
    return this.#joystickKeys;
  }

  /** The joystick switches that are closed now. */
  get stick(): number {
    return this.#stick;
  }

  /** How many keys are down in the machine. */
  get heldKeys(): number {
    return this.#held.size;
  }

  /** Turns joystick keys on or off. Whatever those keys were holding is let go. */
  setJoystickKeys(on: boolean): KeyEffect[] {
    if (on === this.#joystickKeys) return [];
    this.#joystickKeys = on;
    const effects: KeyEffect[] = [];
    if (this.#stick !== 0) {
      this.#stick = 0;
      effects.push({ type: 'joystick', bits: 0 });
    }
    for (const code of Object.keys(JOYSTICK_KEYS)) {
      const raw = this.#held.get(code);
      if (raw === undefined) continue;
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
    const shortcut = event.ctrlKey && event.altKey ? SHORTCUT_KEYS[event.code] : undefined;
    if (shortcut !== undefined) {
      return event.repeat === true ? NOTHING : { handled: true, effects: [{ type: 'shortcut', action: shortcut }] };
    }
    const switchBit = this.#joystickKeys ? JOYSTICK_KEYS[event.code] : undefined;
    if (switchBit !== undefined) {
      if ((this.#stick & switchBit) !== 0) return NOTHING;
      this.#stick |= switchBit;
      return { handled: true, effects: [{ type: 'joystick', bits: this.#stick }] };
    }
    const raw = this.#codes.get(event.code);
    if (raw === undefined) return NOT_OURS;
    if (raw === CAPS_LOCK) return event.repeat === true ? NOTHING : this.#capsLock();
    // The browser repeats a key that is held; the Amiga does that itself.
    if (this.#held.has(event.code)) return NOTHING;
    this.#held.set(event.code, raw);
    return { handled: true, effects: [{ type: 'key', raw, down: true }] };
  }

  up(event: KeyLike): KeyResult {
    const effects: KeyEffect[] = [];
    let handled = false;

    const switchBit = JOYSTICK_KEYS[event.code];
    if (switchBit !== undefined && (this.#stick & switchBit) !== 0) {
      this.#stick &= ~switchBit;
      effects.push({ type: 'joystick', bits: this.#stick });
      handled = true;
    }
    const raw = this.#held.get(event.code);
    if (raw !== undefined) {
      this.#held.delete(event.code);
      effects.push({ type: 'key', raw, down: false });
      handled = true;
    } else if (this.#codes.get(event.code) === CAPS_LOCK) {
      return this.#capsLockPerEvent ? this.#capsLock() : NOTHING;
    } else if (this.#codes.has(event.code) || event.code in SHORTCUT_KEYS) {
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
    if (this.#stick !== 0) {
      this.#stick = 0;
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

/** The width of the picture in low-resolution pixels: half of the frame's 736. */
export const LOW_RES_WIDTH = 368;

/**
 * Mouse counts for a movement of the host's pointer.
 *
 * The scale is a choice, not a fact about hardware: a movement across the
 * whole width of the displayed picture makes as many counts as the picture
 * has low-resolution pixels, and the same along its height in lines. With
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
): { dx: number; dy: number } {
  if (!(shownWidth > 0) || !(shownHeight > 0)) return { dx: 0, dy: 0 };
  return {
    dx: (movementX * LOW_RES_WIDTH) / shownWidth,
    dy: (movementY * frameHeight) / shownHeight,
  };
}
