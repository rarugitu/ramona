// Keyboard and mouse of the user, connected to the emulated machine. The
// rules are in `input-map.ts`; this file listens to the page.
//
// # Who has the keyboard
//
// The machine has the keyboard while the screen element has the focus and
// the machine is on: by a click on the picture or by moving there with Tab.
// Every key the Amiga has is then the machine's, Tab included, and the
// browser does not act on it. The way out is one of Ramona's own shortcuts,
// Control+Alt+K or Control+Alt+O (the overlay), or a click anywhere else; the
// hint below the picture says so, with the names that the keys have on the
// user's keyboard, and it is tied to the screen element as its description. When the
// focus leaves, every key that is down in the machine is let go.
//
// # The mouse
//
// A click on the picture captures the pointer (Pointer Lock): its movement
// then goes to the mouse in its controller port (port 1 unless the user
// changed that: `ports.ts`), and its buttons are the mouse's buttons. Esc
// ends the capture, and so does losing the keyboard. That Esc is not sent to
// the machine: see `EscapeGuard`. Without a mouse in
// either port, the pointer stays with the page.
//
// # Gamepads
//
// Every gamepad the browser can lay out is a joystick (requirement IN-6,
// decision D42; the rules are in `gamepad.ts`), in port 2 together with the
// joystick keys unless the user changed that (IN-7). Gamepads have no events for their buttons: while one is
// connected and the machine runs, they are read once per picture of the
// browser, and not at all otherwise. Browsers tell a page about a gamepad
// only after one of its buttons was pressed while the page was in sight.

import { rawCodes } from '../core/machine-json.ts';
import { Observable } from './dom.ts';
import { machineState, sendJoystick, sendKey, sendMouseButtons, sendMouseMove } from './emulator.ts';
import { readPads, type PadSummary } from './gamepad.ts';
import { EscapeGuard, KeyboardInput, mouseButtonBits, mouseCounts, type AppShortcut, type KeyEffect, type MachineKey } from './input-map.ts';
import { functionKey, isModifier, RAW } from './key-strip.ts';
import { isMac } from './keyboard-layout.ts';
import { keyboardReset, noteKeyUp, pressKey, toggleSticky } from './machine-keys.ts';
import type { Area } from './picture-area.ts';
import { playSettings } from './play-settings.ts';
import { deviceIn, gamepadPorts, joystickKeysOf, keysPort, mousePort, PORTS, usesGamepad, usesKeys, type Port } from './ports.ts';
import { somethingFillsTheScreen } from './screen.ts';
import { prepareSound } from './sound.ts';
import { coreState } from './state.ts';

export interface Capture {
  /** The machine has the keyboard. */
  keyboard: boolean;
  /** The machine has the mouse. */
  mouse: boolean;
}

export const capture = new Observable<Capture>({ keyboard: false, mouse: false });

/** The gamepads that are connected. */
export const gamepads = new Observable<PadSummary>({ usable: [], ports: [], unknown: [] });

/** Carries out a shortcut that stands for a key of the machine. */
export function sendMachineKey(key: MachineKey): void {
  if (key === 'left-amiga') toggleSticky(RAW.leftAmiga);
  else if (key === 'right-amiga') toggleSticky(RAW.rightAmiga);
  else if (key === 'keyboard-reset') keyboardReset();
  else if (key === 'escape') pressKey(RAW.escape);
  else pressKey(key === 'help' ? RAW.help : functionKey(Number(key.slice(1))));
}

export function isMachineKey(action: AppShortcut | MachineKey): action is MachineKey {
  return action === 'escape' || action === 'help' || action === 'left-amiga' || action === 'right-amiga' || action === 'keyboard-reset' || /^f\d+$/.test(action);
}

export interface InputHost {
  /** The element that takes the focus for the machine. */
  screen: HTMLElement;
  canvas: HTMLCanvasElement;
  /** The part of the frame buffer that is shown now; `null` without a picture. */
  area(): Area | null;
  onShortcut(action: AppShortcut): void;
}

function machineIsOn(): boolean {
  const phase = machineState.get().phase;
  return phase === 'running' || phase === 'paused';
}

export function attachInput(host: InputHost): void {
  const { screen, canvas } = host;
  const mac = isMac();
  const escape = new EscapeGuard();
  let keyboard: KeyboardInput | null = null;

  // The joystick of a port is the joystick keys, a gamepad, or both together.
  let padBits: readonly [number, number] = [0, 0];
  const sentBits = [0, 0];
  const sendSticks = (): void => {
    const settings = playSettings.get();
    for (const port of PORTS) {
      const device = deviceIn(settings, port);
      const bits = (usesKeys(device) ? (keyboard?.stick ?? 0) : 0) | (usesGamepad(device) ? padBits[port] : 0);
      if (bits === sentBits[port]) continue;
      sentBits[port] = bits;
      sendJoystick(port, bits);
    }
  };
  /** The port the mouse is in, to let go of its buttons when it leaves. */
  let mouseIn: Port | null = mousePort(playSettings.get());

  const apply = (effects: readonly KeyEffect[]): void => {
    for (const effect of effects) {
      if (effect.type === 'key') {
        sendKey(effect.raw, effect.down);
        if (!effect.down && !isModifier(effect.raw)) noteKeyUp(effect.raw);
      } else if (effect.type === 'joystick') sendSticks();
      else if (isMachineKey(effect.action)) sendMachineKey(effect.action);
      else host.onShortcut(effect.action);
    }
  };
  readGamepads((bits) => {
    padBits = bits;
    sendSticks();
  });

  // The table of keys is the core's. Until it is there, no key is taken.
  coreState.watch((state) => {
    if (state.status !== 'ready' || keyboard !== null) return;
    keyboard = new KeyboardInput(rawCodes(state.keys), {
      joystickKeys: playSettings.get().joystickKeys && keysPort(playSettings.get()) !== null,
      layout: joystickKeysOf(playSettings.get(), mac),
      capsLockPerEvent: mac,
    });
  });
  playSettings.watch((settings) => {
    if (keyboard !== null) apply(keyboard.setJoystickKeys(settings.joystickKeys && keysPort(settings) !== null, joystickKeysOf(settings, mac)));
    const mouse = mousePort(settings);
    if (mouse !== mouseIn) {
      if (mouseIn !== null) sendMouseButtons(mouseIn, 0);
      mouseIn = mouse;
      if (mouse === null && document.pointerLockElement === canvas) document.exitPointerLock();
    }
    sendSticks();
  });

  screen.addEventListener('keydown', (event) => {
    if (keyboard === null || !machineIsOn()) return;
    if (event.code === 'Escape' && escape.keeps(locked() || somethingFillsTheScreen(), performance.now())) {
      // Left to the browser, which may leave full screen by it. The mouse
      // comes back in any case: one press is enough.
      event.stopPropagation();
      if (locked()) document.exitPointerLock();
      return;
    }
    const result = keyboard.down(event);
    if (!result.handled) return;
    event.preventDefault();
    event.stopPropagation();
    apply(result.effects);
  });
  screen.addEventListener('keyup', (event) => {
    if (keyboard === null || !machineIsOn()) return;
    const result = keyboard.up(event);
    if (!result.handled) return;
    event.preventDefault();
    event.stopPropagation();
    apply(result.effects);
  });

  const release = (): void => {
    if (keyboard !== null) apply(keyboard.releaseAll());
  };
  screen.addEventListener('focus', () => capture.set({ ...capture.get(), keyboard: machineIsOn() }));
  screen.addEventListener('blur', () => {
    release();
    if (locked()) document.exitPointerLock();
    capture.set({ ...capture.get(), keyboard: false });
  });
  // A machine that goes off lets go of the keyboard; one that comes on while
  // the screen has the focus takes it.
  machineState.watch(() => {
    // A machine that has just started knows of no switch that is closed.
    if (!machineIsOn()) sentBits.fill(0);
    const has = machineIsOn() && document.activeElement === screen;
    if (!has) release();
    if (capture.get().keyboard !== has) capture.set({ ...capture.get(), keyboard: has });
    if (!machineIsOn() && document.pointerLockElement === canvas) document.exitPointerLock();
  });

  // The mouse.
  const locked = (): boolean => document.pointerLockElement === canvas;
  canvas.addEventListener('click', () => {
    // Any click is also a chance to wake a sound output the browser held back.
    prepareSound();
    if (machineState.get().phase !== 'running' || locked() || mouseIn === null) return;
    if (typeof canvas.requestPointerLock !== 'function') return;
    try {
      // Newer browsers answer with a promise; a refusal is not an error worth showing.
      const answer: unknown = canvas.requestPointerLock();
      if (answer instanceof Promise) answer.catch(() => undefined);
    } catch {
      // Refused: the keyboard works all the same.
    }
  });
  document.addEventListener('pointerlockchange', () => {
    const has = locked();
    if (!has && mouseIn !== null) sendMouseButtons(mouseIn, 0);
    if (!has && capture.get().mouse) escape.left(performance.now());
    capture.set({ ...capture.get(), mouse: has });
  });
  for (const name of ['fullscreenchange', 'webkitfullscreenchange']) {
    document.addEventListener(name, () => {
      if (!somethingFillsTheScreen()) escape.left(performance.now());
    });
  }
  document.addEventListener('mousemove', (event) => {
    if (!locked() || mouseIn === null) return;
    const box = canvas.getBoundingClientRect();
    const area = host.area();
    if (area === null) return;
    const { dx, dy } = mouseCounts(event.movementX, event.movementY, box.width, box.height, area.height, area.width / 2);
    if (dx !== 0 || dy !== 0) sendMouseMove(mouseIn, dx, dy);
  });
  const buttons = (event: MouseEvent): void => {
    if (!locked() || mouseIn === null) return;
    event.preventDefault();
    sendMouseButtons(mouseIn, mouseButtonBits(event.buttons));
  };
  canvas.addEventListener('mousedown', buttons);
  // On the document: a button let go is reported wherever the pointer is.
  document.addEventListener('mouseup', buttons);
  // The right button is the Amiga's menu button, not the browser's.
  canvas.addEventListener('contextmenu', (event) => {
    if (locked()) event.preventDefault();
  });
}

/**
 * Follows the gamepads: says which are connected, and, while a machine runs,
 * hands over the joystick switches they close, once per picture of the
 * browser.
 */
function readGamepads(onBits: (bits: readonly [number, number]) => void): void {
  if (typeof navigator.getGamepads !== 'function') return;
  let scheduled = false;
  let connected = false;
  let owners: ReadonlyMap<number, Port> = new Map();

  const read = (): void => {
    let pads: readonly (Gamepad | null)[];
    try {
      pads = navigator.getGamepads();
    } catch {
      // Refused to this page: there are none.
      pads = [];
    }
    const settings = playSettings.get();
    const { bits, summary, owners: now } = readPads(pads, { ports: gamepadPorts(settings), actions: settings.padActions, before: owners });
    owners = now;
    connected = summary.usable.length > 0;
    if (JSON.stringify(summary) !== JSON.stringify(gamepads.get())) gamepads.set(summary);
    onBits(machineState.get().phase === 'running' ? bits : [0, 0]);
  };
  const follow = (): void => {
    if (scheduled || !connected || machineState.get().phase !== 'running') return;
    scheduled = true;
    requestAnimationFrame(() => {
      scheduled = false;
      read();
      follow();
    });
  };
  const look = (): void => {
    read();
    follow();
  };
  window.addEventListener('gamepadconnected', look);
  window.addEventListener('gamepaddisconnected', look);
  machineState.watch(look);
  // A change of the ports starts the handing out anew.
  let rules = '';
  playSettings.watch((settings) => {
    const next = gamepadPorts(settings).join();
    if (next === rules) return;
    rules = next;
    owners = new Map();
    look();
  });
}
