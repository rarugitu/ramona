// When the next emulated field is due, and how fast the emulation runs.
// Plain arithmetic on times in milliseconds, with no clock of its own, so
// that it can be tested without waiting.
//
// # The rule
//
// The machine makes one field per call, and a field covers a known stretch
// of machine time: 141,648 clock periods of the 7,093,790 a PAL machine has
// per second, which is 19.968 ms (the core's status block gives the exact
// figure for every field, long fields of an interlaced picture included).
// The pacer keeps one number, the real time at which the next field is due.
// Running a field moves it on by the machine time that field covered. So
// the machine's time follows real time exactly, whatever the timers of the
// browser do: a field that starts late shortens the wait for the next one.
//
// # The limit
//
// A machine that cannot keep up must not try to make up for it for ever: the
// work would pile up, and every field would be later than the one before.
// When the next field is overdue by more than `MAX_LAG_FRAMES` fields, the
// pacer forgets the debt: the next field is due now, and the fields that
// were skipped in time are counted as dropped. The emulated machine then
// simply ran slower than a real one for a moment. Below the limit, the
// worker catches up by running at most `MAX_FRAMES_PER_TICK` fields in a
// row before it lets its messages in again.

//
// # Faster than a real machine
//
// The user can ask for twice or four times the speed of a real machine
// (decision D69). A field's machine time then counts for a half or a
// quarter of its real time: the fields are due that much sooner, and the
// rule above holds as before. A computer that cannot keep up at that speed
// reaches a lower one, and nothing else happens: dropped fields count
// machine time lost against real time, and a machine that runs faster than
// a real one loses none. The worker runs as many more fields in a row to
// catch up, the same stretch of real time.
//
// # Fast loading
//
// While a machine loads with the option on (requirement DISK-5), the worker
// fills the wait for the next field with further fields. The pacer is not
// told about them: they move the machine's time on, and not the time at
// which the next field is due. So there is nothing to catch up with and
// nothing to wait for when loading is over. `SpareTime` says whether one
// more field fits before the next one is due.

/** The machine time of one PAL field in milliseconds: 312 lines of 227 colour clocks of 2 clock periods. */
export const PAL_FRAME_MS = (312 * 227 * 2 * 1000) / 7_093_790;

/** The speeds the user can choose, as multiples of a real machine's (decision D69). */
export const SPEED_FACTORS = [1, 2, 4] as const;
export type SpeedFactor = (typeof SPEED_FACTORS)[number];

/** How many fields the emulation may be behind before the debt is dropped. */
export const MAX_LAG_FRAMES = 3;

/** How many fields are run in a row to catch up, before input is looked at again. */
export const MAX_FRAMES_PER_TICK = 2;

/**
 * A field counts as due this long before its time. Timers are not exact to
 * the millisecond, and waking up twice for one field costs more than
 * starting it a little early; the next field waits that much longer.
 */
export const EARLY_MS = 1;

export class Pacer {
  readonly frameMs: number;
  readonly maxLagFrames: number;
  #due = 0;
  #dropped = 0;
  #factor: SpeedFactor = 1;

  constructor(frameMs: number = PAL_FRAME_MS, maxLagFrames: number = MAX_LAG_FRAMES) {
    this.frameMs = frameMs;
    this.maxLagFrames = maxLagFrames;
  }

  /** Starts, or starts again after a pause: the next field is due now, and nothing is owed. */
  restart(now: number): void {
    this.#due = now;
  }

  /** How many times as fast as a real machine the fields are due. */
  get factor(): SpeedFactor {
    return this.#factor;
  }

  /** Changes the speed from `now` on: the next field is due now, and nothing is owed. */
  setFactor(factor: SpeedFactor, now: number): void {
    this.#factor = factor;
    this.#due = now;
  }

  /** How many fields are run in a row to catch up: at a higher speed as many more, the same stretch of real time. */
  get mostInARow(): number {
    return MAX_FRAMES_PER_TICK * this.#factor;
  }

  /**
   * How long to wait for the next field, in milliseconds; zero or less
   * means that it is due. A debt beyond the limit is dropped here, and
   * counted at a real machine's speed only: faster, it is a lower speed
   * reached, not machine time lost.
   */
  wait(now: number): number {
    const lag = now - this.#due;
    if (lag > this.maxLagFrames * this.frameMs) {
      if (this.#factor === 1) this.#dropped += Math.floor(lag / this.frameMs);
      this.#due = now;
      return 0;
    }
    return this.#due - now;
  }

  /** A field was run that covered `emulatedMs` of machine time. */
  ran(emulatedMs: number): void {
    this.#due += emulatedMs / this.#factor;
  }

  /** Fields of machine time given up so far because the emulation was too far behind. */
  get droppedFrames(): number {
    return this.#dropped;
  }
}

/**
 * Whether a further field fits into the time that is left. What it will take
 * is judged by the fields before it: by the last one, or by the slowest of
 * the last few if that was slower, because their cost goes up and down.
 */
export class SpareTime {
  #expected = 0;

  /** A field took `costMs`. */
  took(costMs: number): void {
    // A slow field is remembered for a while: it loses a tenth of its weight with each that follows.
    this.#expected = Math.max(costMs, this.#expected * 0.9);
  }

  /** Whether a field started now would be over before the next one is due, `waitMs` from now. */
  fits(waitMs: number): boolean {
    return waitMs - EARLY_MS > this.#expected;
  }
}

/** How the emulation did over the last stretch of time. */
export interface SpeedSample {
  /** Machine time as a percentage of the real time that passed: 100 is the speed of a real machine. */
  speedPercent: number;
  /** Fields per second of real time. */
  framesPerSecond: number;
  /** Processor time per field in milliseconds, on average. */
  frameMs: number;
  /** The longest a field took, in milliseconds. */
  frameMsMax: number;
}

/**
 * Measures speed between the ends of fields: the machine time of the fields
 * of a stretch against the real time from the end of the field before the
 * stretch to the end of its last one. Measured that way, the result does not
 * depend on where a stretch happens to begin.
 */
export class SpeedMeter {
  readonly windowMs: number;
  #from: number | null = null;
  #frames = 0;
  #emulatedMs = 0;
  #costMs = 0;
  #costMax = 0;

  constructor(windowMs = 1000) {
    this.windowMs = windowMs;
  }

  /** Forgets what was measured: after a start, a pause or dropped fields. */
  restart(): void {
    this.#from = null;
    this.#frames = 0;
    this.#emulatedMs = 0;
    this.#costMs = 0;
    this.#costMax = 0;
  }

  /**
   * A field ended at `now`. It covered `emulatedMs` of machine time and
   * took `costMs` to compute. Returns a sample when a stretch is complete.
   */
  frame(now: number, emulatedMs: number, costMs: number): SpeedSample | null {
    if (this.#from === null) {
      // The first field only marks where the stretch begins.
      this.#from = now;
      return null;
    }
    this.#frames += 1;
    this.#emulatedMs += emulatedMs;
    this.#costMs += costMs;
    this.#costMax = Math.max(this.#costMax, costMs);
    const elapsed = now - this.#from;
    if (elapsed < this.windowMs) return null;
    const sample: SpeedSample = {
      speedPercent: (this.#emulatedMs / elapsed) * 100,
      framesPerSecond: (this.#frames / elapsed) * 1000,
      frameMs: this.#costMs / this.#frames,
      frameMsMax: this.#costMax,
    };
    this.restart();
    this.#from = now;
    return sample;
  }
}
