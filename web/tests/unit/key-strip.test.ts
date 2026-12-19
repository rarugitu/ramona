// The on-screen keys (requirement IN-2): from presses to raw key codes.

import assert from 'node:assert/strict';
import { test } from 'node:test';

import { Core } from '../../src/core/core.ts';
import { parseKeyMap } from '../../src/core/machine-json.ts';
import { functionKey, isModifier, PAD_KEYS, RAW, RESET_KEYS, STICKY_KEYS, StickyKeys, type KeyChange } from '../../src/app/key-strip.ts';
import { DRAWING_ROWS, DRAWING_WIDTH, DRAWN_KEYS, keyName, keyNames } from '../../src/app/keyboard-layout.ts';
import { builtCore } from './helpers.ts';

const down = (raw: number): KeyChange => ({ raw, down: true });
const up = (raw: number): KeyChange => ({ raw, down: false });

test('the raw key codes are those of the core', async () => {
  const keys = parseKeyMap(await (await Core.load(builtCore())).keyMap());
  const legend = (raw: number): string | undefined => keys.find((key) => key.raw === raw)?.legend;
  assert.deepEqual(
    Object.fromEntries(Object.entries(RAW).map(([name, raw]) => [name, legend(raw)])),
    {
      escape: 'Esc',
      delete: 'Del',
      f1: 'F1',
      help: 'Help',
      leftShift: 'left Shift',
      rightShift: 'right Shift',
      capsLock: 'Caps Lock',
      ctrl: 'Ctrl',
      leftAlt: 'left Alt',
      rightAlt: 'right Alt',
      leftAmiga: 'left Amiga',
      rightAmiga: 'right Amiga',
    },
  );
  for (let number = 1; number <= 10; number += 1) assert.equal(legend(functionKey(number)), `F${number}`);
  const pad = PAD_KEYS.flat();
  assert.equal(new Set(pad).size, pad.length);
  assert.deepEqual(
    keys.filter((key) => key.legend.startsWith('numeric pad')).map((key) => key.raw).filter((raw) => !pad.includes(raw)),
    [],
    'the strip has every key of the numeric pad',
  );
});

test('every Amiga key has a key on the host, and is in the drawing once, with no overlap', async () => {
  const keys = parseKeyMap(await (await Core.load(builtCore())).keyMap());
  assert.equal(keys.length, 96);
  assert.deepEqual(keys.filter((key) => keyNames(key.codes, false).length === 0), []);
  assert.deepEqual([...DRAWN_KEYS].map((key) => key.raw).sort((a, b) => a - b), keys.map((key) => key.raw).sort((a, b) => a - b));
  const taken = new Set<string>();
  for (const key of DRAWN_KEYS) {
    assert.ok(key.x >= 0 && key.x + key.width <= DRAWING_WIDTH && key.row + key.rows <= DRAWING_ROWS, `key ${key.raw} is inside`);
    for (let x = key.x; x < key.x + key.width; x += 1) {
      for (let row = key.row; row < key.row + key.rows; row += 1) {
        assert.ok(!taken.has(`${x},${row}`), `key ${key.raw} overlaps another at ${x}, ${row}`);
        taken.add(`${x},${row}`);
      }
    }
  }
  // A name that is only the code would be a gap in the names, except where the code is what is printed on the key.
  for (const key of keys) {
    for (const code of key.codes) if (!/^(F\d+|OSLeft|OSRight)$/.test(code) && !/^(Tab|Enter|Backspace|Delete|Insert|Help)$/.test(code)) assert.notEqual(keyName(code, false), code);
  }
  assert.equal(keyName('MetaLeft', true), 'Left Command');
  assert.equal(keyName('MetaLeft', false), 'Left Windows');
});

test('a sticky key stays down for the next key, and goes up after it', () => {
  const keys = new StickyKeys();
  assert.deepEqual(keys.toggle(RAW.leftAmiga), [down(0x66)]);
  assert.deepEqual(keys.toggle(RAW.leftShift), [down(0x60)]);
  assert.deepEqual(keys.latched, [0x66, 0x60]);
  assert.deepEqual(keys.press(functionKey(3)), [down(0x52)]);
  assert.deepEqual(keys.release(functionKey(3)), [up(0x52), up(0x66), up(0x60)]);
  assert.deepEqual(keys.latched, []);
  // Pressed twice it goes up at once.
  keys.toggle(RAW.ctrl);
  assert.deepEqual(keys.toggle(RAW.ctrl), [up(0x63)]);
  // A key of the user's own keyboard counts as the next key too; a modifier does not.
  keys.toggle(RAW.rightAmiga);
  assert.deepEqual(keys.release(0x60, false), []);
  assert.deepEqual(keys.release(0x20, false), [up(0x67)]);
  assert.ok(STICKY_KEYS.every(isModifier));
});

test('the keyboard reset holds its three keys, whichever were down already, and leaves none down', () => {
  const keys = new StickyKeys();
  assert.deepEqual(keys.pressReset(), RESET_KEYS.map(down));
  assert.deepEqual(keys.releaseReset(), [up(0x67), up(0x66), up(0x63)]);
  keys.toggle(RAW.leftAmiga);
  keys.toggle(RAW.leftAlt);
  assert.deepEqual(keys.pressReset(), [down(0x63), down(0x67)]);
  assert.deepEqual(keys.releaseReset(), [up(0x67), up(0x66), up(0x63), up(0x64)]);
  assert.deepEqual(keys.latched, []);
  keys.toggle(RAW.ctrl);
  keys.forget();
  assert.deepEqual(keys.latched, [], 'a machine that is gone holds nothing');
});
