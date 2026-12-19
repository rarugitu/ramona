import assert from 'node:assert/strict';
import { test } from 'node:test';

import { AudioRing } from '../../src/emu/audio-ring.ts';

const RATE = 48_000;
const BLOCK = 128;

/** `frames` stereo samples of a sine wave that goes on where the last call stopped. */
function tone(state: { phase: number }, frames: number, hz = 440, level = 8000): Int16Array {
  const samples = new Int16Array(frames * 2);
  for (let index = 0; index < frames; index += 1) {
    const value = Math.round(Math.sin(state.phase) * level);
    samples[2 * index] = value;
    samples[2 * index + 1] = -value;
    state.phase += (2 * Math.PI * hz) / RATE;
  }
  return samples;
}

/** A counting signal: sample n is n on the left and -n on the right. */
function ramp(from: number, frames: number): Int16Array {
  const samples = new Int16Array(frames * 2);
  for (let index = 0; index < frames; index += 1) {
    samples[2 * index] = from + index;
    samples[2 * index + 1] = -(from + index);
  }
  return samples;
}

function block(ring: AudioRing): { left: Float32Array; right: Float32Array } {
  const left = new Float32Array(BLOCK);
  const right = new Float32Array(BLOCK);
  ring.read(left, right);
  return { left, right };
}

/**
 * Runs machine and sound card side by side for `seconds`: the machine
 * hands over `machineRate` samples per second in chunks of a field, the
 * sound card takes 48,000 per second in blocks of 128. Returns the fill
 * levels seen and the largest step between two samples that came out.
 */
function play(ring: AudioRing, seconds: number, machineRate: number): { levels: number[]; largestStep: number } {
  const state = { phase: 0 };
  const perField = machineRate / 50;
  let owed = 0;
  let nextField = 0;
  let previous = 0;
  let largestStep = 0;
  const levels: number[] = [];
  for (let taken = 0; taken < seconds * RATE; taken += BLOCK) {
    const time = taken / RATE;
    while (nextField <= time) {
      owed += perField;
      const frames = Math.floor(owed);
      owed -= frames;
      ring.write(tone(state, frames));
      nextField += 1 / 50;
    }
    const { left } = block(ring);
    if (ring.playing) {
      for (const sample of left) {
        largestStep = Math.max(largestStep, Math.abs(sample - previous));
        previous = sample;
      }
    }
    levels.push(ring.level);
  }
  return { levels, largestStep };
}

test('the sizes follow the sample rate', () => {
  const ring = new AudioRing({ sampleRate: RATE });
  assert.equal(ring.target, 2880, '60 ms');
  assert.equal(ring.low, 1440, '30 ms');
  assert.equal(ring.high, 4320, '90 ms');
  assert.equal(ring.jump, 8640, '180 ms');
  assert.equal(ring.capacity, 24_000, '500 ms');
  assert.equal(new AudioRing({ sampleRate: 44_100 }).target, 2646);
});

test('silence until the target is reached, then the samples in order', () => {
  const ring = new AudioRing({ sampleRate: RATE });
  ring.write(ramp(1, 960));
  let out = block(ring);
  assert.ok(out.left.every((sample) => sample === 0), 'not enough yet');
  assert.equal(ring.playing, false);
  assert.equal(ring.level, 960);
  ring.write(ramp(961, 1920));
  assert.equal(ring.level, 2880);

  // The first block fades in from silence.
  out = block(ring);
  assert.equal(ring.playing, true);
  near(out.left[0] as number, (1 / 32768) * (1 / BLOCK));
  near(out.left[63] as number, (64 / 32768) * (64 / BLOCK));
  near(out.left[127] as number, 128 / 32768);
  near(out.right[127] as number, -128 / 32768);
  // From then on, sample for sample.
  out = block(ring);
  out.left.forEach((sample, index) => near(sample, (129 + index) / 32768));
  out.right.forEach((sample, index) => near(sample, -(129 + index) / 32768));
  assert.equal(ring.level, 2880 - 2 * BLOCK);
  assert.deepEqual(ring.stats, { received: 2880, played: 256, underruns: 0, dropped: 0, repeated: 0, jumps: 0 });
});

function near(actual: number, expected: number, slack = 1e-7): void {
  assert.ok(Math.abs(actual - expected) <= slack, `${actual} is not ${expected}`);
}

test('only the first values of a buffer count, and the ring wraps', () => {
  const ring = new AudioRing({ sampleRate: RATE, capacityMs: 100 });
  assert.equal(ring.capacity, 4800);
  let next = 1;
  let expected = 1;
  // Ten times round the ring.
  for (let turn = 0; turn < 400; turn += 1) {
    // A buffer that is larger than what it carries, as the worker's are.
    const buffer = new Int16Array(4096);
    buffer.set(ramp(next, BLOCK));
    buffer.fill(9999, BLOCK * 2);
    ring.write(buffer, BLOCK * 2);
    next += BLOCK;
    if (!ring.playing && ring.level < ring.target) continue;
    const out = block(ring);
    if (expected === 1) {
      // The block that faded in.
      expected += BLOCK;
      continue;
    }
    out.left.forEach((sample, index) => near(sample, ((expected + index) << 16 >> 16) / 32768));
    expected += BLOCK;
  }
  assert.ok(expected > 4800 * 10);
  assert.equal(ring.stats.dropped + ring.stats.repeated + ring.stats.underruns + ring.stats.jumps, 0);
});

test('machine and sound card in step: nothing is corrected', () => {
  const ring = new AudioRing({ sampleRate: RATE });
  const { levels } = play(ring, 20, RATE);
  assert.deepEqual(
    { ...ring.stats, received: 0, played: 0 },
    { received: 0, played: 0, underruns: 0, dropped: 0, repeated: 0, jumps: 0 },
  );
  const playing = levels.slice(100);
  assert.ok(Math.min(...playing) > ring.low && Math.max(...playing) < ring.high);
});

test('a machine that is a little fast: single samples are left out, and the delay stays in the band', () => {
  const ring = new AudioRing({ sampleRate: RATE });
  // Half a percent fast: far more than two crystals ever differ.
  const { levels, largestStep } = play(ring, 60, RATE * 1.005);
  assert.equal(ring.stats.underruns, 0);
  assert.equal(ring.stats.jumps, 0);
  assert.equal(ring.stats.repeated, 0);
  // 240 samples too many per second, minus what the ring took up to its upper edge.
  assert.ok(ring.stats.dropped > 12_000 && ring.stats.dropped < 14_400, `${ring.stats.dropped} dropped`);
  const settled = levels.slice(levels.length / 2);
  assert.ok(Math.max(...settled) < ring.high + 1100, `level up to ${Math.max(...settled)}`);
  assert.ok(Math.min(...settled) > ring.target);
  // Where a sample was left out, the wave goes on smoothly: no step larger
  // than twice that of the tone itself (440 Hz at a quarter of full level).
  assert.ok(largestStep < 2 * 0.0141, `a step of ${largestStep}`);
});

test('a machine that is a little slow: single samples are played twice', () => {
  const ring = new AudioRing({ sampleRate: RATE });
  const { levels, largestStep } = play(ring, 60, RATE * 0.995);
  assert.equal(ring.stats.underruns, 0);
  assert.equal(ring.stats.jumps, 0);
  assert.equal(ring.stats.dropped, 0);
  assert.ok(ring.stats.repeated > 12_000 && ring.stats.repeated < 14_400, `${ring.stats.repeated} repeated`);
  const settled = levels.slice(levels.length / 2);
  assert.ok(Math.min(...settled) > ring.low - 1100, `level down to ${Math.min(...settled)}`);
  assert.ok(Math.max(...settled) < ring.target);
  assert.ok(largestStep < 2 * 0.0141, `a step of ${largestStep}`);
});

test('the sample that is left out or repeated is where the signal changes least', () => {
  // A signal that jumps with every sample, except in one place: samples 40 and 41 are equal.
  const source = (index: number): number => ((index % 2 === 0) === (index <= 40) ? 1000 : 0);
  const signal = new Int16Array(2 * 480);
  for (let index = 0; index < 480; index += 1) signal[2 * index] = signal[2 * index + 1] = source(index);
  assert.equal(source(40), 1000);
  assert.equal(source(42), 0);
  /** The block that came out, with the fade-in of a first block taken back. */
  const heard = (ring: AudioRing): number[] =>
    Array.from(block(ring).left, (sample, index) => Math.round((sample * 32768 * BLOCK) / (index + 1)));

  // The ring starts above its upper edge: one sample is left out.
  const full = new AudioRing({ sampleRate: RATE, targetMs: 10, lowMs: 1, highMs: 2, jumpMs: 400 });
  full.write(signal);
  const shorter = heard(full);
  assert.deepEqual(full.stats, { received: 480, played: 128, underruns: 0, dropped: 1, repeated: 0, jumps: 0 });
  assert.equal(full.level, 480 - 129);
  shorter.forEach((sample, index) => assert.equal(sample, source(index <= 40 ? index : index + 1), `sample ${index}`));

  // The ring starts below its lower edge: one sample is played twice.
  const empty = new AudioRing({ sampleRate: RATE, targetMs: 10, lowMs: 100, highMs: 200, jumpMs: 400 });
  empty.write(signal);
  const longer = heard(empty);
  assert.deepEqual(empty.stats, { received: 480, played: 128, underruns: 0, dropped: 0, repeated: 1, jumps: 0 });
  assert.equal(empty.level, 480 - 127);
  longer.forEach((sample, index) => assert.equal(sample, source(index <= 40 ? index : index - 1), `sample ${index}`));
});

test('running empty fades out, and the sound comes back when the ring has filled again', () => {
  const ring = new AudioRing({ sampleRate: RATE });
  const steady = new Int16Array(2 * 2944).fill(16_384);
  ring.write(steady);
  for (let blocks = 0; blocks < 22; blocks += 1) block(ring);
  assert.equal(ring.level, 128);
  ring.write(steady, 2 * 64);
  // 192 samples are left: one whole block, then 64 that fade out.
  let out = block(ring);
  near(out.left[127] as number, 0.5);
  out = block(ring);
  assert.equal(ring.stats.underruns, 1);
  assert.equal(ring.playing, false);
  near(out.left[0] as number, 0.5);
  near(out.left[32] as number, 0.25);
  near(out.left[63] as number, 0.5 / 64);
  assert.ok(out.left.subarray(64).every((sample) => sample === 0));
  // Silence, and no further underrun is counted while nothing plays.
  out = block(ring);
  assert.ok(out.left.every((sample) => sample === 0));
  assert.equal(ring.stats.underruns, 1);
  // Not yet: the ring waits for the target.
  ring.write(steady, 2 * 960);
  assert.ok(block(ring).left.every((sample) => sample === 0));
  ring.write(steady, 2 * 1920);
  out = block(ring);
  assert.equal(ring.playing, true);
  near(out.left[0] as number, 0.5 / BLOCK);
  near(out.left[127] as number, 0.5);
});

test('far too much sound: the oldest goes, down to the target', () => {
  // A tab that stood still: half a second arrives in one go, on top of what was there.
  const ring = new AudioRing({ sampleRate: RATE });
  ring.write(ramp(0, 2880));
  block(ring);
  for (let chunk = 0; chunk < 23; chunk += 1) ring.write(ramp(chunk * 960, 960));
  assert.equal(ring.stats.jumps, 1, 'the ring was full once');
  // The chunk that did not fit found the ring cut back so far that it filled it to the target.
  assert.equal(ring.level, 2880);
  // What plays next is the newest sound, fading in.
  const out = block(ring);
  near(out.left[127] as number, ((22 * 960 - 1920 + 127) << 16 >> 16) / 32768);
  near(out.left[0] as number, ((22 * 960 - 1920) << 16 >> 16) / 32768 / BLOCK);

  // A ring that is merely much too full, without being full: the same cut.
  const late = new AudioRing({ sampleRate: RATE });
  late.write(ramp(0, 9600));
  block(late);
  assert.equal(late.stats.jumps, 1);
  assert.equal(late.level, 2880 - BLOCK);
  assert.equal(late.stats.dropped, 0, 'no single sample is dropped on top of the cut');

  // One chunk larger than the whole ring: its newest part is kept.
  const small = new AudioRing({ sampleRate: RATE, capacityMs: 100 });
  small.write(ramp(0, 6000));
  assert.equal(small.level, 4800);
  assert.equal(small.stats.received, 6000);
});

test('a sound card with other block sizes is served as well', () => {
  const ring = new AudioRing({ sampleRate: 44_100 });
  ring.write(ramp(1, 3500));
  for (const size of [128, 256, 1, 441]) {
    const left = new Float32Array(size);
    const right = new Float32Array(size);
    ring.read(left, right);
    assert.ok(left.some((sample) => sample !== 0));
  }
  assert.equal(ring.level, 3500 - 128 - 256 - 1 - 441);
});
