// Reads imported files in a worker of their own. The page stays usable
// meanwhile, whatever is in a file.

import type { FromInspector, InspectedFile, ToInspector } from '../emu/inspect-protocol.ts';
import { CORE_FILE, INSPECT_WORKER_FILE } from './build-info.ts';

interface Waiting {
  resolve(found: InspectedFile): void;
  reject(error: Error): void;
}

let worker: Worker | null = null;
let lastId = 0;
const waiting = new Map<number, Waiting>();

function start(): Worker {
  const made = new Worker(new URL(INSPECT_WORKER_FILE, document.baseURI), { name: 'ramona-inspector' });
  made.onmessage = (event: MessageEvent<FromInspector>) => {
    const answer = event.data;
    const request = waiting.get(answer.id);
    waiting.delete(answer.id);
    if (answer.ok) request?.resolve(answer);
    else request?.reject(new Error(answer.reason));
  };
  made.onerror = (event) => {
    event.preventDefault();
    endInspector(`The files could not be read: ${event.message || 'the script of the worker could not be run'}`);
  };
  return made;
}

/** Reads one file as the user supplied it. The data stays with the caller. */
export function inspectFile(name: string, data: Uint8Array): Promise<InspectedFile> {
  worker ??= start();
  const running = worker;
  lastId += 1;
  const id = lastId;
  return new Promise((resolve, reject) => {
    waiting.set(id, { resolve, reject });
    const request: ToInspector = { id, coreUrl: new URL(CORE_FILE, document.baseURI).href, name, data };
    running.postMessage(request);
  });
}

/** Ends the worker, which frees its memory. The next file starts a new one. */
export function endInspector(reason = 'The import has ended.'): void {
  worker?.terminate();
  worker = null;
  const left = [...waiting.values()];
  waiting.clear();
  for (const request of left) request.reject(new Error(reason));
}
