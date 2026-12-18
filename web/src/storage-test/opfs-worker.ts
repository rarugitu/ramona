// Writes one text file into the origin private file system. A worker is
// needed because older Safari versions can write such files only through a
// synchronous handle, which exists in workers alone.

// Makes this file a module, so that its names stay its own.
export {};

declare const self: DedicatedWorkerGlobalScope;

interface WriteRequest {
  name: string;
  text: string;
}

self.onmessage = (event: MessageEvent<WriteRequest>) => {
  void (async () => {
    try {
      const root = await navigator.storage.getDirectory();
      const handle = await root.getFileHandle(event.data.name, { create: true });
      const access = await handle.createSyncAccessHandle();
      try {
        const bytes = new TextEncoder().encode(event.data.text);
        access.truncate(0);
        access.write(bytes, { at: 0 });
        access.flush();
      } finally {
        access.close();
      }
      self.postMessage({ ok: true });
    } catch (error) {
      self.postMessage({ ok: false, error: error instanceof Error ? error.message : String(error) });
    }
  })();
};
