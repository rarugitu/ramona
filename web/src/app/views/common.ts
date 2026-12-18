// Pieces that several views share.

import { append, h, type Child } from '../dom.ts';
import { allMachineStatuses, type MachineStatus } from '../machines.ts';
import { routeHash, type ViewName } from '../router.ts';
import { coreState, knownRomTable, machineList, shownRoms, storedRoms } from '../state.ts';
import { texts } from '../texts.ts';

/** A view: its element, and the name shown in the title of the window. */
export interface View {
  name: ViewName;
  title: string;
  element: HTMLElement;
  /** Called every time the view comes into sight. */
  onShow?: () => void;
}

/** The frame of a view: a section with the view's one main heading. */
export function viewFrame(name: ViewName, heading: string, ...children: Child[]): View {
  const title = h('h1', { tabindex: '-1' }, heading);
  const element = h('section', { class: 'view', id: `view-${name}`, 'aria-labelledby': `view-${name}-title` });
  title.id = `view-${name}-title`;
  append(element, title, ...children);
  return { name, title: heading, element };
}

/** A section inside a view, with its heading. */
export function section(heading: string, ...children: Child[]): HTMLElement {
  return h('section', { class: 'panel' }, h('h2', {}, heading), ...children);
}

/** A link to another view of the app. */
export function viewLink(view: ViewName, label: string, anchor?: string, className = 'action'): HTMLAnchorElement {
  return h('a', { href: routeHash(view, anchor), class: className }, label);
}

/**
 * Puts elements into a text: `fill('The file is {file}.', { file: code })`.
 * Keeps sentences whole in `texts.ts`, which a translation needs.
 */
export function fill(template: string, parts: Record<string, Node>): DocumentFragment {
  const fragment = document.createDocumentFragment();
  for (const piece of template.split(/(\{\w+\})/)) {
    const name = /^\{(\w+)\}$/.exec(piece)?.[1];
    const part = name === undefined ? undefined : parts[name];
    fragment.append(part ?? piece);
  }
  return fragment;
}

/** The current status of every machine preset. Empty while the core, which knows the machines, is not loaded. */
export function currentStatuses(): MachineStatus[] {
  const table = knownRomTable();
  return allMachineStatuses(machineList()?.machines ?? [], table, shownRoms(storedRoms.get(), table));
}

/** What to say in place of the machines while the core is not loaded, or `null` when it is. */
export function machinesUnavailable(): string | null {
  const state = coreState.get();
  if (state.status === 'ready') return null;
  return state.status === 'loading' ? texts.machines.coreLoading : texts.machines.coreMissing;
}

/** Calls `redraw` now and whenever the stored ROMs or the core's tables change. */
export function watchMachines(redraw: () => void): void {
  let started = false;
  const run = (): void => {
    if (started) redraw();
  };
  storedRoms.watch(run);
  coreState.watch(run);
  started = true;
  redraw();
}

/** "Ready, with …" or "Needs Kickstart 1.3", with a mark that does not rely on colour. */
export function statusLine(status: MachineStatus): HTMLElement {
  if (status.using !== null) {
    return h(
      'span',
      { class: 'status status-ready' },
      h('span', { class: 'status-mark', 'aria-hidden': 'true' }, '✓'),
      texts.machines.readyWith(status.using.name),
    );
  }
  return h(
    'span',
    { class: 'status status-missing' },
    h('span', { class: 'status-mark', 'aria-hidden': 'true' }, '!'),
    texts.machines.needs(texts.machines.kickstart(status.machine.kickstart)),
  );
}

/** Where to find the missing ROM: the Amiga Forever file name and folder (requirement ROM-5). */
export function missingHint(status: MachineStatus): HTMLElement | null {
  if (status.using !== null) return null;
  const hint = h('span', { class: 'hint' });
  hint.append(
    fill(texts.machines.missingFile('{file}', '{folder}'), {
      file: h('code', {}, status.machine.amigaForeverFile),
      folder: h('code', {}, machineList()?.amigaForeverFolder ?? ''),
    }),
  );
  return hint;
}

/** A short list: one line per machine, for the Library and Machine views. */
export function machineSummaryList(withHardware: boolean): HTMLElement {
  const list = h('ul', { class: 'machine-list' });
  const unavailable = h('p', { class: 'hint' });
  watchMachines(() => {
    const reason = machinesUnavailable();
    unavailable.textContent = reason ?? '';
    unavailable.hidden = reason === null;
    list.hidden = reason !== null;
    list.replaceChildren(
      ...currentStatuses().map((status) =>
        h(
          'li',
          {},
          h('strong', {}, status.machine.name),
          withHardware ? h('span', { class: 'hint' }, texts.machines.hardware[status.machine.id] ?? '') : null,
          statusLine(status),
          missingHint(status),
        ),
      ),
    );
  });
  return h('div', {}, unavailable, list);
}
