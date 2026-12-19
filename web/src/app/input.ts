// Keyboard and mouse of the user, connected to the emulated machine. The
// rules are in `input-map.ts`; this file listens to the page.
//
// # Who has the keyboard
//
// The machine has the keyboard while the screen element has the focus and
// the machine is on: by a click on the picture or by moving there with Tab.
// Every key the Amiga has is then the machine's, Tab included, and the
// browser does not act on it. The way out is one of Ramona's own shortcuts,
// Control+Alt+K, or a click anywhere else; the hint below the picture says
// so, and it is tied to the screen element as its description. When the
// focus leaves, every key that is down in the machine is let go.
//
// # The mouse
//
// A click on the picture captures the pointer (Pointer Lock): its movement
// then goes to the mouse in controller port 1, and its buttons are the
// mouse's buttons. Esc ends the capture; that is the browser's own rule.
//
// # Gamepads
//
// SEAM (requirement IN-6, decision D42: planned for a later version): a
// gamepad would be read once per picture with the Gamepad API and sent
// with `sendJoystick`, the same call the joystick keys use. Nothing here
// reads one yet.

import { rawCodes } from '../core/machine-json.ts';
import { Observable } from './dom.ts';
import { machineState, sendJoystick, sendKey, sendMouseButtons, sendMouseMove } from './emulator.ts';
import { KeyboardInput, mouseButtonBits, mouseCounts, type KeyEffect, type Shortcut } from './input-map.ts';
import { playSettings } from './play-settings.ts';
import { prepareSound } from './sound.ts';
import { coreState } from './state.ts';

export interface Capture {
  /** The machine has the keyboard. */
  keyboard: boolean;
  /** The machine has the mouse. */
  mouse: boolean;
}

export const capture = new Observable<Capture>({ keyboard: false, mouse: false });

export interface InputHost {
  /** The element that takes the focus for the machine. */
  screen: HTMLElement;
  canvas: HTMLCanvasElement;
  onShortcut(action: Shortcut): void;
}

function machineIsOn(): boolean {
  const phase = machineState.get().phase;
  return phase === 'running' || phase === 'paused';
}

export function attachInput(host: InputHost): void {
  const { screen, canvas } = host;
  let keyboard: KeyboardInput | null = null;

  const apply = (effects: readonly KeyEffect[]): void => {
    for (const effect of effects) {
      if (effect.type === 'key') sendKey(effect.raw, effect.down);
      else if (effect.type === 'joystick') sendJoystick(effect.bits);
      else host.onShortcut(effect.action);
    }
  };

  // The table of keys is the core's. Until it is there, no key is taken.
  coreState.watch((state) => {
    if (state.status !== 'ready' || keyboard !== null) return;
    keyboard = new KeyboardInput(rawCodes(state.keys), {
      joystickKeys: playSettings.get().joystickKeys,
      capsLockPerEvent: /Mac|iPhone|iPad/.test(navigator.platform),
    });
  });
  playSettings.watch((settings) => {
    if (keyboard !== null) apply(keyboard.setJoystickKeys(settings.joystickKeys));
  });

  screen.addEventListener('keydown', (event) => {
    if (keyboard === null || !machineIsOn()) return;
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
    capture.set({ ...capture.get(), keyboard: false });
  });
  // A machine that goes off lets go of the keyboard; one that comes on while
  // the screen has the focus takes it.
  machineState.watch(() => {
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
    if (machineState.get().phase !== 'running' || locked()) return;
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
    if (!has) sendMouseButtons(0);
    capture.set({ ...capture.get(), mouse: has });
  });
  document.addEventListener('mousemove', (event) => {
    if (!locked()) return;
    const box = canvas.getBoundingClientRect();
    const frameHeight = machineState.get().facts?.frameHeight ?? 284;
    const { dx, dy } = mouseCounts(event.movementX, event.movementY, box.width, box.height, frameHeight);
    if (dx !== 0 || dy !== 0) sendMouseMove(dx, dy);
  });
  const buttons = (event: MouseEvent): void => {
    if (!locked()) return;
    event.preventDefault();
    sendMouseButtons(mouseButtonBits(event.buttons));
  };
  canvas.addEventListener('mousedown', buttons);
  // On the document: a button let go is reported wherever the pointer is.
  document.addEventListener('mouseup', buttons);
  // The right button is the Amiga's menu button, not the browser's.
  canvas.addEventListener('contextmenu', (event) => {
    if (locked()) event.preventDefault();
  });
}
