// Start of the app: builds the frame, shows the views, and sets the core,
// the storage and the offline copy in motion.

import { APP_VERSION } from './build-info.ts';
import { startDataWatch } from './data-watch.ts';
import { append, h } from './dom.ts';
import { startEmulatorWatch } from './emulator.ts';
import { collectDroppedFiles } from './file-drop.ts';
import { importFromLibrary, importRomsFromMachine } from './intake.ts';
import { watchKeycaps } from './keycaps.ts';
import { language } from './language.ts';
import { continueAfterLanguageSwitch, languageSwitch } from './language-switch.ts';
import { startLibrary } from './library.ts';
import { log } from './log.ts';
import { offlineState, startOffline, watchForUpdates } from './offline.ts';
import { parseRoute, routeHash, VIEWS, type Route, type ViewName } from './router.ts';
import { startSaves } from './saves.ts';
import { importFiles, startCore, startStore } from './state.ts';
import { refreshStorageState } from './storage-status.ts';
import { texts } from './texts.ts';
import type { View } from './views/common.ts';
import { goneNotice } from './views/data-notices.ts';
import { helpView } from './views/help.ts';
import { libraryView } from './views/library.ts';
import { machineView, offerDroppedDisk } from './views/machine.ts';
import { profilesView } from './views/profiles.ts';
import { romsView } from './views/roms.ts';
import { updateNoticeBar } from './views/update-notice.ts';
import { offlineMessage, storageView } from './views/storage.ts';

function buildFrame(root: HTMLElement): { main: HTMLElement; links: Map<ViewName, HTMLAnchorElement> } {
  const links = new Map<ViewName, HTMLAnchorElement>();
  const list = h('ul', {});
  for (const view of VIEWS) {
    const link = h('a', { href: routeHash(view) }, texts.nav[view]);
    links.set(view, link);
    list.append(h('li', {}, link));
  }

  const main = h('main', { id: 'content', tabindex: '-1' });
  const offline = h('p', { role: 'status', id: 'offline-status' });
  offlineState.watch((state) => {
    offline.textContent = offlineMessage(state);
    offline.dataset['status'] = state.status;
  });

  // The address after the `#` belongs to the router, so the skip link moves
  // the focus itself instead of jumping to an anchor.
  const skip = h('a', { href: '#content', class: 'skip-link' }, texts.app.skipToContent);
  skip.addEventListener('click', (event) => {
    event.preventDefault();
    main.focus();
  });

  root.replaceChildren();
  append(
    root,
    skip,
    h(
      'header',
      { class: 'app-header' },
      h(
        'p',
        { class: 'brand' },
        h('span', { class: 'brand-name' }, texts.app.name),
        ' ',
        // Requirement UPD-3: the version, and what is new in it.
        h('a', { class: 'brand-version', href: routeHash('help', 'whats-new') }, texts.app.preview(APP_VERSION)),
      ),
      h('nav', { 'aria-label': texts.app.mainNavigation, class: 'app-nav' }, list),
    ),
    updateNoticeBar(),
    goneNotice(),
    main,
    h(
      'footer',
      { class: 'app-footer' },
      offline,
      h('p', {}, texts.app.footerFiles),
      h('p', {}, texts.app.footer),
      h('p', {}, languageSwitch()),
    ),
  );
  return { main, links };
}

function startRouter(views: Map<ViewName, View>, links: Map<ViewName, HTMLAnchorElement>): void {
  let shown: ViewName | null = null;

  const show = (route: Route, moveFocus: boolean): void => {
    for (const [name, view] of views) {
      view.element.hidden = name !== route.view;
      const link = links.get(name);
      if (name === route.view) link?.setAttribute('aria-current', 'page');
      else link?.removeAttribute('aria-current');
    }
    const view = views.get(route.view);
    if (view === undefined) return;
    document.title = texts.app.title(view.title);
    view.onShow?.();

    // A place inside the view, such as a section of the ROM guide.
    const target =
      route.anchor === null ? null : document.getElementById(route.view === 'roms' ? `needs-rom-${route.anchor}` : `guide-${route.anchor}`);
    if (target !== null) {
      target.scrollIntoView();
      target.focus({ preventScroll: true });
    } else if (moveFocus) {
      // Keyboard and screen-reader users land on the heading of the new view.
      window.scrollTo(0, 0);
      view.element.querySelector<HTMLElement>('h1')?.focus({ preventScroll: true });
    }
    if (shown !== route.view) log('info', `View: ${route.view}`);
    shown = route.view;
  };

  window.addEventListener('hashchange', () => show(parseRoute(window.location.hash), true));
  show(parseRoute(window.location.hash), false);
}

/**
 * Dropping files anywhere on the page takes them in. What they are taken
 * for depends on the view: on the Library view they are games, on the
 * Machine view a dropped file is a disk for the first drive, and everywhere
 * else they are ROMs. Files that look like ROMs are ROMs everywhere.
 */
function startDropTarget(): void {
  const overlay = h('div', { class: 'drop-overlay', hidden: true, 'aria-hidden': 'true' }, texts.roms.dropHere);
  document.body.append(overlay);
  let depth = 0;

  const hasFiles = (event: DragEvent): boolean => event.dataTransfer?.types.includes('Files') ?? false;
  const currentView = (): ViewName => parseRoute(window.location.hash).view;

  window.addEventListener('dragenter', (event) => {
    if (!hasFiles(event)) return;
    event.preventDefault();
    depth += 1;
    const view = currentView();
    overlay.textContent = view === 'machine' ? texts.machine.dropHere : view === 'library' ? texts.library.dropHere : texts.roms.dropHere;
    overlay.hidden = false;
  });
  window.addEventListener('dragleave', (event) => {
    if (!hasFiles(event)) return;
    depth = Math.max(0, depth - 1);
    if (depth === 0) overlay.hidden = true;
  });
  // Without this the browser would leave the app and open the dropped file.
  window.addEventListener('dragover', (event) => {
    if (!hasFiles(event)) return;
    event.preventDefault();
    if (event.dataTransfer !== null) event.dataTransfer.dropEffect = 'copy';
  });
  window.addEventListener('drop', (event) => {
    if (event.dataTransfer === null || !hasFiles(event)) return;
    event.preventDefault();
    depth = 0;
    overlay.hidden = true;
    const view = currentView();
    // The files are taken from the event now; reading them goes on afterwards.
    const disk = event.dataTransfer.files[0];
    const collected = collectDroppedFiles(event.dataTransfer);
    if (view === 'machine') {
      void importRomsFromMachine(collected).then((roms) => {
        if (!roms && disk !== undefined) offerDroppedDisk(disk);
      });
      return;
    }
    if (view === 'library') {
      void importFromLibrary(collected);
      return;
    }
    if (view !== 'roms') window.location.hash = routeHash('roms');
    void importFiles(collected);
  });
}

function start(): void {
  const root = document.getElementById('app');
  if (root === null) throw new Error('The page has no place for the app.');

  window.addEventListener('error', (event) => log('error', `Uncaught: ${event.message}`));
  window.addEventListener('unhandledrejection', (event) => {
    const reason: unknown = event.reason;
    log('error', `Unhandled: ${reason instanceof Error ? reason.message : String(reason)}`);
  });

  document.documentElement.lang = language;
  log('info', `Ramona ${APP_VERSION} started.`);
  const { main, links } = buildFrame(root);
  const views = new Map<ViewName, View>();
  for (const view of [libraryView(), machineView(), profilesView(), romsView(), storageView(), helpView()]) {
    views.set(view.name, view);
    view.element.hidden = true;
    main.append(view.element);
  }
  startRouter(views, links);
  watchKeycaps(document.body);
  startDropTarget();
  startEmulatorWatch();
  watchForUpdates();
  document.documentElement.dataset['app'] = 'started';

  // These run side by side; each reports its own result on the screen.
  void startCore();
  void startStore()
    // The saved states after the library: they are kept with its games.
    .then((database) => (database === null ? undefined : startLibrary(database).then(() => startSaves(database))))
    .then(continueAfterLanguageSwitch)
    .then(startDataWatch)
    .then(refreshStorageState);
  void startOffline();
}

try {
  start();
} catch (error) {
  const root = document.getElementById('app') ?? document.body;
  root.replaceChildren(
    h(
      'div',
      { class: 'fatal', role: 'alert' },
      h('h1', {}, texts.app.startFailed),
      h('p', {}, error instanceof Error ? error.message : String(error)),
    ),
  );
}
