// The Help view: about this version, the two kinds of saves, "Copy
// diagnostics", the ROM guide and the description of the file of saves.
//
// The guide is the text of `docs/rom-guide.md`, converted when the app is
// built and shipped inside it, so it is readable offline and cannot drift
// from the repository's copy (requirement ROM-9). The description of the
// file of saves is `web/docs/saves-file.md`, brought in the same way
// (requirement DATA-8).

import { html as guideHtml, sections as guideSections, title as guideTitle } from 'virtual:rom-guide';
import { html as savesFormatHtml, title as savesFormatTitle } from 'virtual:saves-format';

import { APP_VERSION, buildId, REPOSITORY_URL } from '../build-info.ts';
import { diagnosticsText } from '../diagnostics.ts';
import { button, h, uniqueId } from '../dom.ts';
import { log } from '../log.ts';
import { coreState } from '../state.ts';
import { texts } from '../texts.ts';
import { section, viewFrame, viewLink, type View } from './common.ts';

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
    h('p', {}, t.thirdParty),
    h('p', {}, t.privacy),
    h('p', {}, texts.app.footer),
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
  const page = h('div', { class: 'help-page' });
  // Our own document, converted by our own build: safe to insert as HTML.
  page.innerHTML = savesFormatHtml;
  // The route `#/help/saves-format` leads to this heading.
  const heading = h('h2', { id: 'guide-saves-format', tabindex: '-1' }, savesFormatTitle);
  return h('section', { class: 'panel guide-panel' }, heading, h('p', { class: 'hint' }, texts.help.formatIntro), page);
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
      button(t.copyDiagnostics, () => void copy()),
      button(t.refreshDiagnostics, () => void refresh(), { class: 'secondary' }),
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

export function helpView(): View {
  const diagnostics = diagnosticsPanel();
  const view = viewFrame('help', texts.help.heading, aboutPanel(), savesHelpPanel(), diagnostics.panel, guidePanel(), savesFormatPanel());
  // The text describes the moment it is made, so it is made anew whenever
  // the view is opened.
  view.onShow = diagnostics.refresh;
  return view;
}
