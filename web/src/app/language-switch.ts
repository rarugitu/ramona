// The switch between the languages of the interface, in the header.
//
// A new language takes effect by loading the page again, because the views
// keep the texts they were built with (see `language.ts`). A game that is
// on is not lost: its resume point is written first, and after the reload
// the game is continued from it.

import { h } from './dom.ts';
import { language, LANGUAGE_NAMES, LANGUAGE_OFFERS, LANGUAGES, storeLanguage, type Language } from './language.ts';
import { log } from './log.ts';
import { continueGame, sessionOwner, writeResumePoint } from './saves.ts';
import { MACHINE_OWNER } from './saves-model.ts';
import { machineState } from './emulator.ts';

/** The game to continue after the reload, kept for this tab only. */
const CONTINUE_KEY = 'ramona-continue-after-language';

function gameIsOn(): boolean {
  const phase = machineState.get().phase;
  return phase === 'running' || phase === 'paused';
}

async function switchTo(choice: Language): Promise<void> {
  if (!storeLanguage(choice)) log('warning', 'The choice of language could not be kept.');
  // The machine by itself has no resume point: only a game is continued.
  if (gameIsOn() && sessionOwner() !== MACHINE_OWNER) {
    await writeResumePoint();
    try {
      sessionStorage.setItem(CONTINUE_KEY, sessionOwner());
    } catch {
      // Without session storage the game waits in the library with "Continue".
    }
  }
  log('info', `Language: ${choice}`);
  window.location.reload();
}

/** The button that shows the interface in the other language. */
export function languageSwitch(): HTMLElement {
  const other = LANGUAGES.find((candidate) => candidate !== language) ?? 'en';
  const control = h(
    'button',
    { type: 'button', class: 'language-switch', lang: other, title: LANGUAGE_OFFERS[other], 'aria-label': LANGUAGE_OFFERS[other] },
    LANGUAGE_NAMES[other],
  );
  control.addEventListener('click', () => void switchTo(other));
  return control;
}

/**
 * After a reload for a new language: continues the game that was on, once
 * the saved states are known. Does nothing otherwise.
 */
export function continueAfterLanguageSwitch(): void {
  let gameId: string | null = null;
  try {
    gameId = sessionStorage.getItem(CONTINUE_KEY);
    sessionStorage.removeItem(CONTINUE_KEY);
  } catch {
    return;
  }
  if (gameId !== null) void continueGame(gameId);
}
