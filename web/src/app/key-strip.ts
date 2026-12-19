// The keys that a browser or an operating system may keep for itself, sent
// to the machine by other means (requirement IN-2): the rules of the
// on-screen key strip, tested under Node. `machine-keys.ts` connects them to
// the machine.
//
// Ctrl, Alt, Shift and the two Amiga keys are sticky: pressed once, such a
// key goes down and stays down for the next key, from the strip or from the
// keyboard, and then goes up with it. Pressed again, it goes up at once.
//
// Raw key codes: Amiga Hardware Reference Manual, Appendix G, "Matrix Table".

export const RAW = {
  escape: 0x45,
  delete: 0x46,
  f1: 0x50,
  help: 0x5f,
  leftShift: 0x60,
  rightShift: 0x61,
  capsLock: 0x62,
  ctrl: 0x63,
  leftAlt: 0x64,
  rightAlt: 0x65,
  leftAmiga: 0x66,
  rightAmiga: 0x67,
} as const;

/** The raw key code of a function key, 1 to 10. */
export function functionKey(number: number): number {
  return RAW.f1 + number - 1;
}

/** The sticky keys of the strip, in the order they are shown. */
export const STICKY_KEYS: readonly number[] = [RAW.ctrl, RAW.leftShift, RAW.leftAlt, RAW.leftAmiga, RAW.rightAmiga];

/** Ctrl and both Amiga keys together: the keyboard resets the computer (HRM Appendix G, "Hard Reset"). */
export const RESET_KEYS: readonly number[] = [RAW.ctrl, RAW.leftAmiga, RAW.rightAmiga];

/**
 * The keys of the numeric pad and the two keys that only international
 * keyboards have, row by row as on the Amiga: a laptop has no keys for
 * them, so the strip offers them too.
 */
export const PAD_KEYS: readonly (readonly number[])[] = [
  [0x5a, 0x5b, 0x5c, 0x5d],
  [0x3d, 0x3e, 0x3f, 0x4a],
  [0x2d, 0x2e, 0x2f, 0x5e],
  [0x1d, 0x1e, 0x1f, 0x43],
  [0x0f, 0x3c],
  [0x2b, 0x30],
];

/** Shift, Caps Lock, Ctrl, Alt and Amiga keys: they change what another key means. */
export function isModifier(raw: number): boolean {
  return raw >= RAW.leftShift && raw <= RAW.rightAmiga;
}

export interface KeyChange {
  raw: number;
  down: boolean;
}

const down = (raw: number): KeyChange => ({ raw, down: true });
const up = (raw: number): KeyChange => ({ raw, down: false });

export class StickyKeys {
  readonly #latched = new Set<number>();

  /** The sticky keys that are down now. */
  get latched(): readonly number[] {
    return [...this.#latched];
  }

  /** A sticky key was pressed on the strip. */
  toggle(raw: number): KeyChange[] {
    if (this.#latched.delete(raw)) return [up(raw)];
    this.#latched.add(raw);
    return [down(raw)];
  }

  /** Another key of the strip goes down. */
  press(raw: number): KeyChange[] {
    return [down(raw)];
  }

  /** A key that is no modifier goes up, or went up on the keyboard: the sticky keys go up after it. */
  release(raw: number, send = true): KeyChange[] {
    const changes = send ? [up(raw)] : [];
    if (!isModifier(raw)) changes.push(...this.releaseAll());
    return changes;
  }

  /** All three keys of the keyboard reset go down, whichever were down already. */
  pressReset(): KeyChange[] {
    return RESET_KEYS.filter((raw) => !this.#latched.has(raw)).map(down);
  }

  releaseReset(): KeyChange[] {
    const rest = this.releaseAll().filter((change) => !RESET_KEYS.includes(change.raw));
    return [...[...RESET_KEYS].reverse().map(up), ...rest];
  }

  /** Every sticky key goes up. */
  releaseAll(): KeyChange[] {
    const changes = [...this.#latched].map(up);
    this.#latched.clear();
    return changes;
  }

  /** The machine is gone, and with it every key that was down in it. */
  forget(): void {
    this.#latched.clear();
  }
}
