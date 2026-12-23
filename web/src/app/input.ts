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
// joystick keys unless the user changed that (IN-7). Its right stick and its
// triggers are the mouse as well (IN-10), and what each control does comes
// from a control profile (IN-12), which can also put keys of the Amiga
// keyboard on it. Its start button opens the overlay, which it then works instead of the machine (IN-9). Gamepads have
// no events for their buttons: while one is connected and the machine is on,
// they are read once per picture of the browser, and not at all otherwise.
// Browsers tell a page about a gamepad only after one of its buttons was
// pressed while the page was in sight.

import { rawCodes } from '../core/machine-json.ts';
import { controlProfiles, resolveControls, type ActiveControls } from './control-profiles.ts';
import { Observable } from './dom.ts';
import { machineState, sendJoystick, sendKey, sendMouseButtons, sendMouseMove } from './emulator.ts';
import { PadMenu, readPads, stickMouseCounts, type PadCommand, type PadsOutput, type PadSummary } from './gamepad.ts';
import { altGr, EscapeGuard, KeyboardInput, mouseButtonBits, mouseCounts, type AppShortcut, type KeyEffect, type MachineKey } from './input-map.ts';
import { mappedCodes } from './key-map.ts';
import { functionKey, isModifier, RAW } from './key-strip.ts';
import { isMac } from './keyboard-layout.ts';
import { keyboardReset, noteKeyUp, pressKey, toggleSticky } from './machine-keys.ts';
import type { Area } from './picture-area.ts';
import { playSettings } from './play-settings.ts';
import { deviceIn, joystickKeysOf, keysPort, mousePort, PORTS, usesGamepad, usesKeys, type Port } from './ports.ts';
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
export const gamepads = new Observable<PadSummary>({ usable: [], ports: [], families: [], unknown: [], playstation: false });

function currentControls(): ActiveControls {
  return resolveControls(playSettings.get(), controlProfiles.get(), gamepads.get().families);
}

/** What is in the ports and what the keys and the gamepads do, from the settings, the control profile and what is connected. */
export const activeControls = new Observable<ActiveControls>(currentControls());

{
  let shown = JSON.stringify(activeControls.get());
  const update = (): void => {
    const next = currentControls();
    const text = JSON.stringify(next);
    if (text === shown) return;
    shown = text;
    activeControls.set(next);
  };
  playSettings.watch(update);
  controlProfiles.watch(update);
  gamepads.watch(update);
}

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
  /** The overlay over the picture, which a gamepad can work (requirement IN-9). */
  pad: {
    /** It has the focus: the gamepads work it, and not the machine. */
    open(): boolean;
    command(command: PadCommand): void;
  };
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
  let table: ReadonlyMap<string, number> = new Map();

  // The joystick of a port is the joystick keys, a gamepad, or both together.
  let padBits: readonly [number, number] = [0, 0];
  const sentBits = [0, 0];
  const sendSticks = (): void => {
    const { ports } = activeControls.get();
    for (const port of PORTS) {
      const device = deviceIn(ports, port);
      const bits = (usesKeys(device) ? (keyboard?.stick ?? 0) : 0) | (usesGamepad(device) ? padBits[port] : 0);
      if (bits === sentBits[port]) continue;
      sentBits[port] = bits;
      sendJoystick(port, bits);
    }
  };
  /** The port the mouse is in, to let go of its buttons when it leaves. */
  let mouseIn: Port | null = mousePort(activeControls.get().ports);
  // The buttons of the mouse: those of the user's mouse while it is
  // captured, and those of a gamepad, held together.
  let pointerButtons = 0;
  let padButtons = 0;
  let sentButtons = 0;
  const sendButtons = (): void => {
    const bits = pointerButtons | padButtons;
    if (mouseIn === null || bits === sentButtons) return;
    sentButtons = bits;
    sendMouseButtons(mouseIn, bits);
  };

  // The keys of the Amiga that a gamepad holds (requirement IN-7).
  let padKeys: ReadonlySet<number> = new Set();
  const holdKeys = (keys: readonly number[]): void => {
    const next = new Set(keys);
    for (const raw of padKeys) {
      if (next.has(raw)) continue;
      sendKey(raw, false);
      if (!isModifier(raw)) noteKeyUp(raw);
    }
    for (const raw of next) if (!padKeys.has(raw)) sendKey(raw, true);
    padKeys = next;
  };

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
  readGamepads({
    open: host.pad.open,
    command: host.pad.command,
    bits: (bits) => {
      padBits = bits;
      sendSticks();
    },
    mouse: (mouse, ms) => {
      padButtons = mouse.buttons;
      sendButtons();
      if (mouseIn === null) return;
      const { dx, dy } = stickMouseCounts(mouse.x, mouse.y, ms, mouse.speed);
      if (dx !== 0 || dy !== 0) sendMouseMove(mouseIn, dx, dy);
    },
    keys: holdKeys,
  });

  // The table of keys is the core's. Until it is there, no key is taken.
  coreState.watch((state) => {
    if (state.status !== 'ready' || keyboard !== null) return;
    const { ports, keys, keyMap } = activeControls.get();
    table = rawCodes(state.keys);
    keyboard = new KeyboardInput(mappedCodes(table, keyMap), {
      joystickKeys: playSettings.get().joystickKeys && keysPort(ports) !== null,
      layout: joystickKeysOf(keys, mac),
      capsLockPerEvent: mac,
    });
  });
  const follow = (): void => {
    const { ports, keys, keyMap } = activeControls.get();
    if (keyboard !== null) apply(keyboard.setCodes(mappedCodes(table, keyMap)));
    if (keyboard !== null) apply(keyboard.setJoystickKeys(playSettings.get().joystickKeys && keysPort(ports) !== null, joystickKeysOf(keys, mac)));
    const mouse = mousePort(ports);
    if (mouse !== mouseIn) {
      if (mouseIn !== null && sentButtons !== 0) sendMouseButtons(mouseIn, 0);
      mouseIn = mouse;
      sentButtons = 0;
      sendButtons();
      if (mouse === null && document.pointerLockElement === canvas) document.exitPointerLock();
    }
    sendSticks();
  };
  playSettings.watch(follow);
  activeControls.watch(follow);

  // Which Alt key is down has to be known wherever it was pressed.
  window.addEventListener('keydown', (event) => altGr.key(event.code, true), true);
  window.addEventListener('keyup', (event) => altGr.key(event.code, false), true);
  window.addEventListener('blur', () => altGr.forget());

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
    // A machine that has just started knows of no switch that is closed, and no button that is held.
    if (!machineIsOn()) {
      sentBits.fill(0);
      sentButtons = 0;
      padKeys = new Set();
    }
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
    if (!has) {
      pointerButtons = 0;
      sendButtons();
    }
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
    pointerButtons = mouseButtonBits(event.buttons);
    sendButtons();
  };
  canvas.addEventListener('mousedown', buttons);
  // On the document: a button let go is reported wherever the pointer is.
  document.addEventListener('mouseup', buttons);
  // The right button is the Amiga's menu button, not the browser's.
  canvas.addEventListener('contextmenu', (event) => {
    if (locked()) event.preventDefault();
  });
}

/** Where what the gamepads do goes. */
interface PadSink {
  /** The overlay has the focus. */
  open(): boolean;
  /** What is asked of Ramona itself, while a machine is on. */
  command(command: PadCommand): void;
  /** The joystick switches closed in each port. */
  bits(bits: readonly [number, number]): void;
  /** The stick that moves the mouse and the buttons of the mouse, and how long they have been as they are, in milliseconds. */
  mouse(mouse: PadsOutput['mouse'], ms: number): void;
  /** The keys of the Amiga keyboard that are held. */
  keys(keys: readonly number[]): void;
}

/**
 * Follows the gamepads: says which are connected, and, while a machine is
 * on, hands over what they do, once per picture of the browser.
 */
function readGamepads(sink: PadSink): void {
  if (typeof navigator.getGamepads !== 'function') return;
  let scheduled = false;
  let connected = false;
  let owners: ReadonlyMap<number, Port> = new Map();
  const menu = new PadMenu();
  let readAt: number | null = null;

  const read = (): void => {
    let pads: readonly (Gamepad | null)[];
    try {
      pads = navigator.getGamepads();
    } catch {
      // Refused to this page: there are none.
      pads = [];
    }
    const now = performance.now();
    const on = machineIsOn();
    const { commands, forMachine } = menu.read(pads, on && sink.open(), now);
    if (on) for (const command of commands) sink.command(command);
    const { takers, bindings, loose } = activeControls.get();
    const { bits, mouse, keys, summary, owners: next } = readPads(forMachine, { ports: takers, bindings: (family, port) => (port === null ? loose : bindings[port])[family], before: owners });
    owners = next;
    connected = summary.usable.length > 0;
    const running = machineState.get().phase === 'running';
    sink.bits(running ? bits : [0, 0]);
    const ms = readAt === null ? 0 : now - readAt;
    readAt = running ? now : null;
    sink.mouse(running ? mouse : { x: 0, y: 0, speed: 1, buttons: 0 }, ms);
    sink.keys(running ? keys : []);
    // Last: what is connected can change the ports, and then the gamepads are read again.
    if (JSON.stringify(summary) !== JSON.stringify(gamepads.get())) gamepads.set(summary);
  };
  const follow = (): void => {
    // Also while the machine is paused: the start button and the overlay work then too.
    if (scheduled || !connected || !machineIsOn()) return;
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
  activeControls.watch(({ takers }) => {
    const next = takers.join();
    if (next === rules) return;
    rules = next;
    owners = new Map();
    look();
  });
}
