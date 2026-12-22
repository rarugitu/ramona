// Which view is shown. The address carries it after the `#`, as `#/roms` or
// `#/help/aros-rom`: that needs nothing from the host and works in any
// folder (constraint A2 in PRD section 9).

export const VIEWS = ['library', 'machine', 'profiles', 'roms', 'storage', 'help'] as const;
export type ViewName = (typeof VIEWS)[number];

export interface Route {
  view: ViewName;
  /** A place inside the view, such as a section of the ROM guide. */
  anchor: string | null;
}

export const DEFAULT_VIEW: ViewName = 'library';

/** Reads a route from the part of an address after the `#`. Anything unknown leads to the default view. */
export function parseRoute(hash: string): Route {
  const parts = hash.replace(/^#\/?/, '').split('/');
  const name = parts[0] ?? '';
  const view = (VIEWS as readonly string[]).includes(name) ? (name as ViewName) : DEFAULT_VIEW;
  const anchor = parts[1] !== undefined && /^[\w-]+$/.test(parts[1]) ? parts[1] : null;
  return { view, anchor };
}

export function routeHash(view: ViewName, anchor?: string): string {
  return anchor === undefined ? `#/${view}` : `#/${view}/${anchor}`;
}
