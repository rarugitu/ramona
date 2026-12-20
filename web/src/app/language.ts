// The language of the interface: English or Polish. The choice made in the
// header is kept on this device; without one, the browser's own list of
// languages decides, and English is the default.
//
// The choice is read once, when the page starts: the views are built once
// and keep their texts, so a new choice takes effect by loading the page
// again (see `switchLanguage` in `main.ts`).

export const LANGUAGES = ['en', 'pl'] as const;
export type Language = (typeof LANGUAGES)[number];

/** Where the choice is kept: read before anything is drawn, so it has to be at hand at once. */
export const LANGUAGE_KEY = 'ramona-language';

/** Each language under its own name. */
export const LANGUAGE_NAMES: Record<Language, string> = { en: 'English', pl: 'Polski' };

/** What the switch to each language does, said in that language. */
export const LANGUAGE_OFFERS: Record<Language, string> = { en: 'Show Ramona in English', pl: 'Pokaż Ramonę po polsku' };

function isLanguage(value: unknown): value is Language {
  return typeof value === 'string' && (LANGUAGES as readonly string[]).includes(value);
}

/**
 * The language for a stored choice and the browser's languages, most
 * preferred first: the choice if there is one, else the first of the
 * browser's languages that Ramona has, else English.
 */
export function pickLanguage(stored: string | null, browser: readonly string[]): Language {
  if (isLanguage(stored)) return stored;
  for (const tag of browser) {
    const primary = tag.toLowerCase().split('-')[0];
    if (isLanguage(primary)) return primary;
  }
  return 'en';
}

function storedChoice(): string | null {
  try {
    return typeof localStorage === 'undefined' ? null : localStorage.getItem(LANGUAGE_KEY);
  } catch {
    // Storage can be switched off; the browser's languages decide then.
    return null;
  }
}

function browserLanguages(): readonly string[] {
  if (typeof navigator === 'undefined') return [];
  return navigator.languages.length > 0 ? navigator.languages : [navigator.language];
}

/** The language of this page, decided once when it starts. */
export const language: Language = pickLanguage(storedChoice(), browserLanguages());

/**
 * The locale for dates and times: the browser's own if it is of the page's
 * language, so that its regional customs stay, else the page's language.
 */
export const dateLocale: string = ((): string => {
  const first = browserLanguages()[0];
  return first !== undefined && first.toLowerCase().split('-')[0] === language ? first : language;
})();

/** Keeps a choice for the next start. False if the browser does not let the page keep it. */
export function storeLanguage(choice: Language): boolean {
  try {
    localStorage.setItem(LANGUAGE_KEY, choice);
    return true;
  } catch {
    return false;
  }
}
