// The Help view (requirements DOC-1, DOC-3 and UPD-3): getting started,
// importing, controls with the keyboard map, the two kinds of saves,
// troubleshooting, legal notes, about this version and what is new in it,
// "Copy diagnostics", the ROM guide, the description of the file of saves,
// and the licences.
//
// The texts of `web/docs/help.md`, `changelog.md` and `notices.md` are
// converted when the app is built, like the guide.
//
// The guide is the text of `docs/rom-guide.md`, converted when the app is
// built and shipped inside it, so it is readable offline and cannot drift
// from the repository's copy (requirement ROM-9). The description of the
// file of saves is `web/docs/saves-file.md`, brought in the same way
// (requirement DATA-8).

import * as helpPages from 'virtual:help-pages';
import * as guides from 'virtual:rom-guide';
import * as savesFormats from 'virtual:saves-format';

import { APP_VERSION, buildId, REPOSITORY_URL } from '../build-info.ts';
import { diagnosticsText } from '../diagnostics.ts';
import { button, h, uniqueId } from '../dom.ts';
import { log } from '../log.ts';
import { language } from '../language.ts';
import { coreState } from '../state.ts';
import { texts } from '../texts.ts';
import { section, viewFrame, viewLink, type View } from './common.ts';
import { keyboardMap, shortcutTable } from './keyboard-map.ts';

// The documents in the language of the page.
const { help, changelog, notices, amiga } = helpPages[language];
const { html: guideHtml, sections: guideSections, title: guideTitle } = guides[language];
const { html: savesFormatHtml, title: savesFormatTitle } = savesFormats[language];

function aboutPanel(): HTMLElement {
  const t = texts.help;
  const core = h('p', {});
  coreState.watch((state) => {
    core.textContent = state.status === 'ready' ? t.coreVersion(state.version) : t.coreMissing;
  });
  return section(
    t.aboutHeading,
    h('p', { class: 'lead' }, texts.app.description),
    h('p', {}, t.status),
    h('p', { id: 'about-version' }, t.version(APP_VERSION, buildId())),
    core,
    h('p', {}, t.licence, ' ', h('a', { href: REPOSITORY_URL, target: '_blank', rel: 'noopener noreferrer' }, t.repository), '.'),
    h('p', {}, t.thirdParty, ' ', viewLink('help', t.noticesLink, 'notices', 'plain')),
    h('p', {}, t.privacy),
    h('p', {}, texts.app.footer),
  );
}

/** A panel whose heading the route `#/help/<anchor>` leads to. */
function anchored(anchor: string, heading: string, ...children: (HTMLElement | null)[]): HTMLElement {
  return h('section', { class: 'panel guide-panel' }, h('h2', { id: `guide-${anchor}`, tabindex: '-1' }, heading), ...children);
}

/** One of our own documents, converted by our own build: safe to insert as HTML. */
function page(html: string, className = 'help-text'): HTMLElement {
  const element = h('div', { class: className });
  element.innerHTML = html;
  return element;
}

/** Requirement DOC-1: the licence of Ramona, and whose other work is in it. */
function noticesPanel(): HTMLElement {
  return anchored(
    'notices',
    notices.title,
    page(notices.html),
    ...notices.licences.map((licence) => h('details', { class: 'licence' }, h('summary', {}, licence.name), h('pre', { tabindex: '0', role: 'region', 'aria-label': licence.name }, licence.text))),
  );
}

/** Requirement IN-1: the keyboard map, and the shortcuts. */
function keyboardPanel(): HTMLElement {
  return anchored('keyboard', texts.keyboardMap.heading, shortcutTable(), keyboardMap().element);
}

/** What Help holds, as links. */
function contentsPanel(): HTMLElement {
  const t = texts.help;
  const titleId = uniqueId('help-contents');
  const entries: [string, string][] = [
    ...help.sections.map((section): [string, string] => [section.title, section.anchor]),
    [texts.keyboardMap.heading, 'keyboard'],
    [amiga.title, 'amiga'],
    [t.savesHeading, 'saves'],
    [t.aboutHeading, 'about'],
    [changelog.title, 'whats-new'],
    [t.diagnosticsHeading, 'diagnostics'],
    [guideTitle, 'rom-guide'],
    [savesFormatTitle, 'saves-format'],
    [notices.title, 'notices'],
  ];
  return h(
    'section',
    { class: 'panel' },
    h(
      'nav',
      { class: 'guide-contents', 'aria-labelledby': titleId },
      h('h2', { id: titleId }, t.pagesHeading),
      h('ul', {}, ...entries.map(([title, anchor]) => h('li', {}, viewLink('help', title, anchor, 'plain')))),
    ),
  );
}

/** Requirement SAVE-6: saves made inside a game, and save states. */
function savesHelpPanel(): HTMLElement {
  const t = texts.help;
  const panel = section(
    t.savesHeading,
    ...t.saves.map((paragraph) => h('p', {}, paragraph)),
    h('p', {}, viewLink('storage', texts.nav.storage, undefined, 'plain'), ' · ', viewLink('help', savesFormatTitle, 'saves-format', 'plain')),
  );
  panel.id = 'help-saves';
  return panel;
}

function savesFormatPanel(): HTMLElement {
  return anchored('saves-format', savesFormatTitle, h('p', { class: 'hint' }, texts.help.formatIntro), page(savesFormatHtml, 'help-page'));
}

function diagnosticsPanel(): { panel: HTMLElement; refresh: () => void } {
  const t = texts.help;
  const areaId = uniqueId('diagnostics');
  const area = h('textarea', { id: areaId, readonly: true, rows: '12', spellcheck: 'false', class: 'diagnostics' });
  const result = h('p', { role: 'status', class: 'hint' });

  const refresh = async (): Promise<string> => {
    const text = await diagnosticsText();
    area.value = text;
    return text;
  };

  const copy = async (): Promise<void> => {
    const text = await refresh();
    try {
      await navigator.clipboard.writeText(text);
      result.textContent = t.copied;
    } catch (error) {
      log('warning', `Copying diagnostics failed: ${error instanceof Error ? error.message : String(error)}`);
      result.textContent = t.copyFailed;
      area.focus();
      area.select();
    }
  };

  const panel = section(
    t.diagnosticsHeading,
    h('p', {}, t.diagnosticsIntro),
    h(
      'p',
      { class: 'buttons' },
      button(t.copyDiagnostics, t.copyDiagnosticsTip, () => void copy()),
      button(t.refreshDiagnostics, t.refreshDiagnosticsTip, () => void refresh(), { class: 'secondary' }),
    ),
    result,
    h('label', { for: areaId, class: 'visually-hidden' }, t.diagnosticsLabel),
    area,
  );
  return { panel, refresh: () => void refresh() };
}

function guidePanel(): HTMLElement {
  const t = texts.help;
  const guide = h('div', { class: 'guide' });
  // Our own document, converted by our own build: safe to insert as HTML.
  guide.innerHTML = guideHtml;
  const contentsId = uniqueId('guide-contents');
  const contents = h(
    'nav',
    { class: 'guide-contents', 'aria-labelledby': contentsId },
    h('h3', { id: contentsId }, t.contents),
    h('ul', {}, ...guideSections.map((entry) => h('li', {}, viewLink('help', entry.title, entry.anchor, 'plain')))),
  );
  // The route `#/help/rom-guide` leads to this heading.
  const heading = h('h2', { id: 'guide-rom-guide', tabindex: '-1' }, guideTitle);
  return h('section', { class: 'panel guide-panel' }, heading, contents, guide);
}

/** Makes the heading of a panel the place that `#/help/<anchor>` leads to. */
function withAnchor(panel: HTMLElement, anchor: string): HTMLElement {
  const heading = panel.querySelector('h2');
  if (heading !== null) {
    heading.id = `guide-${anchor}`;
    heading.tabIndex = -1;
  }
  return panel;
}

export function helpView(): View {
  const diagnostics = diagnosticsPanel();
  const start = h('section', { class: 'panel guide-panel help-start' }, page(help.html));
  const view = viewFrame(
    'help',
    texts.help.heading,
    contentsPanel(),
    start,
    keyboardPanel(),
    anchored('amiga', amiga.title, page(amiga.html)),
    withAnchor(savesHelpPanel(), 'saves'),
    withAnchor(aboutPanel(), 'about'),
    anchored('whats-new', changelog.title, page(changelog.html)),
    withAnchor(diagnostics.panel, 'diagnostics'),
    guidePanel(),
    savesFormatPanel(),
    noticesPanel(),
  );
  // The text describes the moment it is made, so it is made anew whenever
  // the view is opened.
  view.onShow = diagnostics.refresh;
  return view;
}
