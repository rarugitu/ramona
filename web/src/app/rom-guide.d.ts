// The ROM guide, converted from `docs/rom-guide.md` when the app is built.
// The build supplies this module (see `scripts/build.ts`).
// Each module has one export for each language of the interface; the
// documents of every language have the same heading ids.
declare module 'virtual:rom-guide' {
  interface Guide {
    /** The title of the guide: its first heading. */
    title: string;
    /** The guide without its title, as HTML. Heading ids start with `guide-`, and links inside the guide are app routes. */
    html: string;
    /** The sections of the guide: title and the anchor of the route `#/help/<anchor>`. */
    sections: { title: string; anchor: string }[];
  }
  export const en: Guide;
  export const pl: Guide;
}

// The description of the file of saves, converted from
// `web/docs/saves-file.md` when the app is built.
declare module 'virtual:saves-format' {
  interface Format {
    /** The title of the page: its first heading. */
    title: string;
    /** The page without its title, as HTML. Heading ids start with `guide-saves-`, and links inside the page are app routes. */
    html: string;
  }
  export const en: Format;
  export const pl: Format;
}

// The pages of `web/docs/` that Help shows: `help.md`, `changelog.md`,
// `notices.md` with the texts of the licences the notices name, and
// `amiga.md`.
declare module 'virtual:help-pages' {
  interface Page {
    title: string;
    /** The page without its title, as HTML. */
    html: string;
    /** Its sections: title and the anchor of the route `#/help/<anchor>`. */
    sections: { title: string; anchor: string }[];
  }
  interface Pages {
    help: Page;
    changelog: Page;
    notices: Page & { licences: { name: string; text: string }[] };
    amiga: Page;
  }
  export const en: Pages;
  export const pl: Pages;
}
