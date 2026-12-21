// The on-screen key strip (requirement IN-2): the Amiga keys that a browser
// or an operating system may keep for itself, as buttons below the picture.
// It lies inside the element that fills the display, so it is there in full
// screen too. The rules are in `key-strip.ts`.

import { button, h } from '../dom.ts';
import { machineState } from '../emulator.ts';
import { functionKey, PAD_KEYS, RAW, STICKY_KEYS } from '../key-strip.ts';
import { keyboardReset, latchedKeys, pressKey, toggleSticky } from '../machine-keys.ts';
import { playSettings } from '../play-settings.ts';
import { INTERNATIONAL_KEYS } from '../keyboard-layout.ts';
import { coreState } from '../state.ts';
import { texts } from '../texts.ts';

const t = texts.keyStrip;

/** The keys as elements. `onSize` is called when the strip comes, goes or changes its height. */
export function keyStripView(onSize: () => void): HTMLElement {
  const buttons: HTMLButtonElement[] = [];
  const keyButton = (label: string, hint: string, act: () => void, attributes: Record<string, string> = {}): HTMLButtonElement => {
    const element = button(label, hint, act, { class: 'strip-key', ...attributes });
    buttons.push(element);
    return element;
  };

  const sticky = STICKY_KEYS.map((raw) => {
    const name = t.sticky[raw] ?? '';
    const element = keyButton(name, t.stickyTip(name), () => toggleSticky(raw), { 'aria-pressed': 'false' });
    element.dataset['raw'] = String(raw);
    return element;
  });
  const escape = keyButton(t.escape, t.keyTip(t.escape), () => pressKey(RAW.escape));
  const help = keyButton(t.help, t.keyTip(t.help), () => pressKey(RAW.help));
  const functions = Array.from({ length: 10 }, (_, index) => keyButton(`F${index + 1}`, t.keyTip(`F${index + 1}`), () => pressKey(functionKey(index + 1))));
  const reset = keyButton(t.reset, t.resetHint, () => keyboardReset());

  const pad = h('div', { class: 'strip-pad', role: 'group', 'aria-label': t.padLabel });
  const international = h('div', { class: 'strip-row' });
  pad.hidden = true;
  international.hidden = true;
  const more = keyButton(
    t.pad,
    t.padTip,
    () => {
      pad.hidden = !pad.hidden;
      international.hidden = pad.hidden;
      more.setAttribute('aria-expanded', String(!pad.hidden));
      onSize();
    },
    { 'aria-expanded': 'false' },
  );

  // The legends of the numeric pad are the core's.
  coreState.watch((state) => {
    if (state.status !== 'ready' || pad.childElementCount > 0) return;
    for (const row of PAD_KEYS) {
      for (const raw of row) {
        const legend = t.padCap[raw] ?? state.keys.find((key) => key.raw === raw)?.legend ?? '';
        const place = INTERNATIONAL_KEYS.includes(raw) ? international : pad;
        place.append(keyButton(legend, t.keyTip(legend), () => pressKey(raw), { 'aria-label': t.padKey(legend) }));
      }
    }
    refresh();
  });

  const strip = h(
    'div',
    { class: 'key-strip', role: 'group', 'aria-label': t.label, 'data-no-keycaps': '' },
    h(
      'div',
      { class: 'strip-keys' },
      h('div', { class: 'strip-row' }, ...sticky, escape, help, reset, more),
      h('div', { class: 'strip-row' }, ...functions),
      international,
    ),
    pad,
  );
  // A press on the strip does not take the keyboard from the machine.
  strip.addEventListener('mousedown', (event) => event.preventDefault());

  const refresh = (): void => {
    const phase = machineState.get().phase;
    for (const element of buttons) element.disabled = element !== more && phase !== 'running' && phase !== 'paused';
  };
  machineState.watch(refresh);
  latchedKeys.watch((raws) => {
    for (const element of sticky) element.setAttribute('aria-pressed', String(raws.includes(Number(element.dataset['raw']))));
  });
  let shown: boolean | null = null;
  playSettings.watch((settings) => {
    if (settings.keyStrip === shown) return;
    shown = settings.keyStrip;
    strip.hidden = !shown;
    onSize();
  });
  return strip;
}
