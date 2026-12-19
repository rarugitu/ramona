// When Ramona recommends to install it (requirement DATA-7).

import assert from 'node:assert/strict';
import { test } from 'node:test';

import { adviseInstalling } from '../../src/app/storage-status.ts';

test('installing is recommended while the data is not protected, and not to the installed app', () => {
  assert.equal(adviseInstalling('not-asked', false), true);
  assert.equal(adviseInstalling('declined', false), true);
  assert.equal(adviseInstalling('protected', false), false);
  // A browser that does not say is not told to be unsafe.
  assert.equal(adviseInstalling('unknown', false), false);
  assert.equal(adviseInstalling('declined', true), false);
});
