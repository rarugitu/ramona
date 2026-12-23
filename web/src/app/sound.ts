// The sound output: an audio context with the worklet that plays what the
// emulated machine produces. See `../worker/audio-worklet.ts` and
// `../emu/audio-ring.ts` for what happens to the samples.
//
// Browsers let a page make sound only after the user has done something:
// `prepare` must therefore be called from a click or a key press, which the
// Start button is. A browser without audio worklets, or one that refuses,
// leaves the machine running in silence, and the interface says so.

import { describeError } from '../core/core.ts';
import { audioRateFor } from '../core/machine-core.ts';
import { WORKLET_PROCESSOR, type PageToWorklet, type WorkletReport } from '../emu/protocol.ts';
import { WORKLET_FILE } from './build-info.ts';
import { Observable } from './dom.ts';
import { log } from './log.ts';

export type SoundState =
  /** Nothing has asked for sound yet. */
  | { status: 'idle' }
  /** Sound is coming out, or would if the machine made any. */
  | { status: 'on' }
  /** Everything is set up, and the browser has not let the output start yet. */
  | { status: 'waiting' }
  /** The machine runs in silence: this browser has no audio worklets, or setting one up failed. */
  | { status: 'unavailable'; reason: string };

export const soundState = new Observable<SoundState>({ status: 'idle' });
/** The worklet's last report, for the diagnostics and the tests. */
export const soundReport = new Observable<WorkletReport | null>(null);

/** The rate the machine is asked for when there is no sound output to match. */
const SILENT_RATE = 48_000;

type AudioContextClass = typeof AudioContext;

function audioContextClass(): AudioContextClass | null {
  const scope = globalThis as typeof globalThis & { AudioContext?: AudioContextClass; webkitAudioContext?: AudioContextClass };
  return scope.AudioContext ?? scope.webkitAudioContext ?? null;
}

let context: AudioContext | null = null;
let gain: GainNode | null = null;
let node: AudioWorkletNode | null = null;
/** Resolves to whether the worklet is running. */
let setUp: Promise<boolean> | null = null;
let volume = 1;
let muted = false;

function unavailable(reason: string): false {
  log('warning', `No sound: ${reason}`);
  soundState.set({ status: 'unavailable', reason });
  return false;
}

function reflectContext(): void {
  if (context === null || node === null) return;
  soundState.set({ status: context.state === 'running' ? 'on' : 'waiting' });
}

async function build(audio: AudioContext): Promise<boolean> {
  if (audio.audioWorklet === undefined || typeof AudioWorkletNode === 'undefined') {
    return unavailable('this browser has no audio worklets');
  }
  try {
    await audio.audioWorklet.addModule(new URL(WORKLET_FILE, document.baseURI));
    node = new AudioWorkletNode(audio, WORKLET_PROCESSOR, {
      numberOfInputs: 0,
      numberOfOutputs: 1,
      outputChannelCount: [2],
    });
  } catch (error) {
    return unavailable(`the audio worklet could not be started: ${describeError(error)}`);
  }
  node.port.onmessage = (event: MessageEvent<WorkletReport>) => {
    if (event.data.type === 'report') soundReport.set(event.data);
  };
  gain = audio.createGain();
  gain.gain.value = muted ? 0 : volume;
  node.connect(gain).connect(audio.destination);
  audio.addEventListener('statechange', reflectContext);
  reflectContext();
  log('info', `Sound: ${audio.sampleRate} Hz, context ${audio.state}.`);
  return true;
}

/**
 * Sets the sound output up, or wakes it. Call this from a click or a key
 * press: browsers allow sound only then.
 */
export function prepareSound(): void {
  if (context === null) {
    const AudioContextClass = audioContextClass();
    if (AudioContextClass === null) {
      unavailable('this browser has no audio output for web pages');
      setUp = Promise.resolve(false);
      return;
    }
    try {
      // "interactive": the shortest delay the device offers.
      context = new AudioContextClass({ latencyHint: 'interactive' });
      const rate = audioRateFor(context.sampleRate);
      if (rate !== context.sampleRate) {
        // A device outside the rates of the core: the browser converts then.
        log('info', `Sound: the output runs at ${context.sampleRate} Hz; the machine is played at ${rate} Hz.`);
        const native = context;
        context = null;
        void native.close().catch(() => undefined);
        context = new AudioContextClass({ latencyHint: 'interactive', sampleRate: rate });
      }
    } catch (error) {
      unavailable(`the audio output could not be opened: ${describeError(error)}`);
      setUp = Promise.resolve(false);
      return;
    }
    setUp = build(context);
  }
  if (context.state === 'suspended') void context.resume().catch(() => undefined);
}

/** The sample rate the machine has to produce: that of the sound output. */
export function soundSampleRate(): number {
  return context?.sampleRate ?? SILENT_RATE;
}

/**
 * Opens a channel into the worklet and returns the end the emulation worker
 * writes to; `null` if there is no sound. An earlier channel is replaced.
 */
export async function connectSound(): Promise<MessagePort | null> {
  if (setUp === null || !(await setUp) || node === null) return null;
  const channel = new MessageChannel();
  const message: PageToWorklet = { type: 'source', port: channel.port1 };
  node.port.postMessage(message, [channel.port1]);
  return channel.port2;
}

function applyGain(): void {
  if (gain === null || context === null) return;
  // A short glide, not a step: a step in the gain is heard as a click.
  gain.gain.setTargetAtTime(muted ? 0 : volume, context.currentTime, 0.015);
}

/** Sets the volume, from 0 to 1. */
export function setSoundVolume(value: number, mute: boolean): void {
  volume = Math.max(0, Math.min(1, value));
  muted = mute;
  applyGain();
}

/** Silences the output while the session is hidden, and brings it back. */
export function suspendSound(suspend: boolean): void {
  if (context === null || setUp === null) return;
  if (suspend && context.state === 'running') void context.suspend().catch(() => undefined);
  if (!suspend && context.state === 'suspended') void context.resume().catch(() => undefined);
}

/** One line for the diagnostics text. */
export function describeSound(): string {
  const state = soundState.get();
  const report = soundReport.get();
  const base =
    state.status === 'unavailable' ? `unavailable (${state.reason})` : `${state.status}${context === null ? '' : `, ${context.sampleRate} Hz`}`;
  if (report === null) return base;
  return `${base}; ${report.received} samples received, ${report.played} played, level ${report.level}, ${report.underruns} underruns, ${report.dropped} dropped, ${report.repeated} repeated, ${report.jumps} jumps`;
}
