// The Machine view: a placeholder until there is a core to switch on.

import { h } from '../dom.ts';
import { texts } from '../texts.ts';
import { machineSummaryList, section, viewFrame, viewLink, type View } from './common.ts';

export function machineView(): View {
  const t = texts.machine;
  return viewFrame(
    'machine',
    t.heading,
    section(t.placeholderHeading, h('p', {}, t.placeholder)),
    section(t.presetsHeading, machineSummaryList(true), h('p', {}, viewLink('roms', t.goToRoms))),
  );
}
