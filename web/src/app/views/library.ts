// The Library view. Games cannot be imported yet, so this is an empty state
// that says so and points at what can be done now.

import { h } from '../dom.ts';
import { texts } from '../texts.ts';
import { machineSummaryList, section, viewFrame, viewLink, type View } from './common.ts';

export function libraryView(): View {
  const t = texts.library;
  return viewFrame(
    'library',
    t.heading,
    section(t.emptyHeading, h('p', {}, t.empty)),
    section(t.nowHeading, h('p', {}, t.now), h('p', {}, viewLink('roms', t.goToRoms))),
    section(t.machinesHeading, machineSummaryList(false)),
  );
}
