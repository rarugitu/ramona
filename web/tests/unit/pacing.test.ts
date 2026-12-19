import assert from 'node:assert/strict';
import { test } from 'node:test';

import { EARLY_MS, MAX_FRAMES_PER_TICK, MAX_LAG_FRAMES, Pacer, PAL_FRAME_MS, SpeedMeter } from '../../src/emu/pacing.ts';

const near = (actual: number, expected: number, slack = 1e-6): void => {
  assert.ok(Math.abs(actual - expected) <= slack, `${actual} is not ${expected}`);
};

/**
 * Drives a pacer the way the worker does, with a clock of its own: each
 * turn runs the fields that are due (at most `MAX_FRAMES_PER_TICK`), each
 * costing `cost(index)` milliseconds, and then sleeps until the next is
 * due, waking `late` milliseconds after that.
 */
function simulate(
  pacer: Pacer,
  until: number,
  cost: (frame: number) => number,
  late = 0,
): { frames: number; now: number; mostInARow: number } {
  let now = 0;
  let frames = 0;
  let mostInARow = 0;
  pacer.restart(now);
  while (now < until) {
    let ran = 0;
    while (ran < MAX_FRAMES_PER_TICK && pacer.wait(now) <= EARLY_MS) {
      now += cost(frames);
      pacer.ran(pacer.frameMs);
      frames += 1;
      ran += 1;
    }
    mostInARow = Math.max(mostInARow, ran);
    const wait = pacer.wait(now);
    if (wait > EARLY_MS) now += wait - EARLY_MS + late;
  }
  return { frames, now, mostInARow };
}

test('a PAL field is 19.968 ms', () => {
  // 312 lines of 227 colour clocks, at 3,546,895 colour clocks per second.
  near(PAL_FRAME_MS, 19.968, 0.0005);
  near(1000 / PAL_FRAME_MS, 50.08, 0.005);
});

test('a machine that keeps up runs at exactly the speed of a real one', () => {
  const pacer = new Pacer();
  const run = simulate(pacer, 10_000, () => 3);
  // The machine's time is real time, to within one field.
  near(run.frames * PAL_FRAME_MS, run.now, PAL_FRAME_MS);
  assert.equal(pacer.droppedFrames, 0);
  assert.equal(run.mostInARow, 1);
});

test('timers that fire late do not slow the machine down', () => {
  const pacer = new Pacer();
  // Every sleep ends 4 ms late: the next sleep is that much shorter.
  const run = simulate(pacer, 10_000, () => 3, 4);
  near(run.frames * PAL_FRAME_MS, run.now, PAL_FRAME_MS + 4);
  assert.equal(pacer.droppedFrames, 0);
});

test('a hiccup is caught up, two fields at a time', () => {
  const pacer = new Pacer();
  // One field takes 50 ms; that is two and a half fields behind, below the limit.
  const run = simulate(pacer, 5_000, (frame) => (frame === 100 ? 50 : 2));
  near(run.frames * PAL_FRAME_MS, run.now, PAL_FRAME_MS);
  assert.equal(pacer.droppedFrames, 0);
  assert.equal(run.mostInARow, MAX_FRAMES_PER_TICK);
});

test('a debt beyond the limit is dropped and counted', () => {
  const pacer = new Pacer();
  pacer.restart(1000);
  assert.equal(pacer.wait(1000), 0);
  pacer.ran(PAL_FRAME_MS);
  near(pacer.wait(1000), PAL_FRAME_MS);
  near(pacer.wait(1010), PAL_FRAME_MS - 10);
  // Just below the limit, the debt is still owed.
  const limit = 1000 + PAL_FRAME_MS + MAX_LAG_FRAMES * PAL_FRAME_MS - 0.001;
  near(pacer.wait(limit), -MAX_LAG_FRAMES * PAL_FRAME_MS + 0.001);
  assert.equal(pacer.droppedFrames, 0);
  // The tab stood still for a second: fifty fields are given up, and the next is due now.
  const late = 1000 + PAL_FRAME_MS + 1000;
  assert.equal(pacer.wait(late), 0);
  assert.equal(pacer.droppedFrames, 50);
  pacer.ran(PAL_FRAME_MS);
  near(pacer.wait(late), PAL_FRAME_MS);
  assert.equal(pacer.droppedFrames, 50);
});

test('a machine that is too slow never spirals', () => {
  const pacer = new Pacer();
  // Every field takes 30 ms: two thirds of real speed, for ever.
  const run = simulate(pacer, 30_000, () => 30);
  assert.ok(Math.abs(run.frames - 1000) <= 2, `${run.frames} fields in 30 s`);
  // The machine's time plus what was given up is real time: nothing is owed.
  const accounted = (run.frames + pacer.droppedFrames) * PAL_FRAME_MS;
  assert.ok(run.now - accounted >= 0 && run.now - accounted <= (MAX_LAG_FRAMES + 2) * PAL_FRAME_MS);
  assert.ok(pacer.droppedFrames > 400);
  // And the debt never exceeds the limit by more than the fields of one turn.
  assert.ok(-pacer.wait(run.now) <= (MAX_LAG_FRAMES + MAX_FRAMES_PER_TICK) * PAL_FRAME_MS);
});

test('a pause leaves no debt', () => {
  const pacer = new Pacer();
  pacer.restart(0);
  pacer.ran(PAL_FRAME_MS);
  pacer.restart(60_000);
  assert.equal(pacer.wait(60_000), 0);
  assert.equal(pacer.droppedFrames, 0);
});

test('speed is machine time over real time', () => {
  const meter = new SpeedMeter(500);
  let now = 0;
  let sample = null;
  // Full speed: a field every 19.968 ms, 4 ms of work each, one of them 9 ms.
  for (let frame = 0; sample === null; frame += 1) {
    now += PAL_FRAME_MS;
    sample = meter.frame(now, PAL_FRAME_MS, frame === 7 ? 9 : 4);
    assert.ok(frame < 40);
  }
  near(sample.speedPercent, 100, 1e-9);
  near(sample.framesPerSecond, 1000 / PAL_FRAME_MS, 1e-9);
  near(sample.frameMsMax, 9);
  assert.ok(sample.frameMs > 4 && sample.frameMs < 4.3);

  // Two thirds of full speed: a field every 30 ms.
  sample = null;
  while (sample === null) {
    now += 30;
    sample = meter.frame(now, PAL_FRAME_MS, 30);
  }
  near(sample.speedPercent, (PAL_FRAME_MS / 30) * 100, 1e-9);
  near(sample.frameMs, 30);

  // After a restart the first field only marks the beginning.
  meter.restart();
  assert.equal(meter.frame(now + 5_000, PAL_FRAME_MS, 1), null);
  assert.equal(meter.frame(now + 5_020, PAL_FRAME_MS, 1), null);
});
