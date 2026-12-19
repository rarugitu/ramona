// When the overlay over the picture is shown (requirement PLAY-6). Only the
// rules and the timing, tested under Node; `views/overlay.ts` connects them
// to the page.
//
// - It is there only while a machine is on.
// - While the machine runs it shows when the pointer moves near it, when the
//   picture is touched, and on its shortcut, and goes away by itself a
//   moment later.
// - It stays as long as it is in use: the pointer or the focus is on it, or
//   one of its panels is open.
// - While the machine is paused it stays.

/** How long the overlay stays after the last sign of interest. */
export const HIDE_AFTER_MS = 2500;

export interface OverlayUse {
  /** A machine is on. */
  on: boolean;
  paused: boolean;
  focusInside: boolean;
  pointerInside: boolean;
  panelOpen: boolean;
}

export class OverlayVisibility {
  readonly #hideAfter: number;
  #use: OverlayUse = { on: false, paused: false, focusInside: false, pointerInside: false, panelOpen: false };
  #until = Number.NEGATIVE_INFINITY;

  constructor(hideAfter = HIDE_AFTER_MS) {
    this.#hideAfter = hideAfter;
  }

  /** Whether something other than time keeps the overlay in place. */
  get held(): boolean {
    const use = this.#use;
    return use.on && (use.paused || use.focusInside || use.pointerInside || use.panelOpen);
  }

  /** The user showed interest: the pointer moved near the overlay, or the picture was touched. */
  poke(now: number): void {
    if (this.#use.on) this.#until = now + this.#hideAfter;
  }

  /** The user went back to the game: the overlay need not wait. */
  dismiss(): void {
    this.#until = Number.NEGATIVE_INFINITY;
  }

  /** What the overlay is used for changed. Once nothing holds it any more, it goes a moment later. */
  update(change: Partial<OverlayUse>, now: number): void {
    const before = this.held;
    const wasOn = this.#use.on;
    this.#use = { ...this.#use, ...change };
    if (!this.#use.on) this.dismiss();
    else if ((before && !this.held) || !wasOn) this.poke(now);
  }

  visible(now: number): boolean {
    return this.#use.on && (this.held || now < this.#until);
  }

  /** In how many milliseconds the overlay goes away by itself, or `null` if it does not. */
  hidesIn(now: number): number | null {
    return this.visible(now) && !this.held ? this.#until - now : null;
  }
}

/** How far above the overlay the pointer counts as near it, in CSS pixels. */
export const NEAR_MARGIN = 64;

/**
 * Whether a pointer at `y` (from the top of the picture's frame, which is
 * `height` high) is near the overlay, which lies at the bottom and is
 * `overlayHeight` high. At least the lowest quarter counts.
 */
export function nearOverlay(y: number, height: number, overlayHeight: number): boolean {
  return y <= height && y >= height - Math.max(height / 4, overlayHeight + NEAR_MARGIN);
}
