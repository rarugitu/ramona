// The overlay over the picture (requirement PLAY-6): the controls that are
// wanted during play, also in full screen, where nothing else of the page is
// in sight.
//
// When it shows and goes away is decided in `overlay-visibility.ts`. It
// takes nothing from the machine: the machine has the keyboard as long as
// the picture has the focus, and a click on a button of the overlay leaves
// the focus where it is. With the keyboard, Control+Alt+O leads into the
// overlay and back, and Esc leads back. A gamepad does the same with its
// start button, moves between the controls with its directional pad or left
// stick, presses with the lower of its four buttons and leads back with the
// right one (requirement IN-9, `gamepad.ts`).

import { button, h, relabel, setChildren } from '../dom.ts';
import { cycleSpeed, driveSlots, ejectDisk, machineState, machineStatus, speedFactor, togglePause } from '../emulator.ts';
import { isChosenState, pictureGame, screenshotFile, useAutomaticPicture, useScreenPicture, useStatePicture } from '../game-picture.ts';
import type { PadCommand } from '../gamepad.ts';
import { capture } from '../input.ts';
import { shortcutOf, type Shortcut } from '../input-map.ts';
import { nearestBox } from '../pad-focus.ts';
import { gameForDrive, games, insertGameDisk, playingGame } from '../library.ts';
import { diskPlace } from '../library-model.ts';
import { nearOverlay, OverlayVisibility } from '../overlay-visibility.ts';
import { changePlaySettings, playSettings } from '../play-settings.ts';
import {
  cancelLoad,
  canUndoLoad,
  confirmLoad,
  loadState,
  loadUndo,
  quickLoad,
  quickSave,
  saveNotice,
  saveToNewSlot,
  sessionOwner,
  stateLabel,
  statePicture,
  stateRecords,
  statesOf,
  undoLoad,
} from '../saves.ts';
import { singleState } from '../saves-model.ts';
import { fullScreenSupported, isFullScreen } from '../screen.ts';
import { quitToLibrary } from '../session.ts';
import { drawPicture, PICTURE_HEIGHT, PICTURE_WIDTH } from '../state-picture.ts';
import { texts } from '../texts.ts';
import { download } from './common.ts';
import { controlsSheet } from './controls-sheet.ts';
import { keyboardMap } from './keyboard-map.ts';
import { playControls } from './play-fields.ts';
import { moment, noticeWords } from './saves-panel.ts';

const t = texts.overlay;

type Panel = 'slots' | 'disks' | 'settings' | 'keys';

export interface OverlayHost {
  /** The element that fills the display in full screen: the picture, the overlay and the key strip. */
  frame: HTMLElement;
  /** The part of it that the overlay lies over. */
  stage: HTMLElement;
  /** The element that has the focus while the machine has the keyboard. */
  screen: HTMLElement;
  toggleFullScreen(): void;
  onShortcut(action: Shortcut): void;
}

export interface Overlay {
  element: HTMLElement;
  /** Control+Alt+O: into the overlay, or from it back to the picture. */
  toggleFocus(): void;
  /** The overlay has the focus: a gamepad works it, and not the machine. */
  hasFocus(): boolean;
  /** What a gamepad asks of the overlay (requirement IN-9). */
  padCommand(command: PadCommand): void;
  onFullScreenChange(): void;
}

export function overlayView(host: OverlayHost): Overlay {
  const { frame, stage, screen } = host;
  const rules = new OverlayVisibility();

  // -------------------------------------------------------------------------
  // The bar

  // Named "Pause (overlay)" and so on: the page has buttons of the same
  // names, and a list of all buttons should tell them apart.
  const barButton = (label: string, hint: string, act: () => void, name = label): HTMLButtonElement =>
    button(label, hint, act, { class: 'overlay-button', 'aria-label': t.named(name) });
  const rename = (element: HTMLButtonElement, label: string, hint: string): void => {
    relabel(element, label, hint);
    element.setAttribute('aria-label', t.named(label));
  };

  const pause = barButton(t.pause, texts.machine.pauseTip, () => togglePause());
  const speedUp = barButton(t.speedUp(1), texts.machine.speedUpTip, () => cycleSpeed());
  const save = barButton(t.quickSave, texts.saves.quickSaveTip, () => void quickSave());
  const load = barButton(t.quickLoad, texts.saves.quickLoadTip, () => void quickLoad());
  const mute = barButton(t.mute, t.muteTip, () => changePlaySettings({ muted: !playSettings.get().muted }));
  const full = barButton(t.fullScreen, texts.machine.fullScreenTip, () => host.toggleFullScreen());
  full.hidden = !fullScreenSupported(frame);
  const strip = barButton(t.keyStrip, t.keyStripTip, () => changePlaySettings({ keyStrip: !playSettings.get().keyStrip }));
  const quit = barButton(t.quitShort, texts.machine.quitTip, () => void quitToLibrary(), t.quit);

  const openers = Object.fromEntries(
    (['slots', 'disks', 'settings', 'keys'] as const).map((name) => {
      const element = barButton(t.opener[name], t.openerTip[name], () => setPanel(open === name ? null : name));
      element.setAttribute('aria-expanded', 'false');
      return [name, element];
    }),
  ) as Record<Panel, HTMLButtonElement>;

  const bar = h(
    'div',
    { class: 'overlay-bar' },
    pause,
    speedUp,
    save,
    load,
    openers.slots,
    openers.disks,
    mute,
    openers.settings,
    strip,
    openers.keys,
    full,
    quit,
  );

  // -------------------------------------------------------------------------
  // The panels

  const body = h('div', { class: 'overlay-panel' });
  body.hidden = true;
  let open: Panel | null = null;
  let dispose: () => void = () => undefined;

  const closeButton = (): HTMLElement =>
    button(t.close, t.closeTip, () => setPanel(null), { class: 'overlay-button', 'aria-label': t.closeNamed });

  const contents: Record<Panel, () => { element: HTMLElement; dispose: () => void }> = {
    slots: slotsPanel,
    disks: disksPanel,
    settings: () => {
      const controls = playControls(false);
      return { element: h('div', { class: 'overlay-sheet' }, controls.element), dispose: controls.dispose };
    },
    keys: () => {
      // Requirement PLAY-8: how this game is controlled; then every key.
      const controls = controlsSheet();
      const map = keyboardMap();
      return {
        element: h('div', { class: 'overlay-sheet' }, controls.element, h('h4', {}, texts.controls.mapHeading), map.element),
        dispose: () => {
          controls.dispose();
          map.dispose();
        },
      };
    },
  };

  function setPanel(next: Panel | null): void {
    if (open === next) return;
    // Asked before the old panel goes: what has the focus may go with it.
    const from = open;
    const inOverlay = element.contains(document.activeElement);
    const inPanel = body.contains(document.activeElement);
    dispose();
    dispose = () => undefined;
    open = next;
    for (const [name, element] of Object.entries(openers)) element.setAttribute('aria-expanded', String(name === next));
    if (next === null) {
      body.hidden = true;
      setChildren(body);
      if (inPanel && from !== null) openers[from].focus();
    } else {
      const made = contents[next]();
      dispose = made.dispose;
      setChildren(body, h('div', { class: 'overlay-head' }, h('h3', {}, t.panel[next]), closeButton()), made.element);
      body.hidden = false;
      body.scrollTop = 0;
      // A keyboard user goes on inside the panel; with the mouse the machine keeps the keyboard.
      if (inOverlay) body.querySelector<HTMLElement>('button:not(:disabled), input:not(:disabled), select:not(:disabled)')?.focus();
    }
    note({ panelOpen: next !== null || question.hidden === false });
  }

  // -------------------------------------------------------------------------
  // The question before a load, where the page's own box is out of sight

  const question = h('div', { class: 'overlay-question', role: 'alert' });
  question.hidden = true;
  const refreshQuestion = (): void => {
    const notice = saveNotice.get();
    const ask = notice !== null && notice.kind === 'confirm' && isFullScreen(frame);
    const answering = question.contains(document.activeElement);
    const inside = element.contains(document.activeElement);
    if (!ask) {
      if (question.hidden) return;
      setChildren(question);
      question.hidden = true;
      if (answering) pause.focus();
    } else {
      const n = texts.saves.notice;
      const no = button(n.confirmNo, n.confirmNoTip, () => cancelLoad(), { class: 'overlay-button' });
      const yes = button(n.confirmYes, n.confirmYesTip, () => void confirmLoad(), { class: 'overlay-button' });
      setChildren(question, h('p', {}, noticeWords(notice).text), h('p', { class: 'buttons' }, no, yes));
      question.hidden = false;
      if (inside) no.focus();
    }
    note({ panelOpen: open !== null || !question.hidden });
  };

  const element = h('div', { class: 'overlay', role: 'group', 'aria-label': t.label }, question, body, bar);
  element.dataset['visible'] = 'false';

  // -------------------------------------------------------------------------
  // Showing and hiding

  let timer: ReturnType<typeof setTimeout> | undefined;
  const sync = (): void => {
    const now = performance.now();
    clearTimeout(timer);
    element.dataset['visible'] = String(rules.visible(now));
    const left = rules.hidesIn(now);
    if (left !== null) timer = setTimeout(sync, left + 1);
  };
  function note(use: Parameters<OverlayVisibility['update']>[0]): void {
    rules.update(use, performance.now());
    sync();
  }
  const poke = (): void => {
    rules.poke(performance.now());
    sync();
  };

  stage.addEventListener('pointermove', (event) => {
    if (event.pointerType === 'touch' || document.pointerLockElement !== null) return;
    const box = stage.getBoundingClientRect();
    if (nearOverlay(event.clientY - box.top, box.height, bar.offsetHeight)) poke();
  });
  stage.addEventListener('pointerdown', (event) => {
    if (event.pointerType === 'touch') poke();
  });
  element.addEventListener('pointerenter', (event) => {
    if (event.pointerType !== 'touch') note({ pointerInside: true });
  });
  element.addEventListener('pointerleave', () => note({ pointerInside: false }));
  /** A gamepad is moving the focus now. */
  let padMoves = false;
  element.addEventListener('focusin', (event) => {
    note({ focusInside: true });
    // Into the overlay by a key or a pointer: no ring for a gamepad.
    const fromInside = event.relatedTarget instanceof Node && element.contains(event.relatedTarget);
    if (!padMoves && !fromInside) delete element.dataset['pad'];
  });
  element.addEventListener('focusout', (event) => {
    if (event.relatedTarget instanceof Node && element.contains(event.relatedTarget)) return;
    note({ focusInside: false });
    delete element.dataset['pad'];
  });
  // The ring that shows where a gamepad is goes when a pointer or a key is used.
  element.addEventListener('pointerdown', () => delete element.dataset['pad']);
  // A button keeps the focus where it is; a field that is typed into or opened takes it.
  element.addEventListener('mousedown', (event) => {
    if (!(event.target instanceof Element) || event.target.closest('input, select, textarea, summary, .joystick-custom') === null) event.preventDefault();
  });
  element.addEventListener('keydown', (event) => {
    delete element.dataset['pad'];
    const shortcut = shortcutOf(event);
    if (shortcut !== null) {
      event.preventDefault();
      if (!event.repeat) host.onShortcut(shortcut);
      return;
    }
    if (event.key !== 'Escape' || event.defaultPrevented) return;
    event.preventDefault();
    escape();
  });

  /** Esc: out of the open panel, or out of the overlay. */
  const escape = (): void => {
    if (open !== null) {
      const from = open;
      setPanel(null);
      openers[from].focus();
    } else back();
  };

  const back = (): void => {
    setPanel(null);
    screen.focus();
    rules.dismiss();
    sync();
  };
  const toggleFocus = (): void => {
    if (element.contains(document.activeElement)) {
      back();
      return;
    }
    const phase = machineState.get().phase;
    if (phase !== 'running' && phase !== 'paused') return;
    // The pointer comes back too: the overlay cannot be clicked without it.
    if (document.pointerLockElement !== null) document.exitPointerLock();
    poke();
    (question.querySelector('button') ?? pause).focus();
  };

  // -------------------------------------------------------------------------
  // A gamepad (requirement IN-9)

  /** The controls of the overlay that can take the focus now. */
  const controls = (): HTMLElement[] =>
    [...element.querySelectorAll<HTMLElement>('button, input, select, summary, a[href]')].filter(
      (control) => !(control as HTMLButtonElement).disabled && control.getClientRects().length > 0,
    );
  const focused = (): HTMLElement | null => {
    const active = document.activeElement;
    return active instanceof HTMLElement && element.contains(active) ? active : null;
  };
  /** Changes a value the way a user would, so that the page hears of it. */
  const changed = (control: HTMLElement): void => {
    control.dispatchEvent(new Event('input', { bubbles: true }));
    control.dispatchEvent(new Event('change', { bubbles: true }));
  };
  /** The next or the previous choice of a list; `around` goes from the last to the first. */
  const step = (select: HTMLSelectElement, by: number, around: boolean): void => {
    const options = [...select.options].filter((option) => !option.disabled);
    const at = options.findIndex((option) => option.selected);
    let next = at + by;
    if (around) next = (next + options.length) % options.length;
    const option = options[next];
    if (option === undefined || next === at) return;
    select.value = option.value;
    changed(select);
  };
  /** A twentieth of a slider's range. */
  const slide = (input: HTMLInputElement, by: number): void => {
    const min = Number(input.min || 0);
    const max = Number(input.max || 100);
    const value = Math.min(max, Math.max(min, Number(input.value) + (by * (max - min)) / 20));
    if (String(value) === input.value) return;
    input.value = String(value);
    changed(input);
  };
  const move = (direction: 'up' | 'down' | 'left' | 'right'): void => {
    const from = focused();
    const sideways = direction === 'left' || direction === 'right';
    if (sideways && from instanceof HTMLSelectElement) {
      step(from, direction === 'right' ? 1 : -1, false);
      return;
    }
    if (sideways && from instanceof HTMLInputElement && from.type === 'range') {
      slide(from, direction === 'right' ? 1 : -1);
      return;
    }
    const all = controls();
    if (from === null) {
      all[0]?.focus();
      return;
    }
    const box = (control: HTMLElement): DOMRect | null => (control === from ? null : control.getBoundingClientRect());
    const index = nearestBox(from.getBoundingClientRect(), all.map(box), direction);
    if (index !== null) all[index]?.focus();
  };
  const press = (): void => {
    const control = focused();
    if (control === null) return;
    if (control instanceof HTMLSelectElement) step(control, 1, true);
    else if (!(control instanceof HTMLInputElement) || control.type === 'checkbox' || control.type === 'radio') control.click();
  };
  const padCommand = (command: PadCommand): void => {
    // A ring shows where the gamepad is, also where the browser would show none.
    element.dataset['pad'] = 'true';
    padMoves = true;
    try {
      if (command === 'menu') toggleFocus();
      else if (focused() === null) return;
      else if (command === 'press') press();
      else if (command === 'back') escape();
      else move(command);
    } finally {
      padMoves = false;
      // Out of the overlay: no ring is left behind.
      if (focused() === null) delete element.dataset['pad'];
    }
  };

  // -------------------------------------------------------------------------
  // What the buttons say

  const refresh = (): void => {
    const phase = machineState.get().phase;
    const on = phase === 'running' || phase === 'paused';
    if (!on) {
      // The overlay goes with the machine, and the focus must not stay on something out of sight.
      if (element.contains(document.activeElement)) screen.focus();
      setPanel(null);
    }
    rename(pause, phase === 'paused' ? t.resume : t.pause, phase === 'paused' ? texts.machine.resumeTip : texts.machine.pauseTip);
    load.disabled = singleState(stateRecords.get(), sessionOwner(), 'quick') === null;
    note({ on, paused: phase === 'paused', ...(on ? {} : { pointerInside: false, focusInside: false }) });
  };
  machineState.watch(refresh);
  stateRecords.watch(refresh);
  driveSlots.watch(refresh);
  saveNotice.watch(refreshQuestion);
  speedFactor.watch((factor) => rename(speedUp, t.speedUp(factor), texts.machine.speedUpTip));
  playSettings.watch((settings) => {
    rename(mute, settings.muted ? t.unmute : t.mute, settings.muted ? t.unmuteTip : t.muteTip);
    strip.setAttribute('aria-pressed', String(settings.keyStrip));
  });
  // While the machine has the mouse there is no pointer that could be near.
  capture.watch((state) => {
    if (state.mouse && !rules.held) {
      rules.dismiss();
      sync();
    }
  });

  return {
    element,
    toggleFocus,
    hasFocus: () => focused() !== null,
    padCommand,
    onFullScreenChange: () => {
      rename(full, isFullScreen(frame) ? t.leaveFullScreen : t.fullScreen, isFullScreen(frame) ? texts.machine.leaveFullScreenTip : texts.machine.fullScreenTip);
      refreshQuestion();
      // In full screen this is the only control in sight: show that it is there.
      poke();
    },
  };
}

// ---------------------------------------------------------------------------
// The slots and the disks

/** Fills `list` anew and puts the focus back on the control it was on, or on the first there is. */
function refill(list: HTMLElement, ...children: (HTMLElement | null)[]): void {
  const active = document.activeElement;
  const before = active instanceof HTMLElement && list.contains(active) ? active : null;
  setChildren(list, ...children);
  if (before === null) return;
  const all = [...list.querySelectorAll<HTMLButtonElement>('button:not(:disabled)')];
  (all.find((candidate) => candidate.dataset['key'] === before.dataset['key']) ?? all[0] ?? list.closest('.overlay')?.querySelector('button'))?.focus();
}

function slotsPanel(): { element: HTMLElement; dispose: () => void } {
  const element = h('div', { class: 'overlay-sheet' });
  const pictures = new Map<string, HTMLCanvasElement>();
  const list = h('div', {});
  const said = h('p', { role: 'status' });
  const s = texts.saves;
  const pictureSet = (done: boolean): void => {
    said.textContent = done ? s.pictureSet : s.pictureFailed;
  };
  let signature = '';
  const refresh = (): void => {
    const records = statesOf(sessionOwner());
    const game = pictureGame();
    const next = JSON.stringify([records, canUndoLoad(), game?.id, game?.picture]);
    if (next === signature) return;
    signature = next;
    const saveNew = button(texts.saves.saveNew, texts.saves.saveNewTip, () => void saveToNewSlot(), { class: 'overlay-button', 'aria-label': t.named(texts.saves.saveNew) });
    saveNew.dataset['key'] = 'new';
    const undo = button(texts.saves.undoLoad, texts.saves.undoLoadTip, () => void undoLoad(), { class: 'overlay-button', 'aria-label': t.named(texts.saves.undoLoad) });
    undo.dataset['key'] = 'undo';
    undo.disabled = !canUndoLoad();
    // Requirement LIB-12: the picture that stands for the game in the library.
    const useScreen =
      game === null ? null : button(s.usePictureNow, s.usePictureNowTip, () => void useScreenPicture().then(pictureSet), { class: 'overlay-button', 'aria-label': t.named(s.usePictureNowNamed) });
    if (useScreen !== null) useScreen.dataset['key'] = 'picture';
    const automatic =
      game?.picture === undefined
        ? null
        : button(
            s.pictureAutomatic,
            s.pictureAutomaticTip,
            () =>
              void useAutomaticPicture(game.id).then((done) => {
                if (done) said.textContent = s.pictureAutomaticSet;
              }),
            { class: 'overlay-button', 'aria-label': t.named(s.pictureAutomaticNamed) },
          );
    if (automatic !== null) automatic.dataset['key'] = 'automatic';
    // Requirement PLAY-9.
    const shot = button(
      texts.machine.screenshot,
      texts.machine.screenshotTip,
      () =>
        void screenshotFile().then((file) => {
          if (file !== null) download(file.name, file.data);
          said.textContent = file === null ? texts.machine.screenshotFailed : texts.machine.screenshotSaved(file.name);
        }),
      { class: 'overlay-button', 'aria-label': t.named(texts.machine.screenshot) },
    );
    shot.dataset['key'] = 'shot';
    const items = records.map((record) => {
      const key = `${record.id}@${record.createdAt}`;
      let picture = pictures.get(key);
      if (picture === undefined) {
        picture = h('canvas', { class: 'state-picture', 'aria-hidden': 'true', width: String(PICTURE_WIDTH), height: String(PICTURE_HEIGHT) });
        pictures.set(key, picture);
        const canvas = picture;
        if (record.picture) void statePicture(record.id).then((file) => (file === null ? false : drawPicture(canvas, file)));
      }
      const label = stateLabel(record);
      const load = button(texts.saves.load, texts.saves.loadTip, () => void loadState(record.id), {
        class: 'overlay-button',
        'aria-label': t.named(texts.saves.loadNamed(label)),
      });
      load.dataset['key'] = record.id;
      const used = isChosenState(game, record);
      const use =
        !record.picture || game === null || used
          ? null
          : button(s.usePicture, s.usePictureTip, () => void useStatePicture(record.id).then(pictureSet), { class: 'overlay-button', 'aria-label': t.named(s.usePictureNamed(label)) });
      if (use !== null) use.dataset['key'] = `${record.id}:picture`;
      return h('li', {}, picture, h('strong', {}, label), h('span', {}, moment(record.createdAt)), used ? h('span', {}, s.pictureUsed) : null, load, use);
    });
    refill(
      list,
      h('p', { class: 'buttons' }, saveNew, undo, useScreen, automatic, shot),
      items.length === 0 ? h('p', {}, texts.saves.none) : h('ul', { class: 'overlay-slots' }, ...items),
      h('p', { class: 'hint' }, t.slotsHint),
    );
  };
  const ends = [stateRecords.watch(refresh), loadUndo.watch(refresh), driveSlots.watch(refresh), games.watch(refresh), playingGame.watch(refresh), machineState.watch(refresh)];
  element.append(said, list);
  return { element, dispose: () => ends.forEach((end) => end()) };
}

function disksPanel(): { element: HTMLElement; dispose: () => void } {
  const list = h('div', {});
  const said = h('p', { role: 'status' });
  let signature = '';
  const refresh = (): void => {
    const slots = driveSlots.get();
    const connected = machineStatus.get()?.drives ?? [];
    const drives = slots
      .map((slot, drive) => ({ slot, drive, game: gameForDrive(drive), hasDisk: connected[drive]?.hasDisk === true }))
      .filter(({ drive }) => connected[drive]?.connected === true);
    const next = JSON.stringify(drives.map(({ slot, drive, game, hasDisk }) => [drive, slot.name, slot.disk?.diskId, hasDisk, game?.title, game?.disks.map((disk) => [disk.id, disk.name])]));
    if (next === signature) return;
    signature = next;
    refill(
      list,
      ...drives.map(({ slot, drive, game, hasDisk }) => {
        const eject = button(texts.machine.eject, texts.machine.ejectTip, () => ejectDisk(drive), {
          class: 'overlay-button',
          'aria-label': t.named(texts.machine.ejectNamed(drive)),
        });
        eject.dataset['key'] = `${drive}:eject`;
        eject.disabled = !hasDisk;
        const others = (game?.disks ?? []).map((disk) => {
          const place = game === null ? 0 : diskPlace(game, disk.id).place;
          const control = button(
            texts.machine.swap(place, disk.name),
            texts.machine.swapTip,
            () => {
              void insertGameDisk(drive, disk.id).then((went) => {
                if (went) said.textContent = texts.machine.swapped(disk.name, drive);
              });
            },
            { class: 'overlay-button', 'aria-label': t.named(texts.machine.swapNamed(place, disk.name, drive)) },
          );
          control.dataset['key'] = `${drive}:${disk.id}`;
          if (hasDisk && slot.disk?.diskId === disk.id) control.setAttribute('aria-current', 'true');
          return control;
        });
        return h(
          'div',
          { class: 'overlay-drive' },
          h('p', {}, h('strong', {}, texts.machine.driveName(drive)), ' ', hasDisk ? (slot.name ?? '?') : texts.machine.driveEmpty),
          h('p', { class: 'buttons' }, ...others, eject),
        );
      }),
    );
  };
  const ends = [driveSlots.watch(refresh), machineStatus.watch(refresh), games.watch(refresh)];
  return { element: h('div', { class: 'overlay-sheet' }, list, said, h('p', { class: 'hint' }, t.disksHint)), dispose: () => ends.forEach((end) => end()) };
}
