// The Storage view: whether the app is stored for offline use, whether the
// browser protects Ramona's data, and how much space is used.

import { button, h, setChildren } from '../dom.ts';
import { applyUpdate, offlineState, type OfflineState } from '../offline.ts';
import { storedRoms } from '../state.ts';
import { requestProtection, storageState, type StorageState } from '../storage-status.ts';
import { texts } from '../texts.ts';
import { section, viewFrame, viewLink, type View } from './common.ts';

/** The offline status in plain words, for this view and for the footer. */
export function offlineMessage(state: OfflineState): string {
  const t = texts.offline;
  switch (state.status) {
    case 'unsupported':
      return t.unsupported;
    case 'storing':
      return t.storing;
    case 'ready':
      return t.ready;
    case 'other-version':
      return t.otherVersion;
    case 'failed':
      return t.failed(state.reason);
  }
}

function offlinePanel(): HTMLElement {
  const t = texts.offline;
  const body = h('div', {});
  offlineState.watch((state) => {
    const update = state.status === 'ready' && state.updateWaiting;
    setChildren(
      body,
      h('p', { class: `offline offline-${state.status}` }, offlineMessage(state)),
      state.status === 'ready' ? h('p', { class: 'hint' }, t.readyDetail) : null,
      state.status === 'failed' ? h('p', { class: 'hint' }, t.failedDetail) : null,
      update ? h('p', {}, t.updateWaiting) : null,
      update ? h('p', {}, button(t.applyUpdate, applyUpdate)) : null,
    );
  });
  return section(t.heading, body);
}

function protectionText(state: StorageState): string {
  const t = texts.storage;
  switch (state.protection) {
    case 'protected':
      return t.protected;
    case 'not-asked':
    case 'declined':
      return t.notProtected;
    case 'unknown':
      return t.unknown;
  }
}

function protectionPanel(): HTMLElement {
  const t = texts.storage;
  const body = h('div', {});
  // The button stays in place while the texts around it change, so that
  // keyboard focus is not lost when the answer arrives.
  const ask = button(t.ask, () => void requestProtection('user'));
  const statusText = h('p', { class: 'protection' });
  const detail = h('p', { class: 'hint' });
  const announce = h('p', { role: 'status', class: 'hint' });
  body.append(statusText, detail, h('p', {}, ask), announce);

  storageState.watch((state) => {
    statusText.textContent = protectionText(state);
    statusText.dataset['protection'] = state.protection;
    detail.textContent =
      state.protection === 'not-asked' ? t.notAskedYet : state.protection === 'declined' ? t.refused : '';
    detail.hidden = detail.textContent === '';
    const canAsk = state.protection === 'not-asked' || state.protection === 'declined';
    ask.hidden = !canAsk && !state.asking;
    ask.disabled = state.asking;
    announce.textContent = state.asking ? t.asking : '';
  });
  return section(t.protectionHeading, body);
}

function spacePanel(): HTMLElement {
  const t = texts.storage;
  const usage = h('p', {});
  const roms = h('p', {});
  storageState.watch((state) => {
    usage.textContent =
      state.usage !== null && state.quota !== null ? t.usage(state.usage, state.quota) : t.usageUnknown;
  });
  storedRoms.watch((stored) => {
    roms.textContent = t.roms(
      stored.length,
      stored.reduce((sum, rom) => sum + rom.size, 0),
    );
  });
  return section(t.spaceHeading, usage, roms, h('p', {}, viewLink('roms', t.manageRoms)));
}

export function storageView(): View {
  return viewFrame(
    'storage',
    texts.storage.heading,
    h('p', { class: 'lead' }, texts.storage.local),
    offlinePanel(),
    protectionPanel(),
    spacePanel(),
  );
}
