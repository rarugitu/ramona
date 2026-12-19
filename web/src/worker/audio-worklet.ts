// The audio worklet: it runs on the browser's audio thread, takes the
// machine's samples from the emulation worker and hands them to the sound
// card, 128 at a time. Everything worth thinking about is in
// `../emu/audio-ring.ts`; this file connects it to the browser.

import { AudioRing } from '../emu/audio-ring.ts';
import {
  WORKLET_PROCESSOR,
  type FromWorklet,
  type PageToWorklet,
  type ToWorklet,
  type WorkletReport,
} from '../emu/protocol.ts';

// What the audio worklet's global scope offers. TypeScript has no library
// for it, so the few names used here are declared by hand, from the Web
// Audio specification.
declare const sampleRate: number;
declare class AudioWorkletProcessor {
  readonly port: MessagePort;
  constructor();
}
declare function registerProcessor(name: string, processor: new () => AudioWorkletProcessor): void;

/** How many blocks of 128 samples pass between two reports to the page: about half a second. */
const REPORT_EVERY = Math.max(1, Math.round(sampleRate / 128 / 2));

class RamonaAudio extends AudioWorkletProcessor {
  readonly #ring = new AudioRing({ sampleRate });
  #source: MessagePort | null = null;
  #blocks = 0;

  constructor() {
    super();
    this.port.onmessage = (event: MessageEvent<PageToWorklet>) => {
      if (event.data.type !== 'source') return;
      this.#source?.close();
      this.#ring.clear();
      const source = event.data.port;
      this.#source = source;
      source.onmessage = (chunk: MessageEvent<ToWorklet>) => {
        if (chunk.data.type !== 'samples') return;
        const buffer = chunk.data.samples;
        this.#ring.write(new Int16Array(buffer), chunk.data.values);
        const back: FromWorklet = { type: 'recycle', samples: buffer };
        source.postMessage(back, [buffer]);
      };
    };
  }

  process(_inputs: Float32Array[][], outputs: Float32Array[][]): boolean {
    const output = outputs[0];
    const left = output?.[0];
    if (left === undefined) return true;
    // A sound card with one channel gets the left side.
    const right = output?.[1] ?? new Float32Array(left.length);
    this.#ring.read(left, right);

    this.#blocks += 1;
    if (this.#blocks >= REPORT_EVERY) {
      this.#blocks = 0;
      const report: WorkletReport = { type: 'report', level: this.#ring.level, ...this.#ring.stats };
      this.port.postMessage(report);
    }
    return true;
  }
}

registerProcessor(WORKLET_PROCESSOR, RamonaAudio);
