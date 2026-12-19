// Where the keys of an Amiga 500 keyboard are, for the drawing of the
// keyboard map (requirement IN-1), and what the keys of the user's keyboard
// are called. Tested under Node; `views/keyboard-map.ts` draws it.
//
// Which key of the user's keyboard produces which Amiga key is not said
// here: that is the core's table (`ramona_key_map`).
//
// The arrangement follows the Amiga Hardware Reference Manual, chapter 8,
// Figure 8-10, "The Amiga 500/2000/3000 Keyboard, Showing Keycodes in
// Hexadecimal". The widths of the keys are rounded to quarters of a letter
// key, so that the rows line up in a grid.

/** A key of the drawing. Numbers are quarters of a letter key's width, and rows from the top. */
export interface DrawnKey {
  raw: number;
  x: number;
  row: number;
  width: number;
  /** How many rows the key is high. */
  rows: number;
}

/** The whole drawing is this many quarters wide. */
export const DRAWING_WIDTH = 94;
export const DRAWING_ROWS = 6;

type Entry = readonly [raw: number, width: number, rows?: number];

/** Keys side by side, from `x` on. A raw key code of -1 is a gap. */
function rowOf(row: number, x: number, ...entries: Entry[]): DrawnKey[] {
  const keys: DrawnKey[] = [];
  let at = x;
  for (const [raw, width, rows] of entries) {
    if (raw >= 0) keys.push({ raw, x: at, row, width, rows: rows ?? 1 });
    at += width;
  }
  return keys;
}

/** A run of letter keys whose raw key codes follow each other. */
function run(first: number, last: number, width = 4): Entry[] {
  return Array.from({ length: last - first + 1 }, (_, index) => [first + index, width] as const);
}

const GAP = -1;

export const DRAWN_KEYS: readonly DrawnKey[] = [
  // Esc, F1 to F5, F6 to F10.
  ...rowOf(0, 0, [0x45, 6], [GAP, 2], ...run(0x50, 0x54, 5), [GAP, 2], ...run(0x55, 0x59, 5)),
  // ` 1 to 0 - = \ Backspace.
  ...rowOf(1, 0, ...run(0x00, 0x0d), [0x41, 6]),
  // Tab, Q to ], Return, which is two rows high.
  ...rowOf(2, 0, [0x42, 8], ...run(0x10, 0x1b), [0x44, 6, 2]),
  // Ctrl, Caps Lock, A to ', and the key cut out of Return on international keyboards.
  ...rowOf(3, 0, [0x63, 4], [0x62, 4], ...run(0x20, 0x2b)),
  // Shift, the key beside it on international keyboards, Z to /, Shift.
  ...rowOf(4, 0, [0x60, 7], [0x30, 4], ...run(0x31, 0x3a), [0x61, 11]),
  // Alt, Amiga, space bar, Amiga, Alt.
  ...rowOf(5, 2, [0x64, 6], [0x66, 6], [0x40, 32], [0x67, 6], [0x65, 6]),
  // Del and Help, and the cursor keys.
  ...rowOf(1, 64, [0x46, 6], [0x5f, 6]),
  ...rowOf(3, 68, [0x4c, 4]),
  ...rowOf(4, 64, [0x4f, 4], [0x4d, 4], [0x4e, 4]),
  // The numeric pad.
  ...rowOf(1, 78, ...run(0x5a, 0x5d)),
  ...rowOf(2, 78, ...run(0x3d, 0x3f), [0x4a, 4]),
  ...rowOf(3, 78, ...run(0x2d, 0x2f), [0x5e, 4]),
  ...rowOf(4, 78, ...run(0x1d, 0x1f), [0x43, 4, 2]),
  ...rowOf(5, 78, [0x0f, 8], [0x3c, 4]),
];

/** The keys that only international keyboards have (HRM Appendix G, notes of the matrix table). */
export const INTERNATIONAL_KEYS: readonly number[] = [0x2b, 0x30];

/** Names for the `code` values of keyboard events that do not say it themselves (W3C, "UI Events KeyboardEvent code Values"). */
const NAMES: Readonly<Record<string, readonly [other: string, mac?: string]>> = {
  Backquote: ['`'],
  Minus: ['-'],
  Equal: ['='],
  Backslash: ['\\'],
  BracketLeft: ['['],
  BracketRight: [']'],
  Semicolon: [';'],
  Quote: ["'"],
  Comma: [','],
  Period: ['.'],
  Slash: ['/'],
  IntlBackslash: ['Key beside left Shift'],
  IntlHash: ['Key beside Enter'],
  IntlRo: ['Key beside right Shift'],
  IntlYen: ['¥'],
  Space: ['Space bar'],
  Escape: ['Esc'],
  Tab: ['Tab'],
  Enter: ['Enter', 'Return'],
  Backspace: ['Backspace', 'Delete'],
  CapsLock: ['Caps Lock'],
  ShiftLeft: ['Left Shift'],
  ShiftRight: ['Right Shift'],
  ControlLeft: ['Left Ctrl', 'Left Control'],
  ControlRight: ['Right Ctrl', 'Right Control'],
  AltLeft: ['Left Alt', 'Left Option'],
  AltRight: ['Right Alt', 'Right Option'],
  MetaLeft: ['Left Windows', 'Left Command'],
  MetaRight: ['Right Windows', 'Right Command'],
  ContextMenu: ['Menu'],
  ArrowUp: ['Up arrow'],
  ArrowDown: ['Down arrow'],
  ArrowLeft: ['Left arrow'],
  ArrowRight: ['Right arrow'],
  Insert: ['Insert'],
  Delete: ['Delete', 'Forward Delete'],
  Home: ['Home'],
  End: ['End'],
  PageUp: ['Page Up'],
  PageDown: ['Page Down'],
  Help: ['Help'],
  NumLock: ['Num Lock', 'Clear (pad)'],
  ScrollLock: ['Scroll Lock'],
  NumpadAdd: ['+ (pad)'],
  NumpadSubtract: ['- (pad)'],
  NumpadMultiply: ['* (pad)'],
  NumpadDivide: ['/ (pad)'],
  NumpadDecimal: ['. (pad)'],
  NumpadComma: [', (pad)'],
  NumpadEnter: ['Enter (pad)'],
  NumpadEqual: ['= (pad)'],
  NumpadParenLeft: ['( (pad)'],
  NumpadParenRight: [') (pad)'],
};

/** Second names of keys that have another one in {@link NAMES}: no keyboard needs both. */
const ALIASES: ReadonlySet<string> = new Set(['OSLeft', 'OSRight']);

/** What a key of the user's keyboard is called, by the `code` of its keyboard events, on a keyboard from the USA. */
export function keyName(code: string, mac: boolean): string {
  const known = NAMES[code];
  if (known !== undefined) return (mac ? known[1] : undefined) ?? known[0];
  const letter = /^Key([A-Z])$/.exec(code)?.[1];
  if (letter !== undefined) return letter;
  const digit = /^Digit([0-9])$/.exec(code)?.[1];
  if (digit !== undefined) return digit;
  const pad = /^Numpad([0-9])$/.exec(code)?.[1];
  if (pad !== undefined) return `${pad} (pad)`;
  return code;
}

/** The names of the keys that act as one Amiga key, without second names for the same key. */
export function keyNames(codes: readonly string[], mac: boolean): string[] {
  return [...new Set(codes.filter((code) => !ALIASES.has(code)).map((code) => keyName(code, mac)))];
}

/** What the two keys of Ramona's own shortcuts are called: the same keys everywhere, with other names on a Mac. */
export function shortcutModifiers(mac: boolean): string {
  return mac ? 'Control+Option' : 'Ctrl+Alt';
}

/** Whether the user's keyboard is a Mac's, as far as the browser says. */
export function isMac(): boolean {
  return typeof navigator !== 'undefined' && /Mac|iPhone|iPad/.test(navigator.platform);
}
