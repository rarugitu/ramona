// The Machine view: the emulated computer itself. Its picture with power,
// pause and reset; the model and its Kickstart; the disk drives; sound and
// controls.
//
// The pieces that change often (the lights, the speed) are updated in
// place; nothing here is rebuilt while the machine runs, so the focus stays
// where the user put it.

import type { DriveStatus, InsertReport } from '../../core/machine-json.ts';
import { button, h, relabel, setChildren, uniqueId } from '../dom.ts';
import {
  cycleSpeed,
  driveSlots,
  ejectDisk,
  machineState,
  machineStatus,
  MAX_DISK_FILE,
  pauseMachine,
  powerCycleMachine,
  powerOffMachine,
  recycleFrame,
  resetMachine,
  resumeMachine,
  setFrameSink,
  speedFactor,
  speedState,
  startMachine,
  togglePause,
  type DriveSlot,
} from '../emulator.ts';
import { screenshotFile, setPictureSource } from '../game-picture.ts';
import { attachInput, capture, isMachineKey, sendMachineKey } from '../input.ts';
import type { Shortcut } from '../input-map.ts';
import { driveCount, machineChoice } from '../session-settings.ts';
import { quitToLibrary, takeKeyboardNow } from '../session.ts';
import {
  changeSets,
  diskAsFile,
  diskById,
  gameById,
  gameForDrive,
  games,
  insertFile,
  insertGameDisk,
  insertNextDisk,
  playGame,
  playingGame,
  restoreOriginal,
  saveSetup,
  setDiskProtected,
  setGameMachine,
  storing,
} from '../library.ts';
import { compareNames, diskPlace, onlyFormatted } from '../library-model.ts';
import { chosenKickstart, otherMachines, type MachineStatus as RomStatus } from '../machines.ts';
import { changePlaySettings, playSettings, type Scaling } from '../play-settings.ts';
import { fullScreenSupported, isFullScreen, Screen, toggleFullScreen } from '../screen.ts';
import { setSoundVolume, soundReport, soundState } from '../sound.ts';
import { continueGame, quickLoad, quickSave, stateRecords, undoLoad } from '../saves.ts';
import { singleState } from '../saves-model.ts';
import { coreState, storedRomSha1 } from '../state.ts';
import { texts } from '../texts.ts';
import { checkbox, currentStatuses, download, missingHint, section, statusLine, unrecognisedLine, viewFrame, viewLink, watchMachines, type View } from './common.ts';
import { keyStripView } from './key-strip-view.ts';
import { overlayView } from './overlay.ts';
import { machineFields, playControls, startRom } from './play-fields.ts';
import { quickControls, savesPanel } from './saves-panel.ts';

const t = texts.machine;

/** The status of the preset the user has chosen, or `null` while the core is not loaded. */
function chosenStatus(): RomStatus | null {
  const statuses = currentStatuses();
  const chosen = playSettings.get().preset;
  return statuses.find((status) => status.machine.id === chosen) ?? null;
}

/** Above this, a speed is that of fast loading: without it a machine is never ahead of real time by more than a moment. */
const FAST_PERCENT = 110;

/** Hands the picture on the screen to the browser as a file, and says so. */
async function takeScreenshot(): Promise<string> {
  const file = await screenshotFile();
  if (file === null) return t.screenshotFailed;
  download(file.name, file.data);
  return t.screenshotSaved(file.name);
}

// ---------------------------------------------------------------------------
// The screen

function screenPanel(): { panel: HTMLElement; onShow: () => void } {
  const hintId = uniqueId('machine-hint');
  const canvas = h('canvas', { class: 'screen-picture', width: '640', height: '512' });
  const note = h('p', { class: 'screen-note' });
  const saves = quickControls();
  let screen: Screen | null = null;
  const screenElement = h(
    'div',
    { class: 'screen', tabindex: '0', role: 'application', 'aria-label': t.screenLabel, 'aria-describedby': hintId },
    canvas,
    note,
    saves.toast,
  );
  // The frame is what fills the display in full screen: the stage with the
  // picture and the overlay over it, and the on-screen keys below.
  const stage = h('div', { class: 'screen-stage' }, screenElement);
  const frame = h('div', { class: 'screen-frame' }, stage);

  // In full screen the status line of the page is out of sight, so the drives
  // have their lights below the picture there (requirement DISK-4).
  const fullLights = [0, 1, 2, 3].map((drive) => h('span', { class: 'light', 'data-light': String(drive) }));
  const fullLightsRow = h('p', { class: 'screen-lights', role: 'group', 'aria-label': t.driveLightsLabel }, ...fullLights);

  const strip = keyStripView(() => screen?.fit());
  let screenProblem: string | null = null;
  try {
    screen = new Screen(canvas, frame, recycleFrame, () => strip.offsetHeight + fullLightsRow.offsetHeight);
  } catch (error) {
    screenProblem = error instanceof Error ? error.message : String(error);
  }
  const picture = screen;
  if (picture !== null) {
    setFrameSink((buffer) => picture.push(buffer));
    setPictureSource(picture);
  }

  // Controls. They stay in place and are switched off when they do not
  // apply, so that the focus never sits on something that vanished.
  const start = button(t.start, t.startTip, () => {
    const status = chosenStatus();
    const settings = playSettings.get();
    const rom = startRom(status, settings);
    if (status === null || rom === null) return;
    // The ROM is found by the checksum it is stored under.
    const sha1 = storedRomSha1(rom.id);
    if (sha1 === null) return;
    void startMachine(status.machine.id, sha1, driveCount(settings), machineChoice(settings, status.machine.options));
    screenElement.focus();
  });
  const pause = button(t.pause, t.pauseTip, () => togglePause(), { class: 'secondary' });
  // Decision D69: 1×, 2× and 4× in turn, for this session only.
  const speedUp = button(t.speedUp(1), t.speedUpTip, () => cycleSpeed(), { class: 'secondary' });
  const reset = button(t.reset, t.resetTip, () => resetMachine(), { class: 'secondary' });
  const powerCycle = button(t.powerCycle, t.powerCycleTip, () => powerCycleMachine(), { class: 'secondary' });
  const powerOff = button(t.powerOff, t.powerOffTip, () => powerOffMachine(), { class: 'secondary' });
  const quit = button(t.quit, t.quitTip, () => void quitToLibrary(), { class: 'secondary' });
  const switchFullScreen = (): void => {
    toggleFullScreen(frame);
    // In full screen only the picture and its overlay are there: the
    // keyboard goes with the picture, and Control+Alt+F or Esc lead back.
    screenElement.focus();
  };
  const fullScreen = button(t.fullScreen, t.fullScreenTip, switchFullScreen, { class: 'secondary' });
  fullScreen.hidden = !fullScreenSupported(frame);
  // Requirement PLAY-9.
  const screenshot = button(t.screenshot, t.screenshotTip, () => void takeScreenshot().then((said) => (shotNote.textContent = said)), { class: 'secondary', id: 'machine-screenshot' });
  const shotNote = h('p', { role: 'status', class: 'hint shot-note' });
  saves.group.append(screenshot);
  // Requirement LIB-13: a game that does not start may want another machine.
  const tryOther = h('div', { class: 'try-other', id: 'machine-try-other' });
  let shownOthers = '';
  const refreshOthers = (): void => {
    const game = gameById(playingGame.get());
    const others = game === null ? [] : otherMachines(currentStatuses(), game.machine);
    const next = JSON.stringify([game?.id, others.map((status) => status.machine.id)]);
    tryOther.hidden = game === null || others.length === 0;
    if (next === shownOthers) return;
    shownOthers = next;
    setChildren(
      tryOther,
      ...(game === null || others.length === 0
        ? []
        : [
            h('p', { class: 'hint' }, t.tryOther(game.title)),
            h(
              'p',
              { class: 'buttons' },
              ...others.map((status) =>
                button(t.tryOn(status.machine.name), t.tryOnTip, () => void setGameMachine(game.id, status.machine.id).then(() => playGame(game.id)), { class: 'secondary' }),
              ),
            ),
          ]),
    );
  };
  const controls = h(
    'div',
    { class: 'buttons', role: 'group', 'aria-label': t.controlsLabel },
    start,
    pause,
    speedUp,
    reset,
    powerCycle,
    powerOff,
    quit,
    fullScreen,
  );

  const problem = h('div', { class: 'problem', role: 'alert', id: 'machine-problem' });
  const needs = h('div', { class: 'problem', id: 'machine-needs-rom' });
  const captured = h('p', { role: 'status', class: 'hint capture-note' });
  // Which disks are in the drives, always in sight below the picture. It is
  // also the answer to the shortcut that puts in the next disk.
  const swapNote = h('p', { role: 'status', class: 'hint swap-note' });
  let swapProblem = '';
  const refreshDiskNote = (): void => {
    const drives = machineStatus.get()?.drives ?? [];
    const held = driveSlots.get().flatMap((slot, drive) => (drives[drive]?.hasDisk === true && slot.name !== null ? [t.swapped(slot.name, drive)] : []));
    const text = [...(held.length > 0 ? held : [t.noDiskIn(0)]), swapProblem].join(' ').trim();
    // Only a change is written: the line is read out when it changes.
    if (swapNote.textContent !== text) swapNote.textContent = text;
  };

  // The lights and the speed.
  const powerLight = h('span', { class: 'light', id: 'machine-power' });
  const driveLights = [0, 1, 2, 3].map((drive) => h('span', { class: 'light', 'data-drive': String(drive) }));
  const speed = h('span', { id: 'machine-speed' });
  const dropped = h('span', { id: 'machine-dropped' });
  const sound = h('span', { id: 'machine-sound' });
  const statusRow = h(
    'p',
    { class: 'machine-status', role: 'group', 'aria-label': t.statusLabel, id: 'machine-status' },
    powerLight,
    ...driveLights,
    speed,
    dropped,
    sound,
  );

  const light = (element: HTMLElement, lit: 'on' | 'dim' | 'off', text: string): void => {
    if (element.dataset['lit'] === lit && element.dataset['text'] === text) return;
    element.dataset['lit'] = lit;
    element.dataset['text'] = text;
    setChildren(element, h('span', { class: 'lamp', 'aria-hidden': 'true' }), text);
  };

  const refreshLights = (): void => {
    const status = machineStatus.get();
    const on = status?.on === true;
    light(powerLight, !on ? 'off' : status.powerLed ? 'on' : 'dim', t.powerLight(!on ? 'off' : status.powerLed ? 'on' : 'dim'));
    for (const lights of [driveLights, fullLights]) {
      lights.forEach((element, index) => {
        const drive: DriveStatus | undefined = status?.drives[index];
        element.hidden = drive === undefined || !drive.connected;
        if (drive === undefined) return;
        const state = !drive.hasDisk && !drive.motor ? 'empty' : drive.motor ? 'busy' : 'idle';
        light(element, drive.motor ? 'on' : 'off', t.driveLight(index, state, drive.cylinder));
      });
    }
  };

  const refreshSpeed = (): void => {
    const state = machineState.get();
    const measured = speedState.get();
    statusRow.dataset['phase'] = state.phase;
    statusRow.dataset['frames'] = String(measured?.frames ?? 0);
    statusRow.dataset['dropped'] = String(measured?.droppedFrames ?? 0);
    statusRow.dataset['ahead'] = String(measured?.framesAhead ?? 0);
    statusRow.dataset['speed'] = measured?.sample == null ? '' : measured.sample.speedPercent.toFixed(1);
    statusRow.dataset['frameMs'] = measured?.sample == null ? '' : measured.sample.frameMs.toFixed(3);
    statusRow.dataset['frameMsMax'] = measured?.sample == null ? '' : measured.sample.frameMsMax.toFixed(3);
    if (state.phase === 'off' || state.phase === 'starting') speed.textContent = t.speedOff;
    else if (state.phase === 'paused') speed.textContent = t.speedPaused;
    else if (measured?.sample == null) speed.textContent = t.speedMeasuring;
    else {
      // Faster than it was set to run: it loads fast.
      const factor = speedFactor.get();
      speed.textContent = t.speed(Math.round(measured.sample.speedPercent), playSettings.get().fastLoading && measured.sample.speedPercent > FAST_PERCENT * factor, factor);
    }
    const lost = measured?.droppedFrames ?? 0;
    dropped.textContent = lost > 0 ? t.dropped(lost) : '';
    dropped.hidden = lost === 0;
  };

  const refreshSound = (): void => {
    const state = soundState.get();
    const report = soundReport.get();
    statusRow.dataset['sound'] = state.status;
    statusRow.dataset['soundReceived'] = String(report?.received ?? 0);
    statusRow.dataset['soundPlayed'] = String(report?.played ?? 0);
    if (state.status === 'unavailable') sound.textContent = t.sound.unavailable(state.reason);
    else if (state.status === 'waiting') sound.textContent = t.sound.waiting;
    else if (state.status === 'idle') sound.textContent = t.sound.idle;
    else sound.textContent = playSettings.get().muted ? t.sound.muted : t.sound.on;
  };

  const refresh = (): void => {
    const state = machineState.get();
    const core = coreState.get();
    const status = chosenStatus();
    const on = state.phase === 'running' || state.phase === 'paused';
    const rom = startRom(status, playSettings.get());

    start.disabled = state.phase !== 'off' || rom === null;
    start.textContent = state.phase === 'starting' ? t.starting : t.start;
    pause.disabled = !on;
    relabel(pause, state.phase === 'paused' ? t.resume : t.pause, state.phase === 'paused' ? t.resumeTip : t.pauseTip);
    speedUp.disabled = !on;
    reset.disabled = !on;
    powerCycle.disabled = !on;
    powerOff.disabled = !on;
    quit.disabled = !on;
    screenshot.disabled = !on;
    refreshOthers();

    statusRow.dataset['phase'] = state.phase;
    screenElement.dataset['phase'] = state.phase;
    if (state.phase === 'off') note.textContent = screenProblem ?? t.screenOff;
    else if (state.phase === 'starting') note.textContent = t.screenStarting;
    else if (state.phase === 'paused') note.textContent = state.pausedBy === 'hidden' ? t.screenPausedHidden : t.screenPaused;
    else note.textContent = '';
    note.hidden = note.textContent === '';

    // Why there is nothing to start, if so (requirement ROM-5).
    if (core.status === 'loading') setChildren(needs, h('p', {}, t.coreLoading));
    else if (core.status === 'failed') setChildren(needs, h('p', {}, t.coreMissing));
    else if (status !== null && rom === null && status.machine.available && state.phase === 'off') {
      setChildren(
        needs,
        h('p', {}, t.needsRom(status.machine.name, texts.machines.kickstart(status.machine.kickstart))),
        missingHint(status),
        h('p', {}, viewLink('roms', t.goToRoms)),
      );
    } else setChildren(needs);
    needs.hidden = needs.childElementCount === 0;

    const failure = state.problem;
    // PRD section 7.4: after an error the user is offered the last resume point.
    const crashedGame = state.crash === null ? null : gameById(lastOwner);
    const resume = crashedGame === null ? null : singleState(stateRecords.get(), crashedGame.id, 'resume');
    setChildren(
      problem,
      state.crash !== null ? h('p', {}, t.crashed(state.crash)) : null,
      crashedGame === null || resume === null
        ? null
        : h('p', {}, button(t.continueAfterCrash(crashedGame.title), t.continueAfterCrashTip, () => void continueGame(crashedGame.id), { id: 'machine-continue' })),
      failure === null
        ? null
        : h(
            'p',
            {},
            failure.kind === 'rom-gone'
              ? t.startProblem.romGone
              : failure.kind === 'refused'
                ? t.startProblem.refused(failure.message)
                : t.startProblem.failed(failure.reason),
          ),
    );
    problem.hidden = problem.childElementCount === 0;
    refreshSpeed();
  };

  // The game that was on, for the offer after an error: by then the session is over.
  let lastOwner: string | null = null;
  const noteOwner = (): void => {
    const phase = machineState.get().phase;
    if (phase !== 'running' && phase !== 'paused') return;
    lastOwner = playingGame.get() ?? driveSlots.get().find((slot) => slot.disk !== null)?.disk?.gameId ?? null;
  };
  playingGame.watch(noteOwner);
  playingGame.watch(refreshOthers);
  games.watch(refreshOthers);
  driveSlots.watch(noteOwner);
  driveSlots.watch(() => {
    swapProblem = '';
    refreshDiskNote();
  });
  machineStatus.watch(refreshDiskNote);
  stateRecords.watch(() => refresh());

  let size = '';
  machineState.watch((state) => {
    noteOwner();
    // A machine that starts says how large its picture is.
    const next = state.facts === null ? '' : `${state.facts.frameWidth}x${state.facts.frameHeight} ${state.facts.video}`;
    if (state.facts !== null && next !== size) picture?.setFrameSize(state.facts.frameWidth, state.facts.frameHeight, state.facts.video);
    if (state.phase === 'off' && size !== '') picture?.clear();
    size = state.phase === 'off' ? '' : next;
    refresh();
  });
  watchMachines(refresh);
  machineStatus.watch(refreshLights);
  speedState.watch(refreshSpeed);
  speedFactor.watch((factor) => {
    relabel(speedUp, t.speedUp(factor), t.speedUpTip);
    statusRow.dataset['speedFactor'] = String(factor);
    refreshSpeed();
  });
  soundState.watch(refreshSound);
  soundReport.watch(refreshSound);

  let lastScaling: Scaling | null = null;
  let lastStart = '';
  playSettings.watch((settings) => {
    if (settings.scaling !== lastScaling) picture?.setScaling(settings.scaling);
    lastScaling = settings.scaling;
    picture?.setBorder(settings.showBorder);
    setSoundVolume(settings.volume, settings.muted);
    refreshSound();
    const start = `${settings.preset} ${settings.kickstart ?? ''}`;
    if (start !== lastStart) refresh();
    lastStart = start;
  });

  const onFullScreenChange = (): void => {
    const full = isFullScreen(frame);
    relabel(fullScreen, full ? t.leaveFullScreen : t.fullScreen, full ? t.leaveFullScreenTip : t.fullScreenTip);
    frame.dataset['full'] = String(full);
    picture?.fit();
    overlay.onFullScreenChange();
  };
  const onShortcut = (action: Shortcut): void => {
    if (isMachineKey(action)) {
      sendMachineKey(action);
      return;
    }
    switch (action) {
      case 'release':
        // The focus goes to the control a keyboard user most likely wants
        // next. In full screen that is in the overlay.
        if (isFullScreen(frame) && !pause.disabled) overlay.toggleFocus();
        else (pause.disabled ? start : pause).focus();
        break;
      case 'overlay':
        overlay.toggleFocus();
        break;
      case 'key-strip':
        changePlaySettings({ keyStrip: !playSettings.get().keyStrip });
        break;
      case 'pause':
        if (machineState.get().phase === 'running') pauseMachine();
        else resumeMachine();
        break;
      case 'fullscreen':
        toggleFullScreen(frame);
        break;
      case 'joystick':
        changePlaySettings({ joystickKeys: !playSettings.get().joystickKeys });
        break;
      case 'mute':
        changePlaySettings({ muted: !playSettings.get().muted });
        break;
      case 'speed':
        cycleSpeed();
        break;
      case 'disk':
        // Requirement DISK-2: one keyboard shortcut swaps the disk.
        void insertNextDisk(0).then((name) => {
          const slot = driveSlots.get()[0];
          if (name !== null || slot === undefined || slot.busy) return;
          // Why nothing happened. With no game there is no disk either, and the line says so already.
          if (slot.problem !== null) swapProblem = t.readFailed(slot.problem);
          else if (gameForDrive(0) !== null) swapProblem = t.noOtherDisk;
          refreshDiskNote();
        });
        break;
      // Requirement SAVE-1: quick save and quick load by shortcut.
      case 'quick-save':
        void quickSave();
        break;
      case 'quick-load':
        void quickLoad();
        break;
      case 'undo-load':
        void undoLoad();
        break;
    }
  };
  const overlay = overlayView({ frame, stage, screen: screenElement, toggleFullScreen: switchFullScreen, onShortcut });
  attachInput({
    screen: screenElement,
    canvas,
    area: () => picture?.area ?? null,
    onShortcut,
    pad: { open: () => overlay.hasFocus(), command: (command) => overlay.padCommand(command) },
  });
  stage.append(overlay.element);
  frame.append(fullLightsRow, strip);

  document.addEventListener('fullscreenchange', onFullScreenChange);
  document.addEventListener('webkitfullscreenchange', onFullScreenChange);

  let hadKeyboard = false;
  capture.watch((state) => {
    screenElement.dataset['keyboard'] = String(state.keyboard);
    screenElement.dataset['mouse'] = String(state.mouse);
    if (state.mouse) captured.textContent = t.mouseCaptured;
    else if (state.keyboard) captured.textContent = t.keyboardCaptured;
    else captured.textContent = hadKeyboard ? t.keyboardReleased : '';
    hadKeyboard = hadKeyboard || state.keyboard;
  });

  const panel = section(
    t.screenHeading,
    problem,
    needs,
    controls,
    saves.group,
    saves.problem,
    frame,
    statusRow,
    saves.status,
    captured,
    swapNote,
    shotNote,
    tryOther,
    h('p', { class: 'hint', id: hintId }, t.keyboardHint),
    h('p', { class: 'hint' }, t.overlayHint),
    h('p', { class: 'hint' }, t.shortcutsHint),
    h('p', {}, viewLink('help', t.keyboardMapLink, 'keyboard', 'plain')),
  );
  panel.classList.add('machine-screen');

  // A game that was started in the library gets the keyboard when it runs.
  // Until then the focus is on the heading of this view, or nowhere.
  const takeKeyboard = (): void => {
    const view = panel.closest<HTMLElement>('.view');
    if (view === null || view.hidden) return;
    const active = document.activeElement;
    const free = active === null || active === document.body || active === view.querySelector('h1');
    if (takeKeyboardNow(free)) screenElement.focus();
  };
  machineState.watch(takeKeyboard);
  return {
    panel,
    onShow: () => {
      picture?.fit();
      // The router puts the focus on the heading right after this.
      queueMicrotask(takeKeyboard);
    },
  };
}

// ---------------------------------------------------------------------------
// The model

function modelPanel(): HTMLElement {
  const group = uniqueId('machine-model');
  const choices = h('div', { class: 'choices' });
  const kickstart = h('p', { class: 'model-kickstart' });
  const locked = h('p', { class: 'hint' }, t.modelLocked);
  const fields = machineFields({
    key: 'model',
    get: () => playSettings.get(),
    change: changePlaySettings,
    status: chosenStatus,
    locked: () => machineState.get().phase !== 'off',
  });
  const unavailable = h('p', { class: 'hint' });

  const refresh = (): void => {
    const core = coreState.get();
    const off = machineState.get().phase === 'off';
    const settings = playSettings.get();
    unavailable.textContent =
      core.status === 'ready' ? '' : core.status === 'loading' ? texts.machines.coreLoading : texts.machines.coreMissing;
    unavailable.hidden = core.status === 'ready';

    const statuses = currentStatuses();
    // The radio buttons are rebuilt only when the list itself changes.
    const signature = statuses.map((status) => `${status.machine.id}:${status.machine.available}`).join(',');
    if (choices.dataset['machines'] !== signature) {
      choices.dataset['machines'] = signature;
      setChildren(
        choices,
        ...statuses.map((status) => {
          const input = h('input', { type: 'radio', name: group, value: status.machine.id });
          input.addEventListener('change', () => {
            if (input.checked) changePlaySettings({ preset: status.machine.id });
          });
          return h(
            'label',
            { class: 'check choice', 'data-machine': status.machine.id, 'data-available': String(status.machine.available) },
            input,
            h(
              'span',
              {},
              h('strong', {}, status.machine.name),
              status.machine.available ? null : h('span', { class: 'unavailable' }, ` (${t.notAvailable})`),
              h('span', { class: 'hint' }, texts.machines.hardware[status.machine.id] ?? ''),
            ),
          );
        }),
      );
    }
    for (const input of choices.querySelectorAll('input')) {
      const status = statuses.find((candidate) => candidate.machine.id === input.value);
      input.checked = input.value === settings.preset;
      input.disabled = !off || status?.machine.available !== true;
    }
    const found = statuses.find((status) => status.machine.id === settings.preset);
    // With the Kickstart a start would use, which may be one the user chose.
    const chosen = found === undefined ? undefined : { ...found, using: startRom(found, settings) ?? found.using };
    const unknown = found === undefined ? undefined : chosenKickstart(found, settings.kickstart);
    if (chosen !== undefined && unknown?.role === 'unrecognised') setChildren(kickstart, ...unrecognisedLine(unknown.rom.name));
    else setChildren(kickstart, chosen === undefined ? null : statusLine(chosen), chosen === undefined ? null : missingHint(chosen));
    kickstart.hidden = chosen === undefined;

    fields.refresh();
    locked.hidden = off;
    const playing = gameById(playingGame.get());
    locked.textContent = playing === null ? t.modelLocked : t.modelLockedGame(playing.title);
  };
  watchMachines(refresh);
  machineState.watch(refresh);
  playSettings.watch(refresh);
  playingGame.watch(refresh);

  return section(
    t.modelHeading,
    unavailable,
    h('fieldset', { class: 'plain' }, h('legend', {}, t.modelLegend), choices),
    kickstart,
    fields.element,
    locked,
    h('p', { class: 'hint' }, t.checkRom),
    h('p', {}, viewLink('roms', t.goToRoms, undefined, 'plain')),
  );
}

// ---------------------------------------------------------------------------
// The disk drives

function insertReport(report: InsertReport | null, slot: DriveSlot, drive: number): HTMLElement[] {
  const parts: HTMLElement[] = [];
  if (slot.problem !== null) {
    parts.push(h('p', { class: 'problem' }, slot.problem === 'too-large' ? t.tooLarge(MAX_DISK_FILE) : t.readFailed(slot.problem)));
  }
  if (report === null) return parts;
  if (report.error === 'no-image') parts.push(h('p', { class: 'problem' }, t.noImage));
  else if (report.error === 'bad-changes') parts.push(h('p', { class: 'problem' }, t.badChanges));
  else if (report.error === 'out-of-memory') parts.push(h('p', { class: 'problem' }, t.noMemory));
  else if (report.error !== null) parts.push(h('p', { class: 'problem' }, t.noDrive));
  else if (report.inserted !== null) {
    parts.push(
      h(
        'p',
        {},
        report.packing === null || report.packing === 'plain'
          ? t.inserted(report.inserted, drive)
          : t.insertedFrom(report.inserted, report.packing, drive),
      ),
    );
  }
  if (report.images.length > 1) parts.push(h('p', {}, t.otherImages(report.images.slice(1).join(', '))));
  if (report.skipped.length > 0) {
    parts.push(
      h(
        'table',
        { class: 'report skipped' },
        h('caption', {}, `${t.skippedHeading} (${report.skipped.length})`),
        h('thead', {}, h('tr', {}, h('th', { scope: 'col' }, t.columnFile), h('th', { scope: 'col' }, t.columnReason))),
        h(
          'tbody',
          {},
          ...report.skipped.map((item) =>
            h('tr', {}, h('th', { scope: 'row', class: 'file-name' }, item.name), h('td', { class: 'detail' }, item.reason)),
          ),
        ),
      ),
    );
  }
  return parts;
}

/** The part of the view for one drive, and the function that puts a file into it. */
function driveBlock(drive: number): { element: HTMLElement; offer: (file: File) => void } {
  const disk = h('p', { class: 'drive-disk' });
  const game = h('p', { class: 'drive-game hint' });
  const note = h('p', { class: 'hint' });
  const unsaved = h('p', { class: 'unsaved', role: 'status' });
  const report = h('div', { class: 'drive-report', role: 'status' });
  const confirm = h('div', { class: 'problem drive-confirm', role: 'alert' });
  const announce = h('p', { role: 'status', class: 'hint drive-announce' });
  const swaps = h('div', { class: 'drive-swap' });

  const input = h('input', {
    type: 'file',
    accept: '.adf,.adz,.zip,.gz,.rp9',
    class: 'visually-hidden',
    'aria-label': t.insertNamed(drive),
    'aria-hidden': 'true',
    tabindex: '-1',
  });
  input.dataset['picker'] = `df${drive}`;

  const status = (): DriveStatus | undefined => machineStatus.get()?.drives[drive];
  const inDrive = (): string | null => driveSlots.get()[drive]?.disk?.diskId ?? null;

  const offer = (file: File): void => {
    announce.textContent = '';
    void insertFile(drive, file);
  };
  input.addEventListener('change', () => {
    const file = input.files?.[0];
    // Emptied so that choosing the same file again is noticed as a change.
    input.value = '';
    if (file !== undefined) offer(file);
  });

  const insert = button(t.insert, t.insertTip, () => input.click(), { 'aria-label': t.insertNamed(drive) });
  const eject = button(
    t.eject,
    t.ejectTip,
    () => {
      announce.textContent = '';
      // What the machine wrote goes into storage on the way out: nothing to ask.
      ejectDisk(drive);
    },
    { class: 'secondary', 'aria-label': t.ejectNamed(drive) },
  );
  const save = button(
    t.download,
    t.downloadTip,
    () => {
      const diskId = inDrive();
      if (diskId === null) return;
      void diskAsFile(diskId).then((file) => {
        if (file === null) {
          announce.textContent = t.downloadFailed;
          return;
        }
        download(file.name, file.data);
        announce.textContent = file.missing > 0 ? t.downloadedPartly(file.name, file.missing) : t.downloaded(file.name);
      });
    },
    { class: 'secondary', 'aria-label': t.downloadNamed(drive) },
  );
  const restore = button(
    t.restore,
    t.restoreTip,
    () => {
      const diskId = inDrive();
      const name = driveSlots.get()[drive]?.name ?? '';
      if (diskId === null) return;
      // A disk that was made here has no original: it can be emptied.
      const held = diskById(diskId)?.disk;
      const own = held?.blank === true;
      const words = texts.library;
      const close = (): void => {
        setChildren(confirm);
        confirm.hidden = true;
      };
      const yes = button(
        own ? words.emptyYes : t.restoreYes,
        own ? words.emptyYesTip : t.restoreYesTip,
        () => {
          close();
          insert.focus();
          void restoreOriginal(diskId).then(() => {
            announce.textContent = own ? words.emptied(name) : t.restored(name);
          });
        },
        { class: 'danger' },
      );
      const no = button(
        own ? words.emptyNo : t.restoreNo,
        own ? words.emptyNoTip : t.restoreNoTip,
        () => {
          close();
          restore.focus();
        },
        { class: 'secondary' },
      );
      setChildren(confirm, h('p', {}, own ? `${words.emptyConfirm(name, held.formatted !== undefined)} ${t.emptyRunning}` : t.restoreConfirm(name)), h('p', { class: 'buttons' }, no, yes));
      confirm.hidden = false;
      no.focus();
    },
    { class: 'secondary', 'aria-label': t.restoreNamed(drive) },
  );
  const protect = checkbox(t.writeProtected, (checked) => {
    const diskId = inDrive();
    if (diskId !== null) void setDiskProtected(diskId, checked);
  });
  protect.input.setAttribute('aria-label', t.writeProtectedNamed(drive));

  // A disk from the library (requirement ADV-2).
  const chooseId = uniqueId('drive-library');
  const choose = h('select', { id: chooseId });
  const fromLibrary = button(
    t.libraryInsert,
    t.libraryInsertTip,
    () => {
      announce.textContent = '';
      if (choose.value !== '') void insertGameDisk(drive, choose.value);
    },
    { class: 'secondary', 'aria-label': t.libraryInsertNamed(drive) },
  );
  choose.addEventListener('change', () => {
    fromLibrary.disabled = choose.value === '';
  });
  const libraryRow = h('p', { class: 'field drive-library' }, h('label', { for: chooseId }, t.libraryLabel(drive)), choose, fromLibrary);

  let shownChoices = '';
  const refreshChoices = (): void => {
    const all = [...games.get()].sort((a, b) => compareNames(a.title, b.title));
    const key = JSON.stringify(all.map((entry) => [entry.id, entry.title, entry.disks.map((item) => [item.id, item.name])]));
    if (key === shownChoices) return;
    shownChoices = key;
    const chosen = choose.value;
    setChildren(
      choose,
      h('option', { value: '' }, all.length === 0 ? t.libraryEmpty : t.libraryChoose),
      ...all.map((entry) => {
        const group = h('optgroup', {});
        group.label = entry.title;
        group.append(...entry.disks.map((item, index) => h('option', { value: item.id }, t.swap(index + 1, item.name))));
        return group;
      }),
    );
    choose.value = [...choose.options].some((option) => option.value === chosen) ? chosen : '';
    choose.disabled = all.length === 0;
    fromLibrary.disabled = choose.value === '';
  };

  let shownSwaps = '';
  /** The place of the swap button that was used last, until the buttons are made anew. */
  let usedSwap: number | null = null;
  /** The other disks of the game, each one click away (requirement DISK-2). */
  const refreshSwaps = (): void => {
    const set = gameForDrive(drive);
    const others = set === null ? [] : set.disks.filter((item) => item.id !== inDrive());
    const key = JSON.stringify([set?.id, set?.title, others.map((item) => [item.id, item.name]), set?.disks.length]);
    if (key === shownSwaps) return;
    shownSwaps = key;
    // A swap makes these buttons anew: the focus stays at the place it was
    // at, also where a click does not move the focus to a button.
    const active = swaps.contains(document.activeElement) ? [...swaps.querySelectorAll('button')].indexOf(document.activeElement as HTMLButtonElement) : -1;
    const focused = usedSwap ?? active;
    usedSwap = null;
    if (set === null || others.length === 0) {
      setChildren(swaps);
      swaps.hidden = true;
      if (focused >= 0) insert.focus();
      return;
    }
    const buttons = others.map((item, index) => {
      const place = diskPlace(set, item.id).place;
      const control = button(
        t.swap(place, item.name),
        t.swapTip,
        () => {
          announce.textContent = '';
          usedSwap = index;
          void insertGameDisk(drive, item.id).then((went) => {
            if (went) announce.textContent = t.swapped(item.name, drive);
            else usedSwap = null;
          });
        },
        { class: 'secondary', 'aria-label': t.swapNamed(place, item.name, drive) },
      );
      control.dataset['swap'] = String(place);
      return control;
    });
    setChildren(swaps, h('p', { class: 'hint' }, t.swapLabel(set.title)), h('p', { class: 'buttons' }, ...buttons));
    swaps.hidden = false;
    if (focused >= 0) (buttons[Math.min(focused, buttons.length - 1)] ?? insert).focus();
  };

  const refresh = (): void => {
    const slot = driveSlots.get()[drive];
    const now = status();
    const on = machineStatus.get()?.on === true;
    const hasDisk = now?.hasDisk === true;
    if (slot === undefined) return;
    const held = slot.disk === null ? null : diskById(slot.disk.diskId);

    element.dataset['disk'] = hasDisk ? (slot.name ?? '') : '';
    element.dataset['busy'] = String(slot.busy);
    disk.textContent = slot.busy ? t.reading : hasDisk ? t.driveHolds(slot.name ?? '?') : t.driveEmpty;
    if (hasDisk && held !== null) {
      const { place, of } = diskPlace(held.game, held.disk.id);
      game.textContent = t.driveGame(place, of, held.game.title);
    } else {
      game.textContent = '';
    }
    game.hidden = game.textContent === '';
    note.textContent = on && now?.connected !== true ? t.driveNotConnected : '';
    note.hidden = note.textContent === '';
    insert.disabled = slot.busy;
    eject.disabled = !hasDisk || slot.busy;
    save.disabled = !hasDisk || slot.busy;
    protect.input.disabled = !hasDisk;
    // The disk's own record where there is one: the machine's status follows it a moment later.
    protect.input.checked = held !== null ? held.disk.writeProtected : now?.writeProtected === true;
    libraryRow.hidden = false;

    // What is known about the writing: on its way, failed, or stored.
    const diskId = slot.disk?.diskId ?? null;
    const state = diskId === null ? undefined : storing.get().get(diskId);
    const summary = diskId === null ? undefined : changeSets.get().find((entry) => entry.diskId === diskId);
    const own = held?.disk.blank === true;
    const untouched = held !== null && onlyFormatted(held.disk, summary);
    const waiting = now?.unsaved === true || (state?.pending ?? 0) > 0;
    const failed = state?.problem ?? null;
    unsaved.textContent =
      failed !== null
        ? t.changesNotStored(failed)
        : waiting
          ? t.storingChanges
          : hasDisk && summary !== undefined
            ? own
              ? t.saveDiskStored
              : t.changesStored(summary.tracks, summary.bitCellTracks)
            : '';
    unsaved.hidden = unsaved.textContent === '';
    element.dataset['unsaved'] = String(waiting || failed !== null);
    element.dataset['changed'] = String(hasDisk && summary !== undefined && !untouched);
    restore.hidden = !(hasDisk && summary !== undefined) || untouched;
    relabel(restore, own ? texts.library.emptyDisk : t.restore, own ? texts.library.emptyDiskTip : t.restoreTip);
    restore.setAttribute('aria-label', own ? t.emptyNamed(drive) : t.restoreNamed(drive));
    restore.disabled = slot.busy;
    if (!hasDisk && !confirm.hidden) {
      setChildren(confirm);
      confirm.hidden = true;
    }
    refreshSwaps();
  };

  let shownReport: InsertReport | null | undefined;
  let shownProblem: string | null | undefined;
  const refreshReport = (): void => {
    const slot = driveSlots.get()[drive];
    if (slot === undefined || (slot.report === shownReport && slot.problem === shownProblem)) return;
    shownReport = slot.report;
    shownProblem = slot.problem;
    setChildren(report, ...insertReport(slot.report, slot, drive));
  };

  const element = h(
    'div',
    { class: 'drive', 'data-drive': String(drive) },
    h('h3', {}, t.driveName(drive)),
    disk,
    game,
    note,
    h('p', { class: 'buttons' }, insert, input, eject, save, restore),
    swaps,
    libraryRow,
    protect.row,
    unsaved,
    confirm,
    report,
    announce,
  );
  confirm.hidden = true;
  swaps.hidden = true;
  driveSlots.watch(() => {
    refresh();
    refreshReport();
  });
  machineStatus.watch(refresh);
  games.watch(() => {
    refreshChoices();
    refresh();
  });
  changeSets.watch(refresh);
  storing.watch(refresh);
  playingGame.watch(refresh);
  return { element, offer };
}

let offerToFirstDrive: ((file: File) => void) | null = null;

/** Puts a dropped file into DF0. */
export function offerDroppedDisk(file: File): void {
  offerToFirstDrive?.(file);
}

function drivesPanel(): HTMLElement {
  const blocks = [0, 1, 2, 3].map((drive) => driveBlock(drive));
  offerToFirstDrive = blocks[0]?.offer ?? null;
  const playing = h('p', { class: 'drive-playing' });

  // A drive after DF0 is shown when the user asked for it, and while a running machine has it.
  const refresh = (): void => {
    const wanted = driveCount(playSettings.get());
    blocks.forEach((block, drive) => {
      block.element.hidden = drive >= wanted && machineStatus.get()?.drives[drive]?.connected !== true && drive > 0;
    });
    const game = gameById(playingGame.get());
    playing.textContent = game === null ? '' : t.playing(game.title);
    playing.hidden = game === null;
  };
  playSettings.watch(refresh);
  machineStatus.watch(refresh);
  playingGame.watch(refresh);
  games.watch(refresh);

  return section(t.drivesHeading, h('p', {}, t.drivesIntro), playing, ...blocks.map((block) => block.element));
}

// ---------------------------------------------------------------------------
// Sound and controls

function settingsPanel(): HTMLElement {
  return section(t.settingsHeading, playControls().element);
}

// ---------------------------------------------------------------------------
// The setup as an entry of the library (requirement ADV-5)

function setupPanel(): HTMLElement {
  const id = uniqueId('setup-title');
  const title = h('input', { type: 'text', id, maxlength: '120', autocomplete: 'off' });
  const said = h('p', { class: 'hint', role: 'status' });
  const needsDisk = h('p', { class: 'hint' }, t.setupNeedsDisk);
  /** The title as proposed last: one the user typed stays. */
  let proposed = '';
  const save = button(t.setupSave, t.setupSaveTip, () => {
    if (title.value.trim() === '') {
      said.textContent = t.setupNoTitle;
      title.focus();
      return;
    }
    save.disabled = true;
    void saveSetup(title.value).then((saved) => {
      said.textContent = saved === null ? t.setupFailed : t.setupSaved(saved);
      const lost = document.activeElement === document.body;
      refresh();
      if (lost && !save.disabled) save.focus();
    });
  });
  title.addEventListener('keydown', (event) => {
    if (event.key === 'Enter' && !save.disabled) save.click();
  });
  const refresh = (): void => {
    const disk = driveSlots.get()[0]?.disk ?? null;
    const game = disk === null ? null : gameById(disk.gameId);
    save.disabled = game === null;
    needsDisk.hidden = game !== null;
    if (title.value !== proposed) return;
    proposed = game === null ? '' : t.setupName(game.title);
    title.value = proposed;
  };
  driveSlots.watch(refresh);
  games.watch(refresh);
  const panel = section(
    t.setupHeading,
    h('p', { class: 'hint' }, t.setupIntro),
    h('p', { class: 'field' }, h('label', { for: id }, t.setupTitle), title, save),
    needsDisk,
    said,
  );
  panel.id = 'machine-setup';
  return panel;
}

export function machineView(): View {
  const screen = screenPanel();
  const view = viewFrame('machine', t.heading, screen.panel, savesPanel(), modelPanel(), drivesPanel(), settingsPanel(), setupPanel());
  // A view that was hidden had no size: the picture is fitted when it comes into sight.
  view.onShow = screen.onShow;
  return view;
}
