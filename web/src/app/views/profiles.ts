// The Profiles view (requirement IN-12): the list of control profiles, and
// everything one of them says: what each part of a gamepad does, which keys
// are the joystick, and which keys stand for other keys of the Amiga. The
// ports only choose a profile (`play-fields.ts`).
//
// A change counts at once, like every setting of Ramona, also for a game that
// is on. The profiles that come with Ramona stay as they are: a copy of one
// can be changed. While this view is open, the part of a gamepad that is
// pressed is marked, so that it can be found.

import { rawCodes, type KeyInfo } from '../../core/machine-json.ts';
import {
  changeProfiles,
  cleanProfileName,
  controlProfiles,
  copyOf,
  defaultProfile,
  findProfile,
  freeName,
  isReady,
  MAX_PROFILE_NAME,
  MAX_PROFILES,
  nameTaken,
  PROFILE_KINDS,
  shownFamily,
  withDefault,
  withoutProfile,
  withProfile,
  type ControlProfile,
} from '../control-profiles.ts';
import { padControlName, profileName } from '../controls.ts';
import { button, h, setChildren, uniqueId } from '../dom.ts';
import { pressedControls } from '../gamepad.ts';
import { gamepads } from '../input.ts';
import { mappable } from '../key-map.ts';
import { RAW } from '../key-strip.ts';
import { isMac, keyName } from '../keyboard-layout.ts';
import { GROUP_ACTIONS, MOUSE_SPEEDS, PAD_BUTTONS, PAD_DIRECTIONS, PAD_GROUPS, READY_PROFILE_IDS, SWITCH_NAMES, type PadControl } from '../pad-bindings.ts';
import { playSettings } from '../play-settings.ts';
import { deviceIn, joystickKeysOf, PORTS, profileIn, usesGamepad, usesKeys } from '../ports.ts';
import { parseRoute } from '../router.ts';
import { coreState } from '../state.ts';
import { texts } from '../texts.ts';
import { checkbox, field, viewFrame, type View } from './common.ts';
import { joystickKeyFields } from './key-fields.ts';

const t = texts.profiles;
const setup = texts.setup;

const capital = (text: string): string => text.charAt(0).toUpperCase() + text.slice(1);
const option = (value: string, label: string): HTMLElement => h('option', { value }, label);

/** The keys of the Amiga in the order in which a game asks for them: function keys, then the large and the special ones, then the rest. */
function orderedKeys(keys: readonly KeyInfo[]): KeyInfo[] {
  const rank = (raw: number): number => (raw >= RAW.f1 && raw < RAW.f1 + 10 ? 0 : raw >= 0x40 ? 1 : 2);
  // Caps Lock changes its state with each press, so nothing can hold it.
  return keys.filter((key) => key.raw !== RAW.capsLock).sort((a, b) => rank(a.raw) - rank(b.raw) || a.raw - b.raw);
}

/** The list of what a button can do. The keys come with the emulation core. */
function buttonOptions(keys: readonly KeyInfo[]): HTMLElement[] {
  const group = (label: string, options: HTMLElement[]): HTMLElement => h('optgroup', { label }, ...options);
  return [
    option('none', setup.padAction.none),
    group(setup.padActionGroup.own, SWITCH_NAMES.map((name) => option(name, setup.switchName[name]))),
    group(setup.padActionGroup.mouse, (['mouse-left', 'mouse-right'] as const).map((name) => option(name, setup.padAction[name]))),
    group(setup.padActionGroup.keys, orderedKeys(keys).map((key) => option(`key-${key.raw}`, setup.padActionKey(key.legend)))),
    ...([1, 2] as const).map((port) => group(setup.padActionGroup[`port${port}`], SWITCH_NAMES.map((name) => option(`port${port}-${name}`, setup.padActionPort(setup.switchName[name], port))))),
  ];
}

function knownKeys(): readonly KeyInfo[] {
  const core = coreState.get();
  return core.status === 'ready' ? core.keys : [];
}

/** Everything about one profile. Built anew for another one. */
interface Editor {
  element: HTMLElement;
  refresh(): void;
  /** Marks the parts of the gamepad that are pressed. */
  mark(pressed: readonly PadControl[]): void;
}

export function profilesView(): View {
  const said = h('p', { class: 'hint profile-said', role: 'status' });
  /** The profile that is shown, and the one the user opened: without one, the view follows what is in use. */
  let chosen: string | null = null;
  let opened: string | null = null;
  let editor: Editor | null = null;

  /** Changes the profiles, and says so if the browser does not keep them. */
  const store = (change: Parameters<typeof changeProfiles>[0], text = ''): void => {
    const kept = changeProfiles(change);
    said.textContent = kept ? text : `${text} ${t.notStored}`.trim();
  };

  // -------------------------------------------------------------------------
  // The list

  const list = h('div', { class: 'profile-list' });
  const select = (id: string): void => {
    opened = id;
    said.textContent = '';
    draw();
  };
  const add = (from: ControlProfile, wanted: string): void => {
    const set = controlProfiles.get();
    if (set.own.length >= MAX_PROFILES) {
      said.textContent = t.full;
      return;
    }
    const profile = copyOf(from, freeName(set, wanted));
    opened = profile.id;
    store((now) => withProfile(now, profile), t.made(profile.name));
    draw();
    const name = editorPlace.querySelector<HTMLInputElement>('.profile-name');
    name?.focus();
    name?.select();
  };
  const create = button(t.create, t.createTip, () => add(defaultProfile({ own: [], defaults: { keyboard: 'standard', playstation: 'standard', other: 'standard' } }, 'other'), t.newName));

  /** Where a profile is in use now, in a few words. */
  const marks = (profile: ControlProfile): string[] => {
    const settings = playSettings.get();
    const set = controlProfiles.get();
    return [
      ...PORTS.filter((port) => {
        const device = deviceIn(settings, port);
        return (usesKeys(device) || usesGamepad(device)) && profileIn(settings, port) === profile.id;
      }).map((port) => t.inPort(port + 1)),
      ...PROFILE_KINDS.filter((kind) => set.defaults[kind] === profile.id).map((kind) => t.defaultMark[kind]),
    ];
  };
  let listed = '';
  const drawList = (): void => {
    const set = controlProfiles.get();
    const item = (profile: ControlProfile): { id: string; name: string; hint: string; marks: string[] } => ({
      id: profile.id,
      name: profileName(profile),
      hint: isReady(profile.id) ? setup.readyProfile[profile.id].hint : '',
      marks: marks(profile),
    });
    const own = set.own.map(item);
    const ready = READY_PROFILE_IDS.flatMap((id) => findProfile(set, id) ?? []).map(item);
    const next = JSON.stringify([own, ready, chosen]);
    if (next === listed) return;
    listed = next;
    const focused = document.activeElement instanceof HTMLElement && list.contains(document.activeElement) ? document.activeElement.dataset['profile'] : undefined;
    const entries = (items: typeof own): HTMLElement =>
      h(
        'ul',
        {},
        ...items.map((entry) => {
          const control = h(
            'button',
            { type: 'button', class: 'profile-item', title: t.openTip(entry.name) },
            h('strong', {}, entry.name),
            entry.hint === '' ? null : h('span', { class: 'hint' }, entry.hint),
            entry.marks.length === 0 ? null : h('span', { class: 'profile-marks' }, entry.marks.join(' · ')),
          );
          control.dataset['profile'] = entry.id;
          control.setAttribute('aria-pressed', String(entry.id === chosen));
          control.addEventListener('click', () => select(entry.id));
          return h('li', {}, control);
        }),
      );
    setChildren(
      list,
      h('h2', {}, t.own),
      own.length === 0 ? h('p', { class: 'hint' }, t.ownNone) : entries(own),
      h('p', { class: 'buttons' }, create),
      h('h2', {}, t.ready),
      entries(ready),
    );
    if (focused !== undefined) list.querySelector<HTMLElement>(`[data-profile="${focused}"]`)?.focus();
  };

  // -------------------------------------------------------------------------
  // The editor

  const editorPlace = h('div', { class: 'profile-editor' });

  const buildEditor = (id: string): Editor => {
    const fixed = isReady(id);
    const mac = isMac();
    const get = (): ControlProfile => findProfile(controlProfiles.get(), id) ?? defaultProfile(controlProfiles.get(), 'other');
    const change = (part: Partial<ControlProfile>): void => store((set) => withProfile(set, { ...get(), ...part }));
    const keyed = <T extends HTMLElement>(element: T, name: string): T => {
      element.dataset['key'] = `profile:${name}`;
      return element;
    };

    // Name, copy, delete.
    const heading = h('h2', { tabindex: '-1' });
    const name = h('input', { type: 'text', class: 'profile-name', maxlength: String(MAX_PROFILE_NAME), autocomplete: 'off' });
    const problem = h('p', { class: 'problem', role: 'alert', id: uniqueId('profile-problem'), hidden: true });
    name.setAttribute('aria-describedby', problem.id);
    name.addEventListener('input', () => {
      const wanted = cleanProfileName(name.value);
      const wrong = wanted === '' ? t.nameEmpty : nameTaken(controlProfiles.get(), wanted, id) ? t.nameTaken : null;
      problem.hidden = wrong === null;
      problem.textContent = wrong ?? '';
      if (wrong === null) {
        name.removeAttribute('aria-invalid');
        change({ name: wanted });
      } else name.setAttribute('aria-invalid', 'true');
    });
    name.addEventListener('blur', () => {
      // A name that cannot be is given up, for the one that is stored.
      name.value = get().name;
      name.removeAttribute('aria-invalid');
      problem.hidden = true;
    });
    const copy = button(fixed ? t.copyReady : t.copy, t.copyTip, () => add(get(), t.copyName(profileName(get()))), fixed ? {} : { class: 'secondary' });
    const question = h('div', { class: 'problem', role: 'alert' });
    const place = h('div', {});
    const remove = button(
      t.remove,
      t.removeTip,
      () => {
        const no = button(t.cancel, t.cancelTip, () => {
          place.replaceChildren();
          remove.focus();
        }, { class: 'secondary' });
        const yes = button(t.removeYes, t.removeYesTip, () => {
          const gone = get().name;
          opened = null;
          store((set) => withoutProfile(set, id), t.removed(gone));
          draw();
          create.focus();
        }, { class: 'secondary' });
        setChildren(question, h('p', {}, t.removeAsk(get().name)), h('p', { class: 'buttons' }, yes, no));
        place.replaceChildren(question);
        no.focus();
      },
      { class: 'secondary' },
    );

    // What it is the default for.
    const defaults = PROFILE_KINDS.map((kind) => {
      const box = checkbox(t.defaultFor[kind], (checked) => store((set) => withDefault(set, kind, checked ? id : 'standard')));
      return { kind, ...box };
    });

    // The gamepad.
    const assignment = (control: PadControl, options: HTMLElement[]) => {
      const choice = keyed(h('select', {}, ...options), control);
      choice.addEventListener('change', () => change({ bindings: { ...get().bindings, [control]: choice.value } }));
      const row = field(capital(control === 'mouse-speed' ? setup.padMouseSpeed : padControlName(control, gamepads.get())), choice);
      row.dataset['control'] = control;
      return { control, choice, row, label: row.querySelector('label') };
    };
    const groups = PAD_GROUPS.map((group) => ({
      group,
      whole: assignment(group, GROUP_ACTIONS.map((value) => option(value, setup.groupAction[value]))),
      parts: PAD_DIRECTIONS.map((direction) => assignment(`${group}-${direction}`, [])),
    }));
    const buttons = PAD_BUTTONS.map((number) => assignment(`b${number}`, []));
    const speed = assignment('mouse-speed', MOUSE_SPEEDS.map((value) => option(value, setup.padMouseSpeedOption[value])));
    const singles = [...groups.flatMap((entry) => entry.parts), ...buttons];
    const rows = [...groups.map((entry) => entry.whole), speed, ...singles];
    const gamepadPart = h(
      'fieldset',
      { disabled: fixed },
      h('legend', {}, t.gamepad),
      h('p', { class: 'hint' }, t.gamepadHint),
      h('div', { class: 'pad-buttons' }, ...groups.flatMap((entry) => [entry.whole.row, ...entry.parts.map((part) => part.row)]), speed.row),
      h('div', { class: 'pad-buttons' }, ...buttons.map((entry) => entry.row)),
    );

    // The joystick on the keyboard.
    const joystick = joystickKeyFields({ key: 'profile', get: () => get().keys, change: (part) => change({ keys: { ...get().keys, ...part } }) });
    const joystickPart = h('fieldset', { disabled: fixed }, h('legend', {}, t.joystick), h('p', { class: 'hint' }, t.joystickHint), joystick.element);

    // Keys that stand for other keys.
    const mapRows = h('div', { class: 'key-map' });
    const mapSaid = h('p', { class: 'hint', role: 'status' });
    let asking = false;
    const addKey = button('', t.mapAddTip, () => {
      asking = true;
      mapSaid.textContent = t.mapAsk;
      addKey.textContent = t.mapPress;
      // Not every browser gives the focus to a button that is clicked.
      addKey.focus();
    }, { class: 'secondary' });
    const stopAsking = (text: string): void => {
      asking = false;
      mapSaid.textContent = text;
      addKey.textContent = t.mapAdd;
    };
    addKey.textContent = t.mapAdd;
    addKey.addEventListener('keydown', (event) => {
      if (!asking || event.isComposing) return;
      event.preventDefault();
      event.stopPropagation();
      if (event.code === 'Escape') {
        stopAsking('');
        return;
      }
      const { keyMap, keys } = get();
      const key = keyName(event.code, mac);
      if (!mappable(event.code)) mapSaid.textContent = t.mapCannot;
      else if (event.code in joystickKeysOf(keys, mac)) mapSaid.textContent = setup.extraKeyTaken(key);
      else if (event.code in keyMap) mapSaid.textContent = t.mapThere(key);
      else {
        stopAsking(t.mapAdded(key));
        // It starts as the key it is, for the user to choose another one.
        change({ keyMap: { ...keyMap, [event.code]: rawCodes(knownKeys()).get(event.code) ?? null } });
        mapRows.querySelector<HTMLElement>(`[data-code="${event.code}"] select`)?.focus();
      }
    });
    addKey.addEventListener('blur', () => {
      if (asking) stopAsking('');
    });
    const mapPart = h(
      'fieldset',
      { disabled: fixed },
      h('legend', {}, t.map),
      h('p', { class: 'hint' }, t.mapHint),
      mapRows,
      h('p', { class: 'buttons' }, addKey),
      mapSaid,
    );
    let mapped = '';
    const drawMap = (keys: readonly KeyInfo[]): void => {
      const { keyMap } = get();
      const next = JSON.stringify([Object.keys(keyMap), keys.length]);
      if (next !== mapped) {
        mapped = next;
        const codes = Object.keys(keyMap);
        setChildren(
          mapRows,
          ...(codes.length === 0 ? [h('p', { class: 'hint' }, t.mapNone)] : []),
          ...codes.map((code) => {
            const key = keyName(code, mac);
            const choice = h('select', {}, option('none', setup.padAction.none), ...orderedKeys(keys).map((entry) => option(String(entry.raw), entry.legend)));
            choice.addEventListener('change', () => change({ keyMap: { ...get().keyMap, [code]: choice.value === 'none' ? null : Number(choice.value) } }));
            const row = field(t.mapKey(key), choice);
            row.dataset['code'] = code;
            row.append(
              button(t.mapRemove, t.mapRemoveTip(key), () => {
                const { [code]: _gone, ...rest } = get().keyMap;
                change({ keyMap: rest });
                mapSaid.textContent = t.mapRemoved(key);
                addKey.focus();
              }, { class: 'secondary', 'aria-label': t.mapRemoveNamed(key) }),
            );
            return row;
          }),
        );
      }
      for (const [code, raw] of Object.entries(keyMap)) {
        const choice = mapRows.querySelector<HTMLSelectElement>(`[data-code="${code}"] select`);
        if (choice !== null) choice.value = raw === null ? 'none' : String(raw);
      }
    };

    let keysShown: readonly KeyInfo[] | null = null;
    const refresh = (): void => {
      const profile = get();
      heading.textContent = profileName(profile);
      if (document.activeElement !== name) name.value = profile.name;
      const { defaults: now } = controlProfiles.get();
      for (const { kind, input } of defaults) {
        input.checked = now[kind] === id;
        // There is always a default: the standard one goes only when another takes its place.
        input.disabled = input.checked && id === 'standard';
      }
      const keys = knownKeys();
      if (keys !== keysShown) {
        keysShown = keys;
        for (const entry of singles) entry.choice.replaceChildren(...buttonOptions(keys));
      }
      for (const { control, choice, label } of rows) {
        choice.value = profile.bindings[control] ?? 'none';
        if (control === 'mouse-speed' || label === null) continue;
        // Named as the gamepads that are there name them (requirement IN-11).
        const text = capital(padControlName(control, gamepads.get()));
        if (label.textContent !== text) label.textContent = text;
      }
      for (const { group, parts } of groups) for (const part of parts) part.row.hidden = profile.bindings[group] !== 'each';
      speed.row.hidden = !PAD_GROUPS.some((group) => profile.bindings[group] === 'mouse');
      joystick.refresh();
      drawMap(keys);
    };
    refresh();
    return {
      element: h(
        'section',
        { class: 'panel' },
        heading,
        ...(fixed ? [h('p', {}, setup.readyProfile[id].hint), h('p', { class: 'hint' }, t.readyFixed)] : [field(t.name, name), problem]),
        h('p', { class: 'buttons' }, copy, fixed ? null : remove),
        place,
        h('fieldset', {}, h('legend', {}, t.defaults), h('p', { class: 'hint' }, t.defaultsHint), ...defaults.map((entry) => entry.row)),
        gamepadPart,
        joystickPart,
        mapPart,
      ),
      refresh,
      mark: (pressed) => {
        for (const { control, row } of rows) {
          const on = String(pressed.includes(control));
          if (row.dataset['pressed'] !== on) row.dataset['pressed'] = on;
        }
      },
    };
  };

  let built: string | null = null;
  const draw = (): void => {
    const set = controlProfiles.get();
    const settings = playSettings.get();
    // One that was deleted, perhaps in another window: the one in use is shown.
    chosen = [opened, settings.profile2, settings.profile1].find((id) => findProfile(set, id ?? null) !== null) ?? defaultProfile(set, gamepads.get().usable.length > 0 ? shownFamily(gamepads.get()) : 'keyboard').id;
    if (chosen !== built || editor === null) {
      built = chosen;
      editor = buildEditor(chosen);
      editorPlace.replaceChildren(editor.element);
    } else editor.refresh();
    drawList();
  };

  // -------------------------------------------------------------------------
  // Finding a part of the gamepad by pressing it

  const connected = h('p', { class: 'hint gamepad-note', role: 'status' });
  const view = viewFrame(
    'profiles',
    t.heading,
    h('p', {}, t.intro),
    connected,
    said,
    h('div', { class: 'profiles-layout' }, list, editorPlace),
  );
  let following = false;
  const follow = (): void => {
    if (following) return;
    following = true;
    const look = (): void => {
      if (view.element.hidden || gamepads.get().usable.length === 0) {
        following = false;
        editor?.mark([]);
        return;
      }
      editor?.mark([...navigator.getGamepads()].flatMap((pad) => (pad === null ? [] : pressedControls(pad))));
      requestAnimationFrame(look);
    };
    requestAnimationFrame(look);
  };

  controlProfiles.watch(draw);
  playSettings.watch(draw);
  coreState.watch(draw);
  gamepads.watch((found) => {
    connected.textContent = found.usable.length > 0 ? t.connected(found.usable) : t.notConnected;
    draw();
    if (!view.element.hidden) follow();
  });
  return {
    ...view,
    onShow: () => {
      const wanted = parseRoute(window.location.hash).anchor;
      if (wanted !== null && findProfile(controlProfiles.get(), wanted) !== null) opened = wanted;
      draw();
      follow();
    },
  };
}
