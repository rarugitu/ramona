// The bar below the header that says that a newer version is stored
// (requirement UPD-1), or that this is one (UPD-3). It offers to start the
// newer version, never while a machine is on, and says what is new.

import { APP_VERSION, buildId } from '../build-info.ts';
import { button, h, relabel } from '../dom.ts';
import { applyUpdate, newerVersions, updateBlocked, updateState } from '../offline.ts';
import { texts } from '../texts.ts';
import { viewLink } from './common.ts';

const t = texts.offline;

/** The build that ran here last, to notice that this is another one. */
const BUILD_KEY = 'ramona.last-build';

/** Whether another build of Ramona ran in this browser before this one. Remembers this one. */
function justUpdated(): boolean {
  try {
    const last = localStorage.getItem(BUILD_KEY);
    localStorage.setItem(BUILD_KEY, buildId());
    return last !== null && last !== buildId();
  } catch {
    // No storage, as in some private windows: nothing is said then.
    return false;
  }
}

export function updateNoticeBar(): HTMLElement {
  const said = h('p', { role: 'status' });
  const now = button(t.updateNow, t.updateNowTip, () => void applyUpdate());
  const later = button(
    t.updateLater,
    t.updateLaterTip,
    () => {
      dismissed = newerVersions.get();
      refresh();
      // The button is gone: the focus goes on to the content.
      document.getElementById('content')?.focus();
    },
    { class: 'secondary' },
  );
  const news = viewLink('help', t.whatsNew, 'whats-new', 'plain');
  const bar = h('div', { class: 'update-notice', role: 'region', 'aria-label': t.noticeLabel }, said, now, news, later);

  /** Which newer version the user has put off, by its number; 0 is the notice that this one is new. */
  let dismissed: number | null = null;
  let updated = justUpdated();
  const refresh = (): void => {
    const state = updateState.get();
    if (state !== 'none') updated = false;
    const about = state === 'none' && updated;
    bar.dataset['state'] = about ? 'updated' : state;
    bar.hidden = dismissed === newerVersions.get() || (state === 'none' && !updated);
    said.textContent = bar.hidden
      ? ''
      : about
        ? t.updated(APP_VERSION)
        : state === 'ready'
          ? updateBlocked.get()
            ? t.noticeBlocked
            : t.noticeReady
          : state === 'machine-on'
            ? t.noticeMachineOn
            : t.noticeApplying;
    now.hidden = about;
    now.disabled = state !== 'ready';
    // What is new in a version is in that version: the link is for the one that runs.
    news.hidden = !about;
    relabel(later, about ? t.close : t.updateLater, about ? t.closeTip : t.updateLaterTip);
    later.hidden = state === 'applying';
  };
  updateState.watch(refresh);
  newerVersions.watch(refresh);
  updateBlocked.watch(refresh);
  return bar;
}
