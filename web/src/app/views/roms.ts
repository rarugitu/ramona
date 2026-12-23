// The ROMs view: what a Kickstart ROM is and where it can come from
// (requirement ROM-1), importing (ROM-2, ROM-3), the status of every machine
// (ROM-5), and the list of stored ROMs with deletion (ROM-8).

import { dateLocale } from '../language.ts';
import type { RomFault } from '../../core/rom-json.ts';
import { button, h, setChildren, uniqueId } from '../dom.ts';
import { collectPickedFiles } from '../file-drop.ts';
import { isKept, MAX_IMPORT_FILES, type ImportEntry, type ImportReport } from '../rom-import.ts';
import {
  coreState,
  deleteRom,
  importFiles,
  importState,
  keepRom,
  knownRomTable,
  lastReport,
  machineList,
  shownRoms,
  startCore,
  storedRoms,
  storeProblem,
  type ShownRom,
} from '../state.ts';
import { parseRoute } from '../router.ts';
import { texts } from '../texts.ts';
import {
  currentStatuses,
  machinesUnavailable,
  missingHint,
  section,
  statusLine,
  viewFrame,
  viewLink,
  watchMachines,
  type View,
} from './common.ts';

const t = texts.roms;

function aboutPanel(): HTMLElement {
  return section(
    t.aboutHeading,
    ...t.about.map((paragraph) => h('p', {}, paragraph)),
    h('ul', {}, ...t.sources.map((source) => h('li', {}, source))),
    h('p', {}, t.licence),
    h('p', {}, t.local),
    h('p', {}, viewLink('help', t.guideLink, 'rom-guide', 'plain')),
  );
}

/** A hidden file input with a visible button that opens it. */
function picker(label: string, hint: string, folder: boolean): { control: HTMLButtonElement; input: HTMLInputElement } {
  // Kept out of sight, out of the tab order and out of the accessibility
  // tree, but not `hidden`: the button beside it is the control, and it
  // opens this input's dialog.
  const input = h('input', {
    type: 'file',
    multiple: true,
    class: 'visually-hidden',
    'aria-label': label,
    'aria-hidden': 'true',
    tabindex: '-1',
  });
  if (folder) input.setAttribute('webkitdirectory', '');
  input.dataset['picker'] = folder ? 'folder' : 'files';
  input.addEventListener('change', () => {
    const picked = collectPickedFiles(input.files ?? []);
    // Emptied so that picking the same files again is noticed as a change.
    input.value = '';
    if (picked.files.length > 0) void importFiles(picked);
  });
  const control = button(label, hint, () => input.click());
  return { control, input };
}

function importPanel(): HTMLElement {
  const files = picker(t.chooseFiles, t.chooseFilesTip, false);
  const folder = picker(t.chooseFolder, t.chooseFolderTip, true);
  // Choosing a whole folder is not possible everywhere, notably not on the
  // iPad; choosing several files always is.
  const folderSupported = 'webkitdirectory' in HTMLInputElement.prototype;

  const problem = h('div', { class: 'problem', role: 'alert' });
  const progress = h('p', { role: 'status', class: 'progress' });

  const refresh = (): void => {
    const core = coreState.get();
    const busy = importState.get();
    const ready = core.status === 'ready' && busy.status === 'idle';
    files.control.disabled = !ready;
    folder.control.disabled = !ready;

    const storage = storeProblem.get();
    setChildren(
      problem,
      core.status === 'failed'
        ? h('p', {}, t.coreMissing(core.reason), ' ', button(t.coreRetry, t.coreRetryTip, () => void startCore(), { class: 'secondary' }))
        : null,
      storage !== null ? h('p', {}, t.storageFailed(storage)) : null,
    );
    problem.hidden = problem.childElementCount === 0;

    if (core.status === 'loading') progress.textContent = t.coreLoading;
    else if (busy.status === 'collecting') progress.textContent = t.readingFolder;
    else if (busy.status === 'examining') progress.textContent = t.examining(busy.done, busy.total);
    else progress.textContent = '';
  };
  coreState.watch(refresh);
  importState.watch(refresh);
  storeProblem.watch(refresh);

  return section(
    t.importHeading,
    h('p', {}, t.importHint),
    h(
      'p',
      { class: 'buttons' },
      files.control,
      files.input,
      folderSupported ? folder.control : null,
      folderSupported ? folder.input : null,
    ),
    progress,
    problem,
  );
}

/** What is wrong with a faulty copy of a known ROM (requirement ROM-12). */
function faultText(fault: RomFault): string {
  switch (fault.kind) {
    case 'byte-swapped':
      return t.detail.faultByteSwapped(fault.romName);
    case 'repeated':
      return t.detail.faultRepeated(fault.romName, fault.copies ?? 2);
    case 'over-dump':
      return t.detail.faultOverDump(fault.romName, fault.extraBytes ?? 0);
    case 'other':
      // A fault that this version of the interface has no words for: the
      // core's own sentence is better than silence.
      return fault.description;
  }
}

function verdict(entry: ImportEntry): { label: string; detail: string } {
  const outcome = entry.outcome;
  switch (outcome.status) {
    case 'added':
      return { label: t.verdict.added, detail: t.detail.added(outcome.rom.name) };
    case 'already-stored':
      return { label: t.verdict.alreadyStored, detail: t.detail.alreadyStored(outcome.rom.name) };
    case 'other-machine':
      return { label: t.verdict.otherMachine, detail: t.detail.otherMachine(outcome.rom.name) };
    case 'encoded':
      return { label: t.verdict.encoded, detail: t.detail.encoded };
    case 'unrecognised': {
      const facts = t.detail.unrecognised(outcome.size, outcome.sha1);
      const fault = outcome.fault === null ? null : faultText(outcome.fault);
      const unusable =
        outcome.unusable === null ? null : outcome.unusable === 'size' ? t.detail.unusableSize(machineList()?.romSizes ?? []) : t.detail.unusableSwapped;
      return { label: t.verdict.unrecognised, detail: [fault, facts, unusable].filter((part) => part !== null).join(' ') };
    }
    case 'not-a-rom':
      return { label: t.verdict.notARom, detail: t.detail.notARom };
    case 'too-large':
      return { label: t.verdict.notARom, detail: t.detail.tooLarge(outcome.size) };
    case 'empty':
      return { label: t.verdict.notARom, detail: t.detail.empty };
    case 'unknown-kind':
      return { label: t.verdict.unknownKind, detail: t.detail.unknownKind };
    case 'unreadable':
      return { label: t.verdict.failed, detail: t.detail.unreadable };
    case 'changed':
      return { label: t.verdict.failed, detail: t.detail.changed };
    case 'failed':
      return { label: t.verdict.failed, detail: t.detail.failed(outcome.reason) };
  }
}

function reportTable(caption: string, entries: ImportEntry[], className: string, keep: (entry: ImportEntry) => void): HTMLElement | null {
  if (entries.length === 0) return null;
  return h(
    'table',
    { class: `report ${className}` },
    h('caption', {}, `${caption} (${entries.length})`),
    h(
      'thead',
      {},
      h(
        'tr',
        {},
        h('th', { scope: 'col' }, t.columnFile),
        h('th', { scope: 'col' }, t.columnVerdict),
        h('th', { scope: 'col' }, t.columnDetail),
      ),
    ),
    h(
      'tbody',
      {},
      ...entries.map((entry) => {
        const { label, detail } = verdict(entry);
        const row = h(
          'tr',
          {},
          h('th', { scope: 'row', class: 'file-name' }, entry.name),
          h('td', {}, label),
          h(
            'td',
            { class: 'detail' },
            detail,
            entry.outcome.status === 'unrecognised' && entry.outcome.unusable === null
              ? h('p', { class: 'buttons keep-rom' }, button(t.keep, t.keepTip, () => keep(entry), { class: 'secondary', 'aria-label': t.keepNamed(entry.name) }))
              : null,
          ),
        );
        row.dataset['status'] = entry.outcome.status;
        return row;
      }),
    ),
  );
}

function reportPanel(): HTMLElement {
  // The summary is announced to screen readers when an import ends.
  const summary = h('p', { role: 'status', class: 'report-summary' });
  const tables = h('div', {});
  const heading = h('h2', { tabindex: '-1' }, t.reportHeading);
  // What became of "Keep it anyway". The focus goes here: the button is gone by then.
  const announce = h('p', { role: 'status', tabindex: '-1', class: 'hint announce' });
  let keeping = false;
  const keep = (entry: ImportEntry): void => {
    if (keeping) return;
    keeping = true;
    announce.textContent = t.keeping;
    announce.focus();
    void keepRom(entry).then((kept) => {
      keeping = false;
      const { outcome } = lastReport.get()?.entries.find((other) => other.name === entry.name) ?? entry;
      announce.textContent = kept && 'rom' in outcome ? t.keptNow(outcome.rom.name) : t.keepFailed;
    });
  };

  lastReport.watch((report: ImportReport | null) => {
    if (report === null) {
      summary.textContent = t.reportNone;
      tables.replaceChildren();
      return;
    }
    if (!keeping) announce.textContent = '';
    const examined = report.entries.length;
    summary.textContent =
      examined === 0
        ? t.reportEmptyDrop
        : t.reportSummary(examined, report.kept, report.alreadyStored, report.leftOut);
    setChildren(
      tables,
      report.truncated ? h('p', { class: 'problem' }, t.reportTruncated(MAX_IMPORT_FILES)) : null,
      reportTable(t.reportKeptHeading, report.entries.filter((entry) => isKept(entry.outcome)), 'report-kept', keep),
      reportTable(t.reportLeftOutHeading, report.entries.filter((entry) => !isKept(entry.outcome)), 'report-left-out', keep),
      report.entries.some((entry) => entry.outcome.status === 'unrecognised' && entry.outcome.unusable === null) ? h('p', { class: 'hint' }, t.keepHint) : null,
    );
    if (!keeping) heading.scrollIntoView({ block: 'nearest' });
  });

  return h('section', { class: 'panel', id: 'import-report' }, heading, summary, announce, tables);
}

function statusPanel(): HTMLElement {
  const body = h('tbody', {});
  // Requirement ROM-7: what a game that was to start is waiting for.
  const waiting = h('p', { class: 'problem', role: 'status' });
  const unavailable = h('p', { class: 'hint' });
  const table = h(
    'table',
    { class: 'machines' },
    h(
      'thead',
      {},
      h(
        'tr',
        {},
        h('th', { scope: 'col' }, t.statusColumnMachine),
        h('th', { scope: 'col' }, t.statusColumnNeeds),
        h('th', { scope: 'col' }, t.statusColumnStatus),
      ),
    ),
    body,
  );

  const refresh = (): void => {
    const reason = machinesUnavailable();
    unavailable.textContent = reason ?? '';
    unavailable.hidden = reason === null;
    table.hidden = reason !== null;
    const route = parseRoute(window.location.hash);
    const wanted = route.view === 'roms' ? currentStatuses().find((status) => status.machine.id === route.anchor) : undefined;
    if (wanted === undefined) setChildren(waiting);
    else if (wanted.ready) setChildren(waiting, t.wantedReady(wanted.machine.name), ' ', viewLink('machine', t.wantedGo, undefined, 'plain'));
    else setChildren(waiting, t.wanted(wanted.machine.name, texts.machines.kickstart(wanted.machine.kickstart)));
    waiting.hidden = wanted === undefined;
    setChildren(
      body,
      ...currentStatuses().map((status) => {
        const machine = status.machine;
        const needs = h('td', {}, texts.machines.kickstart(machine.kickstart));
        if (status.substituteVersions.length > 0) {
          const accepted = status.substituteVersions.map((version) => texts.machines.kickstart(version)).join(', ');
          needs.append(' ', h('span', { class: 'hint' }, texts.machines.alsoAccepted(accepted)));
        }
        const state = h('td', {}, statusLine(status), missingHint(status));
        for (const extra of status.extras) {
          state.append(h('span', { class: 'hint' }, texts.machines.alsoStored(extra.name)));
        }
        const row = h('tr', {}, h('th', { scope: 'row' }, machine.name), needs, state);
        row.dataset['machine'] = machine.id;
        row.dataset['ready'] = String(status.ready);
        row.dataset['wanted'] = String(machine.id === wanted?.machine.id && !status.ready);
        row.id = `needs-rom-${machine.id}`;
        row.tabIndex = -1;
        return row;
      }),
    );
  };
  watchMachines(refresh);
  // Before the router looks for the row: its own listener comes later.
  window.addEventListener('hashchange', refresh);

  return section(t.statusHeading, h('p', {}, t.statusIntro), waiting, unavailable, table);
}

function storedPanel(): HTMLElement {
  const list = h('ul', { class: 'stored-roms' });
  const none = h('p', {}, t.storedNone);
  const intro = h('p', { class: 'hint' }, t.storedIntro);
  // Focus goes here after a deletion, and screen readers read it out.
  const announce = h('p', { role: 'status', tabindex: '-1', class: 'hint announce' });
  /** The ROM whose deletion is waiting for confirmation. */
  let confirming: string | null = null;

  const item = (rom: ShownRom): HTMLLIElement => {
    const date = new Date(rom.stored.addedAt);
    const facts = [
      t.storedSize(rom.stored.size),
      Number.isNaN(date.getTime()) ? null : t.storedAdded(date.toLocaleDateString(dateLocale)),
      rom.inTable ? null : t.storedNotInTable,
      rom.inTable ? null : t.storedSha1(rom.sha1),
    ].filter((fact) => fact !== null);
    const actions = h('div', { class: 'buttons' });

    if (confirming === rom.sha1) {
      const question = h('span', { id: uniqueId('confirm') }, t.deleteConfirm(rom.name));
      const yes = button(t.deleteYes, t.deleteYesTip, () => {
        confirming = null;
        void deleteRom(rom.sha1).then((worked) => {
          announce.textContent = worked ? t.deleted(rom.name) : t.deleteFailed(rom.name);
          if (!worked) redraw();
          announce.focus();
        });
      }, { class: 'danger', 'aria-describedby': question.id });
      const no = button(t.deleteNo, t.deleteNoTip, () => {
        confirming = null;
        redraw();
        list.querySelector<HTMLButtonElement>(`[data-delete="${rom.sha1}"]`)?.focus();
      }, { class: 'secondary' });
      actions.append(question, yes, no);
      queueMicrotask(() => no.focus());
    } else {
      const remove = button(t.delete, t.deleteTip, () => {
        confirming = rom.sha1;
        redraw();
      }, { class: 'secondary', 'aria-label': t.deleteNamed(rom.name) });
      remove.dataset['delete'] = rom.sha1;
      actions.append(remove);
    }

    const element = h(
      'li',
      {},
      h('div', {}, h('strong', {}, rom.name), h('span', { class: 'hint' }, facts.join(' · '))),
      actions,
    );
    element.dataset['sha1'] = rom.sha1;
    return element;
  };

  const redraw = (): void => {
    const roms = shownRoms(storedRoms.get(), knownRomTable());
    none.hidden = roms.length > 0;
    intro.hidden = roms.length === 0;
    list.hidden = roms.length === 0;
    list.replaceChildren(...roms.map(item));
  };
  watchMachines(redraw);

  return h('section', { class: 'panel', id: 'stored-roms' }, h('h2', {}, t.storedHeading), announce, none, intro, list);
}

export function romsView(): View {
  return viewFrame('roms', t.heading, aboutPanel(), importPanel(), reportPanel(), statusPanel(), storedPanel());
}
