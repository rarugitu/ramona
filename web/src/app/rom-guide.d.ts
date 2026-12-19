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

// The description of the file of saves, converted from
// `web/docs/saves-file.md` when the app is built.
declare module 'virtual:saves-format' {
  /** The title of the page: its first heading. */
  export const title: string;
  /** The page without its title, as HTML. Heading ids start with `guide-saves-`, and links inside the page are app routes. */
  export const html: string;
}

// The pages of `web/docs/` that Help shows: `help.md`, `changelog.md` and
// `notices.md`, with the texts of the licences the notices name.
declare module 'virtual:help-pages' {
  interface Page {
    title: string;
    /** The page without its title, as HTML. */
    html: string;
    /** Its sections: title and the anchor of the route `#/help/<anchor>`. */
    sections: { title: string; anchor: string }[];
  }
  export const help: Page;
  export const changelog: Page;
  export const notices: Page & { licences: { name: string; text: string }[] };
}
