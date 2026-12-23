// Two notices about stored data: that some of it has gone (requirement
// DATA-10), on every view, and the reminder to export saves (DATA-9), in the
// library, where no game is being played.

import { dateLocale } from '../language.ts';
import { REMIND_AFTER, shouldRemind, type Gone } from '../data-care.ts';
import { changeExportMemory, exportMemory, goneData, noteExport, unexported } from '../data-watch.ts';
import { button, h, setChildren } from '../dom.ts';
import { exportSaves } from '../saves.ts';
import { texts } from '../texts.ts';
import { download, viewLink } from './common.ts';

const t = texts.dataCare;

/** The most titles the notice lists: the rest is a number. */
const MOST_NAMES = 12;

function names(list: readonly string[]): string {
  const shown = list.slice(0, MOST_NAMES).join(', ');
  return list.length > MOST_NAMES ? t.andMore(shown, list.length - MOST_NAMES) : shown;
}

function goneLines(gone: Gone): HTMLElement[] {
  const lines: HTMLElement[] = [];
  if (gone.roms.length > 0) lines.push(h('li', {}, t.goneRoms(gone.roms.length, names(gone.roms)), ' ', viewLink('roms', t.goToRoms, undefined, 'plain')));
  if (gone.games.length > 0) lines.push(h('li', {}, t.goneGames(gone.games.length, names(gone.games)), ' ', viewLink('library', t.goToLibrary, undefined, 'plain')));
  if (gone.withoutDisk.length > 0) lines.push(h('li', {}, t.goneDisks(names(gone.withoutDisk)), ' ', viewLink('library', t.goToLibrary, undefined, 'plain')));
  if (gone.states > 0) lines.push(h('li', {}, t.goneStates(gone.states), ' ', viewLink('storage', t.goToStorage, undefined, 'plain')));
  return lines;
}

export function goneNotice(): HTMLElement {
  const body = h('div', {});
  const close = button(t.goneClose, t.goneCloseTip, () => {
    goneData.set(null);
    document.getElementById('content')?.focus();
  });
  const notice = h('div', { class: 'data-notice problem', role: 'alert', id: 'gone-notice' }, body, h('p', { class: 'buttons' }, close));
  goneData.watch((gone) => {
    notice.hidden = gone === null;
    setChildren(
      body,
      ...(gone === null
        ? []
        : [
            h('p', {}, h('strong', {}, t.goneHeading)),
            h('p', {}, t.goneIntro(new Date(gone.at).toLocaleDateString(dateLocale, { dateStyle: 'medium' }))),
            h('ul', {}, ...goneLines(gone)),
            h('p', { class: 'hint' }, t.gonePrevent),
          ]),
    );
    // It appears above a page that is there already, and the browser may have scrolled that to where it was.
    if (gone !== null) requestAnimationFrame(() => notice.scrollIntoView({ block: 'center' }));
  });
  return notice;
}

export function exportReminder(): HTMLElement {
  const line = h('p', {});
  const said = h('p', { class: 'hint', role: 'status' });
  const away = (text: string): void => {
    said.textContent = text;
    document.getElementById('view-library-title')?.focus();
  };
  const save = button(t.remindExport, t.remindExportTip, () => {
    void exportSaves(null).then((file) => {
      if (!file.ok) {
        said.textContent = file.reason === 'nothing' ? texts.storage.exportNothing : texts.storage.exportFailed(file.message);
        return;
      }
      download(file.name, file.data);
      noteExport(null);
      away(texts.storage.exported(file.name, file.states, file.disks, file.lost));
    });
  });
  const later = button(
    t.remindLater,
    t.remindLaterTip,
    () => {
      changeExportMemory({ later: unexported.get() });
      away('');
    },
    { class: 'secondary' },
  );
  const never = button(
    t.remindNever,
    t.remindNeverTip,
    () => {
      changeExportMemory({ remind: false });
      away(t.remindOff);
    },
    { class: 'secondary' },
  );
  const notice = h('div', { class: 'data-notice', role: 'region', 'aria-label': t.remindLabel, id: 'export-reminder' }, line, h('p', { class: 'buttons' }, save, later, never));
  const refresh = (): void => {
    const newer = unexported.get();
    notice.hidden = newer < REMIND_AFTER || !shouldRemind(exportMemory.get(), newer);
    line.textContent = t.remind(newer, exportMemory.get().exportedAt !== null);
  };
  exportMemory.watch(refresh);
  unexported.watch(refresh);
  return h('div', {}, notice, said);
}
