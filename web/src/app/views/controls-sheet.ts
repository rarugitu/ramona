// The "controls" panel of the overlay (requirement PLAY-8): how the current
// game is controlled, as `controls.ts` works it out from the active
// settings. It follows a change of the settings and a gamepad that comes or
// goes.

import { describePadMenu, describePorts, describeSpecialKeys, keysAreJoystick, type ControlRow } from '../controls.ts';
import { h, setChildren } from '../dom.ts';
import { pictureGame } from '../game-picture.ts';
import { gamepads } from '../input.ts';
import { isMac } from '../keyboard-layout.ts';
import { games } from '../library.ts';
import { playSettings } from '../play-settings.ts';
import { texts } from '../texts.ts';

const t = texts.controls;

function table(caption: string, rows: readonly ControlRow[]): HTMLElement {
  return h(
    'table',
    { class: 'report controls-table' },
    h('caption', {}, caption),
    h('thead', {}, h('tr', {}, h('th', { scope: 'col' }, t.does), h('th', { scope: 'col' }, t.with))),
    h('tbody', {}, ...rows.map((row) => h('tr', {}, h('th', { scope: 'row' }, row.does), h('td', {}, row.with)))),
  );
}

export function controlsSheet(): { element: HTMLElement; dispose: () => void } {
  const element = h('div', { class: 'controls-sheet' });
  const mac = isMac();
  let shown = '';
  const refresh = (): void => {
    const settings = playSettings.get();
    const ports = describePorts(settings, gamepads.get(), mac);
    const padMenu = describePadMenu(gamepads.get());
    // What the user wrote down about the game, such as what its keys do (requirement LIB-15).
    const note = pictureGame()?.note ?? '';
    const next = JSON.stringify([ports, padMenu, keysAreJoystick(settings), note]);
    if (next === shown) return;
    shown = next;
    setChildren(
      element,
      note === '' ? null : h('p', { class: 'game-own-note' }, note),
      h(
        'div',
        { class: 'controls-ports' },
        ...ports.map((port) => {
          const block = h(
            'div',
            { class: 'controls-port' },
            port.rows.length === 0 ? h('p', { class: 'controls-heading' }, port.heading) : table(port.heading, port.rows),
            port.note === null ? null : h('p', { class: 'hint' }, port.note),
          );
          block.dataset['port'] = String(port.port + 1);
          block.dataset['device'] = port.device;
          return block;
        }),
        padMenu === null ? null : h('div', { class: 'controls-port', 'data-port': 'gamepad' }, table(t.padMenuHeading, padMenu)),
        h(
          'div',
          { class: 'controls-port', 'data-port': 'keyboard' },
          table(t.keyboardHeading, describeSpecialKeys(mac)),
          h('p', { class: 'hint' }, keysAreJoystick(settings) ? t.keyboardJoystick : t.keyboardAll),
        ),
      ),
      h('p', { class: 'hint' }, t.change),
    );
  };
  const ends = [playSettings.watch(refresh), gamepads.watch(refresh), games.watch(refresh)];
  return { element, dispose: () => ends.forEach((end) => end()) };
}
