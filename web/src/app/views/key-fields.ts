// The keys of the joystick on the user's keyboard, as a control profile has
// them (requirements IN-4, IN-8 and IN-12): which layout, a layout of the
// user's own, one more key for "up" and the one of the second fire button.

import { button, h } from '../dom.ts';
import { assignable, assignKey, JOYSTICK_LAYOUTS, JOYSTICK_SWITCHES, type JoystickLayout, type JoystickSwitch } from '../joystick-layouts.ts';
import { isMac, keyName } from '../keyboard-layout.ts';
import { joystickKeysOf, type KeySettings } from '../ports.ts';
import { texts } from '../texts.ts';
import { field } from './common.ts';

const t = texts.setup;

/** Where the keys come from, and what is done with a change. */
export interface KeySource {
  /** Sets apart the controls of different sources: the focus finds them by this after a redraw. */
  key: string;
  get(): KeySettings;
  change(part: Partial<KeySettings>): void;
}

/** A key that goes with every layout: a button that asks for it, and one that takes it away. */
function extraKey(
  source: KeySource,
  keyed: <T extends HTMLElement>(element: T, name: string) => T,
  mac: boolean,
  does: 'up' | 'fire2',
  key: string,
  setting: 'joystickUpKey' | 'joystickFire2Key',
): { element: HTMLElement; refresh(): void } {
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

export function joystickKeyFields(source: KeySource): { element: HTMLElement; refresh(): void } {
  const keyed = <T extends HTMLElement>(element: T, name: string): T => {
    element.dataset['key'] = `${source.key}:${name}`;
    return element;
  };
  const mac = isMac();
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
  const element = h(
    'div',
    { class: 'joystick-keys' },
    field(t.layout, layout),
    custom,
    ...extraKeys.map((entry) => entry.element),
  );

  const refresh = (): void => {
    const settings = source.get();
    layout.value = settings.joystickLayout;
    custom.hidden = settings.joystickLayout !== 'custom';
    for (const entry of extraKeys) entry.refresh();
    for (const { name, control } of keys) {
      control.textContent =
        asking === name ? t.customPress(t.switchName[name]) : t.customKey(t.switchName[name], keyName(settings.joystickCustom[name], mac));
    }
  };
  refresh();
  return { element, refresh };
}
