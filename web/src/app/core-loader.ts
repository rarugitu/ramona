// Fetches the core's file from the app's own address and starts it.

import { Core } from '../core/core.ts';
import { CORE_FILE } from './build-info.ts';

export async function loadCore(): Promise<Core> {
  const url = new URL(CORE_FILE, document.baseURI);
  const response = await fetch(url, { credentials: 'omit' });
  if (!response.ok) {
    throw new Error(`The file ${CORE_FILE} could not be fetched (status ${response.status}).`);
  }
  // The bytes are compiled directly, not while streaming: streaming needs
  // the host to label the file as WebAssembly, and not every static host
  // does (constraint A2 in PRD section 9).
  return Core.load(await response.arrayBuffer());
}
