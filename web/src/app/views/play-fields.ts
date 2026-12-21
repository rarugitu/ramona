// The controls for what a machine is started and played with, used where
// these settings are shown: the Machine view, the overlay over the picture,
// and the details of a game in the library (requirements ADV-1, IN-4 and
// LIB-9).

import { gamepads } from '../input.ts';
import { padButtonNames } from '../controls.ts';
import { connect, deviceIn, gamepadPorts, joystickKeysOf, keysPort, mousePort, PAD_ACTIONS, PORT_DEVICES, PORTS, type PadAction, type PortDevice } from '../ports.ts';
import { button, h, setChildren, uniqueId } from '../dom.ts';
import { assignable, assignKey, JOYSTICK_LAYOUTS, JOYSTICK_SWITCHES, type JoystickLayout, type JoystickSwitch } from '../joystick-layouts.ts';
import { isMac, keyName } from '../keyboard-layout.ts';
import { chosenKickstart, kickstartChoices, kickstartFor, type MachineStatus } from '../machines.ts';
import { changePlaySettings, playSettings, SCALINGS, type Scaling } from '../play-settings.ts';
import type { SessionSettings } from '../session-settings.ts';
import { texts } from '../texts.ts';
import { checkbox } from './common.ts';

const t = texts.setup;

/** Where a set of fields gets its values, and what it does with a change. */
export interface FieldSource {
  /** Set apart the controls of different sources: the focus finds them by this after a redraw. */
  key: string;
  get(): SessionSettings;
  change(part: Partial<SessionSettings>): void;
  /** The machine these settings are for, or `null` while the machines are not known. */
  status(): MachineStatus | null;
  /** Nothing can be changed now, as a machine is on. */
  locked(): boolean;
}

export interface Fields {
  element: HTMLElement;
  /** Shows the values as they are now. */
  refresh(): void;
}

function field(label: string, control: HTMLElement, hint?: HTMLElement): HTMLElement {
  const id = uniqueId('field');
  control.id = id;
  if (hint !== undefined) {
    // Two fields may share a hint.
    if (hint.id === '') hint.id = `${id}-hint`;
    control.setAttribute('aria-describedby', hint.id);
  }
  return h('p', { class: 'field' }, h('label', { for: id }, label), control);
}

/** Fills a select with options, only when they differ from those it has. */
function setOptions(select: HTMLSelectElement, options: readonly { value: string; label: string }[], value: string): void {
  const signature = JSON.stringify(options);
  if (select.dataset['options'] !== signature) {
    select.dataset['options'] = signature;
    setChildren(select, ...options.map((option) => h('option', { value: option.value }, option.label)));
  }
  select.value = value;
}

/** Kickstart, memory, television standard and drives. */
export function machineFields(source: FieldSource): Fields {
  const keyed = <T extends HTMLElement>(element: T, name: string): T => {
    element.dataset['key'] = `${source.key}:${name}`;
    return element;
  };

  const kickstart = keyed(h('select', {}), 'kickstart');
  kickstart.addEventListener('change', () => source.change({ kickstart: kickstart.value === '' ? null : kickstart.value }));
  const kickstartHint = h('p', { class: 'hint' });

  // A size that is the preset's own is kept as "not chosen".
  const size = (name: 'chipMemory' | 'slowMemory', preset: 'defaultChipMemory' | 'defaultSlowMemory'): HTMLSelectElement => {
    const select = keyed(h('select', {}), name);
    select.addEventListener('change', () => {
      const bytes = Number(select.value);
      source.change({ [name]: bytes === source.status()?.machine.options?.[preset] ? null : bytes });
    });
    return select;
  };
  const chip = size('chipMemory', 'defaultChipMemory');
  const slow = size('slowMemory', 'defaultSlowMemory');

  const video = keyed(h('select', {}), 'video');
  video.addEventListener('change', () => source.change({ video: video.value === 'ntsc' ? 'ntsc' : 'pal' }));
  const videoHint = h('p', { class: 'hint' }, t.videoHint);

  const drives = (['secondDrive', 'thirdDrive', 'fourthDrive'] as const).map((name) => {
    const box = checkbox(t[name], (checked) => source.change({ [name]: checked }));
    keyed(box.input, name);
    return { name, ...box };
  });

  const element = h(
    'div',
    { class: 'setup-fields' },
    field(t.kickstart, kickstart, kickstartHint),
    kickstartHint,
    field(t.chipMemory, chip),
    field(t.slowMemory, slow),
    field(t.video, video, videoHint),
    videoHint,
    ...drives.map((drive) => drive.row),
  );

  const refresh = (): void => {
    const settings = source.get();
    const status = source.status();
    const options = status?.machine.options ?? null;
    const locked = source.locked();

    const choices = status === null ? [] : kickstartChoices(status);
    setOptions(
      kickstart,
      [
        { value: '', label: t.kickstartAutomatic(status?.using?.name ?? null) },
        ...choices.map((choice) => ({ value: choice.rom.id, label: t.kickstartRole[choice.role](choice.rom.name) })),
      ],
      status === null ? '' : (chosenKickstart(status, settings.kickstart)?.rom.id ?? ''),
    );
    kickstart.disabled = locked || choices.length === 0;
    kickstartHint.textContent = choices.length === 0 ? t.kickstartNone : t.kickstartHint;

    const sizes = (select: HTMLSelectElement, values: readonly number[], preset: number, chosen: number | null): void => {
      setOptions(
        select,
        values.map((bytes) => ({ value: String(bytes), label: t.memory(bytes, bytes === preset) })),
        String(chosen !== null && values.includes(chosen) ? chosen : preset),
      );
      select.disabled = locked || values.length < 2;
    };
    sizes(chip, options?.chipMemory ?? [], options?.defaultChipMemory ?? 0, settings.chipMemory);
    sizes(slow, options?.slowMemory ?? [], options?.defaultSlowMemory ?? 0, settings.slowMemory);

    const standards = options?.video ?? [];
    setOptions(video, standards.map((value) => ({ value, label: t.videoOption[value] })), settings.video);
    video.disabled = locked || standards.length < 2;

    const most = options?.maxDrives ?? 2;
    let before = true;
    drives.forEach((drive, index) => {
      drive.row.hidden = index + 2 > most;
      drive.input.checked = before && settings[drive.name];
      // The drives form a chain: each needs the one before it.
      drive.input.disabled = locked || !before;
      before = drive.input.checked;
    });
  };
  refresh();
  return { element, refresh };
}

/** "Ready, with Kickstart 1.3" is said elsewhere; this says which ROM a start would use. */
export function startRom(status: MachineStatus | null, settings: SessionSettings): ReturnType<typeof kickstartFor> {
  return status === null || !status.machine.available ? null : kickstartFor(status, settings.kickstart);
}

/** Which sources have the buttons of the gamepad open: a place that is drawn anew opens them again. */
const padOpen = new Set<string>();

/** A key that goes with every layout: a button that asks for it, and one that takes it away. */
function extraKey(
  source: Omit<FieldSource, 'status' | 'locked'>,
  keyed: <T extends HTMLElement>(element: T, name: string) => T,
  mac: boolean,
  does: 'up' | 'fire2',
  key: string,
  setting: 'joystickUpKey' | 'joystickFire2Key',
): Fields {
  const words = t.extraKey[does];
  const said = h('p', { class: 'hint', role: 'status' });
  let asking = false;
  const control = keyed(
    button(
      '',
      words.tip,
      () => {
        asking = true;
        said.textContent = t.customAsk(t.switchName[does]);
        control.focus();
        refresh();
      },
      { class: 'secondary' },
    ),
    key,
  );
  control.addEventListener('keydown', (event) => {
    if (!asking || event.isComposing) return;
    event.preventDefault();
    event.stopPropagation();
    if (event.code !== 'Escape' && !assignable(event.code)) return;
    if (event.code === 'Escape') said.textContent = '';
    else if (event.code in joystickKeysOf({ ...source.get(), [setting]: null }, mac)) {
      said.textContent = t.extraKeyTaken(keyName(event.code, mac));
      return;
    } else {
      said.textContent = t.customSet(words.name, keyName(event.code, mac));
      source.change({ [setting]: event.code });
    }
    asking = false;
    refresh();
  });
  control.addEventListener('keyup', (event) => {
    if (asking || (event.code === source.get()[setting] && said.textContent !== '')) event.preventDefault();
  });
  control.addEventListener('blur', () => {
    if (!asking) return;
    asking = false;
    said.textContent = '';
    refresh();
  });
  const remove = keyed(
    button(
      t.extraKeyRemove,
      words.removeTip,
      () => {
        control.focus();
        source.change({ [setting]: null });
        said.textContent = words.removed;
        refresh();
      },
      { class: 'secondary', 'aria-label': words.removeNamed },
    ),
    `${key}-remove`,
  );
  const refresh = (): void => {
    const code = source.get()[setting];
    control.textContent = asking ? t.customPress(words.name) : t.customKey(words.name, code === null ? t.extraKeyNone : keyName(code, mac));
    remove.hidden = code === null;
  };
  return { element: h('div', { class: 'joystick-custom' }, h('p', { class: 'buttons' }, control, remove), h('p', { class: 'hint' }, words.hint(mac)), said), refresh };
}

/**
 * What is in the two controller ports (requirement IN-7); the joystick
 * keys: on or off, which layout, a layout of the user's own, one more key
 * for "up" and the one of the second fire button; and what the buttons of a
 * gamepad do.
 */
export function joystickFields(source: Omit<FieldSource, 'status' | 'locked'>): Fields {
  const keyed = <T extends HTMLElement>(element: T, name: string): T => {
    element.dataset['key'] = `${source.key}:${name}`;
    return element;
  };
  const mac = isMac();
  const portsHint = h('p', { class: 'hint' }, t.portsHint);
  const ports = PORTS.map((port) => {
    const select = keyed(h('select', {}, ...PORT_DEVICES.map((value) => h('option', { value }, t.portOption[value]))), `port${port + 1}`);
    select.addEventListener('change', () => source.change(connect(source.get(), port, select.value as PortDevice)));
    return { port, select, row: field(t.portLabel(port + 1), select, portsHint) };
  });
  const on = checkbox('', (checked) => source.change({ joystickKeys: checked }));
  keyed(on.input, 'joystick');
  const label = on.row.querySelector('span');

  const layout = keyed(
    h('select', {}, ...JOYSTICK_LAYOUTS.map((value) => h('option', { value }, t.layoutOption(value, mac)))),
    'layout',
  );
  layout.addEventListener('change', () => source.change({ joystickLayout: layout.value as JoystickLayout }));

  // Keys of the user's own: press the button, then the key.
  const said = h('p', { class: 'hint', role: 'status' });
  let asking: JoystickSwitch | null = null;
  const keys = JOYSTICK_SWITCHES.map((name) => {
    const control = keyed(
      button(
        '',
        t.customKeyTip(t.switchName[name]),
        () => {
          asking = name;
          said.textContent = t.customAsk(t.switchName[name]);
          // Not every browser gives the focus to a button that is clicked.
          control.focus();
          refresh();
        },
        { class: 'secondary' },
      ),
      `custom-${name}`,
    );
    control.addEventListener('keydown', (event) => {
      if (asking !== name || event.isComposing) return;
      event.preventDefault();
      event.stopPropagation();
      if (event.code === 'Escape') {
        asking = null;
        said.textContent = '';
        refresh();
        return;
      }
      if (!assignable(event.code)) return;
      asking = null;
      said.textContent = t.customSet(t.switchName[name], keyName(event.code, mac));
      const custom = assignKey(source.get().joystickCustom, name, event.code);
      source.change({ joystickCustom: custom });
      refresh();
    });
    // Letting go of the key that was just assigned must not press the button again.
    control.addEventListener('keyup', (event) => {
      if (event.code === source.get().joystickCustom[name] && said.textContent !== '') event.preventDefault();
    });
    control.addEventListener('blur', () => {
      if (asking !== name) return;
      asking = null;
      said.textContent = '';
      refresh();
    });
    return { name, control };
  });
  const custom = h(
    'div',
    { class: 'joystick-custom' },
    h('p', { class: 'hint' }, t.customHint),
    h('p', { class: 'buttons' }, ...keys.map((entry) => entry.control)),
    said,
  );

  // Keys beside the layout, with any layout: one more for "up", and the one of the second fire button.
  const extraKeys = [extraKey(source, keyed, mac, 'up', 'up-key', 'joystickUpKey'), extraKey(source, keyed, mac, 'fire2', 'fire2-key', 'joystickFire2Key')];
  const keyFields = h(
    'div',
    {},
    on.row,
    field(t.layout, layout),
    custom,
    ...extraKeys.map((entry) => entry.element),
  );

  // The buttons of a gamepad, named as the gamepads that are there name them (requirement IN-11).
  const buttonName = (index: number): string => {
    const name = padButtonNames(gamepads.get())[index] ?? '';
    return name.charAt(0).toUpperCase() + name.slice(1);
  };
  const padButtons = source.get().padActions.map((_, index) => {
    const select = keyed(h('select', {}, ...PAD_ACTIONS.map((value) => h('option', { value }, t.padAction[value]))), `pad${index}`);
    select.addEventListener('change', () => source.change({ padActions: source.get().padActions.map((action, place) => (place === index ? (select.value as PadAction) : action)) }));
    const row = field(buttonName(index), select);
    return { select, row, label: row.querySelector('label') };
  });
  // Requirement IN-10: the right stick is the mouse.
  const stickMouse = checkbox(t.padMouse, (checked) => source.change({ padMouse: checked }));
  keyed(stickMouse.input, 'pad-mouse');
  const stickHint = h('p', { class: 'hint', id: uniqueId('pad-mouse') }, t.padMouseHint);
  stickMouse.input.setAttribute('aria-describedby', stickHint.id);
  const padFields = h(
    'details',
    { class: 'pad-fields' },
    keyed(h('summary', {}, t.padSummary), 'pad'),
    h('p', { class: 'hint' }, t.padHint),
    h('div', { class: 'pad-buttons' }, ...padButtons.map((entry) => entry.row)),
    stickMouse.row,
    stickHint,
  );
  padFields.open = padOpen.has(source.key);
  padFields.addEventListener('toggle', () => {
    // A place that was drawn anew is gone from the page: what it says about itself counts no more.
    if (!padFields.isConnected) return;
    if (padFields.open) padOpen.add(source.key);
    else padOpen.delete(source.key);
  });

  const refresh = (): void => {
    const settings = source.get();
    for (const { port, select } of ports) select.value = deviceIn(settings, port);
    const keysIn = keysPort(settings);
    keyFields.hidden = keysIn === null;
    // A gamepad is of use with a port that takes one, or with the mouse.
    padFields.hidden = gamepadPorts(settings).length === 0 && mousePort(settings) === null;
    padButtons.forEach(({ select, label }, index) => {
      select.value = settings.padActions[index] ?? 'none';
      const name = buttonName(index);
      if (label !== null && label.textContent !== name) label.textContent = name;
    });
    stickMouse.input.checked = settings.padMouse;
    on.input.checked = settings.joystickKeys;
    if (label !== null) label.textContent = t.joystickKeys(settings.joystickLayout, mac, (keysIn ?? 1) + 1);
    layout.value = settings.joystickLayout;
    custom.hidden = settings.joystickLayout !== 'custom';
    for (const entry of extraKeys) entry.refresh();
    for (const { name, control } of keys) {
      control.textContent =
        asking === name ? t.customPress(t.switchName[name]) : t.customKey(t.switchName[name], keyName(settings.joystickCustom[name], mac));
    }
  };
  refresh();
  return { element: h('div', { class: 'joystick-fields' }, ...ports.map((entry) => entry.row), portsHint, keyFields, padFields), refresh };
}

/** Fast loading (requirement DISK-5): for the settings of a session, and for a game. */
export function fastLoadingField(source: Omit<FieldSource, 'status' | 'locked'>): Fields {
  const box = checkbox(t.fastLoading, (checked) => source.change({ fastLoading: checked }));
  box.input.dataset['key'] = `${source.key}:fast-loading`;
  const hint = h('p', { class: 'hint', id: uniqueId('fast-loading') }, t.fastLoadingHint);
  box.input.setAttribute('aria-describedby', hint.id);
  const refresh = (): void => {
    box.input.checked = source.get().fastLoading;
  };
  refresh();
  return { element: h('div', { class: 'fast-loading' }, box.row, hint), refresh };
}

/**
 * Sound, loading, joystick and picture: the play settings that can be changed while a
 * machine runs. `dispose` ends the updates, for a place that comes and goes.
 */
export function playControls(): { element: HTMLElement; dispose: () => void } {
  const m = texts.machine;
  const volume = h('input', { type: 'range', min: '0', max: '100', step: '1' });
  volume.addEventListener('input', () => changePlaySettings({ volume: Number(volume.value) / 100 }));
  const mute = checkbox(m.mute, (checked) => changePlaySettings({ muted: checked }));
  const source = { key: uniqueId('play'), get: () => playSettings.get(), change: changePlaySettings };
  const fast = fastLoadingField(source);
  const joystick = joystickFields(source);
  const pads = h('p', { class: 'hint gamepad-note', role: 'status' });
  const scaling = h('select', {}, ...SCALINGS.map((value) => h('option', { value }, m.scalingOption[value])));
  scaling.addEventListener('change', () => changePlaySettings({ scaling: scaling.value as Scaling }));
  const border = checkbox(m.showBorder, (checked) => changePlaySettings({ showBorder: checked }));
  const strip = checkbox(m.keyStrip, (checked) => changePlaySettings({ keyStrip: checked }));
  const hidden = checkbox(m.pauseWhenHidden, (checked) => changePlaySettings({ pauseWhenHidden: checked }));

  const ends = [
    playSettings.watch((settings) => {
      const percent = String(Math.round(settings.volume * 100));
      if (volume.value !== percent) volume.value = percent;
      mute.input.checked = settings.muted;
      fast.refresh();
      joystick.refresh();
      scaling.value = settings.scaling;
      border.input.checked = settings.showBorder;
      strip.input.checked = settings.keyStrip;
      hidden.input.checked = settings.pauseWhenHidden;
    }),
    gamepads.watch((found) => {
      pads.textContent = t.gamepads(found.usable, found.ports, found.unknown);
      pads.dataset['connected'] = String(found.usable.length);
      // The names of the buttons follow the gamepads.
      joystick.refresh();
    }),
  ];
  return {
    element: h(
      'div',
      { class: 'play-controls' },
      field(m.volume, volume),
      mute.row,
      fast.element,
      joystick.element,
      h('p', { class: 'hint' }, m.joystickHint),
      pads,
      field(m.scaling, scaling),
      border.row,
      strip.row,
      hidden.row,
    ),
    dispose: () => ends.forEach((end) => end()),
  };
}
