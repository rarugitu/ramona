// The ROM guide, converted from `docs/rom-guide.md` when the app is built.
// The build supplies this module (see `scripts/build.ts`).
declare module 'virtual:rom-guide' {
  /** The title of the guide: its first heading. */
  export const title: string;
  /** The guide without its title, as HTML. Heading ids start with `guide-`, and links inside the guide are app routes. */
  export const html: string;
  /** The sections of the guide: title and the anchor of the route `#/help/<anchor>`. */
  export const sections: { title: string; anchor: string }[];
}
