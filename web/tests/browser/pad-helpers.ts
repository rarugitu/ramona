// Made-up gamepads for the browser tests: the browser's own answer is
// replaced, before the app starts, with gamepads the test presses.

import type { Page } from '@playwright/test';

export const MADE_UP_PADS = 'real gamepads: the test puts made-up ones in place of the browser’s answer';

/** The name of a made-up gamepad, as Chrome gives it: Sony's vendor number, or nobody's. */
export const padId = (name: string, playstation = false): string => `${name} (STANDARD GAMEPAD Vendor: ${playstation ? '054c' : '0000'} Product: 0000)`;

/** Puts made-up gamepads in place of the browser's answer, before the app starts. */
export async function installPads(page: Page, ids: readonly string[] = [padId('One'), padId('Two')]): Promise<void> {
  await page.addInitScript((ids) => {
    const pads = ids.map((id, index) => ({
      id,
      index,
      connected: false,
      mapping: 'standard',
      timestamp: 0,
      axes: [0, 0, 0, 0],
      buttons: Array.from({ length: 17 }, () => ({ pressed: false, touched: false, value: 0 })),
    }));
    const shared = globalThis as unknown as { __pads: typeof pads; __reads: number };
    shared.__pads = pads;
    // Each reading is counted, so that a test can hold a button for exactly one.
    shared.__reads = 0;
    const read = (): ((typeof pads)[number] | null)[] => {
      shared.__reads += 1;
      return pads.map((pad) => (pad.connected ? pad : null));
    };
    Object.defineProperty(Navigator.prototype, 'getGamepads', { value: read, configurable: true });
  }, ids);
}

export function connectPad(page: Page, index: number, connected: boolean): Promise<void> {
  return page.evaluate(
    ([index, connected]) => {
      const pad = (globalThis as unknown as { __pads: { connected: boolean }[] }).__pads[index];
      if (pad === undefined) return;
      pad.connected = connected;
      window.dispatchEvent(new Event(connected ? 'gamepadconnected' : 'gamepaddisconnected'));
    },
    [index, connected] as const,
  );
}

export function pressPad(page: Page, index: number, button: number, pressed: boolean): Promise<void> {
  return page.evaluate(
    ([index, button, pressed]) => {
      const held = (globalThis as unknown as { __pads: { buttons: { pressed: boolean }[] }[] }).__pads[index]?.buttons[button];
      if (held !== undefined) held.pressed = pressed;
    },
    [index, button, pressed] as const,
  );
}

/** Puts a stick of a made-up gamepad where it is pushed: 0 the left one, 1 the right one. */
export function pushStick(page: Page, index: number, stick: 0 | 1, x: number, y: number): Promise<void> {
  return page.evaluate(
    ([index, stick, x, y]) => {
      const pad = (globalThis as unknown as { __pads: { axes: number[] }[] }).__pads[index];
      if (pad === undefined) return;
      pad.axes[stick * 2] = x;
      pad.axes[stick * 2 + 1] = y;
    },
    [index, stick, x, y] as const,
  );
}

/** Waits until the page has drawn a few pictures, in which the gamepads are read. */
export function nextPictures(page: Page, count = 3): Promise<void> {
  return page.evaluate(
    (count) =>
      new Promise<void>((resolve) => {
        const next = (left: number): void => {
          if (left === 0) resolve();
          else requestAnimationFrame(() => next(left - 1));
        };
        next(count);
      }),
    count,
  );
}

/**
 * Changes a made-up gamepad, lets the page read it once, and changes it
 * back, all in the page: a press held for longer would repeat in the
 * overlay on a slow computer.
 */
function once(page: Page, index: number, change: { button: number } | { stick: 0 | 1; x: number; y: number }): Promise<void> {
  return page.evaluate(
    ([index, change]) =>
      new Promise<void>((resolve) => {
        const shared = globalThis as unknown as { __pads: { buttons: { pressed: boolean }[]; axes: number[] }[]; __reads: number };
        const pad = shared.__pads[index];
        if (pad === undefined) {
          resolve();
          return;
        }
        const set = (on: boolean): void => {
          if ('button' in change) {
            const button = pad.buttons[change.button];
            if (button !== undefined) button.pressed = on;
          } else {
            pad.axes[change.stick * 2] = on ? change.x : 0;
            pad.axes[change.stick * 2 + 1] = on ? change.y : 0;
          }
        };
        /** Waits for one more reading. */
        const read = (then: () => void): void => {
          const after = shared.__reads;
          const check = (): void => {
            if (shared.__reads > after) then();
            else setTimeout(check, 1);
          };
          check();
        };
        set(true);
        read(() => {
          set(false);
          read(resolve);
        });
      }),
    [index, change] as const,
  );
}

/** Presses a button and lets go of it after the page has read it once. */
export function tapPad(page: Page, index: number, button: number): Promise<void> {
  return once(page, index, { button });
}

/** Pushes a stick and lets it go back after the page has read it once. */
export function flickStick(page: Page, index: number, stick: 0 | 1, x: number, y: number): Promise<void> {
  return once(page, index, { stick, x, y });
}
