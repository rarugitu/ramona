// The controls for what a machine is started and played with, used where
// these settings are shown: the Machine view, the overlay over the picture,
// and the details of a game in the library (requirements ADV-1, IN-7 and
// LIB-9).

import {
  changeProfiles,
  chosenProfile,
  controlProfiles,
  freeName,
  hasOwnControls,
  ownControlsAsProfile,
  resolveControls,
  shownFamily,
  withProfile,
} from '../control-profiles.ts';
import { automaticName, portProfileName } from '../controls.ts';
import { button, h, setChildren, uniqueId } from '../dom.ts';
import { gamepads } from '../input.ts';
import { isMac } from '../keyboard-layout.ts';
import { chosenKickstart, kickstartChoices, kickstartFor, type MachineStatus } from '../machines.ts';
import { READY_PROFILE_IDS } from '../pad-bindings.ts';
import { changePlaySettings, playSettings, SCALINGS, type Scaling } from '../play-settings.ts';
import { connect, connectProfile, DEFAULT_KEYS, deviceIn, keysPort, PORTS, profileIn, usesGamepad, usesKeys, type Port, type PortDevice } from '../ports.ts';
import type { SessionSettings } from '../session-settings.ts';
import { texts } from '../texts.ts';
import { checkbox, field, viewLink } from './common.ts';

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

/** Tells the fields that are on the page that the control profiles or the gamepads are others now. */
const PROFILES_CHANGED = 'ramona-profiles-changed';
const tellFields = (): void => document.querySelectorAll('.joystick-fields').forEach((element) => element.dispatchEvent(new Event(PROFILES_CHANGED)));
controlProfiles.watch(tellFields);
gamepads.watch(tellFields);

const isJoystick = (device: PortDevice): boolean => usesKeys(device) || usesGamepad(device);

/** The value of a port's list for the default profile. */
const AUTOMATIC = 'automatic';
/** What a joystick can be played with. */
const PLAYED_WITH: readonly PortDevice[] = ['joystick', 'keys', 'gamepad'];

/**
 * What is in the two controller ports (requirement IN-7): the mouse,
 * nothing, or a joystick with a control profile (IN-12) and what it is
 * played with. The profiles themselves are made on their own view
 * (`profiles.ts`). `links`: a link leads there.
 */
export function joystickFields(source: Omit<FieldSource, 'status' | 'locked'>, links = true): Fields {
  const keyed = <T extends HTMLElement>(element: T, name: string): T => {
    element.dataset['key'] = `${source.key}:${name}`;
    return element;
  };
  const mac = isMac();
  const portsHint = h('p', { class: 'hint' }, t.portsHint);
  const ports = PORTS.map((port) => {
    const select = keyed(h('select', {}), `port${port + 1}`);
    select.addEventListener('change', () => {
      const { value } = select;
      const now = source.get();
      source.change(value === 'mouse' || value === 'none' ? connect(now, port, value) : connectProfile(now, port, value === AUTOMATIC ? null : value));
      refresh();
    });
    const played = keyed(h('select', {}, ...PLAYED_WITH.map((value) => h('option', { value }, t.playedWith[value as 'joystick' | 'keys' | 'gamepad']))), `port${port + 1}-with`);
    played.addEventListener('change', () => {
      source.change(connect(source.get(), port, played.value as PortDevice));
      refresh();
    });
    return { port, select, row: field(t.portLabel(port + 1), select, portsHint), played, playedRow: field(t.playedWithLabel(port + 1), played) };
  });
  const forcedHint = h('p', { class: 'hint port-forced' });

  const on = checkbox('', (checked) => source.change({ joystickKeys: checked }));
  keyed(on.input, 'joystick');
  const label = on.row.querySelector('span');
  const onHint = h('p', { class: 'hint' }, texts.machine.joystickHint);

  // Keys and buttons that were changed before there were profiles.
  const earlier = (part: Partial<SessionSettings>): void => source.change({ ...DEFAULT_KEYS, padChanges: {}, ...part });
  const keep = keyed(
    button(t.ownControlsKeep, t.ownControlsKeepTip, () => {
      const settings = source.get();
      const set = controlProfiles.get();
      const profile = ownControlsAsProfile(settings, set, shownFamily(gamepads.get()), freeName(set, t.ownControlsName));
      changeProfiles((now) => withProfile(now, profile));
      const forPort = (port: Port): string | null => (chosenProfile(settings, set, port) === null && isJoystick(deviceIn(settings, port)) ? profile.id : profileIn(settings, port));
      earlier({ profile1: forPort(0), profile2: forPort(1) });
      ports[1]?.select.focus();
      refresh();
    }, { class: 'secondary' }),
    'own-keep',
  );
  const forget = keyed(
    button(t.ownControlsForget, t.ownControlsForgetTip, () => {
      earlier({});
      ports[1]?.select.focus();
      refresh();
    }, { class: 'secondary' }),
    'own-forget',
  );
  const own = h('div', { class: 'own-controls' }, h('p', { class: 'hint' }, t.ownControls), h('p', { class: 'buttons' }, keep, forget));
  const edit = links ? h('p', {}, viewLink('profiles', t.editProfiles, undefined, 'plain')) : h('p', { class: 'hint' }, t.editProfilesHint);

  let listed = '';
  const refresh = (): void => {
    const settings = source.get();
    const set = controlProfiles.get();
    const pads = gamepads.get();
    const active = resolveControls(settings, set, pads.families);
    const automatic = automaticName(settings, set, pads);
    const names = JSON.stringify([automatic, active.forced, set.own.map((profile) => [profile.id, profile.name])]);
    for (const { port, select, played, playedRow } of ports) {
      const forced = active.forced === port;
      if (names !== listed) {
        const option = (value: string, text: string): HTMLElement => h('option', { value }, text);
        select.replaceChildren(
          ...(forced ? [option('forced', t.portForced(port === 0 ? 2 : 1))] : []),
          option('mouse', t.portOption.mouse),
          option('none', t.portOption.none),
          h('optgroup', { label: t.portProfiles }, option(AUTOMATIC, t.profileAutomatic(automatic))),
          ...(set.own.length === 0 ? [] : [h('optgroup', { label: t.profileOwn }, ...set.own.map((profile) => option(profile.id, profile.name)))]),
          h('optgroup', { label: t.profileReady }, ...READY_PROFILE_IDS.map((id) => option(id, t.readyProfile[id].name))),
        );
      }
      const device = deviceIn(settings, port);
      select.value = forced ? 'forced' : isJoystick(device) ? (chosenProfile(settings, set, port)?.id ?? AUTOMATIC) : device;
      select.disabled = forced;
      played.value = device;
      playedRow.hidden = forced || !isJoystick(device);
    }
    listed = names;
    forcedHint.hidden = active.forced === null;
    if (active.forced !== null) {
      const from: Port = active.forced === 0 ? 1 : 0;
      forcedHint.textContent = t.portForcedHint(portProfileName(settings, set, from, pads), active.forced + 1);
    }
    const keysIn = keysPort(active.ports);
    on.row.hidden = keysIn === null;
    onHint.hidden = keysIn === null;
    on.input.checked = settings.joystickKeys;
    if (label !== null) label.textContent = t.joystickKeys(active.keys.joystickLayout, mac, (keysIn ?? 1) + 1);
    own.hidden = !hasOwnControls(settings) || !PORTS.some((port) => isJoystick(deviceIn(settings, port)) && chosenProfile(settings, set, port) === null);
  };
  refresh();
  const element = h('div', { class: 'joystick-fields' }, ...ports.flatMap((entry) => [entry.row, entry.playedRow]), portsHint, forcedHint, on.row, onHint, own, edit);
  element.addEventListener(PROFILES_CHANGED, refresh);
  return { element, refresh };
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
 * `links`: links to other views are of use here.
 */
export function playControls(links = true): { element: HTMLElement; dispose: () => void } {
  const m = texts.machine;
  const volume = h('input', { type: 'range', min: '0', max: '100', step: '1' });
  volume.addEventListener('input', () => changePlaySettings({ volume: Number(volume.value) / 100 }));
  const mute = checkbox(m.mute, (checked) => changePlaySettings({ muted: checked }));
  const source = { key: uniqueId('play'), get: () => playSettings.get(), change: changePlaySettings };
  const fast = fastLoadingField(source);
  const joystick = joystickFields(source, links);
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
      pads,
      field(m.scaling, scaling),
      border.row,
      strip.row,
      hidden.row,
    ),
    dispose: () => ends.forEach((end) => end()),
  };
}
