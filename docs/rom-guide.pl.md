# Przewodnik po ROM-ach

Który ROM Kickstartu jest potrzebny Ramonie dla której maszyny, gdzie te pliki są w Amiga Forever, czym jest ROM AROS i co zrobić, gdy plik nie zostanie rozpoznany.

> **Ramona jest wczesną wersją zapoznawczą.** Ten przewodnik opisuje, jak przygotowuje się w niej ROM-y. Kwestie, które nie zostały potwierdzone, są wymienione w sekcji [Stan weryfikacji](#verification-status).

Ramona nie zawiera żadnego ROM-u. ROM-y Kickstartu są chronione prawem autorskim, więc dostarczasz własne: z [Amiga Forever](https://www.amigaforever.com/) albo odczytane z Amigi, którą posiadasz. Darmowy [ROM AROS](#aros-rom) ma w przyszłości zastępować Kickstart; ta wersja Ramony jeszcze go nie rozpoznaje. Ramona nigdzie nie wysyła twoich plików; zostają w pamięci przeglądarki na twoim urządzeniu.

> **Twoja decyzja.** Ten przewodnik opisuje tylko, który plik jest który. Ramona nie ocenia, czy twoje użycie ROM-u mieści się w jego licencji: to ty to sprawdzasz lub o tym decydujesz. W przypadku Amiga Forever baza wiedzy Cloanto mówi, że używanie jej plików ROM poza Amiga Forever podlega jej umowie licencyjnej, opisuje tę umowę jako zezwalającą na użycie do emulacji na dwóch systemach, na których oprogramowanie jest zainstalowane, i odsyła czytelników po szczegóły do samej umowy. Ten przewodnik nie jest poradą prawną.

## W skrócie

| Aby grać w | Potrzebujesz | Plik w Amiga Forever |
|---|---|---|
| Gry na Amigę 500 | Kickstart 1.3 | `amiga-os-130.rom` |
| Gry na Amigę 1200 (AGA) | Kickstart 3.1 dla A1200 | `amiga-os-310-a1200.rom` |

Oba są w tym samym folderze: `Amiga Files/Shared/rom`. Ramona potrzebuje ich w zwykłej postaci: nie używa [zakodowanych ROM-ów](#encoded-roms).

**Najprościej:** przeciągnij cały folder `rom` na Ramonę. Wybierze z niego to, czego może użyć, powie, które maszyny są teraz gotowe, i zignoruje całą resztę. Nazwy plików nie mają dla Ramony znaczenia: rozpoznaje ROM-y po zawartości. Aby samodzielnie sprawdzić plik, zobacz [Sprawdzanie plików](#checking-your-files).

**Nie masz pod ręką Kickstartu?** Późniejsza wersja Ramony ma rozpoznawać darmowy [ROM AROS](#aros-rom) jako zamiennik. Ta wersja tego nie robi.

## Gdzie są pliki w Amiga Forever

Amiga Forever trzyma wszystko w jednym folderze o nazwie **Amiga Files**. ROM-y są w jego podfolderze `Shared/rom`.

| Gdzie jesteś | Jak się tam dostać |
|---|---|
| W odtwarzaczu Amiga Forever | Menu **File**, potem **Open Folder**, potem **Amiga Files**. Wejdź do `Shared`, a potem do `rom`. |
| W systemie Windows, w Eksploratorze | `%AMIGAFOREVERDATA%\Shared\rom`, czyli zwykle `C:\Users\Public\Documents\Amiga Files\Shared\rom`. |
| Na płycie CD, DVD lub w obrazie płyty | Ten sam folder `Amiga Files` jest na najwyższym poziomie nośnika (Amiga Forever 2008 i nowsze). |
| Na płycie CD z Amiga Forever sprzed 2008 roku | Folder nazywa się `Emulation`, a nie `Amiga Files`. |

Nie w instalatorze: Cloanto podaje, że pliku instalatora dla Windows nie da się rozpakować, aby dostać się do ROM-ów. Amiga Forever trzeba zainstalować i raz uruchomić.

**Na Macu.** Amiga Forever to produkt dla Windows. Skopiuj folder `rom` z komputera lub maszyny wirtualnej z Windows, na których zainstalowano Amiga Forever, albo otwórz obraz płyty Amiga Forever i weź folder stamtąd.

## Co jest w folderze `rom`

Edycja Plus zawiera ponad 30 plików ROM. Ramona potrzebuje dwóch z nich, a trzech kolejnych może użyć. Nazwy są zbudowane według jednego wzoru:

```
amiga-<type>-<version>-<machine>.rom
```

| Część | Znaczenie | Przykłady |
|---|---|---|
| type | `os` to ROM Kickstartu. `boot` to ROM rozruchowy. `crt` to kartridż. | `amiga-os-130.rom`, `amiga-boot-a1000.rom` |
| version | Trzy cyfry. | `130` to 1.3, `204` to 2.04, `310` to 3.1 |
| machine | Model, dla którego zbudowano ROM. **Brak części z maszyną oznacza wersję ogólną dla modeli z procesorem 68000:** Amigi 500, 500 Plus i 2000. | `a1200`, `a4000`, `a600`, `cd32`, `cdtv` |
| `-ext` na końcu | Rozszerzony ROM, używany przez CDTV i CD32. | `amiga-os-310-cd32-ext.rom` |

Co zrobić z każdym rodzajem:

| Pliki | Dla Ramony |
|---|---|
| Pięć plików z tabeli w sekcji [Który ROM pasuje do której maszyny](#which-rom-goes-with-which-machine) | Używane. Dodaj je. |
| Inne pliki `amiga-os-*.rom`: Kickstarty dla A600, A1000, A3000, A4000, CDTV i CD32 oraz własne ROM-y „3.X” firmy Cloanto | Rozpoznawane i odkładane na bok. Ramona 1.0 nie emuluje tych maszyn. |
| ROM AROS: dwa pliki z datą kompilacji w miejscu wersji, drugi kończy się na `-ext.rom` | Nierozpoznawany przez tę wersję. Zobacz [ROM AROS](#aros-rom). |
| `amiga-boot-*.rom`, `amiga-crt-*.rom` oraz pliki `-ext.rom` dla CDTV i CD32 | Ignorowane. |
| `rom.key` | Ignorowany. Należy do zakodowanych ROM-ów, których Ramona nie używa. |

Dodanie wszystkiego niczemu nie szkodzi.

## Foldery, których nie potrzebujesz

| Folder | Zawartość | Dlaczego nie |
|---|---|---|
| `Shared/adf` | Workbench i inne dyskietki systemowe | Gry na dyskietkach uruchamiają się bez nich |
| `Shared/hdf`, `Shared/dir` | Obrazy dysków twardych i foldery | Ramona 1.0 uruchamia tylko gry z dyskietek |
| `Titles/Games`, `Titles/Demoscene`, `Titles/Applications` | Jeden pakiet `.rp9` na tytuł | Są w nich gry, nie ROM-y. Dodaj je w widoku Biblioteka: Ramona czyta te z dyskietkami. Tytuły na dysku twardym lub płycie CD są pomijane |

## Która edycja ma które ROM-y

| Edycja Amiga Forever | Zawarte ROM-y Kickstartu | Wystarcza dla |
|---|---|---|
| Value | 1.1, 1.2 i 1.3 | Amigi 500 |
| Plus | Wszystkie wersje | Amigi 500, Amigi 500 Plus, Amigi 1200 |
| Premium | Te same co Plus | Tego samego co Plus |

Do gier na Amigę 1200 potrzebujesz edycji Plus lub Premium.

## Który ROM pasuje do której maszyny

| Maszyna w Ramonie | Kickstart | Rewizja | Plik w Amiga Forever | Rola |
|---|---|---|---|---|
| **Amiga 500** | 1.3 | 34.005 | `amiga-os-130.rom` | Wymagany. Domyślny dla tej maszyny. |
| Amiga 500 | 1.2 | 33.180 | `amiga-os-120.rom` | Opcjonalny. Dla kilku wczesnych gier, które nie działają na 1.3. |
| **Amiga 500 Plus** | 2.04 | 37.175 | `amiga-os-204.rom` | Wymagany dla tej maszyny. |
| **Amiga 1200** | 3.1 | 40.068 | `amiga-os-310-a1200.rom` | Wymagany. Domyślny dla tej maszyny. |
| Amiga 1200 | 3.0 | 39.106 | `amiga-os-300-a1200.rom` | Akceptowany zamiast 3.1. |

Rozmiary i sumy kontrolne są w sekcji [Sprawdzanie plików](#checking-your-files).

Warto wiedzieć:

- **Istnieją dwa dobre obrazy Kickstartu 1.3.** Amiga Forever zawierała oba: oryginalny dla Amigi 500 i 2000 (`C4F0F55F`) oraz późniejszy, poprawiony, przygotowany najpierw dla Amigi 3000 (`E0F37258`). Ramona przyjmuje każdy z nich jako Kickstart 1.3.
- **Numery rewizji zapisuje się na dwa sposoby.** 34.005 i 34.5 to ta sama rewizja, podobnie jak 40.068 i 40.68.
- **Dla Amigi 1200 użyj ROM-u oznaczonego `a1200`.** ROM-y starsze niż 3.0 nie obsługują chipsetu AGA, a ROM-y 3.x dla A3000 i A4000 są zbudowane dla innego sprzętu.
- **ROM-y „3.X” nie są używane.** To późniejsze, własne wersje firmy Cloanto, a te o rozmiarze 512 KB oczekują, że część systemu zostanie wczytana z dysku.

## Którego Kickstartu chce gra

Gry uruchamiają się na Amidze 500, a te, których nazwy plików mówią AGA, na Amidze 1200. Każda gra pamięta swoją maszynę, a wraz z nią Kickstart. Jeśli gra potrzebuje innej maszyny, wybierz ją w szczegółach gry. Oto ogólna reguła:

| Gra | Maszyna | Kickstart |
|---|---|---|
| Większość gier na Amigę 500, mniej więcej z lat 1987–1992 | Amiga 500 | 1.3 |
| Kilka bardzo wczesnych gier | Amiga 500 | 1.2 |
| Późniejsze gry, które wymagają 1 MB pamięci chip lub Kickstartu 2 | Amiga 500 Plus | 2.04 |
| Gry oznaczone AGA lub „A1200” | Amiga 1200 | 3.1 |

Wiele starszych gier nie działa na Kickstarcie 2 ani 3. Dlatego każda generacja ma własną maszynę i własny ROM i dlatego nie wystarczy mieć tylko najnowszego ROM-u.

## ROM AROS

AROS to darmowa implementacja interfejsu programistycznego AmigaOS o otwartym kodzie źródłowym, napisana od nowa. Jej wersja dla Amigi zawiera zamiennik ROM-u Kickstartu. AROS jest publikowany przez swój projekt na licencji AROS Public License. Planowane jest, że Ramona rozpozna go po dodaniu, tak aby można go było użyć zamiast Kickstartu. **Ta wersja jeszcze tego nie robi.** Ramona nigdy go nie dołącza.

| Skąd pochodzi | Jak nazywają się pliki |
|---|---|
| [Kompilacje nocne](https://aros.sourceforge.io/download.html) projektu AROS dla Amigi | `aros-amiga-m68k-rom.bin` dla głównego ROM-u i `aros-amiga-m68k-ext.bin` dla ROM-u rozszerzającego |
| Amiga Forever, w `Shared/rom`, jeśli twoja edycja go zawiera | Dwa pliki nazwane według zwykłego wzoru, z datą kompilacji (rok, miesiąc, dzień) w miejscu wersji. Drugi kończy się na `-ext.rom`. |

Warto wiedzieć:

- **To dwa pliki.** Kod nie mieści się w jednym ROM-ie, więc jest główny ROM i ROM rozszerzający. Należą do siebie.
- **To nie jest oryginał.** Gra, która działa z oryginalnym Kickstartem, może nie działać z AROS. Lista gier Ramony jest testowana wyłącznie z oryginalnymi Kickstartami.
- **Oczekuje większej maszyny.** Podręcznik AROS zaleca skonfigurowanie maszyny jako Amigi 1200 z pełnym procesorem 68020 lub lepszym i 4 MB pamięci fast. Dla pierwszego wydania tego zamiennika Kickstartu, w 2011 roku, jako wymaganie podano 2 MB pamięci chip i 1 MB pamięci fast. Standardowe maszyny Ramony są mniejsze, a standardowa Amiga 500 zdecydowanie, więc AROS może się na nich nie uruchomić.
- **Kompilacje nocne nie są testowane.** Projekt AROS podaje, że jego kompilacje nocne są przeznaczone dla programistów i testerów i mogą zawierać błędy.
- **Kompilacje mają daty, a nie wersje.** W tym przewodniku nie ma tabeli sum kontrolnych dla AROS. Ramona ma rozpoznawać ROM AROS po jego zawartości.
- **Jego licencja** to AROS Public License. Jak w przypadku każdego ROM-u, to ty sprawdzasz, czy twoje użycie się w niej mieści.

## Zakodowane ROM-y

Amiga Forever może przechowywać swoje pliki ROM w postaci zakodowanej, razem z plikiem klucza o nazwie `rom.key`. **Ramona nie używa zakodowanych ROM-ów i ich nie dekoduje.** Potrzebuje zwykłych plików.

- **Które edycje.** Według Cloanto edycja Plus instaluje ROM-y, które nie są zakodowane, a darmowa edycja Express używa zakodowanych ROM-ów, dopóki nie zostanie zarejestrowana lub zaktualizowana do wyższej edycji. Wcześniejsze wydania zawierały zakodowane ROM-y. Strona Cloanto nie mówi, w jakiej postaci są one w edycji Value.
- **Jak to rozpoznać.** Zakodowany ROM zaczyna się od tekstu `AMIROMTYPE1`. W Terminalu na Macu: `head -c 11 amiga-os-130.rom; echo`
- **Co zrobić.** Użyj zwykłych plików ROM, na przykład tych, które instaluje edycja Plus. Ramona mówi, które z dodanych plików są zakodowane, i je pomija.

## Sprawdzanie plików

Ramona rozpoznaje ROM po zawartości. Nazwa pliku nie ma znaczenia, podobnie jak edycja Amiga Forever. Aby samodzielnie sprawdzić plik, porównaj jego rozmiar i sumę kontrolną z tą tabelą. Wartości pochodzą z opublikowanej przez Cloanto listy wersji Kickstartu.

| Kickstart | Rewizja | Rozmiar w bajtach | CRC-32 | SHA-1 |
|---|---|---|---|---|
| 1.2 | 33.180 | 262 144 | `A6CE1636` | `11f9e62cf299f72184835b7b2a70a16333fc0d88` |
| 1.3, oryginalny obraz | 34.005 | 262 144 | `C4F0F55F` | `891e9a547772fe0c6c19b610baf8bc4ea7fcb785` |
| 1.3, poprawiony obraz | 34.005 | 262 144 | `E0F37258` | `c39bd9094d4e5f4e28c1411f3086950406062e87` |
| 2.04 | 37.175 | 524 288 | `C3BDB240` | `c5839f5cb98a7a8947065c3ed2f14f5f42e334a1` |
| 3.0 dla A1200 | 39.106 | 524 288 | `6C9B07D2` | `70033828182fffc7ed106e5373a8b89dda76faa5` |
| 3.1 dla A1200 | 40.068 | 524 288 | `1483A091` | `e21545723fe8374e91342617604f1b3d703094f1` |

Wielkie i małe litery w tych wartościach znaczą to samo.

Jak uzyskać sumę kontrolną pliku:

- **Na Macu, w Terminalu:** `shasum amiga-os-130.rom` wypisuje SHA-1. `crc32 amiga-os-130.rom` wypisuje CRC-32, jeśli twój Mac ma to polecenie.
- **W systemie Windows, w wierszu polecenia:** `certutil -hashfile amiga-os-130.rom SHA1`
- **W Amiga Forever:** menu **Help**, potem **Developer**, potem **Write Log File**. Raport wymienia zainstalowane pliki ROM wraz z ich sumami kontrolnymi.

Zakodowany plik nigdy nie pasuje: sumy kontrolne dotyczą zwykłych plików.

Pełnym źródłem, ze wszystkimi znanymi wersjami Kickstartu, jest strona Cloanto [AmigaOS "Kickstart" ROM versions](https://cloanto.com/amiga/roms/).

## Jeśli Ramona nie rozpozna pliku

| Co mówi Ramona | Co to znaczy | Co zrobić |
|---|---|---|
| "Zakodowany ROM" | Plik zaczyna się od `AMIROMTYPE1`. Ramona nie używa zakodowanych ROM-ów. | Dodaj zamiast niego zwykły plik. Zobacz [Zakodowane ROM-y](#encoded-roms). |
| "ROM innej maszyny" | Prawidłowy Kickstart, ale dla modelu, którego Ramona nie emuluje. | Dodaj plik podany w tabeli dla maszyny, której chcesz używać. |
| "Nierozpoznany ROM" | Wygląda jak ROM, ale jego sumy kontrolnej nie ma w tabeli. Może to być zmodyfikowana lub uszkodzona kopia albo wersja, której jeszcze nie ma w tabeli. | Sprawdź go w sposób opisany powyżej. Nadal możesz go wybrać w widoku Maszyna, według własnego uznania. |
| "To nie jest ROM" | Zły rozmiar lub zawartość. | Nic; plik jest ignorowany. |

Jeśli plik z aktualnej instalacji Amiga Forever nie zostanie rozpoznany, zgłoś to, podając sumę kontrolną, którą pokazuje Ramona. Zawartość ROM-u nie jest do zgłoszenia potrzebna.

## Inne legalne źródła

- **Twoja własna Amiga.** Kickstart można odczytać z prawdziwej maszyny za pomocą małego programu do przesyłania danych i używać go z emulatorami.
- **AROS.** Darmowy, od projektu AROS. Zobacz [ROM AROS](#aros-rom).
- **Inne licencjonowane wydania.** Nowsze wersje Kickstartu sprzedawane przez posiadaczy praw mogą zostać później dodane do tabeli. Ramona 1.0 jest testowana z wersjami 1.3 i 3.1.

Ramona nie prowadzi do stron z ROM-ami do pobrania i nie może pomóc w sprawie plików z nielicencjonowanych źródeł.

## Stan weryfikacji

Ten przewodnik powstał bez dostępu do instalacji Amiga Forever.

Potwierdzone na podstawie opublikowanej dokumentacji wymienionej w sekcji [Źródła](#sources):

- Położenie folderu z ROM-ami, ścieżka w menu, która do niego prowadzi, oraz to, że pliku instalatora nie da się rozpakować.
- Wzór nazw i nazwy wszystkich pięciu plików z tabeli.
- Rewizje, rozmiary, sumy kontrolne CRC-32 i SHA-1 oraz to, że każdy wymieniony ROM był dołączany do Amiga Forever.
- To, że zakodowane ROM-y zaczynają się od `AMIROMTYPE1`, oraz które edycje używają kodowania.
- Które wersje Kickstartu zawiera edycja Value.
- To, że ROM AROS składa się z głównego ROM-u i ROM-u rozszerzającego oraz że Amiga Forever nazywa takie pliki datą kompilacji.
- Licencja AROS, nazwy jego dwóch plików ROM w kompilacjach samego projektu AROS oraz to, co podręcznik AROS i Wikipedia mówią o potrzebnej mu maszynie.

Niepotwierdzone:

- Który z dwóch obrazów Kickstartu 1.3 nosi w aktualnym wydaniu nazwę `amiga-os-130.rom`. Ramona przyjmuje oba.
- Najprostsza droga dla użytkowników Maców.
- Które z plików do pobrania projektu AROS zawierają oba pliki ROM.
- Dokładne nazwy plików AROS w Amiga Forever i to, które edycje je zawierają.

## Źródła

Zgodnie z [zasadą clean room](../CONTRIBUTING.md) projektu ten przewodnik nie korzysta z żadnych materiałów z projektów emulatorów na licencji GPL.

Baza wiedzy Cloanto i Amiga Forever:

- [Location of ROM and operating system files](https://www.amigaforever.com/kb/15-110)
- [Structure and names of emulation and system files](https://www.amigaforever.com/kb/15-101)
- [ROM and operating system files in Amiga Forever](https://www.amigaforever.com/kb/13-114)
- [Use of ROM and operating system files provided in Amiga Forever](https://www.amigaforever.com/kb/13-145)
- [Location of the `rom.key` file](https://www.amigaforever.com/kb/16-128), o zakodowanych ROM-ach
- [Model-specific ROM differences](https://www.amigaforever.com/kb/15-127)
- [WHDLoad support in Amiga Forever](https://www.amigaforever.com/kb/15-120), gdzie podano plik ROM dla każdego Kickstartu
- [AmigaOS "Kickstart" ROM versions](https://cloanto.com/amiga/roms/), ze stroną sum kontrolnych dla każdego obrazu oraz [uwagą o dwóch obrazach 1.3](https://cloanto.com/amiga/roms/notes/e0f37258.html)

Inne:

- [WHDLoad requirements](https://www.whdload.de/docs/en/need.html), gdzie wymieniono nazwy plików ROM z Amiga Forever
- [Strona pobierania](https://aros.sourceforge.io/download.html) i [licencja](https://aros.sourceforge.io/license.html) projektu AROS
- Podręcznik AROS w Wikibooks: [68k support](https://en.wikibooks.org/wiki/Aros/Platforms/68k_support), gdzie podano nazwy obu plików ROM
- Wikipedia o [AROS Research Operating System](https://en.wikipedia.org/wiki/AROS_Research_Operating_System) i [AROS Public License](https://en.wikipedia.org/wiki/AROS_Public_License)
