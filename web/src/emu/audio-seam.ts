// Joining sound that does not follow on (requirement DISK-5).
//
// While a machine loads faster than in real time, only the sound of some of
// its fields is played: one field's worth per field of real time, so that the
// buffer before the sound card stays as full as it was. Where fields were
// left out between two that are played, the signal jumps from one value to
// another, and a jump is heard as a click, fifty times a second.
//
// The join takes the jump away: the first sample after the gap is moved to
// where the last one before it was, and the difference fades to nothing over
// the next few milliseconds. Both sides of the gap stay what they were
// otherwise, and nothing that is already on its way to the sound card has to
// be changed, so it does not matter that a gap is known only when the next
// sound is made.

/** How long the difference takes to fade: short against a field, long against a click. */
export const SEAM_MS = 4;

export class AudioSeam {
  #left = 0;
  #right = 0;
  #gap = false;

  /** Sound was left out here: the next samples do not follow on from the last ones. */
  skipped(): void {
    this.#gap = true;
  }

  /** Nothing was played before what comes next: after a start. */
  restart(): void {
    this.#left = 0;
    this.#right = 0;
    this.#gap = false;
  }

  /** Takes the samples that are played next, interleaved left and right, and joins them, in place, to those before if there was a gap. */
  join(samples: Int16Array, sampleRate: number): void {
    const frames = samples.length >> 1;
    if (frames === 0) return;
    if (this.#gap) {
      const left = this.#left - (samples[0] as number);
      const right = this.#right - (samples[1] as number);
      const length = Math.min(frames, Math.max(1, Math.round((sampleRate * SEAM_MS) / 1000)));
      for (let index = 0; index < length; index += 1) {
        const rest = 1 - index / length;
        samples[2 * index] = clamp((samples[2 * index] as number) + left * rest);
        samples[2 * index + 1] = clamp((samples[2 * index + 1] as number) + right * rest);
      }
      this.#gap = false;
    }
    this.#left = samples[2 * frames - 2] as number;
    this.#right = samples[2 * frames - 1] as number;
  }
}

function clamp(value: number): number {
  return Math.max(-32_768, Math.min(32_767, Math.round(value)));
}
