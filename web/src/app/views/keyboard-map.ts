// The keyboard map (requirement IN-1): a drawing of the Amiga 500 keyboard,
// and the same as a table. Ramona's own drawing, made of plain elements from
// `keyboard-layout.ts`; which key of the user's keyboard is which Amiga key
// comes from the core's table, so the two cannot differ.

import type { KeyInfo } from '../../core/machine-json.ts';
import { h, setChildren } from '../dom.ts';
import { DRAWING_ROWS, DRAWING_WIDTH, DRAWN_KEYS, INTERNATIONAL_KEYS, isMac, keyNames } from '../keyboard-layout.ts';
import { coreState } from '../state.ts';
import { texts } from '../texts.ts';

const t = texts.keyboardMap;

/** Names that tell nothing in the drawing, or that a keyboard of this kind does not have. The table has them all. */
function saysNothing(name: string, mac: boolean): boolean {
  return name.endsWith(' arrow') || name.startsWith('Key beside') || name === '¥' || (mac ? /^(Insert|Scroll Lock)$/.test(name) : name === '= (pad)');
}

/** The user's key, where it is not simply the key with the same name. */
function differing(key: KeyInfo, names: readonly string[], mac: boolean): string | null {
  const legend = key.legend.toLowerCase();
  const same = new Set([legend, legend.split(' ')[0] ?? '', cap(key).toLowerCase(), `left ${legend}`, `right ${legend}`]);
  return names.find((name) => !same.has(name.toLowerCase().replace(' (pad)', '')) && !saysNothing(name, mac)) ?? null;
}

/** What is printed on the drawn key: shorter than the legend where the place says the rest. */
function cap(key: KeyInfo): string {
  return t.cap[key.raw] ?? key.legend;
}

function drawing(keys: readonly KeyInfo[], mac: boolean): HTMLElement {
  const caps = DRAWN_KEYS.flatMap((place) => {
    const key = keys.find((candidate) => candidate.raw === place.raw);
    if (key === undefined) return [];
    const other = differing(key, keyNames(key.codes, mac), mac);
    const element = h('span', { class: 'map-key' }, h('span', { class: 'map-cap' }, cap(key)), other === null ? null : h('span', { class: 'map-host' }, other));
    // Placed one by one: the page's content policy allows no style attribute in HTML.
    element.style.gridColumn = `${place.x + 1} / span ${place.width}`;
    element.style.gridRow = `${place.row + 1} / span ${place.rows}`;
    if (INTERNATIONAL_KEYS.includes(place.raw)) element.dataset['international'] = 'true';
    element.dataset['raw'] = String(place.raw);
    return [element];
  });
  // The drawing shows the Amiga's own keys: no keycaps of this computer in it.
  const board = h('div', { class: 'map-board', 'data-no-keycaps': '' }, ...caps);
  board.style.gridTemplateColumns = `repeat(${DRAWING_WIDTH}, minmax(0, 1fr))`;
  board.style.gridTemplateRows = `repeat(${DRAWING_ROWS}, auto)`;
  // The table says the same in words, for those who cannot see the drawing.
  return h('div', { class: 'map-scroll', role: 'img', 'aria-label': t.drawingLabel }, board);
}

function table(keys: readonly KeyInfo[], mac: boolean): HTMLElement {
  return h(
    'table',
    { class: 'report map-table' },
    h('caption', {}, t.tableCaption),
    h('thead', {}, h('tr', {}, h('th', { scope: 'col' }, t.columnAmiga), h('th', { scope: 'col' }, t.columnYours))),
    h(
      'tbody',
      {},
      ...keys.map((key) => {
        const names = keyNames(key.codes, mac).join(t.or);
        const note = t.alternative[key.raw];
        return h('tr', {}, h('th', { scope: 'row' }, key.legend), h('td', {}, note === undefined ? names : `${names}${t.or}${note}`));
      }),
    ),
  );
}

/** The drawing, the table and the notes. `dispose` ends the updates. */
export function keyboardMap(): { element: HTMLElement; dispose: () => void } {
  const element = h('div', { class: 'keyboard-map' });
  const dispose = coreState.watch((state) => {
    if (state.status !== 'ready') {
      setChildren(element, h('p', { class: 'hint' }, state.status === 'loading' ? t.loading : t.missing));
      return;
    }
    const mac = isMac();
    setChildren(
      element,
      h('p', {}, t.intro(mac)),
      drawing(state.keys, mac),
      h('p', { class: 'hint' }, t.missingKeys),
      h('details', {}, h('summary', {}, t.tableSummary), table(state.keys, mac)),
    );
  });
  return { element, dispose };
}

/** The shortcuts of Ramona as a table. */
export function shortcutTable(): HTMLElement {
  return h(
    'table',
    { class: 'report' },
    h('caption', {}, t.shortcutsCaption),
    h('thead', {}, h('tr', {}, h('th', { scope: 'col' }, t.columnKey), h('th', { scope: 'col' }, t.columnDoes))),
    h('tbody', {}, ...t.shortcuts.map(([key, does]) => h('tr', {}, h('th', { scope: 'row' }, key), h('td', {}, does)))),
  );
}
