// The save states on the Machine view (PRD section 6.5): the buttons for
// quick save, quick load and "Undo load", what the last save or load has
// to say, and the list of the states of the game that is on, with their
// pictures, times and names.
//
// What a save or a load has to say is shown inside the picture's frame for
// a moment as well, where full screen shows it too. The overlay over the
// picture (`overlay.ts`) has the quick controls and the states again, and
// asks the questions while the picture fills the display.

import { dateLocale } from '../language.ts';
import { button, h, setChildren, uniqueId } from '../dom.ts';
import { driveSlots, machineState } from '../emulator.ts';
import { isChosenState, useAutomaticPicture, useScreenPicture, useStatePicture } from '../game-picture.ts';
import { gameById, games, playingGame } from '../library.ts';
import type { ViewName } from '../router.ts';
import {
  cancelLoad,
  canUndoLoad,
  confirmLoad,
  deleteState,
  loadState,
  loadUndo,
  overwriteSlot,
  quickLoad,
  quickSave,
  renameState,
  saveActivity,
  saveNotice,
  saveTimings,
  saveToNewSlot,
  sessionOwner,
  stateLabel,
  statePicture,
  stateRecords,
  statesOf,
  undoLoad,
  type LoadProblem,
  type SaveNotice,
} from '../saves.ts';
import { MACHINE_OWNER, MAX_SLOTS, singleState, type StateRecord } from '../saves-model.ts';
import { somethingFillsTheScreen } from '../screen.ts';
import { prepareSound } from '../sound.ts';
import { drawPicture, PICTURE_HEIGHT, PICTURE_WIDTH } from '../state-picture.ts';
import { texts } from '../texts.ts';
import { section, viewLink } from './common.ts';

const t = texts.saves;
const n = t.notice;

/** A moment as the user's own system writes it. */
export function moment(iso: string): string {
  const time = new Date(iso);
  return Number.isNaN(time.getTime()) ? iso : time.toLocaleString(dateLocale, { dateStyle: 'medium', timeStyle: 'short' });
}

function isOn(): boolean {
  const phase = machineState.get().phase;
  return phase === 'running' || phase === 'paused';
}

function problemText(name: string, problem: LoadProblem): { text: string; link: { view: ViewName; label: string } | null } {
  switch (problem.kind) {
    case 'rom-missing':
      return { text: n.problem.romMissing(name, problem.name), link: { view: 'roms', label: n.goToRoms } };
    case 'disk-missing':
      return problem.blank
        ? { text: n.problem.saveDiskMissing(name, problem.name, problem.drive), link: { view: 'storage', label: n.goToStorage } }
        : { text: n.problem.diskMissing(name, problem.name, problem.drive, problem.game), link: { view: 'library', label: n.goToLibrary } };
    case 'other-version':
      return { text: problem.newer ? n.problem.newer(name) : n.problem.older(name), link: null };
    case 'damaged':
      return { text: n.problem.damaged(name), link: null };
    case 'gone':
      return { text: n.problem.gone(name), link: null };
    case 'failed':
      return { text: n.problem.failed(name, problem.reason), link: null };
  }
}

/** A notice in words: a plain remark, a question, or a problem. */
export function noticeWords(notice: SaveNotice): { tone: 'remark' | 'question' | 'problem'; text: string; link: { view: ViewName; label: string } | null } {
  const remark = (text: string): ReturnType<typeof noticeWords> => ({ tone: 'remark', text, link: null });
  switch (notice.kind) {
    case 'saved':
      return remark(n.saved(notice.what, notice.name));
    case 'save-failed':
      return { tone: 'problem', text: n.saveFailed(notice.reason), link: null };
    case 'machine-off':
      return remark(n.machineOff);
    case 'busy':
      return remark(t.busy);
    case 'no-quick-save':
      return remark(n.noQuickSave);
    case 'no-undo':
      return remark(n.noUndo);
    case 'undo-elsewhere':
      return remark(n.undoElsewhere(notice.game));
    case 'full':
      return remark(n.full(MAX_SLOTS));
    case 'confirm':
      return { tone: 'question', text: n.confirm(notice.name, notice.disks), link: null };
    case 'loaded': {
      const parts = [notice.undoing ? n.undone : n.loaded(notice.name)];
      // The undoing has said it already: the disks are as they were.
      if (!notice.undoing) for (const disk of notice.changed) parts.push(n.rewound(disk.name, disk.tracks));
      if (notice.undo && !notice.undoing) parts.push(n.canUndo);
      return remark(parts.join(' '));
    }
    case 'loaded-not-stored':
      return { tone: 'problem', text: n.loadedNotStored(notice.name, notice.reason), link: null };
    case 'undone-off':
      return remark(n.undoneOff(notice.disks));
    case 'problem': {
      const { text, link } = problemText(notice.name, notice.problem);
      return { tone: 'problem', text: `${text} ${n.notLoaded}`, link };
    }
  }
}

/**
 * The quick controls: three buttons, a line for what the last save or
 * load said, a box for questions and problems, and the note that goes
 * into the frame of the picture.
 */
export function quickControls(): { group: HTMLElement; status: HTMLElement; problem: HTMLElement; toast: HTMLElement } {
  const save = button(t.quickSave, t.quickSaveTip, () => void quickSave(), { class: 'secondary', id: 'machine-quick-save' });
  const load = button(
    t.quickLoad,
    t.quickLoadTip,
    () => {
      // A load into a machine that is off starts one: sound may begin with this click.
      if (!isOn()) prepareSound();
      void quickLoad();
    },
    { class: 'secondary', id: 'machine-quick-load' },
  );
  const undo = button(t.undoLoad, t.undoLoadTip, () => void undoLoad(), { class: 'secondary', id: 'machine-undo-load' });
  const group = h('div', { class: 'buttons', role: 'group', 'aria-label': t.quickLabel }, save, load, undo);

  const status = h('p', { class: 'hint save-status', role: 'status', id: 'save-status' });
  const problem = h('div', { class: 'problem', role: 'alert', id: 'save-problem' });
  const toast = h('p', { class: 'screen-toast', 'aria-hidden': 'true' });
  toast.hidden = true;
  problem.hidden = true;

  const refreshButtons = (): void => {
    const owner = sessionOwner();
    // Not switched off while a save or a load is under way: a button that is switched off loses the
    // focus, and a press in that moment is answered with "busy".
    save.disabled = !isOn();
    load.disabled = machineState.get().phase === 'starting' || singleState(stateRecords.get(), owner, 'quick') === null;
    undo.disabled = !canUndoLoad();
  };

  /** Where the focus was when a question was asked: it goes back there with the answer. */
  let askedFrom: HTMLElement | null = null;
  const backToAsker = (): void => {
    const back = askedFrom;
    askedFrom = null;
    if (back !== null && back.isConnected && !(back as HTMLButtonElement).disabled && back !== document.body) back.focus();
    else load.focus();
  };

  let toastTimer: ReturnType<typeof setTimeout> | undefined;
  const refreshNotice = (): void => {
    const notice = saveNotice.get();
    const activity = saveActivity.get();
    status.dataset['notice'] = notice?.kind ?? '';
    status.dataset['activity'] = activity;
    clearTimeout(toastTimer);
    if (notice === null) {
      const answering = problem.contains(document.activeElement);
      status.textContent = activity === 'saving' ? n.saving : activity === 'loading' ? n.loading : '';
      setChildren(problem);
      problem.hidden = true;
      toast.hidden = true;
      if (answering) backToAsker();
      return;
    }
    const words = noticeWords(notice);
    const answering = problem.contains(document.activeElement);
    if (words.tone === 'remark') {
      status.textContent = words.text;
      setChildren(problem);
    } else if (words.tone === 'question') {
      status.textContent = '';
      const no = button(n.confirmNo, n.confirmNoTip, () => cancelLoad(), { class: 'secondary' });
      const yes = button(n.confirmYes, n.confirmYesTip, () => void confirmLoad(), { class: 'danger' });
      const active = document.activeElement;
      const onScreen = active?.classList.contains('screen') === true;
      if (active instanceof HTMLElement && !problem.contains(active)) askedFrom = active;
      setChildren(problem, h('p', {}, words.text), h('p', { class: 'buttons' }, no, yes));
      problem.hidden = false;
      // The machine keeps the keyboard if it has it: the shortcut answers there. In full screen the
      // overlay asks.
      if (!onScreen && !somethingFillsTheScreen()) no.focus();
    } else {
      status.textContent = '';
      setChildren(problem, h('p', {}, words.text), words.link === null ? null : h('p', {}, viewLink(words.link.view, words.link.label)));
    }
    problem.hidden = problem.childElementCount === 0;
    if (answering && words.tone !== 'question') backToAsker();
    // Inside the frame, where full screen shows it: short, and gone by itself.
    toast.textContent = notice.kind === 'confirm' && notice.quick ? `${words.text} ${n.confirmShortcut}` : words.text;
    toast.dataset['tone'] = words.tone;
    toast.hidden = false;
    const stays = words.tone === 'remark' ? 3500 : words.tone === 'question' ? 20_000 : 9000;
    toastTimer = setTimeout(() => {
      toast.hidden = true;
    }, stays);
  };

  const refreshTimings = (): void => {
    const times = saveTimings.get();
    const last = (values: readonly number[]): string => (values.length === 0 ? '' : String(values[values.length - 1]));
    status.dataset['saves'] = String(times.saves.length);
    status.dataset['loads'] = String(times.loads.length);
    status.dataset['saveMs'] = last(times.saves);
    status.dataset['loadMs'] = last(times.loads);
    status.dataset['loadStoredMs'] = last(times.loadsStored);
  };

  machineState.watch(refreshButtons);
  stateRecords.watch(refreshButtons);
  loadUndo.watch(refreshButtons);
  playingGame.watch(refreshButtons);
  driveSlots.watch(refreshButtons);
  games.watch(refreshButtons);
  saveActivity.watch(() => {
    refreshButtons();
    if (saveNotice.get() === null) refreshNotice();
    else status.dataset['activity'] = saveActivity.get();
  });
  saveNotice.watch(refreshNotice);
  saveTimings.watch(refreshTimings);
  return { group, status, problem, toast };
}

/** The list of the states of the session's game. */
export function savesPanel(): HTMLElement {
  const owner = h('p', { class: 'saves-owner' });
  const offHint = h('p', { class: 'hint' }, t.machineOffHint);
  const saveNew = button(t.saveNew, t.saveNewTip, () => {
    focusWish = 'new';
    void saveToNewSlot();
  });
  saveNew.dataset['key'] = 'new';
  // Requirement LIB-12: the picture that stands for the game in the library.
  const useScreen = button(
    t.usePictureNow,
    t.usePictureNowTip,
    () => void useScreenPicture().then((done) => {
      note.textContent = done ? t.pictureSet : t.pictureFailed;
    }),
    { class: 'secondary', 'aria-label': t.usePictureNowNamed },
  );
  const automatic = button(
    t.pictureAutomatic,
    t.pictureAutomaticTip,
    () => {
      const game = gameById(sessionOwner());
      if (game === null) return;
      void useAutomaticPicture(game.id).then((done) => {
        if (!done) return;
        note.textContent = t.pictureAutomaticSet;
        if (document.activeElement === document.body) useScreen.focus();
      });
    },
    { class: 'secondary', 'aria-label': t.pictureAutomaticNamed },
  );
  const none = h('p', { class: 'hint' }, t.none);
  const note = h('p', { class: 'hint saves-note', role: 'status' });
  const list = h('ul', { class: 'states' });

  /** A question that waits for an answer: `overwrite:<id>` or `delete:<id>`. */
  let asking: string | null = null;
  /** The key of the control the focus is to go to after the next redraw. */
  let focusWish: string | null = null;
  /** The pictures as drawn, by state and time of saving: a state that is saved over gets a new one. */
  const pictures = new Map<string, HTMLElement>();
  let signature = '';

  const picture = (record: StateRecord): HTMLElement => {
    const key = `${record.id}@${record.createdAt}`;
    const known = pictures.get(key);
    if (known !== undefined) return known;
    const label = t.pictureOf(stateLabel(record));
    let element: HTMLElement;
    if (!record.picture) {
      element = h('div', { class: 'state-picture state-picture-none' }, h('span', { class: 'hint' }, t.noPicture));
    } else {
      const canvas = h('canvas', { class: 'state-picture', role: 'img', 'aria-label': label, width: String(PICTURE_WIDTH), height: String(PICTURE_HEIGHT) });
      canvas.dataset['drawn'] = 'false';
      void statePicture(record.id).then(async (file) => {
        if (file !== null && (await drawPicture(canvas, file))) canvas.dataset['drawn'] = 'true';
        else canvas.dataset['drawn'] = 'failed';
      });
      element = canvas;
    }
    pictures.set(key, element);
    return element;
  };

  const question = (key: string, text: string, no: readonly [string, string], yes: readonly [string, string], back: string, act: () => void): HTMLElement =>
    h(
      'div',
      { class: 'problem', role: 'alert' },
      h('p', {}, text),
      h(
        'p',
        { class: 'buttons' },
        keyed(
          button(
            no[0],
            no[1],
            () => {
              asking = null;
              focusWish = back;
              redraw();
            },
            { class: 'secondary' },
          ),
          `${key}:no`,
        ),
        keyed(
          button(
            yes[0],
            yes[1],
            () => {
              asking = null;
              act();
            },
            { class: 'danger' },
          ),
          `${key}:yes`,
        ),
      ),
    );

  // The buttons stay as they are while a save or a load is under way, so
  // that the focus stays too: a second request then is answered with "try
  // again in a moment".
  const item = (record: StateRecord, on: boolean): HTMLElement => {
    const label = stateLabel(record);
    const time = moment(record.createdAt);
    const load = keyed(
      button(
        t.load,
        t.loadTip,
        () => {
          if (!isOn()) prepareSound();
          void loadState(record.id);
        },
        { 'aria-label': t.loadNamed(label) },
      ),
      `${record.id}:load`,
    );
    load.disabled = machineState.get().phase === 'starting';

    const slot = record.kind === 'slot';
    const over = !slot
      ? null
      : keyed(
          button(
            t.overwrite,
            t.overwriteTip,
            () => {
              asking = `overwrite:${record.id}`;
              focusWish = `overwrite:${record.id}:no`;
              redraw();
            },
            { class: 'secondary', 'aria-label': t.overwriteNamed(label) },
          ),
          `${record.id}:overwrite`,
        );
    if (over !== null) over.disabled = !on;
    const remove = keyed(
      button(
        t.delete,
        t.deleteTip,
        () => {
          asking = `delete:${record.id}`;
          focusWish = `delete:${record.id}:no`;
          redraw();
        },
        { class: 'danger', 'aria-label': t.deleteNamed(label) },
      ),
      `${record.id}:delete`,
    );

    const game = gameById(record.owner);
    const used = isChosenState(game, record);
    const asPicture =
      !record.picture || game === null || used
        ? null
        : keyed(
            button(
              t.usePicture,
              t.usePictureTip,
              () => {
                focusWish = `${record.id}:load`;
                void useStatePicture(record.id).then((done) => {
                  note.textContent = done ? t.pictureSet : t.pictureFailed;
                });
              },
              { class: 'secondary', 'aria-label': t.usePictureNamed(label) },
            ),
            `${record.id}:picture`,
          );

    let nameRow: HTMLElement;
    if (slot) {
      const nameId = uniqueId('state-name');
      const name = keyed(h('input', { type: 'text', id: nameId, maxlength: '60', autocomplete: 'off' }), `${record.id}:name`);
      name.value = record.name;
      const rename = async (): Promise<void> => {
        if (name.value.trim() === record.name) return;
        focusWish = `${record.id}:name`;
        const done = await renameState(record.id, name.value);
        note.textContent = done ? t.renamed : t.renameEmpty;
        if (!done) name.value = record.name;
      };
      name.addEventListener('keydown', (event) => {
        if (event.key === 'Enter') void rename();
      });
      nameRow = h(
        'p',
        { class: 'field state-name' },
        h('label', { for: nameId, class: 'visually-hidden' }, t.nameLabel(label)),
        name,
        keyed(button(t.rename, t.renameTip, () => void rename(), { class: 'secondary', 'aria-label': `${t.rename}: ${label}` }), `${record.id}:rename`),
      );
    } else {
      nameRow = h('p', { class: 'state-name' }, h('strong', {}, label));
    }

    const confirm =
      asking === `overwrite:${record.id}`
        ? question(`overwrite:${record.id}`, t.overwriteConfirm(label, time), [t.overwriteNo, t.overwriteNoTip], [t.overwriteYes, t.overwriteYesTip], `${record.id}:overwrite`, () => {
            focusWish = `${record.id}:overwrite`;
            void overwriteSlot(record.id);
            redraw();
          })
        : asking === `delete:${record.id}`
          ? question(`delete:${record.id}`, t.deleteConfirm(label, time), [t.deleteNo, t.deleteNoTip], [t.deleteYes, t.deleteYesTip], `${record.id}:delete`, () => {
              focusWish = 'new';
              void deleteState(record.id).then((worked) => {
                note.textContent = worked ? t.deleted(label) : t.deleteFailed(label);
              });
            })
          : null;

    const element = h(
      'li',
      { class: 'state' },
      picture(record),
      h(
        'div',
        { class: 'state-body' },
        nameRow,
        h('p', { class: 'hint state-facts' }, h('time', { datetime: record.createdAt }, t.savedAt(time)), record.imported ? ` ${t.imported}` : null),
        used ? h('p', { class: 'hint state-used' }, t.pictureUsed) : null,
        h('p', { class: 'buttons' }, load, over, asPicture, remove),
        confirm,
      ),
    );
    element.dataset['state'] = label;
    element.dataset['kind'] = record.kind;
    element.dataset['saved'] = record.createdAt;
    return element;
  };

  const redraw = (): void => {
    const ownerId = sessionOwner();
    const game = gameById(ownerId);
    const records = statesOf(ownerId);
    const on = isOn();
    owner.textContent = ownerId === MACHINE_OWNER || game === null ? t.ownerMachine : t.ownerGame(game.title);
    panel.dataset['owner'] = ownerId === MACHINE_OWNER ? 'machine' : 'game';
    panel.dataset['states'] = String(records.length);
    saveNew.disabled = !on;
    useScreen.hidden = game === null;
    useScreen.disabled = !on;
    automatic.hidden = game?.picture === undefined;
    offHint.hidden = on;
    none.hidden = records.length > 0;
    list.hidden = records.length === 0;
    if (asking !== null && !records.some((record) => asking === `overwrite:${record.id}` || asking === `delete:${record.id}`)) asking = null;

    const next = JSON.stringify([ownerId, records, on, machineState.get().phase === 'starting', asking, game?.picture ?? null]);
    if (next !== signature) {
      signature = next;
      const active = document.activeElement;
      const before = active instanceof HTMLElement && panel.contains(active) ? active : null;
      const beforeKey = before?.dataset['key'] ?? null;
      const typed = before instanceof HTMLInputElement && before.type === 'text' ? { value: before.value, at: before.selectionStart } : null;
      list.replaceChildren(...records.map((record) => item(record, on)));
      for (const key of [...pictures.keys()]) {
        if (!records.some((record) => key === `${record.id}@${record.createdAt}`)) pictures.delete(key);
      }
      // The focus stays on the control it was on, by its key.
      if (before !== null && !before.isConnected && focusWish === null) {
        const again = find(beforeKey);
        (again ?? saveNew).focus();
        if (typed !== null && again instanceof HTMLInputElement) {
          again.value = typed.value;
          again.setSelectionRange(typed.at, typed.at);
        }
      }
    }
    if (focusWish !== null) {
      const inPanel = document.activeElement instanceof HTMLElement && (panel.contains(document.activeElement) || document.activeElement === document.body);
      const wished = inPanel ? find(focusWish) : null;
      if (wished !== null || !inPanel) focusWish = null;
      wished?.focus();
    }
  };

  const find = (key: string | null): HTMLElement | null =>
    key === null
      ? null
      : ([...panel.querySelectorAll<HTMLElement>('[data-key]')].find(
          (element) => element.dataset['key'] === key && !(element as HTMLButtonElement).disabled && element.offsetParent !== null,
        ) ?? null);

  const panel = section(t.heading, owner, h('p', { class: 'hint' }, t.intro), h('p', { class: 'buttons' }, saveNew, useScreen, automatic), offHint, note, none, list);
  panel.classList.add('machine-saves');
  panel.id = 'machine-saves';

  stateRecords.watch(() => redraw());
  machineState.watch(() => redraw());
  playingGame.watch(() => redraw());
  driveSlots.watch(() => redraw());
  games.watch(() => redraw());
  return panel;
}

/** Marks a control so that the focus finds it again after a redraw. */
function keyed<T extends HTMLElement>(element: T, key: string): T {
  element.dataset['key'] = key;
  return element;
}
