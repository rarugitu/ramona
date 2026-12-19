// The buffer between the emulated machine and the sound card, and what it
// does when the two disagree about time. No browser interface is used here,
// so the logic is tested under Node; the audio worklet wraps it.
//
// # Why a buffer
//
// The machine makes its samples a field at a time: every 20 ms about 960
// stereo samples arrive at once (at 48,000 Hz). The sound card asks for 128
// at a time, every 2.7 ms. In between sits this ring of samples.
//
// # How full it is kept
//
// Playing starts when `targetMs` of sound are in the ring (60 ms), so that
// is the delay the ring adds. The fill level then swings by one field's
// worth as chunks arrive, around a mean that stays put as long as the
// machine and the sound card agree about the length of a second.
//
// They never quite do: the machine is paced by the browser's clock, the
// sound card by its own crystal. The ring watches the mean of its fill
// level (smoothed over about a tenth of a second) and corrects gently:
//
// - mean above `highMs` (90 ms): one sample is left out of the next 128;
// - mean below `lowMs` (30 ms): one sample is played twice.
//
// One sample in 128 changes the pitch by 0.8 % for as long as it lasts,
// which is the drift of several seconds corrected in one. The sample that
// goes or comes is the one where the signal changes least from one sample to
// the next, where it cannot be heard as a click.
//
// # When that is not enough
//
// - **Nothing left** (the machine paused, or fell behind): what is still
//   there is faded out to silence instead of ending abruptly, and playing
//   starts again, fading in, when the ring is back at the target.
// - **Far too much** (the mean above `jumpMs`, 180 ms, or the ring full, as
//   after a tab that stood still): the oldest sound is thrown away down to
//   the target, and the rest fades in.

export interface RingSettings {
  /** Samples per second. */
  sampleRate: number;
  /** The fill level at which playing starts, and to which jumps return. */
  targetMs?: number;
  /** Below this mean fill level a sample is repeated now and then. */
  lowMs?: number;
  /** Above this mean fill level a sample is dropped now and then. */
  highMs?: number;
  /** Above this mean fill level the oldest sound is thrown away. */
  jumpMs?: number;
  /** How much the ring holds. */
  capacityMs?: number;
}

export const RING_DEFAULTS = { targetMs: 60, lowMs: 30, highMs: 90, jumpMs: 180, capacityMs: 500 } as const;

/** How much of the difference to the mean one block of 128 samples closes: a time constant of about 0.1 s. */
const SMOOTHING = 1 / 40;

export interface RingStats {
  /** Stereo samples written into the ring. */
  received: number;
  /** Stereo samples handed to the sound card, silence not counted. */
  played: number;
  /** Times the ring ran empty while playing. */
  underruns: number;
  /** Single samples left out to shorten the delay. */
  dropped: number;
  /** Single samples played twice to lengthen it. */
  repeated: number;
  /** Times the oldest sound was thrown away. */
  jumps: number;
}

export class AudioRing {
  /** How many stereo samples the ring holds. */
  readonly capacity: number;
  readonly target: number;
  readonly low: number;
  readonly high: number;
  readonly jump: number;
  /** Interleaved left, right. */
  readonly #data: Int16Array;
  #read = 0;
  #count = 0;
  #playing = false;
  #fadeIn = false;
  #mean = 0;
  readonly stats: RingStats = { received: 0, played: 0, underruns: 0, dropped: 0, repeated: 0, jumps: 0 };

  constructor(settings: RingSettings) {
    const frames = (ms: number): number => Math.round((settings.sampleRate * ms) / 1000);
    this.target = frames(settings.targetMs ?? RING_DEFAULTS.targetMs);
    this.low = frames(settings.lowMs ?? RING_DEFAULTS.lowMs);
    this.high = frames(settings.highMs ?? RING_DEFAULTS.highMs);
    this.jump = frames(settings.jumpMs ?? RING_DEFAULTS.jumpMs);
    this.capacity = Math.max(frames(settings.capacityMs ?? RING_DEFAULTS.capacityMs), this.target + 1);
    this.#data = new Int16Array(this.capacity * 2);
  }

  /** Stereo samples waiting in the ring. */
  get level(): number {
    return this.#count;
  }

  /** Whether sound is coming out (as opposed to silence while the ring fills). */
  get playing(): boolean {
    return this.#playing;
  }

  /** Empties the ring: the next sound starts from silence. */
  clear(): void {
    this.#count = 0;
    this.#playing = false;
  }

  /** Throws the oldest sound away until `keep` stereo samples are left. */
  #discardTo(keep: number): void {
    const gone = this.#count - keep;
    if (gone <= 0) return;
    this.#read = (this.#read + gone) % this.capacity;
    this.#count = keep;
    this.#mean = Math.min(this.#mean, keep);
    this.#fadeIn = true;
    this.stats.jumps += 1;
  }

  /** Adds the first `values` numbers of `samples`: interleaved left, right. */
  write(samples: Int16Array, values: number = samples.length): void {
    let frames = values >> 1;
    let from = 0;
    this.stats.received += frames;
    if (frames > this.capacity) {
      // More than the ring holds at all: only the newest part is of use.
      from = frames - this.capacity;
      frames = this.capacity;
    }
    if (this.#count + frames > this.capacity) {
      // The ring is full: back to the target, counting what comes in now.
      this.#discardTo(Math.max(0, this.target - frames));
    }
    let at = (this.#read + this.#count) % this.capacity;
    for (let index = from; index < from + frames; index += 1) {
      this.#data[2 * at] = samples[2 * index] as number;
      this.#data[2 * at + 1] = samples[2 * index + 1] as number;
      at += 1;
      if (at === this.capacity) at = 0;
    }
    this.#count += frames;
  }

  /** Where, among the next `frames` samples, the signal changes least from one sample to the next. */
  #quietest(frames: number): number {
    let best = 0;
    let least = Infinity;
    for (let index = 0; index + 1 < frames; index += 1) {
      const a = 2 * ((this.#read + index) % this.capacity);
      const b = 2 * ((this.#read + index + 1) % this.capacity);
      const change =
        Math.abs((this.#data[a] as number) - (this.#data[b] as number)) +
        Math.abs((this.#data[a + 1] as number) - (this.#data[b + 1] as number));
      if (change < least) {
        least = change;
        best = index;
      }
    }
    return best;
  }

  /** Fills one block for the sound card: `left.length` samples per side, each from -1 to 1. */
  read(left: Float32Array, right: Float32Array): void {
    const wanted = left.length;
    if (!this.#playing) {
      if (this.#count < this.target) {
        left.fill(0);
        right.fill(0);
        return;
      }
      this.#playing = true;
      this.#fadeIn = true;
      this.#mean = this.#count;
    }

    this.#mean += (this.#count - this.#mean) * SMOOTHING;
    if (this.#mean > this.jump) this.#discardTo(this.target);

    // +1: one sample more is used up than is played. -1: one less.
    let adjust = 0;
    if (this.#mean > this.high) adjust = 1;
    else if (this.#mean < this.low) adjust = -1;

    if (this.#count < wanted + adjust) {
      // Not enough for a whole block: what is there fades out.
      const rest = Math.min(this.#count, wanted);
      for (let index = 0; index < rest; index += 1) {
        const at = 2 * ((this.#read + index) % this.capacity);
        const gain = (rest - index) / rest / 32768;
        left[index] = (this.#data[at] as number) * gain;
        right[index] = (this.#data[at + 1] as number) * gain;
      }
      left.fill(0, rest);
      right.fill(0, rest);
      this.#read = (this.#read + this.#count) % this.capacity;
      this.#count = 0;
      this.#playing = false;
      this.stats.played += rest;
      this.stats.underruns += 1;
      return;
    }

    const place = adjust === 0 ? -1 : this.#quietest(wanted);
    let source = 0;
    for (let index = 0; index < wanted; index += 1) {
      const at = 2 * ((this.#read + source) % this.capacity);
      left[index] = (this.#data[at] as number) / 32768;
      right[index] = (this.#data[at + 1] as number) / 32768;
      if (source === place && adjust !== 0) {
        if (adjust > 0) {
          // The sample after this one is left out.
          source += 2;
          this.stats.dropped += 1;
        } else {
          // This sample is played once more.
          this.stats.repeated += 1;
        }
        adjust = 0;
        continue;
      }
      source += 1;
    }
    this.#read = (this.#read + source) % this.capacity;
    this.#count -= source;
    this.stats.played += wanted;

    if (this.#fadeIn) {
      this.#fadeIn = false;
      for (let index = 0; index < wanted; index += 1) {
        const gain = (index + 1) / wanted;
        left[index] = (left[index] as number) * gain;
        right[index] = (right[index] as number) * gain;
      }
    }
  }
}
