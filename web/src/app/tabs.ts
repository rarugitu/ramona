// Two tabs of Ramona in one browser share one storage, and each shows what
// it has read from there. Whenever one has written something, it tells the
// others, and they read it anew. A tab that heard nothing would go on
// showing, and counting with, what is not there any more.
//
// This keeps the screens in step. It does not keep the storage right: for
// that, every change is worked out inside its own transaction, from what is
// stored at that moment (`library-store.ts`, `saves-store.ts`).

const CHANNEL = 'ramona-storage';

interface Told {
  database: string;
  stores: string[];
}

/** Opened with the first use: this file is also loaded where there are no tabs. */
let channel: BroadcastChannel | null | undefined;

function open(): BroadcastChannel | null {
  if (channel === undefined) channel = typeof BroadcastChannel === 'function' && typeof document === 'object' ? new BroadcastChannel(CHANNEL) : null;
  return channel;
}

/** Tells the other tabs that something in these stores of a database has changed. */
export function tellOtherTabs(database: string, stores: readonly string[]): void {
  try {
    open()?.postMessage({ database, stores: [...stores] } satisfies Told);
  } catch {
    // A page that is going away may not send any more. The next one reads everything anyway.
  }
}

/**
 * Calls `changed` with the names of the stores that another tab has changed.
 * Changes that come quickly one after another are told together. A page that
 * the browser had put away and shows again may have missed some: it is told
 * that everything may have changed (`null`).
 */
export function whenOtherTabsChange(database: string, changed: (stores: ReadonlySet<string> | null) => void): void {
  const heard = new Set<string>();
  let timer: ReturnType<typeof setTimeout> | undefined;
  open()?.addEventListener('message', (event: MessageEvent<Told>) => {
    if (event.data.database !== database) return;
    for (const store of event.data.stores) heard.add(store);
    timer ??= setTimeout(() => {
      timer = undefined;
      const stores = new Set(heard);
      heard.clear();
      changed(stores);
    }, 50);
  });
  window.addEventListener('pageshow', (event) => {
    if (event.persisted) changed(null);
  });
}
