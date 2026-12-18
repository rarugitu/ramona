// The Help view: about this version, "Copy diagnostics", and the ROM guide.
//
// The guide is the text of `docs/rom-guide.md`, converted when the app is
// built and shipped inside it, so it is readable offline and cannot drift
// from the repository's copy (requirement ROM-9).

import { html as guideHtml, sections as guideSections, title as guideTitle } from 'virtual:rom-guide';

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
  const view = viewFrame('help', texts.help.heading, aboutPanel(), diagnostics.panel, guidePanel());
  // The text describes the moment it is made, so it is made anew whenever
  // the view is opened.
  view.onShow = diagnostics.refresh;
  return view;
}
