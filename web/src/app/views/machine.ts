// The Machine view: the emulated computer itself. Its picture with power,
// pause and reset; the model and its Kickstart; the disk drives; sound and
// controls.
//
// The pieces that change often (the lights, the speed) are updated in
// place; nothing here is rebuilt while the machine runs, so the focus stays
// where the user put it.

import type { DriveStatus, InsertReport } from '../../core/machine-json.ts';
import { adfFileName } from '../../shared/format.ts';
import { button, h, setChildren, uniqueId } from '../dom.ts';
import {
  driveSlots,
  ejectDisk,
  exportDisk,
  insertDisk,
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
  setWriteProtected,
  speedState,
  startMachine,
  togglePause,
  type DriveSlot,
} from '../emulator.ts';
import { attachInput, capture } from '../input.ts';
import type { Shortcut } from '../input-map.ts';
import type { MachineStatus as RomStatus } from '../machines.ts';
import { changePlaySettings, playSettings, SCALINGS, type Scaling } from '../play-settings.ts';
import { fullScreenSupported, isFullScreen, Screen, toggleFullScreen } from '../screen.ts';
import { setSoundVolume, soundReport, soundState } from '../sound.ts';
import { coreState, knownRomTable, shownRoms, storedRoms } from '../state.ts';
import { texts } from '../texts.ts';
import { currentStatuses, missingHint, section, statusLine, viewFrame, viewLink, watchMachines, type View } from './common.ts';

const t = texts.machine;

/** The status of the preset the user has chosen, or `null` while the core is not loaded. */
function chosenStatus(): RomStatus | null {
  const statuses = currentStatuses();
  const chosen = playSettings.get().preset;
  return statuses.find((status) => status.machine.id === chosen) ?? null;
}

/** The checksum under which the ROM with a table identifier is stored, or `null`. */
function storedSha1(romId: string): string | null {
  return shownRoms(storedRoms.get(), knownRomTable()).find((rom) => rom.id === romId)?.sha1 ?? null;
}

/** A checkbox with its label, in a row that is large enough to touch. */
function checkbox(label: string, onChange: (checked: boolean) => void): { row: HTMLElement; input: HTMLInputElement } {
  const input = h('input', { type: 'checkbox' });
  input.addEventListener('change', () => onChange(input.checked));
  return { row: h('label', { class: 'check' }, input, h('span', {}, label)), input };
}

// ---------------------------------------------------------------------------
// The screen

function screenPanel(): { panel: HTMLElement; onShow: () => void } {
  const hintId = uniqueId('machine-hint');
  const canvas = h('canvas', { class: 'screen-picture', width: '736', height: '568' });
  const note = h('p', { class: 'screen-note' });
  const screenElement = h(
    'div',
    { class: 'screen', tabindex: '0', role: 'application', 'aria-label': t.screenLabel, 'aria-describedby': hintId },
    canvas,
    note,
  );
  const frame = h('div', { class: 'screen-frame' }, screenElement);

  let screen: Screen | null = null;
  let screenProblem: string | null = null;
  try {
    screen = new Screen(canvas, frame, recycleFrame);
  } catch (error) {
    screenProblem = error instanceof Error ? error.message : String(error);
  }
  const picture = screen;
  if (picture !== null) setFrameSink((buffer) => picture.push(buffer));

  // Controls. They stay in place and are switched off when they do not
  // apply, so that the focus never sits on something that vanished.
  const start = button(t.start, () => {
    const status = chosenStatus();
    if (status === null || status.using === null) return;
    // The ROM is found by the checksum it is stored under.
    const sha1 = storedSha1(status.using.id);
    if (sha1 === null) return;
    void startMachine(status.machine.id, sha1, playSettings.get().secondDrive ? 2 : 1);
    screenElement.focus();
  });
  const pause = button(t.pause, () => togglePause(), { class: 'secondary' });
  const reset = button(t.reset, () => resetMachine(), { class: 'secondary' });
  const powerCycle = button(t.powerCycle, () => powerCycleMachine(), { class: 'secondary' });
  const powerOff = button(t.powerOff, () => powerOffMachine(), { class: 'secondary' });
  const fullScreen = button(
    t.fullScreen,
    () => {
      toggleFullScreen(frame);
      // In full screen only the picture is there: the keyboard goes with it,
      // and Control+Alt+F or Esc lead back.
      screenElement.focus();
    },
    { class: 'secondary' },
  );
  fullScreen.hidden = !fullScreenSupported(frame);
  const controls = h(
    'div',
    { class: 'buttons', role: 'group', 'aria-label': t.controlsLabel },
    start,
    pause,
    reset,
    powerCycle,
    powerOff,
    fullScreen,
  );

  const problem = h('div', { class: 'problem', role: 'alert', id: 'machine-problem' });
  const needs = h('div', { class: 'problem', id: 'machine-needs-rom' });
  const captured = h('p', { role: 'status', class: 'hint capture-note' });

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
    driveLights.forEach((element, index) => {
      const drive: DriveStatus | undefined = status?.drives[index];
      element.hidden = drive === undefined || !drive.connected;
      if (drive === undefined) return;
      const state = !drive.hasDisk && !drive.motor ? 'empty' : drive.motor ? 'busy' : 'idle';
      light(element, drive.motor ? 'on' : 'off', t.driveLight(index, state, drive.cylinder));
    });
  };

  const refreshSpeed = (): void => {
    const state = machineState.get();
    const measured = speedState.get();
    statusRow.dataset['phase'] = state.phase;
    statusRow.dataset['frames'] = String(measured?.frames ?? 0);
    statusRow.dataset['dropped'] = String(measured?.droppedFrames ?? 0);
    statusRow.dataset['speed'] = measured?.sample == null ? '' : measured.sample.speedPercent.toFixed(1);
    statusRow.dataset['frameMs'] = measured?.sample == null ? '' : measured.sample.frameMs.toFixed(3);
    statusRow.dataset['frameMsMax'] = measured?.sample == null ? '' : measured.sample.frameMsMax.toFixed(3);
    if (state.phase === 'off' || state.phase === 'starting') speed.textContent = t.speedOff;
    else if (state.phase === 'paused') speed.textContent = t.speedPaused;
    else if (measured?.sample == null) speed.textContent = t.speedMeasuring;
    else speed.textContent = t.speed(Math.round(measured.sample.speedPercent));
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
    const ready = status !== null && status.using !== null && status.machine.available;

    start.disabled = state.phase !== 'off' || !ready;
    start.textContent = state.phase === 'starting' ? t.starting : t.start;
    pause.disabled = !on;
    pause.textContent = state.phase === 'paused' ? t.resume : t.pause;
    reset.disabled = !on;
    powerCycle.disabled = !on;
    powerOff.disabled = !on;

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
    else if (status !== null && status.using === null && status.machine.available && state.phase === 'off') {
      setChildren(
        needs,
        h('p', {}, t.needsRom(status.machine.name, texts.machines.kickstart(status.machine.kickstart))),
        missingHint(status),
        h('p', {}, viewLink('roms', t.goToRoms)),
      );
    } else setChildren(needs);
    needs.hidden = needs.childElementCount === 0;

    const failure = state.problem;
    setChildren(
      problem,
      state.crash !== null ? h('p', {}, t.crashed(state.crash)) : null,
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

  let size = '';
  machineState.watch((state) => {
    // A machine that starts says how large its picture is.
    const next = state.facts === null ? '' : `${state.facts.frameWidth}x${state.facts.frameHeight}`;
    if (state.facts !== null && next !== size) picture?.setFrameSize(state.facts.frameWidth, state.facts.frameHeight);
    if (state.phase === 'off' && size !== '') picture?.clear();
    size = state.phase === 'off' ? '' : next;
    refresh();
  });
  watchMachines(refresh);
  machineStatus.watch(refreshLights);
  speedState.watch(refreshSpeed);
  soundState.watch(refreshSound);
  soundReport.watch(refreshSound);

  let lastScaling: Scaling | null = null;
  let lastPreset = '';
  playSettings.watch((settings) => {
    if (settings.scaling !== lastScaling) picture?.setScaling(settings.scaling);
    lastScaling = settings.scaling;
    setSoundVolume(settings.volume, settings.muted);
    refreshSound();
    if (settings.preset !== lastPreset) refresh();
    lastPreset = settings.preset;
  });

  const onFullScreenChange = (): void => {
    const full = isFullScreen(frame);
    fullScreen.textContent = full ? t.leaveFullScreen : t.fullScreen;
    frame.dataset['full'] = String(full);
    picture?.fit();
  };
  document.addEventListener('fullscreenchange', onFullScreenChange);
  document.addEventListener('webkitfullscreenchange', onFullScreenChange);

  const onShortcut = (action: Shortcut): void => {
    switch (action) {
      case 'release':
        // The focus goes to the control a keyboard user most likely wants next.
        (pause.disabled ? start : pause).focus();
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
    }
  };
  attachInput({ screen: screenElement, canvas, onShortcut });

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
    frame,
    statusRow,
    captured,
    h('p', { class: 'hint', id: hintId }, t.keyboardHint),
    h('p', { class: 'hint' }, t.shortcutsHint),
  );
  panel.classList.add('machine-screen');
  return { panel, onShow: () => picture?.fit() };
}

// ---------------------------------------------------------------------------
// The model

function modelPanel(): HTMLElement {
  const group = uniqueId('machine-model');
  const choices = h('div', { class: 'choices' });
  const kickstart = h('p', { class: 'model-kickstart' });
  const locked = h('p', { class: 'hint' }, t.modelLocked);
  const second = checkbox(t.secondDrive, (checked) => changePlaySettings({ secondDrive: checked }));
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
    const chosen = statuses.find((status) => status.machine.id === settings.preset);
    setChildren(kickstart, chosen === undefined ? null : statusLine(chosen), chosen === undefined ? null : missingHint(chosen));
    kickstart.hidden = chosen === undefined;

    second.input.checked = settings.secondDrive;
    second.input.disabled = !off;
    locked.hidden = off;
  };
  watchMachines(refresh);
  machineState.watch(refresh);
  playSettings.watch(refresh);

  return section(
    t.modelHeading,
    unavailable,
    h('fieldset', { class: 'plain' }, h('legend', {}, t.modelLegend), choices),
    kickstart,
    second.row,
    locked,
    h('p', {}, viewLink('roms', t.goToRoms, undefined, 'plain')),
  );
}

// ---------------------------------------------------------------------------
// The disk drives

/** Hands bytes to the browser as a file to keep. */
function download(name: string, data: ArrayBuffer): void {
  const url = URL.createObjectURL(new Blob([data], { type: 'application/octet-stream' }));
  const link = h('a', { href: url, download: name, hidden: true });
  document.body.append(link);
  link.click();
  link.remove();
  // The browser has taken the address by now; the bytes need not stay.
  setTimeout(() => URL.revokeObjectURL(url), 60_000);
}

function insertReport(report: InsertReport | null, slot: DriveSlot, drive: number): HTMLElement[] {
  const parts: HTMLElement[] = [];
  if (slot.problem !== null) {
    parts.push(h('p', { class: 'problem' }, slot.problem === 'too-large' ? t.tooLarge(MAX_DISK_FILE) : t.readFailed(slot.problem)));
  }
  if (report === null) return parts;
  if (report.error === 'no-image') parts.push(h('p', { class: 'problem' }, t.noImage));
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
  const note = h('p', { class: 'hint' });
  const unsaved = h('p', { class: 'unsaved', role: 'status' });
  const report = h('div', { class: 'drive-report', role: 'status' });
  const confirm = h('div', { class: 'problem drive-confirm', role: 'alert' });
  const announce = h('p', { role: 'status', class: 'hint' });

  const input = h('input', {
    type: 'file',
    accept: '.adf,.adz,.zip,.gz',
    class: 'visually-hidden',
    'aria-label': t.insertNamed(drive),
    'aria-hidden': 'true',
    tabindex: '-1',
  });
  input.dataset['picker'] = `df${drive}`;

  const status = (): DriveStatus | undefined => machineStatus.get()?.drives[drive];
  const isUnsaved = (): boolean => status()?.unsaved === true;

  /** Asks before changes are thrown away, then does it. */
  const guarded = (yesLabel: string, action: () => void): void => {
    if (!isUnsaved()) {
      action();
      return;
    }
    const yes = button(
      yesLabel,
      () => {
        setChildren(confirm);
        confirm.hidden = true;
        action();
        insert.focus();
      },
      { class: 'danger' },
    );
    const no = button(
      t.confirmNo,
      () => {
        setChildren(confirm);
        confirm.hidden = true;
        insert.focus();
      },
      { class: 'secondary' },
    );
    setChildren(confirm, h('p', {}, t.confirmEject(drive)), h('p', { class: 'buttons' }, no, yes));
    confirm.hidden = false;
    no.focus();
  };

  const offer = (file: File): void => {
    announce.textContent = '';
    guarded(t.confirmReplaceYes, () => void insertDisk(drive, file));
  };
  input.addEventListener('change', () => {
    const file = input.files?.[0];
    // Emptied so that choosing the same file again is noticed as a change.
    input.value = '';
    if (file !== undefined) offer(file);
  });

  const insert = button(t.insert, () => input.click(), { 'aria-label': t.insertNamed(drive) });
  const eject = button(
    t.eject,
    () => {
      announce.textContent = '';
      guarded(t.confirmEjectYes, () => ejectDisk(drive));
    },
    { class: 'secondary', 'aria-label': t.ejectNamed(drive) },
  );
  const save = button(
    t.download,
    () => {
      void exportDisk(drive).then((exported) => {
        if (exported === null) {
          announce.textContent = t.downloadFailed;
          return;
        }
        const name = adfFileName(exported.report.name);
        download(name, exported.data);
        const missing = exported.report.nonStandard.length;
        announce.textContent = missing > 0 ? t.downloadedPartly(name, missing) : t.downloaded(name);
      });
    },
    { class: 'secondary', 'aria-label': t.downloadNamed(drive) },
  );
  const protect = checkbox(t.writeProtected, (checked) => setWriteProtected(drive, checked));
  protect.input.setAttribute('aria-label', t.writeProtectedNamed(drive));

  const refresh = (): void => {
    const slot = driveSlots.get()[drive];
    const now = status();
    const on = machineStatus.get()?.on === true;
    const hasDisk = now?.hasDisk === true;
    if (slot === undefined) return;

    element.dataset['disk'] = hasDisk ? (slot.name ?? '') : '';
    element.dataset['busy'] = String(slot.busy);
    disk.textContent = slot.busy ? t.reading : hasDisk ? t.driveHolds(slot.name ?? '?') : t.driveEmpty;
    note.textContent = on && now?.connected !== true ? t.driveNotConnected : '';
    note.hidden = note.textContent === '';
    insert.disabled = slot.busy;
    eject.disabled = !hasDisk || slot.busy;
    save.disabled = !hasDisk || slot.busy;
    protect.input.disabled = !hasDisk;
    protect.input.checked = now?.writeProtected === true;
    unsaved.textContent = now?.unsaved === true ? t.unsaved : now?.modified === true ? t.modified : '';
    element.dataset['unsaved'] = String(now?.unsaved === true);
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
    note,
    h('p', { class: 'buttons' }, insert, input, eject, save),
    protect.row,
    unsaved,
    confirm,
    report,
    announce,
  );
  confirm.hidden = true;
  driveSlots.watch(() => {
    refresh();
    refreshReport();
  });
  machineStatus.watch(refresh);
  return { element, offer };
}

let offerToFirstDrive: ((file: File) => void) | null = null;

/** Puts a dropped file into DF0. */
export function offerDroppedDisk(file: File): void {
  offerToFirstDrive?.(file);
}

function drivesPanel(): HTMLElement {
  const first = driveBlock(0);
  const second = driveBlock(1);
  offerToFirstDrive = first.offer;

  // DF1 is shown when the user asked for it, and while a running machine has it.
  const refresh = (): void => {
    const connected = machineStatus.get()?.drives[1]?.connected === true;
    second.element.hidden = !playSettings.get().secondDrive && !connected;
  };
  playSettings.watch(refresh);
  machineStatus.watch(refresh);

  return section(t.drivesHeading, h('p', {}, t.drivesIntro), first.element, second.element);
}

// ---------------------------------------------------------------------------
// Sound and controls

function settingsPanel(): HTMLElement {
  const volumeId = uniqueId('machine-volume');
  const volume = h('input', { type: 'range', id: volumeId, min: '0', max: '100', step: '1' });
  volume.addEventListener('input', () => changePlaySettings({ volume: Number(volume.value) / 100 }));
  const mute = checkbox(t.mute, (checked) => changePlaySettings({ muted: checked }));
  const joystick = checkbox(t.joystickKeys, (checked) => changePlaySettings({ joystickKeys: checked }));
  const hidden = checkbox(t.pauseWhenHidden, (checked) => changePlaySettings({ pauseWhenHidden: checked }));

  const scalingId = uniqueId('machine-scaling');
  const scaling = h(
    'select',
    { id: scalingId },
    ...SCALINGS.map((value) => h('option', { value }, t.scalingOption[value])),
  );
  scaling.addEventListener('change', () => changePlaySettings({ scaling: scaling.value as Scaling }));

  playSettings.watch((settings) => {
    const percent = String(Math.round(settings.volume * 100));
    if (volume.value !== percent) volume.value = percent;
    mute.input.checked = settings.muted;
    joystick.input.checked = settings.joystickKeys;
    hidden.input.checked = settings.pauseWhenHidden;
    scaling.value = settings.scaling;
  });

  return section(
    t.settingsHeading,
    h('p', { class: 'field' }, h('label', { for: volumeId }, t.volume), volume),
    mute.row,
    joystick.row,
    h('p', { class: 'hint' }, t.joystickHint),
    h('p', { class: 'field' }, h('label', { for: scalingId }, t.scaling), scaling),
    hidden.row,
  );
}

export function machineView(): View {
  const screen = screenPanel();
  const view = viewFrame('machine', t.heading, screen.panel, modelPanel(), drivesPanel(), settingsPanel());
  // A view that was hidden had no size: the picture is fitted when it comes into sight.
  view.onShow = screen.onShow;
  return view;
}
