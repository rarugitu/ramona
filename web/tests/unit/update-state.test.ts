// When a newer version is looked for and offered (requirement UPD-1).

import assert from 'node:assert/strict';
import { test } from 'node:test';

import { CHECK_AGAIN_MS, CHECK_EVERY_MS, checkDue, updateNotice } from '../../src/app/update-state.ts';

test('a newer version is looked for now and then, only online and in sight', () => {
  assert.equal(checkDue('timer', CHECK_EVERY_MS - 1, 0, true, true), false);
  assert.equal(checkDue('timer', CHECK_EVERY_MS, 0, true, true), true);
  for (const reason of ['returned', 'online'] as const) {
    assert.equal(checkDue(reason, CHECK_AGAIN_MS - 1, 0, true, true), false);
    assert.equal(checkDue(reason, CHECK_AGAIN_MS, 0, true, true), true);
  }
  assert.equal(checkDue('timer', CHECK_EVERY_MS, 0, false, true), false);
  assert.equal(checkDue('timer', CHECK_EVERY_MS, 0, true, false), false);
});

test('a stored version waits for the user, and never starts while a machine is on', () => {
  assert.equal(updateNotice(false, false, false), 'none');
  assert.equal(updateNotice(false, true, true), 'none');
  assert.equal(updateNotice(true, false, false), 'ready');
  assert.equal(updateNotice(true, true, false), 'machine-on');
  assert.equal(updateNotice(true, true, true), 'machine-on');
  assert.equal(updateNotice(true, false, true), 'applying');
});
