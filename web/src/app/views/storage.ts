// The Storage view: whether the app is stored for offline use, whether the
// browser protects Ramona's data, and how much space is used by what: ROMs,
// games, what games wrote to their disks, and save states. Each kind can
// be deleted as a whole from here, after a question; single items are
// deleted where they are listed, on the ROMs view, in the library and on
// the Machine view. The file of saves is exported and imported here.

import { dateLocale } from '../language.ts';
import { changeExportMemory, exportMemory, noteExport, unexported } from '../data-watch.ts';
import { button, h, setChildren } from '../dom.ts';
import { applyUpdate, offlineState, updateState, type OfflineState } from '../offline.ts';
import { changeSets, deleteAllChanges, deleteAllGames, games, storedDisks } from '../library.ts';
import { deleteAllStates, deleteWaitingSaves, exportSaves, importSaves, loadUndo, saveActivity, stateRecords, waitingSaves, type SavesImportReport } from '../saves.ts';
import { WAITING_OWNER } from '../saves-model.ts';
import { deleteAllRoms, storedRoms } from '../state.ts';
import { adviseInstalling, requestProtection, runsInstalled, storageState, type StorageState } from '../storage-status.ts';
import { texts } from '../texts.ts';
import { checkbox, download, section, viewFrame, viewLink, type View } from './common.ts';

/** The offline status in plain words, for this view and for the footer. */
export function offlineMessage(state: OfflineState): string {
  const t = texts.offline;
  switch (state.status) {
    case 'unsupported':
      return t.unsupported;
    case 'storing':
      return t.storing;
    case 'ready':
      return t.ready;
    case 'other-version':
      return t.otherVersion;
    case 'failed':
      return t.failed(state.reason);
  }
}

function offlinePanel(): HTMLElement {
  const t = texts.offline;
  const body = h('div', {});
  const restart = button(t.applyUpdate, t.applyUpdateTip, () => void applyUpdate());
  // Never during a running game (requirement UPD-1).
  updateState.watch((state) => {
    restart.disabled = state !== 'ready';
  });
  offlineState.watch((state) => {
    const update = state.status === 'ready' && state.updateWaiting;
    setChildren(
      body,
      h('p', { class: `offline offline-${state.status}` }, offlineMessage(state)),
      state.status === 'ready' ? h('p', { class: 'hint' }, t.readyDetail) : null,
      state.status === 'failed' ? h('p', { class: 'hint' }, t.failedDetail) : null,
      update ? h('p', {}, t.updateWaiting) : null,
      update ? h('p', {}, restart) : null,
    );
  });
  return section(t.heading, body);
}

function protectionText(state: StorageState): string {
  const t = texts.storage;
  switch (state.protection) {
    case 'protected':
      return t.protected;
    case 'not-asked':
    case 'declined':
      return t.notProtected;
    case 'unknown':
      return t.unknown;
  }
}

function protectionPanel(): HTMLElement {
  const t = texts.storage;
  const body = h('div', {});
  // The button stays in place while the texts around it change, so that
  // keyboard focus is not lost when the answer arrives.
  const ask = button(t.ask, t.askTip, () => void requestProtection('user'));
  const statusText = h('p', { class: 'protection' });
  const detail = h('p', { class: 'hint' });
  const announce = h('p', { role: 'status', class: 'hint' });
  const install = h('p', { class: 'install-advice' }, t.installAdvice, ' ', viewLink('help', t.installLink, 'start-installing-ramona', 'plain'));
  body.append(statusText, detail, install, h('p', {}, ask), announce);

  storageState.watch((state) => {
    statusText.textContent = protectionText(state);
    statusText.dataset['protection'] = state.protection;
    detail.textContent =
      state.protection === 'not-asked' ? t.notAskedYet : state.protection === 'declined' ? t.refused : '';
    detail.hidden = detail.textContent === '';
    install.hidden = !adviseInstalling(state.protection, runsInstalled());
    const canAsk = state.protection === 'not-asked' || state.protection === 'declined';
    ask.hidden = !canAsk && !state.asking;
    ask.disabled = state.asking;
    announce.textContent = state.asking ? t.asking : '';
  });
  return section(t.protectionHeading, body);
}

/**
 * One kind of stored data: what there is of it, and a button that deletes
 * all of it after a question. `refresh` sets the line and says whether
 * there is anything to delete.
 */
function kind(
  name: string,
  heading: string,
  ask: string,
  askTip: string,
  question: string,
  done: string,
  deleteAll: () => Promise<boolean>,
  ...extra: (HTMLElement | null)[]
): { element: HTMLElement; show: (line: string, any: boolean) => void } {
  const t = texts.storage;
  const line = h('p', { class: 'storage-line' });
  const confirm = h('div', { class: 'problem', role: 'alert' });
  const announce = h('p', { class: 'hint', role: 'status' });
  confirm.hidden = true;
  const close = (): void => {
    setChildren(confirm);
    confirm.hidden = true;
  };
  const open = button(
    ask,
    askTip,
    () => {
      announce.textContent = '';
      const no = button(
        t.deleteNo,
        t.deleteNoTip,
        () => {
          close();
          open.focus();
        },
        { class: 'secondary' },
      );
      const yes = button(
        t.deleteYes,
        t.deleteYesTip,
        () => {
          close();
          // The button is disabled once nothing is left: the heading of the view keeps the focus in place.
          document.getElementById('view-storage-title')?.focus();
          void deleteAll().then((worked) => {
            announce.textContent = worked ? done : t.deleteFailed;
          });
        },
        { class: 'danger' },
      );
      setChildren(confirm, h('p', {}, question), h('p', { class: 'buttons' }, no, yes));
      confirm.hidden = false;
      no.focus();
    },
    { class: 'danger' },
  );
  const element = h(
    'div',
    { class: 'storage-kind', 'data-kind': name },
    h('h3', {}, heading),
    line,
    ...extra,
    h('p', { class: 'buttons' }, open),
    confirm,
    announce,
  );
  return {
    element,
    show: (text, any) => {
      line.textContent = text;
      open.disabled = !any;
      if (!any) close();
    },
  };
}

function spacePanel(): HTMLElement {
  const t = texts.storage;
  const usage = h('p', {});
  storageState.watch((state) => {
    usage.textContent =
      state.usage !== null && state.quota !== null ? t.usage(state.usage, state.quota) : t.usageUnknown;
  });

  const roms = kind('roms', t.romsHeading, t.deleteRoms, t.deleteRomsTip, t.deleteRomsConfirm, t.deletedRoms, deleteAllRoms, h('p', {}, viewLink('roms', t.manageRoms, undefined, 'plain')));
  storedRoms.watch((stored) => {
    roms.show(
      t.roms(
        stored.length,
        stored.reduce((sum, rom) => sum + rom.size, 0),
      ),
      stored.length > 0,
    );
  });

  const library = kind('games', t.gamesHeading, t.deleteGames, t.deleteGamesTip, t.deleteGamesConfirm, t.deletedGames, deleteAllGames, h('p', {}, viewLink('library', t.manageGames, undefined, 'plain')));
  const showGames = (): void => {
    const disks = storedDisks.get();
    library.show(
      t.games(
        games.get().length,
        disks.length,
        disks.reduce((sum, disk) => sum + disk.size, 0),
      ),
      games.get().length > 0 || disks.length > 0,
    );
  };
  games.watch(showGames);
  storedDisks.watch(showGames);

  const written = kind('changes', t.changesHeading, t.deleteChanges, t.deleteChangesTip, t.deleteChangesConfirm, t.deletedChanges, deleteAllChanges, h('p', { class: 'hint' }, t.changesHint));
  const showChanges = (): void => {
    const sets = changeSets.get();
    const inGames = new Set(games.get().flatMap((game) => game.disks.map((disk) => disk.id)));
    written.show(
      t.changes(
        sets.length,
        sets.reduce((sum, entry) => sum + entry.bytes, 0),
        sets.filter((entry) => !inGames.has(entry.diskId)).length,
      ),
      sets.length > 0,
    );
  };
  changeSets.watch(showChanges);
  games.watch(showChanges);

  const states = kind('states', t.statesHeading, t.deleteStates, t.deleteStatesTip, t.deleteStatesConfirm, t.deletedStates, deleteAllStates, h('p', { class: 'hint' }, t.statesHint));
  const showStates = (): void => {
    const records = stateRecords.get();
    const count = (name: string): number => records.filter((record) => record.kind === name).length;
    const undo = loadUndo.get();
    states.show(
      t.states(
        count('slot'),
        count('quick'),
        count('resume'),
        records.reduce((sum, record) => sum + record.size, 0),
        records.filter((record) => record.owner.startsWith(WAITING_OWNER)).length,
        undo?.bytes ?? 0,
      ),
      records.length > 0 || undo !== null,
    );
    states.element.dataset['count'] = String(records.length);
  };
  stateRecords.watch(showStates);
  loadUndo.watch(showStates);

  return section(t.spaceHeading, usage, roms.element, library.element, written.element, states.element);
}

/** The file of saves: export, import, and what waits for its game (requirements DATA-4 and DATA-5). */
function savesPanel(): HTMLElement {
  const t = texts.storage;
  const progress = h('p', { class: 'progress', role: 'status' });
  const result = h('p', { class: 'hint saves-result', role: 'status' });
  const problem = h('div', { class: 'problem', role: 'alert' });
  problem.hidden = true;
  const report = h('div', { class: 'saves-report' });
  report.hidden = true;

  const fail = (text: string): void => {
    setChildren(problem, h('p', {}, text));
    problem.hidden = false;
  };
  const clear = (): void => {
    setChildren(problem);
    problem.hidden = true;
    result.textContent = '';
  };

  const exportButton = button(t.exportSaves, t.exportSavesTip, () => {
    clear();
    void exportSaves(null).then((file) => {
      if (file.ok) {
        // The user asked for it with this click: the only way user data leaves the device (DATA-3).
        download(file.name, file.data);
        noteExport(null);
        result.textContent = t.exported(file.name, file.states, file.disks, file.lost);
      } else if (file.reason === 'nothing') result.textContent = t.exportNothing;
      else fail(t.exportFailed(file.message));
    });
  });
  exportButton.id = 'export-saves';

  const input = h('input', { type: 'file', class: 'visually-hidden', 'aria-label': t.importSaves, 'aria-hidden': 'true', tabindex: '-1' });
  input.accept = '.zip';
  input.dataset['picker'] = 'saves-file';
  const showReport = (found: SavesImportReport): void => {
    const missing = found.missingGames.map((title) => title ?? t.untitledGame);
    setChildren(
      report,
      h('h3', {}, t.importReportHeading),
      h('p', { class: 'saves-report-states' }, t.importStates(found.states.added, found.states.beside, found.states.identical, found.states.waiting, found.states.refused)),
      h('p', { class: 'saves-report-disks' }, t.importDisks(found.disks.added, found.disks.beside, found.disks.identical, found.disks.waiting)),
      missing.length === 0 ? null : h('p', {}, t.importMissing),
      missing.length === 0 ? null : h('ul', { class: 'saves-report-missing' }, ...missing.map((title) => h('li', {}, title))),
    );
    report.hidden = false;
  };
  input.addEventListener('change', () => {
    const file = input.files?.[0];
    // Emptied so that picking the same file again is noticed as a change.
    input.value = '';
    if (file === undefined) return;
    clear();
    report.hidden = true;
    importSaves(file).then(showReport, (error: unknown) => fail(t.importFailed(error instanceof Error ? error.message : String(error))));
  });
  const importButton = button(t.importSaves, t.importSavesTip, () => input.click(), { class: 'secondary' });

  // What waits for its game, and the way to let it go.
  const waitingLine = h('p', {});
  const waitingList = h('ul', { class: 'saves-waiting-games' });
  const confirm = h('div', { class: 'problem', role: 'alert' });
  confirm.hidden = true;
  const close = (): void => {
    setChildren(confirm);
    confirm.hidden = true;
  };
  const deleteWaiting = button(
    t.deleteWaiting,
    t.deleteWaitingTip,
    () => {
      const no = button(
        t.deleteNo,
        t.deleteNoTip,
        () => {
          close();
          deleteWaiting.focus();
        },
        { class: 'secondary' },
      );
      const yes = button(
        t.deleteYes,
        t.deleteYesTip,
        () => {
          close();
          exportButton.focus();
          void deleteWaitingSaves().then((worked) => {
            result.textContent = worked ? t.deletedWaiting : t.deleteFailed;
          });
        },
        { class: 'danger' },
      );
      setChildren(confirm, h('p', {}, t.deleteWaitingConfirm(waitingSaves.get().filter((entry) => entry.disk !== undefined).length)), h('p', { class: 'buttons' }, no, yes));
      confirm.hidden = false;
      no.focus();
    },
    { class: 'danger' },
  );
  const waiting = h('div', { class: 'saves-waiting' }, h('h3', {}, t.waitingHeading), waitingLine, waitingList, h('p', { class: 'buttons' }, deleteWaiting), confirm);
  waitingSaves.watch((entries) => {
    waiting.hidden = entries.length === 0;
    waiting.dataset['count'] = String(entries.length);
    if (entries.length === 0) close();
    const imported = entries.filter((entry) => entry.disk === undefined);
    waitingLine.textContent = [
      imported.length === 0 ? '' : t.waiting(imported.filter((entry) => entry.kind === 'state').length, imported.filter((entry) => entry.kind !== 'state').length),
      imported.length === entries.length ? '' : t.waitingKept(entries.length - imported.length),
    ].join(' ').trim();
    const byTitle = new Map<string, number>();
    for (const entry of entries) {
      const title = entry.title ?? t.untitledGame;
      byTitle.set(title, (byTitle.get(title) ?? 0) + 1);
    }
    setChildren(waitingList, ...[...byTitle.entries()].map(([title, items]) => h('li', {}, t.waitingGame(title, items))));
  });

  saveActivity.watch((activity) => {
    const busy = activity === 'exporting' || activity === 'importing';
    exportButton.disabled = busy;
    importButton.disabled = busy;
    progress.textContent = activity === 'exporting' ? t.exporting : activity === 'importing' ? t.importing : '';
  });

  // Requirement DATA-9: how many saves are in no file, and the switch of the reminder.
  const newer = h('p', { class: 'hint saves-newer' });
  const remind = checkbox(texts.dataCare.remindSwitch, (checked) => changeExportMemory({ remind: checked, later: 0 }));
  const showNewer = (): void => {
    const memory = exportMemory.get();
    newer.textContent = texts.dataCare.newer(unexported.get(), memory.exportedAt === null ? null : new Date(memory.exportedAt).toLocaleDateString(dateLocale, { dateStyle: 'medium' }));
    remind.input.checked = memory.remind;
  };
  exportMemory.watch(showNewer);
  unexported.watch(showNewer);

  const panel = section(
    t.savesHeading,
    h('p', {}, t.savesIntro),
    h('p', { class: 'buttons' }, exportButton, importButton, input),
    newer,
    remind.row,
    h('p', {}, viewLink('help', t.formatLink, 'saves-format', 'plain')),
    progress,
    result,
    problem,
    report,
    waiting,
  );
  panel.id = 'storage-saves';
  return panel;
}

export function storageView(): View {
  return viewFrame(
    'storage',
    texts.storage.heading,
    h('p', { class: 'lead' }, texts.storage.local),
    offlinePanel(),
    protectionPanel(),
    spacePanel(),
    savesPanel(),
  );
}
