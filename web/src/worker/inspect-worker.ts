// The worker that reads the files a user imports into the game library, so
// that a large or a hostile file never holds up the page. It has a core of
// its own and answers one request after another.

import { Core, describeError } from '../core/core.ts';
import type { FromInspector, ToInspector } from '../emu/inspect-protocol.ts';

declare const self: DedicatedWorkerGlobalScope;

let core: Promise<Core> | null = null;

async function load(url: string): Promise<Core> {
  const response = await fetch(url, { credentials: 'omit' });
  if (!response.ok) throw new Error(`The core could not be fetched (status ${response.status}).`);
  // Compiled from the bytes, not while streaming: see `core-loader.ts`.
  return Core.load(await response.arrayBuffer());
}

self.onmessage = async (event: MessageEvent<ToInspector>) => {
  const { id, coreUrl, name, data } = event.data;
  let answer: FromInspector;
  let transfer: Transferable[] = [];
  try {
    core ??= load(coreUrl);
    const ready = await core.catch((error: unknown) => {
      // The next request tries again.
      core = null;
      throw error;
    });
    const found = await ready.inspectDisks(name, data);
    answer = { id, ok: true, ...found };
    transfer = [...found.images.map((image) => image.buffer), ...(found.picture === null ? [] : [found.picture.buffer])];
  } catch (error) {
    answer = { id, ok: false, reason: describeError(error) };
  }
  self.postMessage(answer, transfer);
};
