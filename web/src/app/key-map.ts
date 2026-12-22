// Keys of the user's keyboard that stand for another key of the Amiga than
// the one in the same place: the key mapping of a control profile
// (requirement IN-12). No browser interface is used here, so the rules are
// tested under Node.

import { assignable } from './joystick-layouts.ts';
import { LAST_KEY } from './pad-bindings.ts';

/** From the `code` of a keyboard event to a raw key code of the Amiga, or to `null`: the key does nothing. */
export type KeyMap = Readonly<Record<string, number | null>>;

/** How many keys one profile can map: more than a keyboard has. */
const MAX_KEYS = 200;

/**
 * Whether a key can stand for another one. Not Esc, which ends the question
 * for a key, and not Caps Lock: a Mac reports it in halves (`input-map.ts`),
 * so it cannot be held.
 */
export function mappable(code: string): boolean {
  return assignable(code) && code !== 'CapsLock';
}

/** Reads a stored map. What makes no sense is left out. */
export function readKeyMap(value: unknown): KeyMap {
  if (typeof value !== 'object' || value === null) return {};
  const entries = Object.entries(value as Record<string, unknown>).filter(
    ([code, raw]) => mappable(code) && (raw === null || (Number.isInteger(raw) && (raw as number) >= 0 && (raw as number) <= LAST_KEY)),
  );
  return Object.fromEntries(entries.slice(0, MAX_KEYS)) as KeyMap;
}

/** The core's table of keys with the changes of a map. */
export function mappedCodes(codes: ReadonlyMap<string, number>, map: KeyMap): Map<string, number | null> {
  return new Map<string, number | null>([...codes, ...Object.entries(map)]);
}
