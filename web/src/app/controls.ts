// How the current game is controlled (requirement PLAY-8), worked out from
// the active settings: what is in each controller port, which keys and
// buttons move it, and how the special keys of the Amiga are reached. Plain
// data without a browser interface, tested under Node; the overlay shows it.

import type { KeyInfo } from '../core/machine-json.ts';
import { chosenProfile, DEFAULT_PROFILES, defaultProfile, hasOwnControls, resolveControls, shownFamily, type ActiveControls, type ProfileSet } from './control-profiles.ts';
import { JOYSTICK, JOYSTICK_SWITCHES } from './joystick-layouts.ts';
import { keyName } from './keyboard-layout.ts';
import { PAD_BUTTON, type PadSummary } from './gamepad.ts';
import {
  activeControls,
  keyOfAction,
  PAD_BUTTONS,
  PAD_GROUPS,
  switchOfAction,
  type PadBindings,
  type PadControl,
  type PadGroup,
} from './pad-bindings.ts';
import { deviceIn, joystickKeysOf, keysPort, PORTS, usesGamepad, usesKeys, type KeySettings, type Port, type PortDevice } from './ports.ts';
import type { SessionSettings } from './session-settings.ts';
import { texts } from './texts.ts';

const t = texts.controls;

/** What a line of the panel says: what it does on the Amiga, and what the user does for it. */
export interface ControlRow {
  does: string;
  with: string;
}

export interface PortControls {
  port: Port;
  device: PortDevice;
  heading: string;
  rows: ControlRow[];
  /** Something to know about this port, such as that its gamepad is not connected. */
  note: string | null;
}

/** The keys that close exactly these switches. */
function keysClosing(settings: KeySettings, bits: number, mac: boolean): string[] {
  return Object.entries(joystickKeysOf(settings, mac)).flatMap(([code, closes]) => (closes === bits ? [keyName(code, mac)] : []));
}

const DIAGONALS = [JOYSTICK.up | JOYSTICK.left, JOYSTICK.up | JOYSTICK.right, JOYSTICK.down | JOYSTICK.left, JOYSTICK.down | JOYSTICK.right];

/** The names of the buttons of the standard layout: as a PlayStation controller has them, if every gamepad there is is one (requirement IN-11). */
export function padButtonNames(pads: Pick<PadSummary, 'playstation'>): readonly string[] {
  return pads.playstation ? t.padButtonPlayStation : t.padButton;
}

/** What a control of a gamepad is called: a button, or a direction of the directional pad or a stick. */
export function padControlName(control: PadControl, pads: Pick<PadSummary, 'playstation'>): string {
  const button = /^b(\d+)$/.exec(control)?.[1];
  if (button !== undefined) return padButtonNames(pads)[Number(button)] ?? '';
  const [group, direction] = control.split('-') as [PadGroup, 'up' | 'down' | 'left' | 'right' | undefined];
  return direction === undefined ? t.padGroup[group] : t.padGroupDirection(t.padGroup[group], direction);
}

/** The buttons, and the directions that count as buttons, whose action is one of those asked for, by their names. */
function padButtonsFor(bindings: PadBindings, pads: PadSummary, wanted: (action: string) => boolean): string[] {
  const single = activeControls(bindings).filter((control) => !PAD_GROUPS.includes(control as PadGroup) && control !== 'mouse-speed');
  // The buttons first: they are what most assignments are on.
  const order = [...PAD_BUTTONS.map((button): PadControl => `b${button}`), ...single.filter((control) => !/^b\d/.test(control))];
  return order.filter((control) => wanted(bindings[control] ?? 'none')).map((control) => padControlName(control, pads));
}

/** The directional pad and the sticks that do one of `actions` as a whole. */
function padGroupsFor(bindings: PadBindings, actions: readonly string[]): string[] {
  const names = PAD_GROUPS.filter((group) => actions.includes(bindings[group] ?? 'none')).map((group) => t.padGroup[group]);
  return names.length === 0 ? [] : [t.ofPad(names.join(t.or))];
}

/** What the gamepad that is there does: the first one, in the port it has. */
function mainBindings(active: ActiveControls, pads: PadSummary): PadBindings {
  const port = pads.ports[0];
  const place = port === 'both' ? active.takers[0] : (port ?? active.takers[0]);
  return (place === undefined ? active.loose : active.bindings[place])[shownFamily(pads)];
}

function joystickRows(settings: SessionSettings, active: ActiveControls, port: Port, device: PortDevice, pads: PadSummary, mac: boolean): ControlRow[] {
  const family = shownFamily(pads);
  const other: Port = port === 0 ? 1 : 0;
  // What the gamepad in this port does, and what one in the other port does for this one (requirement IN-13).
  const sources = [
    ...(active.forced === port ? [] : [{ bindings: active.bindings[port][family], own: true }]),
    ...(active.takers.includes(other) ? [{ bindings: active.bindings[other][family], own: false }] : []),
  ];
  const keys = usesKeys(device) && settings.joystickKeys;
  const pad = usesGamepad(device);
  const rows: ControlRow[] = [];
  const row = (does: string, ways: readonly string[]): void => {
    if (ways.length > 0) rows.push({ does, with: ways.join(t.or) });
  };
  if (pad) row(t.directions, sources.flatMap(({ bindings, own }) => padGroupsFor(bindings, [...(own ? ['joystick'] : []), port === 0 ? 'port1' : 'port2'])));
  for (const name of [...JOYSTICK_SWITCHES, 'fire2'] as const) {
    const ways = keys ? keysClosing(active.keys, JOYSTICK[name], mac) : [];
    if (pad) {
      for (const { bindings, own } of sources) {
        const closes = (action: string): boolean => {
          const found = switchOfAction(action);
          return found?.name === name && (found.port === null ? own : found.port === port);
        };
        ways.push(...padButtonsFor(bindings, pads, closes));
      }
    }
    row(texts.setup.switchName[name], ways);
  }
  if (keys) row(t.diagonals, DIAGONALS.flatMap((bits) => keysClosing(active.keys, bits, mac)));
  return rows;
}

/** The two ports, port 1 first. `pads` says which gamepads are connected. */
export function describePorts(settings: SessionSettings, pads: PadSummary, mac: boolean, profiles: ProfileSet = DEFAULT_PROFILES): PortControls[] {
  const active = resolveControls(settings, profiles, pads.families);
  const bindings = mainBindings(active, pads);
  return PORTS.map((port): PortControls => {
    const device = deviceIn(active.ports, port);
    const heading = t.portHeading(port + 1, t.device[device]);
    if (device === 'none') return { port, device, heading, rows: [], note: null };
    if (device === 'mouse') {
      // Requirement IN-10: a gamepad that is there moves the mouse and presses its buttons as well.
      const pad = pads.usable.length > 0;
      const [pointer, left, right] = t.mouse;
      const ways = [
        [pointer[1], ...(pad ? padGroupsFor(bindings, ['mouse']) : [])],
        [left[1], ...(pad ? padButtonsFor(bindings, pads, (action) => action === 'mouse-left') : [])],
        [right[1], ...(pad ? padButtonsFor(bindings, pads, (action) => action === 'mouse-right') : [])],
      ];
      return { port, device, heading, rows: t.mouse.map(([does], index) => ({ does, with: (ways[index] ?? []).join(t.or) })), note: t.mouseNote };
    }
    const playing = pads.usable.filter((_, index) => pads.ports[index] === port || pads.ports[index] === 'both');
    const profile = active.forced === port ? null : portProfileName(settings, profiles, port, pads);
    const notes = [
      profile === null ? null : t.profile(profile),
      usesKeys(device) && !settings.joystickKeys ? t.keysOff : null,
      usesGamepad(device) ? (playing.length > 0 ? t.padHere(playing) : t.padMissing) : null,
    ].filter((note) => note !== null);
    return { port, device, heading, rows: joystickRows(settings, active, port, device, pads, mac), note: notes.length === 0 ? null : notes.join(' ') };
  });
}

/** How a gamepad works the overlay (requirement IN-9), while one is connected; otherwise `null`. */
export function describePadMenu(pads: PadSummary): ControlRow[] | null {
  if (pads.usable.length === 0) return null;
  const names = padButtonNames(pads);
  const start = pads.playstation ? t.padStartPlayStation : t.padStart;
  return t.padMenu(start, names[PAD_BUTTON.lower] ?? '', names[PAD_BUTTON.right] ?? '').map(([does, how]) => ({ does, with: how }));
}

/** What a profile is called: Ramona's own by their texts, the user's by the name it was given. */
export function profileName(profile: { id: string; name: string }): string {
  return (texts.setup.readyProfile as Partial<Record<string, { name: string }>>)[profile.id]?.name ?? profile.name;
}

/** The profile where none is chosen, for what is played with now. */
export function automaticName(settings: SessionSettings, profiles: ProfileSet, pads: Pick<PadSummary, 'usable' | 'playstation'>): string {
  const name = profileName(defaultProfile(profiles, pads.usable.length > 0 ? shownFamily(pads) : 'keyboard'));
  return hasOwnControls(settings) ? t.profileOwnControls(name) : name;
}

/** The name of the profile that the joystick in a port has. */
export function portProfileName(settings: SessionSettings, profiles: ProfileSet, port: Port, pads: Pick<PadSummary, 'usable' | 'playstation'>): string {
  const chosen = chosenProfile(settings, profiles, port);
  return chosen === null ? automaticName(settings, profiles, pads) : profileName(chosen);
}

/** The keys of the user's keyboard that stand for another key of the Amiga (requirement IN-12). */
export function describeKeyMap(settings: SessionSettings, pads: PadSummary, profiles: ProfileSet, keys: readonly KeyInfo[], mac: boolean): ControlRow[] {
  const { keyMap } = resolveControls(settings, profiles, pads.families);
  return Object.entries(keyMap).map(([code, raw]) => ({ does: raw === null ? t.keyNothing : (keys.find((key) => key.raw === raw)?.legend ?? ''), with: keyName(code, mac) }));
}

/** The keys of the Amiga that a gamepad presses (requirement IN-7), while one is connected; otherwise `null`. */
export function describePadKeys(settings: SessionSettings, pads: PadSummary, profiles: ProfileSet, keys: readonly KeyInfo[]): ControlRow[] | null {
  if (pads.usable.length === 0) return null;
  const bindings = mainBindings(resolveControls(settings, profiles, pads.families), pads);
  const rows = keys.flatMap((key) => {
    const ways = padButtonsFor(bindings, pads, (action) => keyOfAction(action) === key.raw);
    return ways.length === 0 ? [] : [{ does: key.legend, with: ways.join(t.or) }];
  });
  return rows.length === 0 ? null : rows;
}

/** The keys of the Amiga that other keyboards do not have, or that the browser may keep for itself. */
export function describeSpecialKeys(mac: boolean): ControlRow[] {
  return t.special(mac).map(([does, how]) => ({ does, with: how }));
}

/** Whether keys of the user's keyboard are taken from the Amiga keyboard at the moment. */
export function keysAreJoystick(settings: SessionSettings, profiles: ProfileSet = DEFAULT_PROFILES, pads: Pick<PadSummary, 'families'> = { families: [] }): boolean {
  return settings.joystickKeys && keysPort(resolveControls(settings, profiles, pads.families).ports) !== null;
}
