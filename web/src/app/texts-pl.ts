// The Polish set of texts: an object of the same shape as the English one in
// `texts.ts`, with the same keys, lists and function parameters.

import type { Texts } from './texts.ts';
import { isMac, shortcutModifiers } from './keyboard-layout.ts';

/** The two keys of Ramona's shortcuts, as they are called on the keyboard of this computer. */
const MOD = shortcutModifiers(isMac());

/**
 * The Polish form of a word for a count: the first for 1, the second for
 * 2–4, 22–24, 32–34 and so on (but not 12–14), the third for the rest:
 * 1 plik, 2 pliki, 5 plików.
 */
export function plural(count: number, one: string, few: string, many: string): string {
  const whole = Math.abs(Math.trunc(count));
  if (whole === 1) return one;
  const last = whole % 10;
  const lastTwo = whole % 100;
  return last >= 2 && last <= 4 && (lastTwo < 12 || lastTwo > 14) ? few : many;
}

/** An exact count with a space between thousands: "262 144". */
export function formatCountPl(value: number): string {
  return Math.trunc(value)
    .toString()
    .replace(/\B(?=(\d{3})+(?!\d))/g, ' ');
}

/** A count with the right form of its word: "1 plik", "2 pliki", "1 024 pliki". */
export function counted(count: number, one: string, few: string, many: string): string {
  return `${formatCountPl(count)} ${plural(count, one, few, many)}`;
}

const UNITS = ['KB', 'MB', 'GB', 'TB'] as const;

/**
 * A size for people: "512 KB", "1,5 MB", "5 bajtów". Binary units, as Amiga
 * sizes are quoted in (1 KB = 1024 bajty).
 */
export function formatBytesPl(bytes: number): string {
  if (!Number.isFinite(bytes) || bytes < 0) return '?';
  if (bytes < 1024) return counted(bytes, 'bajt', 'bajty', 'bajtów');
  let value = bytes;
  let unit = -1;
  while (value >= 1024 && unit < UNITS.length - 1) {
    value /= 1024;
    unit += 1;
  }
  const rounded = value >= 100 || Number.isInteger(value) ? Math.round(value).toString() : value.toFixed(1);
  return `${rounded.replace(/\.0$/, '').replace('.', ',')} ${UNITS[unit] as string}`;
}

/** How long ago something happened: "mniej niż minuta", "5 minut", "3 dni 4 godziny". */
export function formatAgePl(milliseconds: number): string {
  if (!Number.isFinite(milliseconds)) return '?';
  const seconds = Math.max(0, Math.floor(milliseconds / 1000));
  if (seconds < 60) return 'mniej niż minuta';
  const minute = (count: number): string => counted(count, 'minuta', 'minuty', 'minut');
  const hour = (count: number): string => counted(count, 'godzina', 'godziny', 'godzin');
  const day = (count: number): string => counted(count, 'dzień', 'dni', 'dni');
  const minutes = Math.floor(seconds / 60);
  if (minutes < 60) return minute(minutes);
  const hours = Math.floor(minutes / 60);
  if (hours < 24) {
    const rest = minutes % 60;
    return rest === 0 ? hour(hours) : `${hour(hours)} ${minute(rest)}`;
  }
  const days = Math.floor(hours / 24);
  const rest = hours % 24;
  return rest === 0 ? day(days) : `${day(days)} ${hour(rest)}`;
}

/** A machine's name after "na": "Amiga 500 Plus" becomes "Amidze 500 Plus". */
function onMachine(name: string): string {
  return name.replace(/^Amiga\b/, 'Amidze');
}

/** "1 z nich nie jest" or "3 z nich nie są": about tracks not in the standard format. */
function notStandard(tracks: number, odd: number): string {
  return tracks === 1
    ? 'Nie jest ona'
    : `${formatCountPl(odd)} z nich ${plural(odd, 'nie jest', 'nie są', 'nie jest')}`;
}

/** "może" or "mogą", agreeing with `notStandard`. */
function can(tracks: number, odd: number): string {
  return tracks === 1 ? 'może' : plural(odd, 'może', 'mogą', 'może');
}

/** The Polish texts. */
export const pl: Texts = {
  app: {
    name: 'Ramona',
    description: 'Emulator Amigi w Twojej przeglądarce.',
    preview: (version: string): string => `Wersja zapoznawcza ${version}`,
    skipToContent: 'Przejdź do treści',
    mainNavigation: 'Główna',
    title: (view: string): string => `${view} · Ramona`,
    startFailed: 'Nie udało się uruchomić Ramony.',
    footer:
      'Ramona to niezależny projekt. Nie jest powiązany z właścicielami znaków towarowych Amiga, z Cloanto ani z Hyperion Entertainment i nie jest przez nich popierany. Nazwa „Amiga” służy wyłącznie do opisu tego, co emuluje to oprogramowanie, a wszystkie znaki towarowe należą do ich właścicieli.',
    footerFiles: 'Ramona nie zawiera żadnego ROM-u ani żadnej gry. Twoje pliki zostają na tym urządzeniu.',
  },

  nav: {
    library: 'Biblioteka',
    machine: 'Maszyna',
    profiles: 'Profile',
    roms: 'ROM-y',
    storage: 'Dane',
    help: 'Pomoc',
  },

  machines: {
    hardware: {
      a500: 'Procesor 68000, chipset OCS, 512 KB pamięci Chip i 512 KB pamięci Slow.',
      a500plus: 'Procesor 68000, chipset ECS, 1 MB pamięci Chip.',
      a1200: 'Procesor 68EC020, chipset AGA, 2 MB pamięci Chip.',
    } as Record<string, string>,
    kickstart: (version: string): string => `Kickstart ${version}`,
    readyWith: (romName: string): string => `Gotowa: ${romName}`,
    needs: (kickstart: string): string => `Wymaga: ${kickstart}`,
    missingFile: (file: string, folder: string): string =>
      `W Amiga Forever to plik ${file} w folderze ${folder}.`,
    alsoAccepted: (kickstarts: string): string => `Zamiast niego można użyć: ${kickstarts}.`,
    alsoStored: (romName: string): string => `Przechowywany jest też: ${romName}.`,
    startsOn: (romName: string): string => `Uruchamia się z wybranym przez Ciebie ROM-em: ${romName}`,
    startsOnHint: 'Ramona nie zna tego ROM-u i nie może powiedzieć, czy maszyna z nim działa.',
    coreLoading: 'Lista maszyn wczytuje się razem z rdzeniem emulacji…',
    coreMissing: 'Lista maszyn jest częścią rdzenia emulacji, którego nie udało się wczytać.',
  },

  library: {
    heading: 'Biblioteka',

    addHeading: 'Dodaj gry',
    addHint:
      'Upuść pliki z obrazami dyskietek albo cały folder w dowolnym miejscu tej strony albo wybierz je tutaj. Ramona czyta pliki ADF i ADZ, archiwa ZIP z plikami ADF w środku oraz pakiety RP9 z grami na dyskietkach. Kopiuje obrazy dyskietek do pamięci tej przeglądarki i informuje, co zostało pominięte. Twoje pliki nie są zmieniane i nie będą już potrzebne.',
    chooseFiles: 'Wybierz pliki…',
    chooseFilesTip: 'Otwiera okno wyboru plików. Wybrane obrazy dyskietek zostają skopiowane do biblioteki w tej przeglądarce; Twoje pliki pozostają bez zmian.',
    chooseFolder: 'Wybierz folder…',
    chooseFolderTip: 'Otwiera okno wyboru folderu. Ramona sprawdza każdy plik w folderze i jego podfolderach i kopiuje do biblioteki obrazy dyskietek, które potrafi odczytać.',
    dropHere: 'Upuść, aby dodać te gry',
    coreLoading: 'Wczytywanie rdzenia emulacji…',
    coreMissing: (reason: string): string =>
      `Nie udało się wczytać rdzenia emulacji, więc nie można sprawdzić plików. ${reason}`,
    coreRetry: 'Spróbuj ponownie',
    coreRetryTip: 'Ponownie próbuje wczytać rdzeń emulacji, którego Ramona potrzebuje do czytania plików i uruchamiania maszyny.',
    coreNotReady: 'Rdzeń emulacji, który czyta pliki, nie jest wczytany.',
    storageFailed: (reason: string): string => `Nie udało się użyć pamięci przeglądarki: ${reason}`,
    actionFailed: (reason: string): string => `To się nie udało: ${reason}`,
    noChecksums: 'Na stronie otwartej w ten sposób ta przeglądarka nie udostępnia sum kontrolnych, więc nie można przechowywać obrazów dyskietek.',
    imageGone: 'Obrazu dyskietki nie ma już w pamięci tej przeglądarki. Zaimportuj plik ponownie.',
    collecting: 'Czytanie upuszczonych plików…',
    examining: (done: number, total: number): string => `Sprawdzanie pliku ${done} z ${total}…`,

    reportHeading: 'Ostatni import',
    reportSummary: (examined: number, games: number, disks: number, already: number, leftOut: number): string => {
      const files = `Sprawdzono ${counted(examined, 'plik', 'pliki', 'plików')}`;
      const parts = [`dodane dyskietki: ${formatCountPl(disks)}${games > 0 ? ` (nowe gry: ${formatCountPl(games)})` : ''}`];
      if (already > 0) parts.push(`już w bibliotece: ${formatCountPl(already)}`);
      parts.push(`pominięte: ${formatCountPl(leftOut)}`);
      return `${files}: ${parts.join(', ')}.`;
    },
    reportEmpty: 'Nie znaleziono żadnych plików w tym, co upuszczono.',
    reportTruncated: (limit: number): string =>
      `Sprawdzono tylko pierwsze ${counted(limit, 'plik', 'pliki', 'plików')}. Resztę dodaj w drugim kroku.`,
    reportClose: 'Zamknij raport',
    reportCloseTip: 'Ukrywa ten raport. Gry zostają w bibliotece.',
    reportAddedHeading: 'Dodane',
    reportAlreadyHeading: 'Już w bibliotece',
    reportLeftOutHeading: 'Pominięte',
    columnGame: 'Gra',
    columnDisks: 'Obrazy dyskietek',
    columnWhat: 'Co się stało',
    columnFile: 'Plik',
    columnReason: 'Powód',
    lineAdded: 'Nowa gra',
    lineAddedLacking: (machine: string): string => `Nowa gra. Jej pakiet prosi o maszynę, której Ramona nie ma: ${machine}. Inną maszynę możesz wybrać w szczegółach gry.`,
    lineExtended: 'Dyskietki dodane do tej gry',
    lineAlready: 'Niczego nie zapisano ponownie',
    reason: {
      tooLarge: (limit: number): string =>
        `Za duży: ponad ${formatBytesPl(limit)}, a tak duży nie jest żaden obraz dyskietki. Pliku nie przeczytano.`,
      unreadable:
        'Nie udało się przeczytać pliku. Jeśli to folder, upuść go w przeglądarce, która umie czytać foldery, albo wybierz jego pliki.',
      plannedLater: 'Obsługa tego formatu jest planowana po wersji 1.0.',
    },

    gamesHeading: 'Gry',
    emptyHeading: 'Nie ma jeszcze gier',
    empty: [
      'Tutaj pojawią się Twoje gry. Ramona nie zawiera żadnych gier: dodaj własne obrazy dyskietek przyciskiem „Wybierz pliki…” powyżej albo upuszczając pliki lub folder na tę stronę.',
      'Do uruchomienia gry potrzebny jest ROM Kickstartu. Jeśli żadnego jeszcze nie ma, widok „ROM-y” podpowie, jak go dodać.',
      'Gry też są chronione prawem autorskim. Dodawaj tylko pliki, do których używania masz prawo: Ramona nie może tego ocenić za Ciebie.',
    ],
    emptyGone: 'Jeśli były tu wcześniej gry, przeglądarka mogła wyczyścić swoją pamięć.',
    emptyGoneLink: 'Co zrobić, gdy gry zniknęły',
    loading: 'Czytanie biblioteki…',
    goToRoms: 'Skonfiguruj ROM-y Kickstartu',
    goToMachine: 'Otwórz widok „Maszyna”',
    search: 'Szukaj',
    searchHint: 'Znajduje tytuły, nazwy obrazów dyskietek i Twoje notatki.',
    sort: 'Sortuj według',
    sortOption: { name: 'Nazwa', played: 'Ostatnio grane', added: 'Ostatnio dodane' },
    shown: (shown: number, total: number): string =>
      shown === total
        ? counted(total, 'gra', 'gry', 'gier')
        : `${formatCountPl(shown)} z ${formatCountPl(total)} ${plural(total, 'gry', 'gier', 'gier')}`,
    noneFound: 'Żadna gra nie pasuje do wyszukiwania.',

    disks: (count: number): string => counted(count, 'dyskietka', 'dyskietki', 'dyskietek'),
    neverPlayed: 'Jeszcze nie grano',
    favourite: 'Ulubiona',
    favouriteTip: 'Oznacza tę grę jako ulubioną albo zdejmuje to oznaczenie. „Pokaż tylko ulubione” pokazuje potem oznaczone gry.',
    favouriteNamed: (title: string): string => `Ulubiona: ${title}`,
    favouritesOnly: 'Pokaż tylko ulubione',
    noteLabel: 'Twoja notatka',
    noteHint: 'Na przykład który klawisz uruchamia grę. Wyszukiwanie ją znajduje, a podczas gry jest na samej górze panelu „Sterowanie” w nakładce.',
    noteStore: 'Zapisz notatkę',
    noteStoreTip: 'Zapisuje notatkę z pola przy tej grze. Puste pole usuwa notatkę.',
    noteStored: 'Notatka została zapisana.',
    noteFailed: 'Notatka nie została zapisana.',
    lastPlayed: (date: string): string => `Ostatnia gra: ${date}`,
    inDrive: (drive: number): string => `Teraz w DF${drive}`,
    play: 'Graj',
    playTip: 'Włącza maszynę z pierwszą dyskietką tej gry w DF0. Gra, która jest teraz włączona, zostaje najpierw zatrzymana, a jej punkt powrotu zapisany. Jeśli brakuje Kickstartu, widok „ROM-y” powie, który dodać.',
    playNamed: (title: string): string => `Graj: ${title}`,
    continue: 'Kontynuuj',
    continueTip: 'Przywraca grę w miejscu, w którym ją przerwano, z jej punktu powrotu. Gra, która jest teraz włączona, zostaje najpierw zatrzymana, a jej punkt powrotu zapisany.',
    continueNamed: (title: string): string => `Kontynuuj grę ${title} tam, gdzie ją przerwano`,
    fromStart: 'Zacznij od początku',
    fromStartTip: 'Uruchamia tę grę od nowa, z pierwszą dyskietką w DF0, z pominięciem jej punktu powrotu.',
    fromStartNamed: (title: string): string => `Zacznij grę ${title} od początku`,
    resumeFrom: (date: string): string => `Przerwano: ${date}`,
    states: (count: number): string => counted(count, 'zapis stanu', 'zapisy stanu', 'zapisów stanu'),
    pictureHeading: 'Obraz',
    pictureHint: 'Obraz, który reprezentuje tę grę w bibliotece. „Automatyczny” to obraz z najnowszego zapisu stanu; zmienia się w miarę grania. Podczas gry przycisk „Użyj obrazu z ekranu” w widoku „Maszyna” bierze obraz z tej chwili.',
    pictureNone: 'Gra dostaje obraz razem ze swoim pierwszym zapisem stanu.',
    pictureAutomatic: 'Automatyczny',
    pictureAutomaticTip: 'Sprawia, że biblioteka pokazuje obraz z najnowszego zapisu stanu; zmienia się on w miarę grania.',
    pictureUseTip: 'Sprawia, że ten obraz reprezentuje grę w bibliotece.',
    pictureChosen: 'Obraz wybrany przez Ciebie',
    pictureCover: 'Twoja okładka',
    coverFile: 'Wybierz plik z obrazem…',
    coverFileTip: 'Otwiera okno wyboru pliku z obrazem, na przykład zdjęciem pudełka. Jego mała kopia reprezentuje potem tę grę w bibliotece.',
    coverFileNamed: (title: string): string => `Wybierz plik z obrazem… dla gry ${title}`,
    coverHint: 'Własny obraz, na przykład zdjęcie pudełka: PNG, JPEG, WebP lub GIF. Ramona trzyma w tej przeglądarce jego małą kopię i nic więcej z tego pliku.',
    coverFailed: 'Obraz się nie zmienił: przeglądarka nie potrafi odczytać tego pliku jako obrazu.',
    pictureChanged: 'Obraz został zmieniony.',
    savesHeading: 'Zapisy',
    savesFacts: (states: number, disks: number): string => {
      const first = states === 0 ? 'Brak zapisów stanu' : counted(states, 'zapis stanu', 'zapisy stanu', 'zapisów stanu');
      const second =
        disks === 0
          ? 'brak dyskietek, na których maszyna coś zapisała'
          : `${counted(disks, 'dyskietka', 'dyskietki', 'dyskietek')}, na ${plural(disks, 'której', 'których', 'których')} maszyna coś zapisała`;
      return `${first}, ${second}.`;
    },
    exportSaves: 'Eksportuj zapisy tej gry',
    exportSavesTip: 'Zapisuje zapisy stanu tej gry i to, co maszyna zapisała na jej dyskietkach, w jednym pliku ZIP przez pobieranie w przeglądarce.',
    exportSavesNamed: (title: string): string => `Eksportuj zapisy gry ${title}`,
    exportSavesHint:
      'Jeden plik z zapisami stanu tej gry i z tym, co maszyna zapisała na jej dyskietkach, do przechowania poza przeglądarką. Nie zawiera Kickstartu ani żadnego zaimportowanego obrazu dyskietki. Odczytuje go „Importuj zapisy” w widoku „Dane”.',
    details: 'Szczegóły',
    detailsTip: 'Pokazuje lub ukrywa szczegóły tej gry: tytuł, notatkę, maszynę, sterowanie, dyskietki, obraz i zapisy.',
    detailsNamed: (title: string): string => `Szczegóły gry ${title}`,
    playFailed: 'Nie udało się uruchomić gry: jej pierwsza dyskietka nie trafiła do stacji.',

    titleLabel: 'Tytuł',
    rename: 'Zmień tytuł',
    renameTip: 'Nadaje grze tytuł wpisany w polu. Enter w polu działa tak samo.',
    renamed: 'Tytuł został zmieniony.',
    renameEmpty: 'Tytuł nie może być pusty.',
    machineLabel: 'Maszyna',
    machineNotAvailable: (name: string): string => `${name} (niedostępna w tej wersji)`,
    spreadDisks: 'Uruchom z dyskietką 2 w DF1',
    spreadHint: 'Wymaga drugiej stacji dyskietek i gry z co najmniej dwiema dyskietkami.',
    settingsLegend: 'Jak uruchamia się ta gra',

    disksHeading: 'Dyskietki',
    diskPlace: (place: number, name: string): string => `Dyskietka ${place}: ${name}`,
    volume: (name: string): string => `Nazwa woluminu: ${name}`,
    blankDisk: 'Pusta, niesformatowana dyskietka.',
    formattedDisk: (name: string): string => `Sformatowana dyskietka na zapisy o nazwie ${name}.`,
    formattedEmpty: 'Nic jeszcze na niej nie zapisano.',
    saveDisk: 'Dyskietka na zapisy.',
    saveDiskWritten: (tracks: number, bitCells: number): string =>
      `${counted(tracks, 'ścieżka', 'ścieżki', 'ścieżek')} ${plural(tracks, 'zawiera', 'zawierają', 'zawiera')} dane.${
        bitCells === 0
          ? ''
          : ` ${notStandard(tracks, bitCells)} w standardowym formacie i nie ${can(tracks, bitCells)} być częścią pliku ADF.`
      }`,
    emptyDisk: 'Wyczyść tę dyskietkę',
    emptyDiskTip: 'Najpierw pyta, potem usuwa wszystko z tej dyskietki na zapisy. Sformatowana dyskietka zostaje ponownie sformatowana ze swoją nazwą.',
    emptyDiskNamed: (name: string): string => `Wyczyść ${name}`,
    emptyConfirm: (name: string, formatted: boolean): string =>
      `Wyczyścić ${name}? Wszystko na tej dyskietce zostanie usunięte. ${formatted ? 'Potem zostanie ponownie sformatowana, z nazwą nadaną jej tutaj.' : 'Potem będzie pustą, niesformatowaną dyskietką.'}`,
    emptyYes: 'Usuń wszystko z dyskietki',
    emptyYesTip: 'Usuwa teraz wszystko z tej dyskietki. Tego nie da się cofnąć.',
    emptyNo: 'Zostaw dyskietkę bez zmian',
    emptyNoTip: 'Zamyka pytanie. Nic nie zostaje usunięte.',
    emptied: (name: string): string => `${name}: dyskietka jest pusta.`,
    unchanged: 'Taka jak przy imporcie.',
    changed: (tracks: number, bitCells: number): string => {
      const count = `${plural(tracks, 'różni', 'różnią', 'różni')} się ${counted(tracks, 'ścieżka', 'ścieżki', 'ścieżek')}`;
      const odd =
        bitCells === 0
          ? ''
          : ` ${notStandard(tracks, bitCells)} w standardowym formacie i nie ${can(tracks, bitCells)} być częścią pliku ADF.`;
      return `Maszyna zapisała coś na tej dyskietce: względem zaimportowanego obrazu ${count}.${odd}`;
    },
    moveUp: 'Przesuń w górę',
    moveUpTip: `Przesuwa tę dyskietkę o jedno miejsce w górę. Kolejność ma znaczenie: „Graj” wkłada dyskietkę 1 do DF0, a ${MOD}+D wkłada kolejne dyskietki po kolei.`,
    moveUpNamed: (name: string): string => `Przesuń ${name} w górę`,
    moveDown: 'Przesuń w dół',
    moveDownTip: `Przesuwa tę dyskietkę o jedno miejsce w dół. Kolejność ma znaczenie: „Graj” wkłada dyskietkę 1 do DF0, a ${MOD}+D wkłada kolejne dyskietki po kolei.`,
    moveDownNamed: (name: string): string => `Przesuń ${name} w dół`,
    split: 'Wydziel jako osobną grę',
    splitTip: 'Wyjmuje tę dyskietkę z tej gry i robi z niej osobną grę w bibliotece. Nic nie zostaje usunięte.',
    splitNamed: (name: string): string => `Wydziel ${name} jako osobną grę`,
    download: 'Pobierz jako ADF',
    downloadTip: 'Zapisuje tę dyskietkę jako plik ADF przez pobieranie w przeglądarce, razem z tym, co zapisała na niej maszyna. Ścieżki w niestandardowym formacie nie mieszczą się w pliku ADF i zostają pominięte.',
    downloadNamed: (name: string): string => `Pobierz ${name} jako ADF`,
    restore: 'Przywróć oryginalną dyskietkę',
    restoreTip: 'Najpierw pyta, potem usuwa wszystko, co maszyna zapisała na tej dyskietce, tak że znów jest zaimportowanym obrazem.',
    restoreNamed: (name: string): string => `Przywróć oryginał dyskietki ${name}`,
    restoreConfirm: (name: string): string =>
      `Przywrócić ${name} do zaimportowanego obrazu? Wszystko, co maszyna zapisała na tej dyskietce, zostanie usunięte.`,
    restoreYes: 'Usuń zmiany',
    restoreYesTip: 'Usuwa teraz to, co maszyna zapisała na tej dyskietce, łącznie z zapisami zrobionymi w grze. Tego nie da się cofnąć.',
    restoreNo: 'Zachowaj zmiany',
    restoreNoTip: 'Zamyka pytanie. Dyskietka zachowuje to, co zapisała na niej maszyna.',
    restored: (name: string): string => `${name} to znów zaimportowany obraz.`,
    writeProtected: 'Zabezpieczona przed zapisem',
    writeProtectedNamed: (name: string): string => `${name}: zabezpieczona przed zapisem`,
    saveDiskHeading: 'Dyskietka na zapisy',
    saveDiskHint:
      'Niektóre gry chcą osobnej dyskietki na zapisy. Sformatowana dyskietka jest gotowa dla Workbencha i dla gier, które zapisują zwykłe pliki; jej nazwa to ta, którą pokazuje Amiga. Pusta dyskietka nie ma na sobie niczego, jak prosto z pudełka: wybierz ją dla gry, która sama formatuje swoją dyskietkę na zapisy.',
    formatName: 'Nazwa sformatowanej dyskietki',
    addFormatted: 'Dodaj sformatowaną dyskietkę',
    addFormattedTip: 'Dodaje do tej gry nową dyskietkę na zapisy, sformatowaną z nazwą z pola, aby Workbench i gry mogły zapisywać na niej pliki.',
    formatAdded: (name: string): string => `Dodano sformatowaną dyskietkę o nazwie ${name}.`,
    formatFailed: 'Nie udało się dodać dyskietki.',
    addBlank: 'Dodaj pustą dyskietkę',
    addBlankTip: 'Dodaje do tej gry nową, niesformatowaną dyskietkę, dla gry, która sama formatuje swoją dyskietkę na zapisy.',
    blankStem: 'Dyskietka na zapisy',
    blankName: (stem: string, number: number): string => (number === 1 ? `${stem}.adf` : `${stem} ${number}.adf`),

    mergeLabel: 'Przenieś te dyskietki do innej gry',
    mergeChoose: 'Wybierz grę…',
    merge: 'Połącz',
    mergeTip: 'Przenosi dyskietki tej gry do gry wybranej na liście, a ta pozycja znika z biblioteki. Dyskietka, którą tamta gra już ma, nie zostaje dodana drugi raz, a to, co maszyna zapisała na tej jej kopii, przepada.',
    removeHeading: 'Usuwanie',
    remove: 'Usuń tę grę…',
    removeTip: 'Najpierw pyta, potem usuwa tę grę i jej obrazy dyskietek z biblioteki. Twoje pliki pozostają nietknięte.',
    removeNamed: (title: string): string => `Usuń ${title}…`,
    removeConfirm: (title: string): string =>
      `Usunąć ${title} z biblioteki? Jej obrazy dyskietek zostaną usunięte z tej przeglądarki, chyba że używa ich inna gra. Twoje pliki pozostaną nietknięte.`,
    removeSaves: (disks: number, states: number): string => {
      const parts = [];
      if (states > 0) parts.push(states === 1 ? 'jej zapis stanu' : `jej ${counted(states, 'zapis stanu', 'zapisy stanu', 'zapisów stanu')}`);
      if (disks > 0) parts.push(`to, co maszyna zapisała na ${disks === 1 ? 'jej dyskietce' : `jej dyskietkach (zmienione: ${formatCountPl(disks)})`}`);
      return `Usuń też ${parts.join(' i ')}`;
    },
    removeSavesHint:
      'Jeśli tego nie zaznaczysz, zostaną w tej przeglądarce i wrócą do gry, gdy ponownie zaimportujesz ten sam obraz dyskietki.',
    removeYes: 'Usuń',
    removeYesTip: 'Usuwa teraz grę z biblioteki. Jej zapisy znikną razem z nią tylko wtedy, gdy zaznaczono to powyżej.',
    removeNo: 'Zostaw',
    removeNoTip: 'Zamyka pytanie. Gra zostaje w bibliotece.',
    removed: (title: string): string => `Usunięto: ${title}.`,

    machinesHeading: 'Maszyny',
  },

  machine: {
    heading: 'Maszyna',

    screenHeading: 'Ekran',
    controlsLabel: 'Zasilanie i sesja',
    start: 'Uruchom',
    startTip: 'Włącza maszynę z modelem i Kickstartem wybranymi na tej stronie oraz z dyskietkami, które są w stacjach.',
    starting: 'Uruchamianie…',
    pause: 'Pauza',
    pauseTip: `Zatrzymuje maszynę w miejscu, w którym jest; „Wznów” pozwala jej działać dalej. Skrót: ${MOD}+P.`,
    resume: 'Wznów',
    resumeTip: `Pozwala wstrzymanej maszynie działać dalej od miejsca, w którym stanęła. Skrót: ${MOD}+P.`,
    speedUp: (factor: number): string => `Prędkość ${factor}×`,
    speedUpTip: `Przyspiesza maszynę: każde naciśnięcie przełącza na kolejną prędkość, 1×, 2× i 4× prędkości prawdziwej maszyny, więc wczytywanie i czekanie mijają szybciej. Powyżej 1× nie ma dźwięku. Każda gra zaczyna z prędkością 1×. Skrót: ${MOD}+T.`,
    reset: 'Reset',
    resetTip: 'Resetuje maszynę: Amiga startuje od nowa ze swojego Kickstartu. Pamięć zachowuje zawartość, a dyskietki zostają w stacjach.',
    powerCycle: 'Wyłącz i włącz',
    powerCycleTip: 'Wyłącza maszynę i od razu włącza ją ponownie: pamięć zostaje wyczyszczona, a dyskietki zostają w stacjach.',
    powerOff: 'Wyłącz',
    powerOffTip: 'Wyłącza maszynę. Najpierw zostaje zapisany punkt powrotu gry, a dyskietki zostają w stacjach.',
    quit: 'Wyjdź do biblioteki',
    quitTip: 'Wyłącza maszynę i wraca do biblioteki. Najpierw zostaje zapisany punkt powrotu gry, więc „Kontynuuj” ją przywróci.',
    fullScreen: 'Pełny ekran',
    fullScreenTip: `Pokazuje obraz na całym ekranie. Esc lub ${MOD}+F z niego wychodzi.`,
    leaveFullScreen: 'Wyjdź z pełnego ekranu',
    leaveFullScreenTip: `Wraca z pełnego ekranu do strony. Esc lub ${MOD}+F działa tak samo.`,
    screenLabel: 'Ekran i klawiatura emulowanej maszyny',
    screenOff: 'Maszyna jest wyłączona.',
    screenStarting: 'Uruchamianie…',
    screenPaused: 'Pauza',
    screenPausedHidden: 'Pauza, bo ta karta była niewidoczna',
    keyboardHint:
      `Kliknij obraz albo przejdź do niego klawiszem Tab: klawiatura należy wtedy do maszyny, łącznie z klawiszem Tab. ${MOD}+K oddaje ją stronie, podobnie jak kliknięcie w dowolnym innym miejscu. Kliknięcie obrazu przekazuje maszynie także mysz; Esc ją odbiera i wtedy nie trafia do gry.`,
    overlayHint:
      `Podczas gry przesuń wskaźnik na dolną część obrazu albo dotknij obrazu, aby otworzyć nakładkę z pauzą, zapisami, dyskietkami, ustawieniami i pełnym ekranem. ${MOD}+O otwiera ją z klawiatury i prowadzi z powrotem do maszyny.`,
    keyboardMapLink: 'Mapa klawiatury i wszystkie skróty',
    shortcutsHint:
      `Więcej skrótów, gdy klawiatura należy do maszyny: ${MOD}+S zapisuje maszynę w obecnym stanie (szybki zapis), ${MOD}+R przywraca szybki zapis (szybkie wczytanie), ${MOD}+U cofa ostatnie wczytanie, ${MOD}+P wstrzymuje i wznawia, ${MOD}+D wkłada następną dyskietkę gry do DF0, ${MOD}+F włącza i wyłącza pełny ekran (Esc też go wyłącza i wtedy nie trafia do gry), ${MOD}+J przełącza klawisze joysticka, ${MOD}+M wycisza dźwięk, ${MOD}+E pokazuje klawisze Amigi pod obrazem.`,
    keyboardCaptured: `Klawiatura należy do maszyny. ${MOD}+K oddaje ją stronie.`,
    mouseCaptured: `Klawiatura i mysz należą do maszyny. Esc zwalnia mysz. ${MOD}+X działa w grze jak Esc.`,
    keyboardReleased: 'Klawiatura znów należy do strony.',

    needsRom: (machine: string, kickstart: string): string =>
      `${machine} nie może wystartować: wymaga ROM-u ${kickstart}, a w tej przeglądarce nie ma żadnego. Ramona nie zawiera Kickstartu; dodaj własny plik w widoku „ROM-y”.`,
    goToRoms: 'Skonfiguruj ROM-y Kickstartu',
    coreLoading: 'Wczytywanie rdzenia emulacji…',
    coreMissing: 'Nie udało się wczytać rdzenia emulacji, więc nie można uruchomić żadnej maszyny.',
    startProblem: {
      romGone: 'Kickstartu nie ma już w pamięci tej przeglądarki. Dodaj go ponownie w widoku „ROM-y”.',
      refused: (message: string): string => `Maszyna nie wystartowała. ${message}`,
      failed: (reason: string): string => `Nie udało się uruchomić maszyny: ${reason}`,
    },
    continueAfterCrash: (title: string): string => `Kontynuuj grę ${title} od punktu powrotu`,
    continueAfterCrashTip: 'Uruchamia grę ponownie od jej ostatniego punktu powrotu.',
    crashed: (reason: string): string =>
      `Emulacja zatrzymała się z powodu błędu w Ramonie i maszyna jest wyłączona. Stacje dyskietek są teraz puste. To, co maszyna zapisała na dyskietkach, zostało zachowane, z wyjątkiem tego, co zapisała w ostatniej sekundzie przed zatrzymaniem. Możesz ponownie uruchomić maszynę. Jeśli zgłaszasz ten problem, dołącz poniższe informacje: ${reason}`,

    statusLabel: 'Stan maszyny',
    powerLight: (state: 'off' | 'on' | 'dim'): string =>
      `Dioda zasilania: ${{ off: 'zgaszona', on: 'świeci', dim: 'przygaszona' }[state]}`,
    driveLightsLabel: 'Stacje dyskietek',
    driveLight: (drive: number, state: 'empty' | 'idle' | 'busy', cylinder: number): string => {
      const name = `DF${drive}`;
      if (state === 'empty') return `${name}: pusta`;
      return state === 'busy' ? `${name}: pracuje, ścieżka ${cylinder}` : `${name}: bezczynna`;
    },
    speedOff: 'Nie działa',
    speedPaused: 'Pauza',
    speedMeasuring: 'Prędkość: pomiar…',
    speed: (percent: number, fast: boolean, factor: number): string =>
      `Prędkość: ${percent}% prawdziwej maszyny${fast ? ', szybkie wczytywanie' : ''}${factor > 1 ? `, ustawiono ${factor}×` : ''}`,
    dropped: (frames: number): string => counted(frames, 'pominięta klatka', 'pominięte klatki', 'pominiętych klatek'),
    sound: {
      idle: 'Dźwięk: włączy się razem z maszyną',
      on: 'Dźwięk: włączony',
      muted: 'Dźwięk: wyciszony',
      waiting: 'Dźwięk: czeka na przeglądarkę. Kliknij obraz, aby mógł się włączyć.',
      unavailable: (reason: string): string => `Brak dźwięku: ${reason}. Maszyna działa bez niego.`,
    },

    modelHeading: 'Model',
    modelLegend: 'Którą maszynę uruchomić',
    modelLocked: 'Wszystko to można zmienić, gdy maszyna jest wyłączona.',
    modelLockedGame: (title: string): string =>
      `Wszystko to można zmienić, gdy maszyna jest wyłączona. Dla gry ${title} można to zmienić także w jej szczegółach w bibliotece, również teraz: zmiana obowiązuje wtedy od następnego uruchomienia.`,
    screenshot: 'Zapisz zrzut ekranu',
    screenshotTip: 'Zapisuje obecny obraz z ekranu jako plik PNG przez pobieranie w przeglądarce.',
    screenshotName: (title: string | null, now: Date): string => {
      const name = title === null ? '' : `-${title.replace(/[^A-Za-z0-9]+/g, '-').replace(/^-+|-+$/g, '').slice(0, 40)}`;
      const two = (value: number): string => String(value).padStart(2, '0');
      const time = `${now.getFullYear()}-${two(now.getMonth() + 1)}-${two(now.getDate())}-${two(now.getHours())}${two(now.getMinutes())}${two(now.getSeconds())}`;
      return `ramona${name === '-' ? '' : name}-${time}.png`;
    },
    screenshotSaved: (name: string): string => `Plik ${name} został przekazany przeglądarce do pobrania.`,
    screenshotFailed: 'Nie ma obrazu do zapisania.',
    tryOther: (title: string): string =>
      `Gra ${title} się nie uruchamia albo źle wygląda? Może potrzebować innej maszyny. Zacznie się wtedy od początku, a biblioteka zapamięta maszynę.`,
    tryOn: (machine: string): string => `Spróbuj na ${onMachine(machine)}`,
    tryOnTip: 'Ustawia tę maszynę dla gry i uruchamia na niej grę od początku. Biblioteka zapamięta ten wybór.',
    setupHeading: 'Zapisz tę konfigurację',
    setupIntro:
      'Tworzy w bibliotece nową pozycję z tego, co jest tu ustawione: model z jego Kickstartem i pamięcią, sterowanie oraz dyskietki w stacjach w obecnym stanie. Nowa pozycja dostaje własne dyskietki, więc to, co maszyna zapisze później, zostaje przy pozycji, na której grano. Dyskietki do DF2 i DF3 wkłada się ręcznie podczas gry.',
    setupTitle: 'Tytuł nowej pozycji',
    setupSave: 'Zapisz jako nową pozycję',
    setupSaveTip: 'Tworzy w bibliotece nową pozycję z tytułem z pola, tą konfiguracją i dyskietkami w stacjach w obecnym stanie. Pozycja dostaje własne dyskietki.',
    setupName: (title: string): string => `${title} (moja konfiguracja)`,
    setupNeedsDisk: 'Najpierw włóż dyskietkę do DF0: pozycja w bibliotece zaczyna się od swojej pierwszej dyskietki.',
    setupSaved: (title: string): string => `${title} jest już w bibliotece. Maszyna działa dalej z dyskietkami, które ma.`,
    setupFailed: 'Pozycja nie została utworzona.',
    setupNoTitle: 'Nowa pozycja potrzebuje tytułu.',
    notAvailable: 'Niedostępne w tej wersji',
    checkRom:
      'Maszyna uruchamia się także bez dyskietki: aby sprawdzić, czy Kickstart działa, uruchom maszynę z pustymi stacjami i poczekaj na obraz z prośbą o dyskietkę.',

    drivesHeading: 'Stacje dyskietek',
    drivesIntro:
      'Dyskietka pochodzi z biblioteki albo z pliku: pliku ADF lub ADZ, archiwum ZIP albo pakietu RP9, który zostaje wtedy dodane do biblioteki jak przy każdym imporcie. Możesz też upuścić plik w dowolnym miejscu tej strony: trafi do DF0. To, co maszyna zapisuje na dyskietce, jest przechowywane w tej przeglądarce i wraca razem z dyskietką; zaimportowany obraz nigdy się nie zmienia.',
    playing: (title: string): string => `Uruchomiona gra: ${title}`,
    driveName: (drive: number): string => `DF${drive}`,
    driveEmpty: 'Brak dyskietki w stacji.',
    driveHolds: (name: string): string => `Dyskietka: ${name}`,
    driveGame: (place: number, of: number, title: string): string =>
      of === 1 ? `Dyskietka gry ${title}.` : `Dyskietka ${place} z ${of} gry ${title}.`,
    driveNotConnected: 'Ta stacja nie jest podłączona do działającej maszyny. Włożona teraz dyskietka będzie w niej przy następnym uruchomieniu.',
    insert: 'Włóż dyskietkę…',
    insertTip: 'Otwiera okno wyboru pliku: wybrany plik ADF, ADZ, ZIP lub RP9 zostaje dodany do biblioteki i trafia do tej stacji.',
    insertNamed: (drive: number): string => `Włóż dyskietkę do DF${drive}…`,
    reading: 'Czytanie dyskietki…',
    eject: 'Wysuń',
    ejectTip: 'Wyjmuje dyskietkę z tej stacji. To, co maszyna na niej zapisała, zostaje przechowane i wraca razem z dyskietką.',
    ejectNamed: (drive: number): string => `Wysuń dyskietkę z DF${drive}`,
    swapLabel: (title: string): string => `Inne dyskietki gry ${title}:`,
    swap: (place: number, name: string): string => `Dyskietka ${place}: ${name}`,
    swapTip: 'Wkłada tę dyskietkę do stacji w miejsce tej, która tam jest.',
    swapNamed: (place: number, name: string, drive: number): string => `Włóż dyskietkę ${place}, ${name}, do DF${drive}`,
    swapped: (name: string, drive: number): string => `${name} jest w DF${drive}.`,
    noDiskIn: (drive: number): string => `W DF${drive} nie ma dyskietki. Aby zagrać, naciśnij „Graj” w bibliotece.`,
    noOtherDisk: 'Ta gra nie ma innej dyskietki do włożenia.',
    libraryLabel: (drive: number): string => `Dyskietka z biblioteki dla DF${drive}`,
    libraryChoose: 'Wybierz dyskietkę z biblioteki…',
    libraryInsert: 'Włóż ją',
    libraryInsertTip: 'Wkłada dyskietkę wybraną na liście do tej stacji w miejsce tej, która tam jest.',
    libraryInsertNamed: (drive: number): string => `Włóż wybraną dyskietkę do DF${drive}`,
    libraryEmpty: 'W bibliotece nie ma jeszcze dyskietek.',
    writeProtected: 'Zabezpieczona przed zapisem',
    writeProtectedNamed: (drive: number): string => `DF${drive}: zabezpieczona przed zapisem`,
    download: 'Pobierz dyskietkę jako ADF',
    downloadTip: 'Zapisuje dyskietkę z tej stacji jako plik ADF przez pobieranie w przeglądarce, razem z tym, co zapisała na niej maszyna. Ścieżki w niestandardowym formacie nie mieszczą się w pliku ADF i zostają pominięte.',
    downloadNamed: (drive: number): string => `Pobierz dyskietkę z DF${drive} jako ADF`,
    storingChanges: 'Przechowywanie zmian, które maszyna wprowadziła na tej dyskietce…',
    changesStored: (tracks: number, bitCells: number): string => {
      const count = `${plural(tracks, 'różni', 'różnią', 'różni')} się ${counted(tracks, 'ścieżka', 'ścieżki', 'ścieżek')}`;
      const odd =
        bitCells === 0
          ? ''
          : ` ${notStandard(tracks, bitCells)} w standardowym formacie (to własny format gry albo zabezpieczenie przed kopiowaniem): Ramona przechowuje takie ścieżki w niezmienionej postaci, a plik ADF nie może ich pomieścić.`;
      return `Maszyna zapisała coś na tej dyskietce: względem zaimportowanego obrazu ${count}. Zmiany są przechowywane w tej przeglądarce i wracają razem z dyskietką.${odd}`;
    },
    emptyNamed: (drive: number): string => `Wyczyść dyskietkę w DF${drive}`,
    emptyRunning: 'Uruchomiona gra może się pogubić przez tę zmianę.',
    saveDiskStored: 'Dyskietka na zapisy. Jej zawartość jest przechowywana w tej przeglądarce.',
    changesNotStored: (reason: string): string =>
      `Nie udało się przechować w tej przeglądarce tego, co maszyna zapisała na tej dyskietce: ${reason} Dane są trzymane w pamięci i nastąpi kolejna próba. Dla bezpieczeństwa pobierz dyskietkę jako ADF.`,
    restore: 'Przywróć oryginalną dyskietkę',
    restoreTip: 'Najpierw pyta, potem usuwa wszystko, co maszyna zapisała na tej dyskietce, tak że znów jest zaimportowanym obrazem.',
    restoreNamed: (drive: number): string => `Przywróć oryginał dyskietki w DF${drive}`,
    restoreConfirm: (name: string): string =>
      `Przywrócić ${name} do zaimportowanego obrazu? Wszystko, co maszyna zapisała na tej dyskietce, zostanie usunięte. Uruchomiona gra może się pogubić przez tę zmianę.`,
    restoreYes: 'Usuń zmiany',
    restoreYesTip: 'Usuwa teraz to, co maszyna zapisała na tej dyskietce, łącznie z zapisami zrobionymi w grze. Tego nie da się cofnąć.',
    restoreNo: 'Zachowaj zmiany',
    restoreNoTip: 'Zamyka pytanie. Dyskietka zachowuje to, co zapisała na niej maszyna.',
    restored: (name: string): string => `${name} to znów zaimportowany obraz.`,
    downloaded: (name: string): string => `Plik ${name} został przekazany przeglądarce do pobrania.`,
    downloadedPartly: (name: string, tracks: number): string =>
      `Plik ${name} został przekazany przeglądarce do pobrania. ${
        tracks === 1
          ? 'Brakuje w nim 1 ścieżki zapisanej przez maszynę: nie da się jej przechować w pliku ADF'
          : `Brakuje w nim ${formatCountPl(tracks)} ścieżek zapisanych przez maszynę: nie da się ich przechować w pliku ADF`
      } (to niestandardowy format, jakiego używają zabezpieczenia przed kopiowaniem).`,
    downloadFailed: 'Nie udało się utworzyć pliku z dyskietki.',
    inserted: (name: string, drive: number): string => `${name} jest w DF${drive}.`,
    insertedFrom: (name: string, packing: string, drive: number): string =>
      `${name} jest w DF${drive} (rozpakowano ${packing === 'zip' ? 'z archiwum ZIP' : 'ze skompresowanego pliku'}).`,
    otherImages: (names: string): string =>
      `Plik zawiera więcej obrazów dyskietek, które dodano razem z nim do biblioteki: ${names}.`,
    noImage: 'Nie włożono dyskietki: plik nie zawiera obrazu dyskietki, który Ramona potrafi odczytać.',
    noDrive: 'Nie włożono dyskietki: działająca maszyna nie ma tej stacji.',
    noMemory: 'Nie włożono dyskietki: brakuje na nią pamięci. Zamknij inne karty albo wczytaj Ramonę ponownie i spróbuj jeszcze raz.',
    badChanges: 'Nie włożono dyskietki: tego, co przechowano dla tej dyskietki, nie udało się połączyć z jej obrazem.',
    skippedHeading: 'Pominięte',
    columnFile: 'Plik',
    columnReason: 'Powód',
    tooLarge: (limit: number): string =>
      `Plik jest większy niż ${formatBytesPl(limit)}, a tak duży nie jest żaden obraz dyskietki. Pliku nie przeczytano.`,
    readFailed: (reason: string): string => `Nie udało się włożyć dyskietki do stacji: ${reason}`,
    dropHere: 'Upuść, aby włożyć tę dyskietkę do DF0',

    settingsHeading: 'Dźwięk, sterowanie i obraz',
    volume: 'Głośność',
    mute: 'Wycisz',
    joystickHint:
      'Gdy to jest włączone, klawisze z wybranego układu poruszają joystickiem i nie trafiają do klawiatury Amigi. Gdy jest wyłączone, są zwykłymi klawiszami.',
    showBorder: 'Pokaż ramkę wokół obrazu',
    keyStrip: 'Pokaż klawisze Amigi pod obrazem',
    scaling: 'Obraz',
    scalingOption: {
      sharp: 'Wypełnij miejsce, ostre piksele',
      smooth: 'Wypełnij miejsce, wygładzone piksele',
      whole: 'Tylko całkowite powiększenia',
    },
    pauseWhenHidden: 'Wstrzymuj, gdy ta karta lub okno jest niewidoczne',
  },

  roms: {
    heading: 'ROM-y Kickstartu',
    aboutHeading: 'Czego Ramona potrzebuje od Ciebie',
    about: [
      'ROM Kickstartu to oprogramowanie systemowe wbudowane w każdą Amigę. Emulowana maszyna nie wystartuje bez niego, a Ramona nie zawiera żadnego.',
      'ROM-y Kickstartu są chronione prawem autorskim, więc plik musi być Twój. Używaj tylko plików, do których używania masz prawo. Kickstart może pochodzić z takich źródeł:',
    ],
    sources: [
      'Amiga Forever, komercyjny pakiet firmy Cloanto. Jego pliki ROM są w folderze Amiga Files/Shared/rom.',
      'Twoja własna Amiga: ROM można odczytać z prawdziwej maszyny.',
      'Darmowy ROM AROS, który może zastąpić Kickstart. Jego rozpoznawanie jest planowane i nie jest częścią tej wersji Ramony.',
    ],
    licence:
      'Ramona nie ocenia, czy Twoje użycie ROM-u mieści się w jego licencji. Sprawdzenie tego należy do Ciebie, na przykład w umowie licencyjnej Amiga Forever.',
    local:
      'Twoje pliki nigdy nie opuszczają tego urządzenia. Ramona sprawdza je tutaj, w Twojej przeglądarce, i trzyma te, których może użyć, w pamięci przeglądarki.',
    guideLink: 'Przeczytaj przewodnik po ROM-ach: który plik jest dla której maszyny i gdzie go znaleźć',

    importHeading: 'Dodaj pliki ROM',
    importHint:
      'Upuść pliki albo cały folder w dowolnym miejscu tej strony, na przykład folder rom z Amiga Forever. Ramona sprawdza wszystko, zachowuje ROM-y, których może użyć, i informuje, co zostało pominięte. Nazwy plików nie mają znaczenia.',
    chooseFiles: 'Wybierz pliki…',
    chooseFilesTip: 'Otwiera okno wyboru plików. Ramona sprawdza wybrane pliki i zachowuje w tej przeglądarce ROM-y Kickstartu, których może użyć.',
    chooseFolder: 'Wybierz folder…',
    chooseFolderTip: 'Otwiera okno wyboru folderu, na przykład folderu rom z Amiga Forever. Ramona sprawdza każdy plik w nim i zachowuje ROM-y, których może użyć.',
    dropHere: 'Upuść, aby dodać te pliki',
    coreMissing: (reason: string): string =>
      `Nie udało się wczytać rdzenia emulacji, więc nie można sprawdzić plików. ${reason}`,
    coreRetry: 'Spróbuj ponownie',
    coreRetryTip: 'Ponownie próbuje wczytać rdzeń emulacji, którego Ramona potrzebuje do sprawdzania plików i uruchamiania maszyny.',
    coreLoading: 'Wczytywanie rdzenia emulacji…',
    examining: (done: number, total: number): string => `Sprawdzanie pliku ${done} z ${total}…`,
    readingFolder: 'Czytanie upuszczonych plików…',

    reportHeading: 'Ostatni import',
    reportNone: 'W tej sesji niczego nie zaimportowano.',
    reportSummary: (examined: number, kept: number, already: number, leftOut: number): string => {
      const files = `Sprawdzono ${counted(examined, 'plik', 'pliki', 'plików')}`;
      const parts = [`zachowane: ${formatCountPl(kept)}`];
      if (already > 0) parts.push(`już przechowywane: ${formatCountPl(already)}`);
      parts.push(`pominięte: ${formatCountPl(leftOut)}`);
      return `${files}: ${parts.join(', ')}.`;
    },
    reportEmptyDrop: 'Nie znaleziono żadnych plików w tym, co upuszczono.',
    reportTruncated: (limit: number): string =>
      `Sprawdzono tylko pierwsze ${counted(limit, 'plik', 'pliki', 'plików')}. Upuść mniejszy folder, na przykład sam folder rom.`,
    reportKeptHeading: 'Zachowane',
    reportLeftOutHeading: 'Pominięte',
    columnFile: 'Plik',
    columnVerdict: 'Co to jest',
    columnDetail: 'Szczegóły',
    verdict: {
      added: 'Zachowany',
      alreadyStored: 'Już przechowywany',
      encoded: 'Zakodowany ROM',
      otherMachine: 'ROM innej maszyny',
      unrecognised: 'Nierozpoznany ROM',
      notARom: 'To nie jest ROM',
      unknownKind: 'Nie do użycia w tej wersji',
      failed: 'Nie udało się sprawdzić',
    },
    unrecognisedName: (sha1: string, size: number): string => `Nierozpoznany ROM ${sha1.slice(0, 8)} (${formatBytesPl(size)})`,
    keep: 'Zachowaj mimo to',
    keepTip: 'Zapisuje ten nierozpoznany ROM w tej przeglądarce, aby można go było wybrać dla maszyny w widoku „Maszyna”.',
    keepNamed: (file: string): string => `Zachowaj mimo to: ${file}`,
    keeping: 'Zapisywanie ROM-u…',
    keptNow: (name: string): string => `Zapisano: ${name}. Możesz go wybrać dla maszyny w widoku „Maszyna”.`,
    keepFailed: 'Plik nie został zapisany. Tabela podaje powód.',
    keepHint:
      'ROM, którego Ramona nie rozpoznaje, możesz zachować, jeśli chcesz, a potem wybrać dla maszyny w widoku „Maszyna”. Ramona nigdy nie wybierze go samodzielnie i nie może powiedzieć, czy cokolwiek z nim działa.',
    detail: {
      added: (name: string): string => name,
      alreadyStored: (name: string): string => `${name}. Identyczny plik jest już przechowywany; zostaje zachowany tylko raz.`,
      encoded: 'Ramona nie używa zakodowanych ROM-ów i ich nie odkodowuje. Dodaj zamiast tego zwykły plik.',
      otherMachine: (name: string): string =>
        `${name}. Prawidłowy Kickstart, ale dla modelu, którego Ramona nie emuluje.`,
      unrecognised: (size: number, sha1: string): string =>
        `Jego sumy kontrolnej nie ma w tabeli Ramony. Rozmiar: ${counted(size, 'bajt', 'bajty', 'bajtów')}. SHA-1: ${sha1}.`,
      unusableSize: (sizes: readonly number[]): string =>
        `Żadna maszyna nie wystartuje z tym plikiem: Kickstart ma ${sizes.map(formatCountPl).join(' lub ')} ${plural(sizes[sizes.length - 1] ?? 0, 'bajt', 'bajty', 'bajtów')}.`,
      unusableSwapped: 'Żadna maszyna nie wystartuje z tym plikiem w obecnej postaci.',
      changed: 'Plik zmienił się od czasu sprawdzenia. Dodaj go ponownie.',
      faultByteSwapped: (romName: string): string =>
        `To ${romName} z zamienionymi bajtami w każdej parze. Ramona nie naprawia plików: dodaj poprawną kopię.`,
      faultRepeated: (romName: string, copies: number): string =>
        `To ${romName} zapisany ${copies} razy z rzędu. Poprawny plik zawiera go raz.`,
      faultOverDump: (romName: string, extraBytes: number): string =>
        `Na początku pliku jest ${romName}, a po nim ${counted(extraBytes, 'bajt', 'bajty', 'bajtów')} ${plural(extraBytes, 'nienależący', 'nienależące', 'nienależących')} do niego. Poprawny plik kończy się tam, gdzie kończy się ROM.`,
      notARom: 'Zły rozmiar lub zawartość. Plik zostaje pominięty.',
      tooLarge: (size: number): string => `${formatBytesPl(size)}: więcej niż jakikolwiek ROM. Pliku nie przeczytano.`,
      empty: 'Plik jest pusty.',
      unknownKind: 'Rdzeń rozpoznaje ten plik, ale ta wersja interfejsu jeszcze nie potrafi go użyć.',
      failed: (reason: string): string => reason,
      unreadable: 'Nie udało się przeczytać pliku. Jeśli to folder, upuść go w przeglądarce, która umie czytać foldery, albo wybierz jego pliki.',
    },

    statusHeading: 'Maszyny',
    statusIntro: 'Każda maszyna potrzebuje własnego Kickstartu.',
    wanted: (machine: string, kickstart: string): string =>
      `Gra nie może jeszcze wystartować: ${machine} wymaga ROM-u ${kickstart}, a w tej przeglądarce nie ma żadnego. Dodaj własny plik powyżej; zaznaczony wiersz mówi, który.`,
    wantedReady: (machine: string): string => `${machine} ma już swój Kickstart. Dyskietka gry jest w stacji:`,
    wantedGo: 'uruchom maszynę w widoku „Maszyna”.',
    statusColumnMachine: 'Maszyna',
    statusColumnNeeds: 'Wymagany Kickstart',
    statusColumnStatus: 'Stan',

    storedHeading: 'ROM-y przechowywane w tej przeglądarce',
    storedNone: 'Nie ma żadnego ROM-u.',
    storedIntro: 'Te pliki są trzymane tylko w tej przeglądarce. Nigdy nie trafiają do eksportu.',
    storedAdded: (date: string): string => `Dodano ${date}`,
    storedSize: (size: number): string => formatBytesPl(size),
    storedNotInTable: 'Nie ma go w tabeli tej wersji Ramony',
    storedSha1: (sha1: string): string => `SHA-1: ${sha1}`,
    delete: 'Usuń',
    deleteTip: 'Najpierw pyta, potem usuwa ten ROM z tej przeglądarki. Twój plik pozostaje nietknięty.',
    deleteNamed: (name: string): string => `Usuń ${name}`,
    deleteConfirm: (name: string): string => `Usunąć ${name} z tej przeglądarki?`,
    deleteYes: 'Usuń',
    deleteYesTip: 'Usuwa teraz ROM z tej przeglądarki. Aby znów go używać, dodaj plik ponownie.',
    deleteNo: 'Zostaw',
    deleteNoTip: 'Zamyka pytanie. ROM zostaje.',
    deleted: (name: string): string => `Usunięto: ${name}.`,
    deleteFailed: (name: string): string => `Nie udało się usunąć: ${name}. Nadal jest w pamięci przeglądarki. Wczytaj Ramonę ponownie i spróbuj jeszcze raz.`,
    storageFailed: (reason: string): string => `Nie udało się użyć pamięci przeglądarki: ${reason}`,
  },

  offline: {
    heading: 'Praca offline',
    unsupported:
      'Ta przeglądarka albo sposób otwarcia tej strony nie pozwala Ramonie zapisać się na urządzeniu. Ramona działa tylko wtedy, gdy masz połączenie z siecią.',
    storing: 'Zapisywanie Ramony do pracy offline…',
    ready: 'Gotowe do pracy offline.',
    readyDetail: 'Cała aplikacja jest zapisana na tym urządzeniu i uruchamia się bez sieci.',
    updateWaiting: 'Zapisano nowszą wersję Ramony. Uruchomi się przy następnym otwarciu Ramony.',
    applyUpdate: 'Uruchom ponownie z nową wersją',
    applyUpdateTip: 'Wczytuje Ramonę ponownie w nowszej wersji, która jest już zapisana. Działa tylko przy wyłączonej maszynie.',
    noticeReady: 'Zapisano nowszą wersję Ramony. Może uruchomić się teraz, jeśli chcesz, albo przy następnym otwarciu Ramony.',
    noticeMachineOn: 'Zapisano nowszą wersję Ramony. Może się uruchomić, gdy maszyna będzie wyłączona, albo przy następnym otwarciu Ramony.',
    noticeApplying: 'Uruchamianie nowszej wersji…',
    noticeBlocked: 'W innym oknie Ramony działa maszyna. Najpierw ją tam wyłącz.',
    noticeLabel: 'Nowsza wersja',
    updateNow: 'Aktualizuj teraz',
    updateNowTip: 'Wczytuje Ramonę ponownie w nowszej wersji, która jest już zapisana. Działa tylko przy wyłączonej maszynie.',
    updateLater: 'Później',
    updateLaterTip: 'Ukrywa ten pasek. Nowsza wersja uruchomi się przy następnym otwarciu Ramony.',
    updated: (version: string): string => `Zaktualizowano Ramonę. To wersja ${version}, wersja zapoznawcza.`,
    whatsNew: 'Co nowego',
    close: 'Zamknij',
    closeTip: 'Ukrywa tę informację o aktualizacji.',
    failed: (reason: string): string => `Nie udało się zapisać Ramony do pracy offline: ${reason}`,
    failedDetail: 'Ramona działa, gdy masz połączenie z siecią. Odśwież stronę, aby spróbować ponownie.',
    incomplete: 'Zapisana kopia Ramony jest niekompletna. Trwa ponowne zapisywanie…',
    otherVersion:
      'Do pracy offline zapisana jest inna wersja Ramony. Uruchomi się przy następnym otwarciu Ramony.',
    reasonNoAnswer: 'zapisana kopia nie odpowiedziała',
    reasonInstall: 'nie każdy plik udało się pobrać i sprawdzić',
  },

  storage: {
    heading: 'Dane',
    local: 'Wszystko, co przechowuje Ramona, jest w tej przeglądarce, na tym urządzeniu. Nic nie jest nigdzie wysyłane.',
    protectionHeading: 'Ochrona Twoich danych',
    protected:
      'Chronione. Ta przeglądarka zgodziła się zachować dane Ramony: nie usunie ich sama, na przykład gdy na urządzeniu zabraknie miejsca. Nadal możesz je usunąć samodzielnie, czyszcząc dane witryn.',
    notProtected:
      'Niechronione. Ta przeglądarka może sama usunąć dane Ramony, na przykład gdy na urządzeniu zabraknie miejsca albo, w Safari, gdy przez jakiś czas nie otwierasz Ramony. Trzeba by wtedy ponownie dodać ROM-y i gry, a to, co gry zapisały na swoich dyskietkach, przepadłoby.',
    unknown: 'Ta przeglądarka nie informuje, czy zachowuje dane Ramony.',
    notAskedYet: 'Ramona poprosi przeglądarkę o ochronę swoich danych po Twoim pierwszym imporcie.',
    refused: 'Przeglądarka odrzuciła prośbę Ramony. Przeglądarki decydują o tym według własnych zasad; możesz poprosić ponownie później.',
    installAdvice:
      'Zalecamy zainstalowanie Ramony jako aplikacji, jeśli Twoja przeglądarka oferuje to w swoim menu: przeglądarki rzadziej usuwają dane zainstalowanej aplikacji niż dane strony internetowej.',
    installLink: 'Jak zainstalować Ramonę',
    ask: 'Poproś przeglądarkę o ochronę danych Ramony',
    askTip: 'Prosi przeglądarkę, aby zachowała dane Ramony i nie usuwała ich sama. Decyduje przeglądarka; jej odpowiedź pojawi się tutaj.',
    asking: 'Wysyłanie prośby do przeglądarki…',
    spaceHeading: 'Miejsce',
    usage: (used: number, quota: number): string =>
      `Ramona zajmuje około ${formatBytesPl(used)} z ${formatBytesPl(quota)}, które udostępnia mu ta przeglądarka.`,
    usageUnknown: 'Ta przeglądarka nie informuje, ile miejsca zajmuje Ramona.',
    roms: (count: number, bytes: number): string =>
      count === 0
        ? 'Nie ma żadnego ROM-u.'
        : `Przechowywane ROM-y: ${formatCountPl(count)}, łącznie ${formatBytesPl(bytes)}.`,
    manageRoms: 'Pokaż i usuń przechowywane ROM-y',
    romsHeading: 'ROM-y Kickstartu',
    gamesHeading: 'Gry',
    games: (games: number, disks: number, bytes: number): string =>
      games === 0 && disks === 0
        ? 'Nie ma żadnej gry.'
        : `${counted(games, 'gra', 'gry', 'gier')} z ${counted(disks, 'obrazem dyskietki', 'obrazami dyskietek', 'obrazami dyskietek')}, łącznie ${formatBytesPl(bytes)}.`,
    manageGames: 'Otwórz bibliotekę',
    changesHeading: 'Co gry zapisały na swoich dyskietkach',
    changes: (disks: number, bytes: number, orphans: number): string => {
      if (disks === 0) return 'Nic nie jest przechowywane: żadna maszyna nie zapisała niczego na dyskietce.';
      const main = `Zmiany na ${counted(disks, 'dyskietce', 'dyskietkach', 'dyskietkach')}, łącznie ${formatBytesPl(bytes)}.`;
      if (orphans === 0) return main;
      return `${main} ${formatCountPl(orphans)} z tych dyskietek ${plural(orphans, 'należy', 'należą', 'należy')} do gry, którą usunięto z biblioteki; zmiany wrócą, gdy ponownie zaimportujesz ten sam obraz dyskietki.`;
    },
    changesHint:
      'To jest to, co gra zapisała na swoich dyskietkach: najlepsze wyniki, zapisane pozycje, sformatowana dyskietka na zapisy. Zaimportowane obrazy dyskietek są przechowywane obok bez zmian.',
    deleteRoms: 'Usuń wszystkie ROM-y…',
    deleteRomsTip: 'Najpierw pyta, potem usuwa z tej przeglądarki wszystkie przechowywane ROM-y.',
    deleteRomsConfirm: 'Usunąć z tej przeglądarki wszystkie przechowywane ROM-y? Maszyny nie wystartują, dopóki znowu nie dodasz Kickstartu. Twoje pliki pozostaną nietknięte.',
    deleteGames: 'Usuń wszystkie gry…',
    deleteGamesTip: 'Najpierw pyta, potem usuwa wszystkie gry i obrazy dyskietek. Zapisy stanu i to, co gry zapisały na swoich dyskietkach, zostają zachowane.',
    deleteGamesConfirm:
      'Usunąć z tej przeglądarki wszystkie gry i wszystkie obrazy dyskietek? Zapisy stanu i to, co gry zapisały na swoich dyskietkach, zostaną zachowane i wrócą, gdy ponownie zaimportujesz te same obrazy dyskietek. Twoje pliki pozostaną nietknięte.',
    deleteChanges: 'Usuń wszystko, co zapisały gry…',
    deleteChangesTip: 'Najpierw pyta, potem usuwa wszystko, co maszyny zapisały na dyskietkach, łącznie z zapisami zrobionymi w grach.',
    deleteChangesConfirm:
      'Usunąć wszystko, co maszyny zapisały na dyskietkach? Każda dyskietka znowu będzie zaimportowanym obrazem, a zapisane na nich pozycje przepadną. Dyskietki zostaną wyjęte ze stacji. Zapisy stanu zostaną zachowane; zapis stanu zrobiony wtedy, gdy gra zapisywała coś na dyskietce, może już do niej nie pasować. Tego nie da się cofnąć.',
    deleteYes: 'Usuń',
    deleteYesTip: 'Usuwa teraz to, czego dotyczy pytanie.',
    deleteNo: 'Zostaw',
    deleteNoTip: 'Zamyka pytanie. Nic nie zostaje usunięte.',
    deletedRoms: 'Usunięto wszystkie ROM-y.',
    deleteFailed: 'Nie udało się tego usunąć: przeglądarka zgłosiła problem z pamięcią. Wczytaj Ramonę ponownie i spróbuj jeszcze raz.',
    deletedGames: 'Usunięto wszystkie gry.',
    deletedChanges: 'Usunięto wszystko, co maszyny zapisały na dyskietkach.',
    statesHeading: 'Zapisy stanu',
    states: (slots: number, quick: number, resume: number, bytes: number, waiting: number, undoBytes: number): string => {
      const count = slots + quick + resume;
      if (count === 0 && undoBytes === 0) return 'Nie ma żadnego zapisu stanu.';
      const kinds = [
        counted(slots, 'miejsce', 'miejsca', 'miejsc'),
        counted(quick, 'szybki zapis', 'szybkie zapisy', 'szybkich zapisów'),
        counted(resume, 'punkt powrotu', 'punkty powrotu', 'punktów powrotu'),
      ].join(', ');
      const main = `${counted(count, 'zapis stanu', 'zapisy stanu', 'zapisów stanu')} (${kinds}), łącznie ${formatBytesPl(bytes)}.`;
      const waits =
        waiting === 0
          ? ''
          : ` ${formatCountPl(waiting)} z nich ${plural(waiting, 'czeka', 'czekają', 'czeka')} na grę, której nie ma w bibliotece.`;
      const undo = undoBytes === 0 ? '' : ` Maszyna sprzed ostatniego wczytania jest zachowana dla „Cofnij wczytanie”: ${formatBytesPl(undoBytes)}.`;
      return `${main}${waits}${undo}`;
    },
    statesHint:
      'Zapis stanu to cała maszyna w jednej chwili. Pojedyncze zapisy usuwa się tam, gdzie są wymienione: w widoku „Maszyna”, gdy ich gra jest włączona.',
    deleteStates: 'Usuń wszystkie zapisy stanu…',
    deleteStatesTip: 'Najpierw pyta, potem usuwa wszystkie zapisy stanu ze wszystkich gier.',
    deleteStatesConfirm:
      'Usunąć z tej przeglądarki wszystkie zapisy stanu: wszystkie miejsca, szybkie zapisy i punkty powrotu, ze wszystkich gier? To, co gry zapisały na swoich dyskietkach, zostanie zachowane. Tego nie da się cofnąć.',
    deletedStates: 'Usunięto wszystkie zapisy stanu.',

    savesHeading: 'Eksport i import zapisów',
    savesIntro:
      'Jeden plik zawiera to, czego nie da się odtworzyć z Twoich własnych plików: zapisy stanu z obrazami i nazwami, punkty powrotu i to, co gry zapisały na swoich dyskietkach, łącznie z dyskietkami na zapisy. Nie zawiera Kickstartu ani żadnego zaimportowanego obrazu dyskietki. Trzymaj go poza przeglądarką albo przenieś na inne urządzenie i tam zaimportuj. Nic nie opuszcza tego urządzenia, jeśli niczego nie wyeksportujesz.',
    exportSaves: 'Eksportuj zapisy',
    exportSavesTip: 'Zapisuje wszystkie zapisy stanu i wszystko, co gry zapisały na swoich dyskietkach, w jednym pliku ZIP przez pobieranie w przeglądarce. Nie trafia do niego żaden ROM ani żaden zaimportowany obraz dyskietki.',
    exporting: 'Tworzenie pliku…',
    exported: (name: string, states: number, disks: number, lost: number): string =>
      `Plik ${name} został przekazany przeglądarce do pobrania: ${counted(states, 'zapis stanu', 'zapisy stanu', 'zapisów stanu')} i to, co zapisano na ${counted(disks, 'dyskietce', 'dyskietkach', 'dyskietkach')}.${lost === 0 ? '' : ` Brakuje w nim: ${counted(lost, 'zapis stanu', 'zapisy stanu', 'zapisów stanu')}. Pamięć przeglądarki nie ma już ich zawartości.`}`,
    exportNothing: 'Nie ma czego eksportować: nie ma żadnego zapisu stanu i żadna maszyna nie zapisała niczego na dyskietce.',
    exportFailed: (reason: string): string => `Nie udało się utworzyć pliku: ${reason}`,
    importSaves: 'Importuj zapisy…',
    importSavesTip: 'Otwiera okno wyboru pliku zapisów utworzonego przez „Eksportuj zapisy”. Jego zawartość zostaje dodana obok tego, co już tu jest; nic nie zostaje zastąpione.',
    importing: 'Czytanie pliku…',
    importFailed: (reason: string): string => `Niczego nie zaimportowano. ${reason}`,
    importReportHeading: 'Ostatni import zapisów',
    importStates: (added: number, beside: number, identical: number, waiting: number, refused: number): string => {
      const parts = [`Dodane zapisy stanu: ${formatCountPl(added)}`];
      if (beside > 0) parts.push(`zachowane obok istniejących i oznaczone jako zaimportowane: ${formatCountPl(beside)}`);
      if (identical > 0) parts.push(`już obecne: ${formatCountPl(identical)}`);
      if (waiting > 0) parts.push(`czekające na swoją grę: ${formatCountPl(waiting)}`);
      if (refused > 0) parts.push(`pominięte, bo uszkodzone: ${formatCountPl(refused)}`);
      return `${parts.join(', ')}.`;
    },
    importDisks: (added: number, beside: number, identical: number, waiting: number): string => {
      const parts = [`Dodane zmiany na dyskietkach: ${formatCountPl(added)}`];
      if (beside > 0) parts.push(`zachowane jako osobne dyskietki obok istniejących i oznaczone jako zaimportowane: ${formatCountPl(beside)}`);
      if (identical > 0) parts.push(`już obecne: ${formatCountPl(identical)}`);
      if (waiting > 0) parts.push(`czekające na swoją grę: ${formatCountPl(waiting)}`);
      return `${parts.join(', ')}.`;
    },
    importMissing: 'Gry z pliku, których nie ma w bibliotece. Ich zapisy są zachowane i same trafią do gry, gdy zaimportujesz jej obrazy dyskietek:',
    untitledGame: 'Gra bez tytułu',
    waitingHeading: 'Zapisy czekające na swoją grę',
    waiting: (states: number, disks: number): string =>
      `${counted(states, 'zapis stanu', 'zapisy stanu', 'zapisów stanu')} i to, co zapisano na ${counted(disks, 'dyskietce', 'dyskietkach', 'dyskietkach')}, pochodzą z pliku zapisów i należą do gier, których nie ma w bibliotece. Same trafią do swojej gry, gdy zaimportujesz jej obrazy dyskietek w widoku „Biblioteka”.`,
    waitingKept: (disks: number): string =>
      `Po usuniętych grach zachowano ${counted(disks, 'dyskietkę', 'dyskietki', 'dyskietek')} na zapisy. ${disks === 1 ? 'Wróci' : 'Wrócą'} do gry, gdy ponownie zaimportujesz jej obrazy dyskietek.`,
    waitingGame: (title: string, items: number): string => `${title}: ${counted(items, 'pozycja', 'pozycje', 'pozycji')}`,
    deleteWaiting: 'Usuń czekające zapisy…',
    deleteWaitingTip: 'Najpierw pyta, potem usuwa zapisy, których gier nie ma w bibliotece.',
    deleteWaitingConfirm: (kept: number): string =>
      `Usunąć zapisy, które czekają na swoją grę? Jeśli nadal masz plik, z którego pochodzą, możesz go później zaimportować ponownie.${kept === 0 ? '' : ' Dyskietki na zapisy z usuniętych gier nie pochodzą z pliku: nie będzie można ich odzyskać.'}`,
    deletedWaiting: 'Usunięto czekające zapisy.',
    formatLink: 'Jak zbudowany jest plik zapisów',
  },

  help: {
    heading: 'Pomoc',
    aboutHeading: 'O Ramonie',
    version: (version: string, build: string): string => `Wersja ${version} (kompilacja ${build}), wersja zapoznawcza.`,
    coreVersion: (version: string): string => `Rdzeń emulacji: wersja ${version}.`,
    coreMissing: 'Rdzeń emulacji: niewczytany.',
    status:
      'Ta kompilacja uruchamia emulowaną Amigę 500 lub Amigę 500 Plus z dodanego przez Ciebie ROM-u Kickstartu, prowadzi bibliotekę Twoich dyskietek z grami razem z tym, co gry na nich zapisują, robi zapisy stanu i działa offline. To wczesna wersja zapoznawcza: licz się z tym, że część oprogramowania nie zadziała.',
    licence: 'Ramona to otwarte oprogramowanie na licencji MIT.',
    thirdParty:
      'Interfejs nie zawiera kodu stron trzecich. Rdzeń emulacji jest skompilowany razem z częściami biblioteki standardowej języka Rust, które mają własne licencje.',
    noticesLink: 'Teksty licencji i informacje o kodzie stron trzecich',
    pagesHeading: 'Co tu jest',
    privacy:
      'Ramona niczego nie zbiera: żadnych statystyk, raportów o błędach ani plików cookie. Łączy się tylko z własnym adresem i tylko po to, by pobrać własne pliki.',
    repository: 'Kod źródłowy i lista zgłoszeń',
    diagnosticsHeading: 'Diagnostyka',
    diagnosticsIntro:
      'Nic nie jest zgłaszane automatycznie. Jeśli zgłaszasz problem, ten tekst pomoże: zawiera wersję, Twoją przeglądarkę, ustawienia, liczbę przechowywanych gier i dyskietek oraz najnowsze wpisy dziennika. Nie zawiera danych ROM-ów ani gier, tytułów ani nazw plików.',
    copyDiagnostics: 'Kopiuj diagnostykę',
    copyDiagnosticsTip: 'Kopiuje poniższy tekst diagnostyki do schowka, aby wkleić go do zgłoszenia. Nic nie zostaje wysłane.',
    refreshDiagnostics: 'Odśwież',
    refreshDiagnosticsTip: 'Tworzy na nowo poniższy tekst diagnostyki, z najnowszym stanem i wpisami dziennika.',
    diagnosticsLabel: 'Tekst diagnostyki',
    copied: 'Skopiowano do schowka.',
    copyFailed: 'Przeglądarka nie pozwoliła skopiować. Zaznacz tekst poniżej i skopiuj go ręcznie.',
    savesHeading: 'Zapisy: dwa rodzaje',
    saves: [
      'Gra może zapisywać na dwa sposoby i nie jest to to samo.',
      'Zapisy zrobione w grze to to, co sama gra zapisuje na swojej dyskietce: zapisana pozycja, tabela najlepszych wyników, dyskietka na zapisy, o którą poprosiła. Na prawdziwej maszynie trafiłyby na dyskietkę. Ramona przechowuje to, co zapisuje maszyna, obok zaimportowanego obrazu dyskietki, i wraca to razem z dyskietką. Te zapisy to trwała postać Twoich postępów: nie zależą od wersji Ramony, a dyskietkę można w każdej chwili pobrać jako plik ADF.',
      'Zapis stanu to migawka całej maszyny w jednej chwili, zrobiona przez Ramonę, a nie przez grę: pamięć, procesor, układy i dyskietki w stacjach. Działa w każdej chwili, także w grach, które nie umieją zapisywać, i przenosi Cię dokładnie do tej chwili. Każda gra ma szybki zapis, punkt powrotu, który Ramona zapisuje, gdy wychodzisz z gry, oraz miejsca, którym nadajesz nazwy.',
      'Zapis stanu jest związany z wersją Ramony, która go zrobiła. W wersjach zapoznawczych, przed wersją 1.0, zapis stanu może przestać się wczytywać po aktualizacji Ramony. Ramona wtedy o tym informuje i go nie wczytuje; nigdy nie wczytuje stanu błędnie. Dlatego postępy, na których Ci zależy, zapisuj także w grze.',
      'Wczytanie zapisu stanu przywraca też dyskietki w stacjach do stanu z tamtej chwili. Jeśli od tego czasu gra zapisała coś na swojej dyskietce, Ramona mówi, która dyskietka by się cofnęła, i najpierw pyta. „Cofnij wczytanie” przywraca maszynę i dyskietki do stanu tuż sprzed ostatniego wczytania.',
      '„Eksportuj zapisy” w widoku „Dane” zapisuje oba rodzaje w jednym pliku, który możesz trzymać poza przeglądarką.',
    ],
    formatIntro: 'To opis pliku, który zapisuje „Eksportuj zapisy”, dla tych, którzy chcą czytać taki plik innymi narzędziami.',
    guideHeading: 'Przewodnik po ROM-ach',
    contents: 'Na tej stronie',
  },

  saves: {
    heading: 'Zapisy stanu',
    quickLabel: 'Zapisy stanu',
    quickSave: 'Szybki zapis',
    quickSaveTip: `Zapisuje obecny stan maszyny jako szybki zapis w miejsce poprzedniego. Skrót: ${MOD}+S.`,
    quickLoad: 'Szybkie wczytanie',
    quickLoadTip: `Przywraca maszynę i jej dyskietki do stanu z szybkiego zapisu. Jeśli gra coś od tego czasu zapisała na dyskietce, Ramona najpierw zapyta. Skrót: ${MOD}+R.`,
    undoLoad: 'Cofnij wczytanie',
    undoLoadTip: `Przywraca maszynę i jej dyskietki do stanu tuż sprzed ostatniego wczytania. Skrót: ${MOD}+U.`,
    ownerGame: (title: string): string => `Zapisy stanu gry ${title}.`,
    ownerMachine:
      'Zapisy stanu maszyny bez gry: w żadnej stacji nie ma dyskietki gry z biblioteki. Są tu wymienione zawsze, gdy tak jest.',
    intro:
      'Zapis stanu to cała maszyna w tej chwili. Wczytanie go przywraca tę chwilę, razem z dyskietkami w ówczesnym stanie. Zapis wskazuje swój Kickstart i swoje dyskietki, ale ich nie zawiera.',
    saveNew: 'Zapisz w nowym miejscu',
    saveNewTip: 'Zapisuje obecny stan maszyny w nowym miejscu; pozostałe miejsca zostają bez zmian.',
    none: 'Nic tu jeszcze nie zapisano.',
    load: 'Wczytaj',
    loadTip: 'Przywraca maszynę i jej dyskietki do stanu z chwili tego zapisu. Wyłączona maszyna zostanie uruchomiona. Jeśli gra coś od tego czasu zapisała na dyskietce, Ramona najpierw zapyta.',
    loadNamed: (name: string): string => `Wczytaj ${name}`,
    overwrite: 'Nadpisz',
    overwriteTip: 'Najpierw pyta, potem zastępuje stan zapisany w tym miejscu obecnym stanem maszyny. Nazwa zostaje.',
    overwriteNamed: (name: string): string => `Nadpisz ${name} obecnym stanem maszyny`,
    overwriteConfirm: (name: string, time: string): string =>
      `Nadpisać ${name} (zapisano ${time}) obecnym stanem maszyny? Stan, który jest w tym miejscu, zostanie zastąpiony.`,
    overwriteYes: 'Nadpisz',
    overwriteYesTip: 'Zastępuje stan w tym miejscu obecnym stanem maszyny. Poprzedni stan przepada.',
    overwriteNo: 'Zostaw',
    overwriteNoTip: 'Zamyka pytanie. Miejsce zachowuje swój stan.',
    delete: 'Usuń',
    deleteTip: 'Najpierw pyta, potem usuwa ten zapis stanu.',
    deleteNamed: (name: string): string => `Usuń ${name}`,
    deleteConfirm: (name: string, time: string): string => `Usunąć ${name} (zapisano ${time})? Tego nie da się cofnąć.`,
    deleteYes: 'Usuń',
    deleteYesTip: 'Usuwa teraz zapis stanu. Tego nie da się cofnąć.',
    deleteNo: 'Zostaw',
    deleteNoTip: 'Zamyka pytanie. Zapis stanu zostaje.',
    deleted: (name: string): string => `Usunięto: ${name}.`,
    deleteFailed: (name: string): string => `Nie udało się usunąć: ${name}. Nadal jest w pamięci przeglądarki. Wczytaj Ramonę ponownie i spróbuj jeszcze raz.`,
    nameLabel: (name: string): string => `Nazwa zapisu ${name}`,
    rename: 'Zmień nazwę',
    renameTip: 'Nadaje miejscu nazwę wpisaną w polu. Enter w polu działa tak samo.',
    renamed: 'Nazwa została zmieniona.',
    renameEmpty: 'Nazwa nie może być pusta.',
    savedAt: (time: string): string => `Zapisano ${time}`,
    imported: 'Zaimportowany z pliku zapisów.',
    pictureOf: (name: string): string => `Obraz maszyny z chwili zapisu: ${name}`,
    noPicture: 'Brak obrazu',
    usePicture: 'Użyj tego obrazu',
    usePictureTip: 'Sprawia, że obraz z tego zapisu stanu reprezentuje grę w bibliotece.',
    usePictureNamed: (name: string): string => `Użyj tego obrazu dla gry: ${name}`,
    usePictureNow: 'Użyj obrazu z ekranu',
    usePictureNowTip: 'Sprawia, że obecny obraz z ekranu reprezentuje tę grę w bibliotece.',
    usePictureNowNamed: 'Użyj obrazu z ekranu dla tej gry w bibliotece',
    pictureUsed: 'Ten obraz reprezentuje grę w bibliotece.',
    pictureSet: 'Ten obraz reprezentuje teraz grę w bibliotece. Pozostanie, dopóki nie wybierzesz innego.',
    pictureFailed: 'Nie udało się zrobić obrazu.',
    pictureAutomatic: 'Obraz automatyczny',
    pictureAutomaticTip: 'Sprawia, że biblioteka znów pokazuje obraz z najnowszego zapisu stanu zamiast wybranego.',
    pictureAutomaticNamed: 'Obraz automatyczny: pokazuj w bibliotece najnowszy zapis stanu',
    pictureAutomaticSet: 'Biblioteka znowu pokazuje obraz z najnowszego zapisu stanu.',
    machineOffHint: 'Zapisywanie wymaga włączonej maszyny. Zapis stanu z tej listy można wczytać przy wyłączonej maszynie: Ramona uruchomi maszynę, na której go zrobiono.',

    kind: { quick: 'Szybki zapis', resume: 'Punkt powrotu', slot: 'Miejsce bez nazwy' },
    slotName: (number: number): string => `Miejsce ${number}`,
    beforeLoad: 'Maszyna sprzed ostatniego wczytania',
    earlierQuick: 'Wcześniejszy szybki zapis',
    earlierResume: 'Wcześniejszy punkt powrotu',
    importedMark: 'zaimportowany',
    someKickstart: 'Kickstart, którego już nie ma w tej przeglądarce',
    unnamedDisk: (number: number): string => `Dyskietka ${number}`,
    fileName: (title: string | null, day: string): string => {
      const name = title === null ? '' : `-${title.replace(/[^A-Za-z0-9]+/g, '-').replace(/^-+|-+$/g, '').slice(0, 40)}`;
      return `ramona-zapisy${name === '-' ? '' : name}-${day}.zip`;
    },

    noStorage: 'Pamięć przeglądarki nie jest otwarta.',
    lost: 'Emulacja zatrzymała się, zanim odpowiedziała.',
    busy: 'Trwa inny zapis lub wczytywanie. Spróbuj ponownie za chwilę.',
    unknownDisk: (drive: number): string => `Dyskietka w DF${drive} nie pochodzi z biblioteki, więc zapis stanu nie może jej wskazać.`,
    changedMeanwhile: 'Inna karta Ramony zmieniła bibliotekę w tej samej chwili. Niczego nie zapisano: spróbuj ponownie.',
    exportTooLarge: 'Wszystkie zapisy razem nie mieszczą się w jednym pliku. Wyeksportuj zapisy każdej gry osobno: przycisk jest w szczegółach gry w widoku „Biblioteka”.',
    exportLost: (lost: number): string => `Pamięć przeglądarki nie ma już zawartości zapisów stanu, które miały trafić do pliku (${formatCountPl(lost)}).`,
    fileTooLarge: 'Plik jest większy, niż może być plik zapisów. Pliku nie przeczytano.',
    coreNotReady: 'Rdzeń emulacji, który sprawdza zapisy stanu, nie jest wczytany.',

    notice: {
      saving: 'Zapisywanie…',
      loading: 'Wczytywanie…',
      saved: (what: 'slot' | 'quick' | 'resume', name: string): string =>
        what === 'quick' ? 'Zrobiono szybki zapis.' : what === 'resume' ? 'Zapisano punkt powrotu.' : `Zapisano: ${name}.`,
      saveFailed: (reason: string): string => `Stan nie został zapisany: ${reason}`,
      machineOff: 'Maszyna jest wyłączona: nie ma czego zapisać.',
      noQuickSave: `Nie ma tu jeszcze szybkiego zapisu. ${MOD}+S go zrobi.`,
      noUndo: 'Nie ma wczytania do cofnięcia.',
      undoElsewhere: (game: string | null): string =>
        `Ostatnie wczytanie było ${game === null ? 'w innej sesji' : `w grze ${game}`}. Niczego nie cofnięto: aby je cofnąć, najpierw wyłącz maszynę.`,
      full: (limit: number): string =>
        `Wszystkie miejsca są zajęte (${formatCountPl(limit)}) i więcej ich być nie może. Nadpisz któreś albo któreś usuń.`,
      confirm: (name: string, disks: readonly string[]): string => {
        const which = disks.length === 1 ? `dyskietkę ${disks[0]}` : `dyskietki ${disks.join(', ')}`;
        return `Wczytanie ${name} cofnie ${which}: od chwili tego zapisu maszyna coś na ${disks.length === 1 ? 'niej' : 'nich'} zapisała, a to, co zapisała, łącznie z zapisami zrobionymi w grze, zostałoby zastąpione stanem dyskietki z tamtej chwili. „Cofnij wczytanie” przywróci to jeden raz. Wczytać zapis stanu?`;
      },
      confirmShortcut: `${MOD}+R jeszcze raz go wczyta.`,
      confirmYes: 'Wczytaj',
      confirmYesTip: 'Wczytuje zapis stanu. Wymienione wyżej dyskietki wracają do stanu z tamtej chwili; „Cofnij wczytanie” przywróci je jeden raz.',
      confirmNo: 'Nie wczytuj',
      confirmNoTip: 'Nie wczytuje zapisu stanu. Maszyna i jej dyskietki zostają bez zmian.',
      loaded: (name: string): string => `Wczytano: ${name}.`,
      undone: 'Wczytanie zostało cofnięte: maszyna i jej dyskietki są takie jak tuż przed nim.',
      rewound: (name: string, tracks: number): string =>
        `${name}: dyskietka jest taka jak w tamtej chwili. ${plural(tracks, 'Zmieniła', 'Zmieniły', 'Zmieniło')} się ${counted(tracks, 'ścieżka', 'ścieżki', 'ścieżek')} z tego, co było dla niej przechowywane.`,
      canUndo: `„Cofnij wczytanie” (${MOD}+U) przywraca maszynę i dyskietki do wcześniejszego stanu.`,
      loadedNotStored: (name: string, reason: string): string =>
        `Wczytano: ${name}, ale ta przeglądarka nie mogła przechować obecnego stanu dyskietek: ${reason} Jest on trzymany w pamięci i nastąpi kolejna próba, gdy maszyna zapisze coś na dyskietce. „Cofnij wczytanie” nie jest dostępne dla tego wczytania.`,
      undoneOff: (disks: number): string =>
        disks === 0
          ? 'Wczytanie zostało cofnięte: maszyna znów jest wyłączona.'
          : `Wczytanie zostało cofnięte: maszyna znów jest wyłączona, a ${disks === 1 ? 'jej dyskietka jest taka' : 'jej dyskietki są takie'} jak przed wczytaniem.`,
      notLoaded: 'Niczego nie wczytano: maszyna i jej dyskietki są takie jak były.',
      problem: {
        romMissing: (name: string, rom: string): string =>
          `Nie można wczytać zapisu ${name}: zrobiono go z ROM-em ${rom}, a tego Kickstartu nie ma w tej przeglądarce. Dodaj plik ponownie w widoku „ROM-y”, a potem wczytaj zapis.`,
        diskMissing: (name: string, disk: string, drive: number, game: string | null): string =>
          `Nie można wczytać zapisu ${name}: potrzebuje w DF${drive} dyskietki ${disk}${game === null ? '' : ` z gry ${game}`}, a tego obrazu dyskietki nie ma w bibliotece. Zaimportuj ponownie ten sam obraz dyskietki w widoku „Biblioteka”, a potem wczytaj zapis.`,
        saveDiskMissing: (name: string, disk: string, drive: number): string =>
          `Nie można wczytać zapisu ${name}: potrzebuje w DF${drive} dyskietki na zapisy ${disk}, a tej dyskietki nie ma już w bibliotece. Jeśli masz plik zapisów, który ją zawiera, zaimportuj go w widoku „Dane”, a potem wczytaj zapis.`,
        newer: (name: string): string =>
          `Nie można wczytać zapisu ${name}: zrobiła go nowsza wersja Ramony niż ta. Zaktualizuj Ramonę, a potem wczytaj go ponownie.`,
        older: (name: string): string =>
          `Nie można wczytać zapisu ${name}: zrobiła go inna wersja Ramony, w postaci, której ta wersja nie czyta. W wersjach zapoznawczych może się to zdarzyć po aktualizacji. Nie dotyczy to zapisów zrobionych w grze, na jej dyskietce.`,
        damaged: (name: string): string =>
          `Nie można wczytać zapisu ${name}: jego dane są uszkodzone. Ramona sprawdza cały zapis, zanim wczyta z niego cokolwiek.`,
        gone: (name: string): string => `Nie można wczytać zapisu ${name}: nie ma go już w pamięci tej przeglądarki.`,
        failed: (name: string, reason: string): string => `Nie udało się wczytać zapisu ${name}: ${reason}`,
      },
      goToRoms: 'Otwórz widok „ROM-y”',
      goToLibrary: 'Otwórz widok „Biblioteka”',
      goToStorage: 'Otwórz widok „Dane”',
    },
  },

  dataCare: {
    remindLabel: 'Przypomnienie o eksporcie zapisów',
    remind: (newer: number, before: boolean): string =>
      `${counted(newer, 'zapis jest', 'zapisy są', 'zapisów jest')} tylko w tej przeglądarce${before ? `: ${plural(newer, 'jest nowszy', 'są nowsze', 'są nowsze')} niż Twój ostatni eksport` : ''}. Wyeksportowany plik ochroni je, jeśli przeglądarka wyczyści swoją pamięć.`,
    remindExport: 'Eksportuj wszystkie zapisy',
    remindExportTip: 'Zapisuje wszystkie zapisy stanu i wszystko, co gry zapisały na swoich dyskietkach, w jednym pliku ZIP przez pobieranie w przeglądarce.',
    remindLater: 'Później',
    remindLaterTip: 'Ukrywa to przypomnienie, dopóki nie zbierze się więcej nowych zapisów.',
    remindNever: 'Nie przypominaj więcej',
    remindNeverTip: 'Wyłącza przypomnienie. Można je znów włączyć w widoku „Dane”.',
    remindOff: 'Ramona nie będzie już przypominać. Przełącznik jest w widoku „Dane”.',
    remindSwitch: 'Przypominaj o eksporcie, gdy zbierze się więcej zapisów',
    newer: (count: number, day: string | null): string => {
      const last = day === null ? 'Jeszcze nie wszystko stąd wyeksportowano.' : `Ostatnio wszystko wyeksportowano ${day}.`;
      return count === 0
        ? `${last} Żaden zapis nie jest nowszy niż jego ostatni eksport.`
        : `${last} ${counted(count, 'zapis nie trafił', 'zapisy nie trafiły', 'zapisów nie trafiło')} do żadnego wyeksportowanego pliku.`;
    },
    andMore: (names: string, more: number): string => `${names} i jeszcze ${formatCountPl(more)}`,
    goneHeading: 'Część danych przechowywanych przez Ramonę zniknęła.',
    goneIntro: (day: string): string =>
      `Były tu ${day}, a Ramona ich nie usunęła. Mogła je wyczyścić przeglądarka albo usunięto je jakimś narzędziem. Nie dotyczy to Twoich plików na tym urządzeniu.`,
    goneRoms: (count: number, names: string): string =>
      `${count === 1 ? 'ROM Kickstartu' : counted(count, 'ROM Kickstartu', 'ROM-y Kickstartu', 'ROM-ów Kickstartu')}: ${names}. Dodaj ${count === 1 ? 'plik' : 'pliki'} ponownie.`,
    goneGames: (count: number, names: string): string =>
      `${count === 1 ? 'Gra' : counted(count, 'gra', 'gry', 'gier')}: ${names}. Zaimportuj ponownie te same obrazy dyskietek; zapisy, które jeszcze tu są, wrócą do nich.`,
    goneDisks: (names: string): string => `Obrazy dyskietek tych gier: ${names}. Zaimportuj ponownie te same obrazy dyskietek.`,
    goneStates: (count: number): string =>
      `${count === 1 ? 'Zapis stanu' : counted(count, 'zapis stanu', 'zapisy stanu', 'zapisów stanu')}. Jeśli masz wyeksportowany plik zapisów, zaimportuj go.`,
    gonePrevent: 'Aby zdarzało się to rzadziej, pozwól przeglądarce chronić dane Ramony (w widoku „Dane”) i co jakiś czas eksportuj zapisy.',
    goToRoms: 'Otwórz widok „ROM-y”',
    goToLibrary: 'Otwórz widok „Biblioteka”',
    goToStorage: 'Otwórz widok „Dane”',
    goneClose: 'Przeczytane',
    goneCloseTip: 'Ukrywa tę informację. Niczego nie przywraca.',
  },

  profiles: {
    heading: 'Profile',
    intro: 'Profil mówi, co robią w grze gamepad i klawiatura. Wybierz go dla każdego portu kontrolera w widoku Maszyna albo w szczegółach gry. Zmiana tutaj działa od razu, w każdej grze, która używa profilu.',
    connected: (names: readonly string[]): string => `Podłączono: ${names.join(', ')}. Naciśnij przycisk lub porusz gałką, a jej wiersz poniżej się zaznaczy.`,
    notConnected: 'Podłącz gamepad i naciśnij jeden z jego przycisków: to, co naciskasz, będzie zaznaczone poniżej.',
    own: 'Twoje profile',
    ownNone: 'Jeszcze żadnego. Utwórz nowy albo skopiuj jeden z poniższych.',
    ready: 'Z Ramony',
    openTip: (name: string): string => `Pokazuje profil „${name}”.`,
    inPort: (port: number): string => `teraz w porcie ${port}`,
    defaultMark: { keyboard: 'automatyczny dla klawiatury', playstation: 'automatyczny dla PlayStation', other: 'automatyczny dla innych gamepadów' },
    create: 'Nowy profil',
    createTip: 'Tworzy twój własny profil, na początku taki jak „Standardowy”.',
    newName: 'Mój profil',
    made: (name: string): string => `Profil „${name}” jest utworzony. Nadaj mu nazwę i zmień go według uznania.`,
    full: 'Nie ma miejsca na więcej profili. Najpierw usuń któryś.',
    notStored: 'Przeglądarka nie zapisała zmiany: zniknie po zamknięciu Ramony.',

    name: 'Nazwa',
    nameEmpty: 'Profil musi mieć nazwę.',
    nameTaken: 'Inny profil ma już tę nazwę. Wybierz inną.',
    readyFixed: 'Ten profil jest częścią Ramony i pozostaje taki, jaki jest. Aby coś zmienić, zrób kopię.',
    copyReady: 'Zrób kopię do zmiany',
    copy: 'Zrób kopię',
    copyTip: 'Tworzy twój własny profil, na początku taki jak ten.',
    copyName: (name: string): string => `${name}, moja kopia`,
    remove: 'Usuń',
    removeTip: 'Najpierw pyta, a potem usuwa ten profil.',
    removeAsk: (name: string): string => `Usunąć profil „${name}”? Gry, które go używają, dostaną profil automatyczny.`,
    removeYes: 'Usuń profil',
    removeYesTip: 'Usuwa profil na dobre.',
    removed: (name: string): string => `Profil „${name}” jest usunięty.`,
    cancel: 'Anuluj',
    cancelTip: 'Niczego nie zmienia.',

    defaults: 'Wybór automatyczny',
    defaultsHint: 'Port ustawiony na „Automatycznie” dostaje ten profil dla:',
    defaultFor: { keyboard: 'Klawiatury', playstation: 'Kontrolerów PlayStation', other: 'Innych gamepadów' },

    gamepad: 'Gamepad',
    gamepadHint: '„W górę” na przycisku jest dla gier platformowych, w których się nim skacze. „Drugi ogień” jest dla gier, które używają dwóch przycisków. Przycisk start (Options lub Menu) zawsze otwiera nakładkę na obraz.',

    joystick: 'Joystick na klawiaturze',
    joystickHint: 'Te klawisze poruszają joystickiem i nie trafiają do klawiatury Amigi.',

    map: 'Mapowanie klawiszy',
    mapHint: 'Każdy inny klawisz to klawisz Amigi w tym samym miejscu. Tutaj twój klawisz może zastąpić inny.',
    mapNone: 'Żaden klawisz nie jest zmieniony.',
    mapAdd: 'Dodaj klawisz',
    mapAddTip: 'Naciśnij ten przycisk, a potem klawisz swojej klawiatury, który ma zastąpić inny.',
    mapPress: 'Naciśnij klawisz…',
    mapAsk: 'Naciśnij klawisz swojej klawiatury albo Esc, aby niczego nie zmieniać.',
    mapCannot: 'Tego klawisza nie można zmienić. Wybierz inny.',
    mapThere: (key: string): string => `${key} jest już na liście.`,
    mapAdded: (key: string): string => `${key} jest na liście. Wybierz klawisz Amigi, który ma zastąpić.`,
    mapKey: (key: string): string => `${key} to klawisz Amigi`,
    mapRemove: 'Usuń',
    mapRemoveTip: (key: string): string => `${key} będzie znów zwykłym klawiszem.`,
    mapRemoveNamed: (key: string): string => `Usuń: ${key}`,
    mapRemoved: (key: string): string => `${key} jest znów zwykłym klawiszem.`,
  },

  setup: {
    kickstart: 'Kickstart',
    kickstartAutomatic: (using: string | null): string => (using === null ? 'Automatycznie' : `Automatycznie: ${using}`),
    kickstartRole: {
      default: (name: string): string => name,
      substitute: (name: string): string => `${name} (przyjmowany w zastępstwie)`,
      optional: (name: string): string => `${name} (dla kilku wczesnych gier)`,
      unrecognised: (name: string): string => `${name} (nie ma go w tabeli Ramony)`,
    },
    kickstartHint: 'Na liście są dodane przez Ciebie Kickstarty, które przewodnik po ROM-ach wskazuje dla tej maszyny, oraz zachowane nierozpoznane ROM-y.',
    kickstartNone: 'Nie ma jeszcze żadnego Kickstartu dla tej maszyny.',
    chipMemory: 'Pamięć Chip',
    slowMemory: 'Pamięć Slow',
    memory: (bytes: number, preset: boolean): string =>
      `${
        bytes === 0
          ? 'Brak'
          : bytes >= 1024 * 1024
            ? `${String(bytes / (1024 * 1024)).replace('.', ',')} MB`
            : `${String(bytes / 1024).replace('.', ',')} KB`
      }${preset ? ' (domyślnie)' : ''}`,
    video: 'Standard telewizyjny',
    videoOption: { pal: 'PAL, 50 obrazów na sekundę', ntsc: 'NTSC, 60 obrazów na sekundę' },
    videoHint: 'Maszyny sprzedawane w Europie to PAL, a te sprzedawane w Ameryce Północnej to NTSC. Gra zrobiona dla drugiego standardu może działać ze złą prędkością albo stracić część obrazu.',
    secondDrive: 'Druga stacja dyskietek (DF1)',
    thirdDrive: 'Trzecia stacja dyskietek (DF2)',
    fourthDrive: 'Czwarta stacja dyskietek (DF3)',

    fastLoading: 'Szybkie wczytywanie z dyskietek',
    fastLoadingHint:
      'Gdy maszyna czyta dyskietkę, działa tak szybko, jak pozwala to urządzenie. Muzyka i animacja są wtedy za szybkie, dopóki wczytywanie się nie skończy. Wyłącz to dla gry, która się z tym nie wczytuje albo działa źle.',

    portLabel: (port: number): string => `Port kontrolera ${port}`,
    portOption: { mouse: 'Mysz', none: 'Nic' },
    portProfiles: 'Joystick lub gamepad, z profilem',
    portForced: (port: number): string => `Joystick, z profilu w porcie ${port}`,
    portForcedHint: (name: string, port: number): string => `„${name}” używa obu portów, więc w porcie ${port} też jest joystick, a nie mysz.`,
    portsHint: 'Większość gier chce myszy w porcie 1 i joysticka w porcie 2. Mysz jest jedna: jeśli wybierzesz ją tutaj, a ma ją drugi port, porty zamienią się miejscami.',
    playedWithLabel: (port: number): string => `W porcie ${port} gra się przez`,
    playedWith: { joystick: 'Klawiaturę i gamepad', keys: 'Tylko klawiaturę', gamepad: 'Tylko gamepad' },
    editProfiles: 'Otwórz profile, aby zmienić działanie przycisków i klawiszy',
    editProfilesHint: 'Działanie przycisków i klawiszy zmienia się w widoku Profile.',
    ownControls: 'We wcześniejszej wersji Ramony zmieniono tu klawisze lub przyciski. Nadal działają, gdy profil jest automatyczny.',
    ownControlsKeep: 'Zrób z nich profil',
    ownControlsKeepTip: 'Zapisuje te klawisze i przyciski jako twój własny profil i wybiera go tutaj.',
    ownControlsForget: 'Zapomnij je',
    ownControlsForgetTip: 'Wraca do tego, co mówi profil automatyczny.',
    ownControlsName: 'Moje sterowanie',
    joystickKeys: (layout: string, mac: boolean, port: number): string =>
      `${
        {
          'arrows-space': 'Strzałki i spacja są',
          'arrows-ctrl': `Strzałki i ${mac ? 'prawy Control lub prawy Option' : 'prawy Ctrl'} są`,
          'wasd-space': 'W, A, S, D i spacja są',
          numpad: 'Klawiatura numeryczna jest',
          custom: 'Twoje własne klawisze są',
        }[layout] ?? 'Klawisze są'
      } joystickiem w porcie ${port}`,
    layout: 'Klawisze joysticka',
    layoutOption: (layout: string, mac: boolean): string =>
      ({
        'arrows-space': 'Strzałki, spacja to ogień',
        'arrows-ctrl': `Strzałki, ${mac ? 'prawy Control lub prawy Option' : 'prawy Ctrl'} to ogień`,
        'wasd-space': 'W, A, S, D, spacja to ogień',
        numpad: 'Klawiatura numeryczna, 0 lub Enter to ogień',
        custom: 'Własne klawisze',
      })[layout] ?? '',
    switchName: { up: 'W górę', down: 'W dół', left: 'W lewo', right: 'W prawo', fire: 'Ogień', fire2: 'Drugi ogień' },
    customHint: 'Naciśnij tu przycisk, a potem klawisz, który ma mu odpowiadać. Esc zostawia obecny klawisz.',
    customKey: (name: string, key: string): string => `${name}: ${key}`,
    customKeyTip: (name: string): string => `Naciśnij ten przycisk, a potem klawisz, który ma działać jako „${name}”. Esc zostawia obecny klawisz.`,
    customPress: (name: string): string => `${name}: naciśnij klawisz…`,
    customAsk: (name: string): string => `Naciśnij klawisz dla ruchu „${name.toLowerCase()}” albo Esc, aby zostawić obecny.`,
    customSet: (name: string, key: string): string => `${name} to teraz ${key}.`,

    extraKeyNone: 'brak',
    extraKeyTaken: (key: string): string => `${key} jest już klawiszem joysticka. Wybierz inny.`,
    extraKeyRemove: 'Usuń',
    extraKey: {
      up: {
        name: 'Dodatkowy klawisz dla ruchu w górę',
        removeNamed: 'Usuń dodatkowy klawisz dla ruchu w górę',
        tip: 'Naciśnij ten przycisk, a potem klawisz, który także ma poruszać joystickiem w górę. Esc zostawia obecny klawisz.',
        removeTip: 'Odbiera dodany klawisz ruchowi w górę: znów jest zwykłym klawiszem.',
        removed: 'Klawisz dodany dla ruchu w górę znów jest zwykłym klawiszem.',
        hint: (_mac: boolean): string => 'Dla gier platformowych, w których skacze się ruchem „w górę”: może to robić także klawisz obok przycisku ognia.',
      },
      fire2: {
        name: 'Klawisz drugiego przycisku ognia',
        removeNamed: 'Usuń klawisz drugiego przycisku ognia',
        tip: 'Naciśnij ten przycisk, a potem klawisz drugiego przycisku ognia. Esc zostawia obecny klawisz.',
        removeTip: 'Odbiera klawisz drugiemu przyciskowi ognia: znów jest zwykłym klawiszem.',
        removed: 'Drugi przycisk ognia nie ma teraz klawisza.',
        hint: (mac: boolean): string =>
          `Niektóre gry używają drugiego przycisku ognia, większość nie. Działa on z każdym wyborem klawiszy joysticka. Na początku jest pod klawiszem End, którego Amiga nie ma.${mac ? ' MacBook nie ma osobnego klawisza End (to Fn ze strzałką w prawo), więc wybierz tam inny klawisz.' : ''}`,
      },
    },

    padMouseSpeed: 'Szybkość myszy',
    padMouseSpeedOption: { slow: 'Wolna', normal: 'Zwykła', fast: 'Szybka' },
    groupAction: {
      joystick: 'Joystick',
      port1: 'Joystick w porcie 1',
      port2: 'Joystick w porcie 2',
      mouse: 'Porusza myszą',
      each: 'Każdy kierunek osobno',
      none: 'Nic',
    },
    padActionGroup: { own: 'Joystick', port1: 'Joystick w porcie 1', port2: 'Joystick w porcie 2', mouse: 'Mysz', keys: 'Klawiatura Amigi' },
    padActionPort: (name: string, port: number): string => `${name}, port ${port}`,
    padActionKey: (legend: string): string => `Klawisz: ${legend}`,
    padAction: { 'mouse-left': 'Lewy przycisk myszy', 'mouse-right': 'Prawy przycisk myszy', none: 'Nic' },

    profileAutomatic: (name: string): string => `Automatycznie: ${name}`,
    profileReady: 'Z Ramony',
    profileOwn: 'Twoje własne',
    readyProfile: {
      standard: { name: 'Standardowy', hint: 'Krzyżak i lewa gałka to joystick, cztery przyciski to ogień, a prawa gałka to mysz.' },
      platform: { name: 'Gry platformowe', hint: 'Dolny przycisk to „w górę”, czyli skok. Przyciski obok niego to ogień, a górny to drugi ogień.' },
      mouse: { name: 'Gry na mysz', hint: 'Obie gałki poruszają myszą. Dolny i prawy przycisk to jej przyciski, tak jak spusty.' },
      pinball: {
        name: 'Pinball na klawiaturze',
        hint: 'Przyciski na ramionach i spusty to dwa klawisze Shift, kierunki to klawisze kursora, a dolny przycisk to spacja. Gry się różnią: pomoc gry mówi, jakich klawiszy używa.',
      },
      split: { name: 'Dwa joysticki w jednym gamepadzie', hint: 'Lewa połowa to joystick w porcie 1, a prawa to joystick w porcie 2.' },
    },

    gamepads: (usable: readonly string[], ports: readonly (number | 'both' | null)[], unknown: readonly string[]): string => {
      if (usable.length > 0) {
        const names = `${usable.length === 1 ? 'Podłączony gamepad' : 'Podłączone gamepady'}: ${usable.join(', ')}.`;
        const places = usable.map((name, index) => {
          const port = ports[index] ?? null;
          if (port === 'both') return `${name} jest joystickiem w obu portach.`;
          return port === null ? `${name} nie jest w żadnym porcie.` : `${name} jest joystickiem w porcie ${port + 1}.`;
        });
        return [names, ...places].join(' ');
      }
      if (unknown.length > 0) return `Przeglądarka nie zna układu tego gamepada, więc Ramona nie może go użyć: ${unknown.join(', ')}.`;
      return 'Gamepad też działa jako joystick. Podłącz go i naciśnij któryś z jego przycisków: przeglądarki zgłaszają gamepad dopiero wtedy.';
    },
  },

  controls: {
    portHeading: (port: number, device: string): string => `Port ${port}: ${device}`,
    device: { mouse: 'mysz', joystick: 'joystick', keys: 'joystick z klawiatury', gamepad: 'joystick z gamepada', none: 'nic' },
    or: ' lub ',
    directions: 'Kierunki',
    diagonals: 'Skosy',
    padGroup: { dpad: 'krzyżak', left: 'lewa gałka', right: 'prawa gałka' },
    padGroupDirection: (group: string, direction: 'up' | 'down' | 'left' | 'right'): string => `${group} ${{ up: 'w górę', down: 'w dół', left: 'w lewo', right: 'w prawo' }[direction]}`,
    ofPad: (names: string): string => `${names} gamepada`,
    padButton: [
      'dolny przycisk (A lub krzyżyk)',
      'prawy przycisk (B lub kółko)',
      'lewy przycisk (X lub kwadrat)',
      'górny przycisk (Y lub trójkąt)',
      'lewy przycisk na ramieniu',
      'prawy przycisk na ramieniu',
      'lewy spust',
      'prawy spust',
      'przycisk View, Share lub Create',
      'przycisk start (Options lub Menu)',
      'wciśnięta lewa gałka',
      'wciśnięta prawa gałka',
    ] as readonly string[],
    padButtonPlayStation: ['krzyżyk ✕', 'kółko ○', 'kwadrat □', 'trójkąt △', 'L1', 'R1', 'L2', 'R2', 'Create', 'Options', 'L3', 'R3'] as readonly string[],
    profile: (name: string): string => `Profil: ${name}.`,
    profileOwnControls: (name: string): string => `${name}, z wcześniejszymi zmianami`,
    keyNothing: 'Nic',
    padKeysHeading: 'Klawisze Amigi na gamepadzie',
    padMenuHeading: 'Gamepad i nakładka',
    padMenu: (start: string, press: string, back: string) =>
      [
        ['Nakładka na obraz', `${start}, także aby wrócić do gry`],
        ['Ruch w nakładce', 'krzyżak lub lewa gałka'],
        ['Wybór', press],
        ['Powrót', back],
      ] as const,
    padStart: 'przycisk start (Options lub Menu)',
    padStartPlayStation: 'Options',
    mouse: [
      ['Wskaźnik', 'Twoja mysz'],
      ['Lewy przycisk myszy', 'lewy przycisk'],
      ['Prawy przycisk myszy', 'prawy przycisk'],
    ] as const,
    mouseNote: 'Kliknięcie obrazu przekazuje mysz maszynie, a Esc ją odbiera i nie trafia do gry.',
    keysOff: `Klawisze joysticka są wyłączone, więc są zwykłymi klawiszami. ${MOD}+J je włącza.`,
    padHere: (names: readonly string[]): string => `Podłączone tutaj: ${names.join(', ')}.`,
    padMissing: 'Do tego portu nie podłączono gamepada.',
    keyboardHeading: 'Klawiatura Amigi',
    keyboardJoystick: 'Klawisze joysticka nie trafiają do klawiatury Amigi. Wszystkie pozostałe działają jak klawisze Amigi w tym samym miejscu.',
    keyboardAll: 'Każdy klawisz działa jak klawisz Amigi w tym samym miejscu.',
    special: (mac: boolean) =>
      [
        ['Lewy i prawy klawisz Amiga', `${mac ? 'lewy i prawy Command' : 'lewy i prawy klawisz Windows'} albo ${shortcutModifiers(mac)}+Comma i ${shortcutModifiers(mac)}+Period`],
        ['Esc', `Esc albo ${shortcutModifiers(mac)}+X, gdy maszyna ma mysz lub zajmuje cały ekran`],
        ['Help', `${shortcutModifiers(mac)}+H`],
        ['F1 do F10', `te same klawisze${mac ? ' (razem z Fn, jeśli zmieniają jasność lub dźwięk)' : ''} albo ${shortcutModifiers(mac)}+1 do 0`],
        ['Reset z klawiatury', `${shortcutModifiers(mac)}+B`],
      ] as const,
    does: 'Na Amidze',
    with: 'Używasz',
    change: 'Inny profil wybiera się w „Ustawieniach”. Działanie profilu zmienia się w widoku Profile.',
    mapHeading: 'Mapa klawiatury',
  },

  overlay: {
    label: 'Nakładka na obraz',
    named: (name: string): string => `${name} (nakładka)`,
    pause: 'Pauza',
    resume: 'Wznów',
    speedUp: (factor: number): string => `Prędkość ${factor}×`,
    quickSave: 'Szybki zapis',
    quickLoad: 'Szybkie wczytanie',
    mute: 'Wycisz',
    muteTip: `Wyłącza dźwięk; maszyna działa dalej. Skrót: ${MOD}+M.`,
    unmute: 'Włącz dźwięk',
    unmuteTip: `Ponownie włącza dźwięk. Skrót: ${MOD}+M.`,
    fullScreen: 'Pełny ekran',
    leaveFullScreen: 'Wyjdź z pełnego ekranu',
    keyStrip: 'Klawisze Amigi',
    keyStripTip: `Pokazuje lub ukrywa pod obrazem klawisze Amigi, dla klawiszy, których Twoja klawiatura albo przeglądarka nie przekazuje. Skrót: ${MOD}+E.`,
    quit: 'Wyjdź do biblioteki',
    quitShort: 'Wyjdź',
    opener: { slots: 'Zapisy', disks: 'Dyskietki', settings: 'Ustawienia', keys: 'Sterowanie' },
    openerTip: {
      slots: 'Otwiera lub zamyka panel zapisów stanu: nowe miejsce, wczytywanie, cofnięcie ostatniego wczytania, obraz dla biblioteki i zrzut ekranu.',
      disks: 'Otwiera lub zamyka panel stacji: inna dyskietka tej gry albo wysunięcie.',
      settings: 'Otwiera lub zamyka panel ustawień: dźwięk, sterowanie i obraz.',
      keys: 'Otwiera lub zamyka panel z opisem sterowania w tej grze i mapą klawiatury.',
    },
    panel: { slots: 'Zapisy stanu', disks: 'Dyskietki', settings: 'Ustawienia', keys: 'Sterowanie' },
    close: 'Zamknij',
    closeTip: 'Zamyka ten panel. Esc działa tak samo.',
    closeNamed: 'Zamknij ten panel nakładki',
    slotsHint: 'Nadawanie nazw, nadpisywanie i usuwanie zapisów jest w widoku „Maszyna”, pod obrazem.',
    disksHint: `Inne dyskietki wkłada się w widoku „Maszyna”, pod obrazem. ${MOD}+D wkłada następną dyskietkę gry do DF0.`,
  },

  keyStrip: {
    label: 'Klawisze Amigi',
    sticky: { 0x63: 'Ctrl', 0x60: 'Shift', 0x64: 'Alt', 0x66: 'Lewy Amiga', 0x67: 'Prawy Amiga' } as Record<number, string>,
    stickyTip: (name: string): string => `Przytrzymuje „${name}” na klawiaturze Amigi dla następnego klawisza, stąd albo z Twojej klawiatury. Ponowne naciśnięcie go puszcza.`,
    keyTip: (name: string): string => `Naciska „${name}” na klawiaturze Amigi.`,
    escape: 'Esc',
    help: 'Help',
    reset: 'Reset z klawiatury',
    resetHint: 'Naciska naraz Ctrl i oba klawisze Amiga: klawiatura resetuje Amigę.',
    pad: 'Klawiatura numeryczna',
    padTip: 'Pokazuje lub ukrywa klawisze klawiatury numerycznej Amigi i dwa klawisze, które mają tylko klawiatury międzynarodowe.',
    padLabel: 'Klawiatura numeryczna i klawisze międzynarodowe',
    padCap: {
      0x0f: '0',
      0x1d: '1',
      0x1e: '2',
      0x1f: '3',
      0x2d: '4',
      0x2e: '5',
      0x2f: '6',
      0x3d: '7',
      0x3e: '8',
      0x3f: '9',
      0x3c: '.',
      0x43: 'Enter',
      0x4a: '-',
      0x5a: '(',
      0x5b: ')',
      0x5c: '/',
      0x5d: '*',
      0x5e: '+',
      0x2b: 'Klawisz obok Return',
      0x30: 'Klawisz obok lewego Shift',
    } as Record<number, string>,
    padKey: (legend: string): string => `${legend} na klawiaturze Amigi`,
  },

  keyboardMap: {
    heading: 'Mapa klawiatury i skróty',
    loading: 'Tabela klawiszy wczytuje się razem z rdzeniem emulacji…',
    missing: 'Tabela klawiszy jest częścią rdzenia emulacji, którego nie udało się wczytać.',
    intro: (mac: boolean): string =>
      `To klawiatura Amigi 500. Klawisz Twojej klawiatury działa jak klawisz Amigi w tym samym miejscu, bez względu na to, co jest na nim nadrukowane. Gdy oba mają różne nazwy, Twój jest w drugim wierszu. ${mac ? 'Klawisze Command to klawisze Amiga, a klawisze Option to Alt.' : 'Klawisze Windows to klawisze Amiga.'}`,
    drawingLabel: 'Rysunek klawiatury Amigi 500. Tabela pod nim mówi to samo słowami.',
    cap: {
      0x0f: '0',
      0x1d: '1',
      0x1e: '2',
      0x1f: '3',
      0x2d: '4',
      0x2e: '5',
      0x2f: '6',
      0x3d: '7',
      0x3e: '8',
      0x3f: '9',
      0x3c: '.',
      0x43: 'Enter',
      0x4a: '-',
      0x5a: '(',
      0x5b: ')',
      0x5c: '/',
      0x5d: '*',
      0x5e: '+',
      0x2b: '*',
      0x30: '*',
      0x40: '',
      0x41: '←',
      0x4c: '↑',
      0x4d: '↓',
      0x4e: '→',
      0x4f: '←',
      0x60: 'Shift',
      0x61: 'Shift',
      0x62: 'Caps',
      0x64: 'Alt',
      0x65: 'Alt',
      0x66: 'Amiga',
      0x67: 'Amiga',
    } as Record<number, string>,
    missingKeys:
      `Każdy klawisz Amigi jest dostępny. Dwa klawisze oznaczone * istnieją tylko na klawiaturach międzynarodowych. Klawisze, których Twoja klawiatura nie ma, na przykład klawiatura numeryczna w laptopie, oraz klawisze, które przeglądarka lub system zatrzymują dla siebie, są wśród klawiszy Amigi pod obrazem: ${MOD}+E je pokazuje.`,
    tableSummary: 'To samo w tabeli',
    tableCaption: 'Klawisze Amigi i klawisze Twojej klawiatury, które działają jak one',
    columnAmiga: 'Klawisz Amigi',
    columnYours: 'Twój klawisz',
    or: ' lub ',
    alternative: {
      0x45: `${MOD}+X`,
      0x50: `${MOD}+1`,
      0x51: `${MOD}+2`,
      0x52: `${MOD}+3`,
      0x53: `${MOD}+4`,
      0x54: `${MOD}+5`,
      0x55: `${MOD}+6`,
      0x56: `${MOD}+7`,
      0x57: `${MOD}+8`,
      0x58: `${MOD}+9`,
      0x59: `${MOD}+0`,
      0x5f: `${MOD}+H`,
      0x66: `${MOD}+Comma`,
      0x67: `${MOD}+Period`,
    } as Record<number, string>,
    shortcutsCaption: 'Skróty, gdy klawiatura należy do maszyny',
    columnKey: 'Naciśnij',
    columnDoes: 'Co robi',
    shortcuts: [
      [`${MOD}+O`, 'Otwiera nakładkę na obraz i prowadzi z niej z powrotem do maszyny'],
      [`${MOD}+K`, 'Oddaje klawiaturę stronie'],
      [`${MOD}+P`, 'Wstrzymuje i wznawia'],
      [`${MOD}+S`, 'Szybki zapis'],
      [`${MOD}+R`, 'Szybkie wczytanie'],
      [`${MOD}+U`, 'Cofa ostatnie wczytanie'],
      [`${MOD}+D`, 'Wkłada następną dyskietkę gry do DF0'],
      [`${MOD}+F`, 'Włącza i wyłącza pełny ekran'],
      [`${MOD}+M`, 'Wycisza i ponownie włącza dźwięk'],
      [`${MOD}+T`, 'Przełącza prędkość maszyny: 1×, 2× i 4× po kolei'],
      [`${MOD}+J`, 'Włącza i wyłącza klawisze joysticka'],
      [`${MOD}+E`, 'Pokazuje i ukrywa klawisze Amigi pod obrazem'],
      [`${MOD}+1 do 0`, 'Klawisze funkcyjne F1 do F10'],
      [`${MOD}+H`, 'Klawisz Help'],
      [`${MOD}+X`, 'Klawisz Esc, także wtedy, gdy samo Esc zwolniłoby mysz lub zamknęło pełny ekran'],
      [`${MOD}+Comma`, 'Lewy klawisz Amiga: zostaje wciśnięty do następnego klawisza'],
      [`${MOD}+Period`, 'Prawy klawisz Amiga: zostaje wciśnięty do następnego klawisza'],
      [`${MOD}+B`, 'Reset z klawiatury: Ctrl i oba klawisze Amiga naraz'],
    ] as const,
  },

  errors: {
    unexpected: (reason: string): string => `Coś poszło nie tak: ${reason}`,
  },
};
