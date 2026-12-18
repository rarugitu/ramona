// A test hook for the app's storage. It is not part of the app and is never
// shipped: the tests bundle this file themselves and run it inside the page,
// to put a made-up ROM record into the app's real storage.
//
// It exists because no real Kickstart may be in the repository, so the tests
// cannot make the app keep a ROM by importing one.

import { RomStore } from '../../../src/app/rom-store.ts';

export interface TestHooks {
  RomStore: typeof RomStore;
}

(globalThis as typeof globalThis & { __ramonaTest?: TestHooks }).__ramonaTest = { RomStore };
