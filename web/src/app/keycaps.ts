// Key combinations in the page's text, such as "Ctrl+Alt+K", shown as
// keycaps: each key in a small box, as modern pages show them. On a Mac the
// modifiers appear as their symbols (⌃ ⌥ ⇧ ⌘). The text of the page does not
// change: the names stay in it, so screen readers, copying and searching
// find the same words as before.
//
// The texts themselves stay plain (see `texts.ts`). A watcher turns every
// combination that appears in the page into keycaps, also in texts that
// change later, such as status lines. The emulated Amiga's own keys, form
// fields and code are left alone.

import { isMac } from './keyboard-layout.ts';

const MODIFIER = '(?:Ctrl|Control|Alt|Option|Shift|Command|Cmd)';
const FINAL = '(?:F10|F[1-9]|Comma|Period|Esc|Tab|Space|Enter|Return|[A-Z0-9](?![\\w]))';
const FUNCTION_KEY = 'F(?:10|[1-9])';
/** The word between the two ends of a range of keys, in either language. */
const TO = ' (?:to|do) ';
/**
 * A combination with at least one modifier; Esc or Tab by itself; and the
 * ends of a range of keys: both function keys in "F1 to F10", and the last
 * key in "Ctrl+Alt+1 to 0". A function key by itself is not taken, since it
 * could be the name of a game.
 */
const COMBINATION = new RegExp(
  [
    `(?<![\\w+])(?:${MODIFIER}\\+)+${FINAL}`,
    `(?<![\\w+])(?:Esc|Tab)(?![\\w+])`,
    `(?<![\\w+])${FUNCTION_KEY}(?=${TO}${FUNCTION_KEY}(?![\\w+]))`,
    `(?<=(?<![\\w+])${FUNCTION_KEY}${TO})${FUNCTION_KEY}(?![\\w+])`,
    `(?<=(?<![\\w+])(?:${MODIFIER}\\+)+[0-9]${TO})[0-9](?![\\w+])`,
  ].join('|'),
  'g',
);

/** The symbols of the Mac's modifier keys. */
const MAC_SYMBOLS: Record<string, string> = { Control: '⌃', Ctrl: '⌃', Option: '⌥', Alt: '⌥', Shift: '⇧', Command: '⌘', Cmd: '⌘' };

/** Keys whose name is a word but whose cap shows a sign, on every computer. */
const KEY_SYMBOLS: Record<string, string> = { Comma: ',', Period: '.' };

/** Elements whose text is never changed. */
const LEFT_ALONE = 'kbd, code, pre, script, style, textarea, input, select, option, button, [data-no-keycaps], [contenteditable]';

/** Whether a text contains a combination. */
export function hasCombination(text: string): boolean {
  COMBINATION.lastIndex = 0;
  return COMBINATION.test(text);
}

/**
 * The keycaps of one combination: a `kbd` with one `kbd` for each key. On
 * a Mac the modifiers show their symbols and no "+"; Comma and Period show
 * their signs everywhere. The names stay in the text for screen readers.
 */
export function keycapsOf(combination: string, mac: boolean): HTMLElement {
  const group = document.createElement('kbd');
  group.className = 'keys';
  const keys = combination.split('+');
  keys.forEach((name, index) => {
    const key = document.createElement('kbd');
    key.className = 'key';
    const symbol = (mac ? MAC_SYMBOLS[name] : undefined) ?? KEY_SYMBOLS[name];
    if (symbol === undefined) {
      key.textContent = name;
    } else {
      // The symbol is drawn by the style sheet; the name stays the text, for
      // screen readers and for anyone who copies it.
      key.title = name;
      key.dataset['symbol'] = symbol;
      const spoken = document.createElement('span');
      spoken.className = 'key-name';
      spoken.textContent = name;
      key.append(spoken);
    }
    group.append(key);
    if (index < keys.length - 1) {
      const plus = document.createElement('span');
      plus.className = mac && MAC_SYMBOLS[name] !== undefined ? 'plus unseen' : 'plus';
      plus.textContent = '+';
      group.append(plus);
    }
  });
  return group;
}

/** Replaces the combinations in one text node by keycaps. */
function convertText(node: Text, mac: boolean): void {
  const text = node.data;
  COMBINATION.lastIndex = 0;
  const parts: (string | HTMLElement)[] = [];
  let at = 0;
  for (const match of text.matchAll(COMBINATION)) {
    const index = match.index;
    if (index > at) parts.push(text.slice(at, index));
    parts.push(keycapsOf(match[0], mac));
    at = index + match[0].length;
  }
  if (parts.length === 0) return;
  if (at < text.length) parts.push(text.slice(at));
  node.replaceWith(...parts);
}

/** Turns every combination in the text inside `root` into keycaps. */
export function convertKeycaps(root: Node, mac: boolean = isMac()): void {
  const start = root instanceof Element ? root : root.parentElement;
  if (start?.closest(LEFT_ALONE)) return;
  if (root instanceof Text) {
    if (hasCombination(root.data)) convertText(root, mac);
    return;
  }
  const walker = document.createTreeWalker(root, NodeFilter.SHOW_TEXT | NodeFilter.SHOW_ELEMENT, {
    acceptNode: (node) => {
      if (node instanceof Element) return node.matches(LEFT_ALONE) ? NodeFilter.FILTER_REJECT : NodeFilter.FILTER_SKIP;
      return hasCombination((node as Text).data) ? NodeFilter.FILTER_ACCEPT : NodeFilter.FILTER_SKIP;
    },
  });
  const found: Text[] = [];
  for (let node = walker.nextNode(); node !== null; node = walker.nextNode()) found.push(node as Text);
  for (const node of found) convertText(node, mac);
}

/** Keeps converting: what is in `root` now, and whatever text appears in it later. */
export function watchKeycaps(root: Element): void {
  const mac = isMac();
  convertKeycaps(root, mac);
  new MutationObserver((records) => {
    for (const record of records) {
      if (record.type === 'characterData') convertKeycaps(record.target, mac);
      else for (const node of record.addedNodes) convertKeycaps(node, mac);
    }
  }).observe(root, { childList: true, subtree: true, characterData: true });
}
