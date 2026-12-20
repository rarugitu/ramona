import assert from 'node:assert/strict';
import { test } from 'node:test';

import { hasCombination } from '../../src/app/keycaps.ts';
import { LANGUAGES, pickLanguage } from '../../src/app/language.ts';

test('a stored choice decides the language', () => {
  assert.equal(pickLanguage('pl', ['en-US']), 'pl');
  assert.equal(pickLanguage('en', ['pl-PL', 'pl']), 'en');
});

test('without a choice the first of the browser languages that Ramona has decides', () => {
  assert.equal(pickLanguage(null, ['pl-PL', 'en']), 'pl');
  assert.equal(pickLanguage(null, ['PL']), 'pl');
  assert.equal(pickLanguage(null, ['de-DE', 'pl', 'en']), 'pl');
  assert.equal(pickLanguage(null, ['en-GB', 'pl']), 'en');
  assert.equal(pickLanguage(null, ['de', 'fr']), 'en');
  assert.equal(pickLanguage(null, []), 'en');
});

test('a choice that is not a language of Ramona counts as none', () => {
  assert.equal(pickLanguage('de', ['pl-PL']), 'pl');
  assert.equal(pickLanguage('', []), 'en');
  assert.deepEqual([...LANGUAGES], ['en', 'pl']);
});

test('key combinations are found in text, and ordinary words are not', () => {
  for (const text of ['Ctrl+Alt+K gives it back', 'press Control+Option+L', 'Esc releases the mouse', 'with the Tab key', 'Ctrl+Alt+1 to 0', 'Ctrl+Alt+Comma', 'Shift+F10', '(Ctrl+Alt+U)', 'F1 to F10', 'od F1 do F10', 'Ctrl+Alt+1 do 0']) {
    assert.ok(hasCombination(text), text);
  }
  for (const text of ['Escape velocity', 'Table', 'a Control panel', 'Alt text', 'Ctrl', 'Option A', 'version 1+2', 'F1 Grand Prix', 'F1 or F2', 'from 1 to 0', 'DF0 to DF1']) {
    assert.ok(!hasCombination(text), text);
  }
});
