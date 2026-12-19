// The Storage view: whether the app is stored for offline use, whether the
// browser protects Ramona's data, and how much space is used by what: ROMs,
// games, and what games wrote to their disks. Each kind can be deleted as a
// whole from here, after a question; single items are deleted where they
// are listed, on the ROMs view and in the library.

import { button, h, setChildren } from '../dom.ts';
import { applyUpdate, offlineState, type OfflineState } from '../offline.ts';
import { changeSets, deleteAllChanges, deleteAllGames, games, storedDisks } from '../library.ts';
import { deleteAllRoms, storedRoms } from '../state.ts';
import { requestProtection, storageState, type StorageState } from '../storage-status.ts';
import { texts } from '../texts.ts';
import { section, viewFrame, viewLink, type View } from './common.ts';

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
  offlineState.watch((state) => {
    const update = state.status === 'ready' && state.updateWaiting;
    setChildren(
      body,
      h('p', { class: `offline offline-${state.status}` }, offlineMessage(state)),
      state.status === 'ready' ? h('p', { class: 'hint' }, t.readyDetail) : null,
      state.status === 'failed' ? h('p', { class: 'hint' }, t.failedDetail) : null,
      update ? h('p', {}, t.updateWaiting) : null,
      update ? h('p', {}, button(t.applyUpdate, applyUpdate)) : null,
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
  const ask = button(t.ask, () => void requestProtection('user'));
  const statusText = h('p', { class: 'protection' });
  const detail = h('p', { class: 'hint' });
  const announce = h('p', { role: 'status', class: 'hint' });
  body.append(statusText, detail, h('p', {}, ask), announce);

  storageState.watch((state) => {
    statusText.textContent = protectionText(state);
    statusText.dataset['protection'] = state.protection;
    detail.textContent =
      state.protection === 'not-asked' ? t.notAskedYet : state.protection === 'declined' ? t.refused : '';
    detail.hidden = detail.textContent === '';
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
  question: string,
  done: string,
  deleteAll: () => Promise<void>,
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
    () => {
      announce.textContent = '';
      const no = button(
        t.deleteNo,
        () => {
          close();
          open.focus();
        },
        { class: 'secondary' },
      );
      const yes = button(
        t.deleteYes,
        () => {
          close();
          // The button is disabled once nothing is left: the heading of the view keeps the focus in place.
          document.getElementById('view-storage-title')?.focus();
          void deleteAll().then(() => {
            announce.textContent = done;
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

  const roms = kind('roms', t.romsHeading, t.deleteRoms, t.deleteRomsConfirm, t.deletedRoms, deleteAllRoms, h('p', {}, viewLink('roms', t.manageRoms, undefined, 'plain')));
  storedRoms.watch((stored) => {
    roms.show(
      t.roms(
        stored.length,
        stored.reduce((sum, rom) => sum + rom.size, 0),
      ),
      stored.length > 0,
    );
  });

  const library = kind('games', t.gamesHeading, t.deleteGames, t.deleteGamesConfirm, t.deletedGames, deleteAllGames, h('p', {}, viewLink('library', t.manageGames, undefined, 'plain')));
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

  const written = kind('changes', t.changesHeading, t.deleteChanges, t.deleteChangesConfirm, t.deletedChanges, deleteAllChanges, h('p', { class: 'hint' }, t.changesHint));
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

  return section(t.spaceHeading, usage, roms.element, library.element, written.element, h('p', { class: 'hint' }, t.exportNote));
}

export function storageView(): View {
  return viewFrame(
    'storage',
    texts.storage.heading,
    h('p', { class: 'lead' }, texts.storage.local),
    offlinePanel(),
    protectionPanel(),
    spacePanel(),
  );
}
