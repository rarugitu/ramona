# Plik zapisów

„Eksportuj zapisy” w widoku Dane tworzy jeden plik ze wszystkim, co samodzielnie utworzono w Ramonie i czego nie da się ponownie uzyskać z własnych plików. „Importuj zapisy” odczytuje taki plik. Ta strona opisuje ten plik, w wersji 1 jego formatu, tak aby można go było odczytać także innymi narzędziami.

## Co jest w pliku, a czego w nim nie ma

Plik zawiera:

- zapisy stanu, z ich obrazami i nazwami;
- punkty powrotu i szybkie zapisy, które są szczególnym rodzajem zapisów stanu;
- to, co maszyny zapisały na dyskietkach gier;
- dyskietki na zapisy: dyskietki do zapisywania dodane do gry w Ramonie, sformatowane lub czyste.

Plik nigdy nie zawiera ROM-u Kickstartu i nigdy nie zawiera zaimportowanego obrazu dyskietki. Zapis stanu wskazuje swój ROM i swoje dyskietki przez sumę kontrolną. Dyskietka gry trafia do pliku tylko jako sektory, które zapisała maszyna i które różnią się od zaimportowanego obrazu; sam obraz jest wskazany przez sumę kontrolną SHA-256. Aby użyć pliku, potrzebne są te same obrazy dyskietek, a dla zapisu stanu także ten sam Kickstart, w bibliotece Ramony, które go importuje.

Plik pomija też to, co należy do pozycji w bibliotece, a nie do zapisu: tytuł nadany tam grze (plik podaje nazwy swoich gier tylko po to, by listę dało się przeczytać), jej ustawienia, to, czy jest ulubiona, notatkę i wybrany dla niej obraz. Obrazy zapisów stanu są w pliku, więc gra bez wybranego obrazu po imporcie znów pokazuje obraz swojego ostatniego zapisu. Import nigdy nie zastępuje wybranego obrazu.

Jeden plik zawiera zapisy wszystkich gier albo jednej gry. Oba mają ten sam format.

## Kontener

Plik jest archiwum ZIP w najprostszej postaci, tworzonym przez własny moduł zapisujący Ramony: każdy wpis jest przechowywany bez zmian, bez kompresji. Narzędzia systemowe go otwierają, a zawarte w nim obrazy dyskietek i obrazy można używać bezpośrednio.

Sama Ramona odczytuje tylko to, co sama zapisuje. Archiwum jest odrzucane w całości, jeśli ma skompresowany lub zaszyfrowany wpis, rekord ZIP64, deskryptor danych, pole dodatkowe, komentarz, bajty między wpisami lub po nich, wpis, którego dwa nagłówki się nie zgadzają, błędne CRC-32, nazwę użytą dwukrotnie albo plik, którego nie wymienia spis zawartości. Archiwum przepakowane innym narzędziem jest więc zwykle odrzucane. Nazwy są w UTF-8, używają `/` między folderami i mają najwyżej 200 bajtów.

Limity, które czytnik stosuje, zanim odczyta zawartość: 1 GiB na plik, 20 000 wpisów, 16 MiB na spis zawartości, 32 MiB na zapis stanu, 512 KiB i 1024 na 1024 piksele na obraz, 901 120 bajtów na obraz dyskietki.

## Wpisy

| Wpis | Zawiera |
|---|---|
| `ramona-saves.json` | Spis zawartości. Wszystko inne odnajduje się przez niego. |
| `README.txt` | Kilka zdań dla kogoś, kto otworzy archiwum. |
| `games/<n> <title>/<key> <name>.adf` | Dyskietkę na zapisy jako zwykły obraz dyskietki ADF o rozmiarze 901 120 bajtów. |
| `games/<n> <title>/<key>.tracks` | Zmienione ścieżki dyskietki, w układzie opisanym poniżej. |
| `games/<n> <title>/s<m>.state` | Zapis stanu. |
| `games/<n> <title>/s<m>.png` | Obraz tego zapisu stanu, plik PNG. |

Nazwy folderów i plików są dla ludzi. Czytnik kieruje się spisem zawartości, który wymienia każdy plik.

## Spis zawartości

`ramona-saves.json` to tekst JSON w UTF-8:

```
{
  "format": "ramona-saves",
  "version": 1,
  "app": "0.0.0",
  "created": "2026-01-01T12:00:00.000Z",
  "games": [
    {
      "title": "The title of the game",
      "disks": [
        {
          "key": "d1",
          "name": "Disk 1.adf",
          "kind": "image",
          "sha256": "the SHA-256 of the imported disk image, 64 hexadecimal digits",
          "foreign": false,
          "adf": null,
          "tracks": "games/1 The title of the game/d1.tracks"
        },
        {
          "key": "d2",
          "name": "Save disk.adf",
          "kind": "save-disk",
          "sha256": null,
          "foreign": false,
          "adf": "games/1 The title of the game/d2 Save disk.adf",
          "tracks": null
        }
      ],
      "states": [
        {
          "kind": "slot",
          "name": "Slot 1",
          "created": "2026-01-01T11:58:00.000Z",
          "stateVersion": 1,
          "app": "0.0.0",
          "preset": "a500",
          "drives": 1,
          "rom": { "sha1": "40 hexadecimal digits", "crc32": "8 hexadecimal digits", "len": 262144, "name": "The name of the Kickstart" },
          "disks": [{ "drive": 0, "key": "d1", "crc32": "8 hexadecimal digits", "len": 901120, "stamp": "1:8 hexadecimal digits" }],
          "keys": [99, 100],
          "file": "games/1 The title of the game/s1.state",
          "picture": "games/1 The title of the game/s1.png"
        }
      ]
    }
  ]
}
```

- `format` ma zawsze wartość `ramona-saves`. `version` to wersja tego formatu. Ramona najpierw odczytuje wersję i odrzuca plik w wersji, której nie zna, zanim zajrzy do czegokolwiek innego.
- `app` to wersja Ramony, która zapisała plik, a `created` to czas zapisu.
- Gra ma `title`, który ma wartość `null` dla zapisów stanu maszyny działającej bez gry oraz dla zapisów, których gry nie było już w bibliotece.
- Dyskietka ma `key`, niepowtarzalny w obrębie jej gry, oraz `name`. Jej `kind` to `image` dla dyskietki zaimportowanej i `save-disk` dla dyskietki na zapisy utworzonej w Ramonie, sformatowanej lub czystej.
- Dyskietka rodzaju `image` ma `sha256` zaimportowanego obrazu dyskietki i może mieć `tracks`. Nigdy nie ma `adf`.
- Dyskietka rodzaju `save-disk` ma `adf`, a `tracks` tylko dla ścieżek, których plik ADF nie może przechować. Jej `sha256` ma wartość `null`.
- `foreign` ma wartość `true` dla dyskietki, która jest wymieniona tylko dlatego, że zapis stanu miał ją w stacji, choć należy ona do innej gry. Taka dyskietka nie ma w tej grze żadnej zawartości.
- Stan ma `kind`: `slot`, `quick` lub `resume`. Gra ma najwyżej jeden `quick`, jeden `resume`, 101 stanów i 64 dyskietki. `stateVersion` to wersja formatu zapisu stanu, `preset` to maszyna, a `drives` to liczba jej stacji dyskietek.
- `rom` stanu wskazuje Kickstart: `sha1` to suma kontrolna, po której zna go biblioteka Ramony, a `crc32` i `len` to wartości zapisane w samym zapisie stanu.
- `disks` stanu wymienia stacje, w których była dyskietka, każdą z `key` dyskietki tej samej gry oraz z CRC-32 i długością jej obrazu w postaci, w jakiej zapisał je zapis stanu.
- `stamp` takiej dyskietki mówi w skrócie, które zmienione ścieżki Ramona przechowywała dla tej dyskietki w chwili zapisania stanu. Jest pustym tekstem, jeśli nie było żadnych, `null`, jeśli nie wiadomo, a w przeciwnym razie liczbą zmienionych ścieżek, dwukropkiem i CRC-32 w postaci 8 cyfr szesnastkowych. CRC-32 obejmuje zmienione ścieżki w kolejności rosnącej, każdą w całości: najpierw 8 bajtów, od których zaczyna się jej rekord w formie 1 lub 2 (patrz niżej), aż do liczby bajtów, a potem jej dane w formie 1 lub 2. Ścieżka, z której plik zawiera tylko zmienione sektory, jest najpierw uzupełniana z zaimportowanego obrazu. Jeśli znacznik jest równy znacznikowi tego, co jest przechowywane dla dyskietki w chwili wczytania stanu, wczytanie niczego na dyskietce nie zmienia i Ramona wczytuje bez pytania.
- `keys` stanu to surowe kody klawiszy (od 0 do 127) klawiszy, które były wciśnięte na emulowanej klawiaturze w chwili zapisania stanu. Szybki zapis skrótem jest wykonywany przy wciśniętych klawiszach Control i Alt. Po wczytaniu Ramona zwalnia te z nich, których użytkownik nie trzyma.

Większa gra jest na liście więcej niż raz, z tym samym tytułem i za każdym razem z dyskietkami, których potrzebują jej wymienione tam stany. Ten sam obraz dyskietki jest wtedy wymieniony za każdym razem, a jego zmienione ścieżki są przy pierwszym. Dyskietka na zapisy powtarza się w całości. Import przypisuje to wszystko do jednej gry.

Import dopasowuje grę według sum kontrolnych SHA-256 jej obrazów dyskietek, nigdy według tytułu.

## Zmienione ścieżki

Dyskietka ma 160 ścieżek: 80 cylindrów po dwie strony. Numer ścieżki = cylinder × 2 + strona.

Plik `.tracks` zawiera ścieżki jednej dyskietki, które różnią się od zaimportowanego obrazu. Liczby są zapisane w kolejności little-endian. Plik zaczyna się od:

| Bajty | Zawiera |
|---|---|
| 8 | litery `RAMONATR` |
| 4 | wersję tego układu: 2 |
| 4 | liczbę następujących rekordów |

Potem jest jeden rekord na ścieżkę, w rosnącej kolejności ścieżek, każda ścieżka najwyżej raz:

| Bajty | Zawiera |
|---|---|
| 2 | ścieżkę, od 0 do 159 |
| 1 | formę: 1 dla całej ścieżki sektorów, 2 dla komórek bitowych, 3 dla zmienionych sektorów ścieżki |
| 1 | zero |
| 4 | forma 1: zero; forma 2: liczbę komórek bitowych, najwyżej 200 000, a zero dla ścieżki, która nie ma żadnej; forma 3: które sektory następują, w postaci bitów: bit 0 dla pierwszego sektora ścieżki, aż do bitu 10 dla ostatniego |
| 4 | liczbę następujących bajtów |
| … | dane |

Zmienione sektory (forma 3) to sektory wskazane przez trzecie pole, każdy po 512 bajtów, w kolejności rosnącej. Sektor numer s ścieżki znajduje się w pliku ADF pod przesunięciem ścieżka × 5632 + s × 512. Cała ścieżka sektorów (forma 1) ma 5632 bajty: jej 11 sektorów, dokładnie tak, jak leżą w pliku ADF pod przesunięciem ścieżka × 5632. Ścieżka komórek bitowych (forma 2) to ścieżka, która nie jest w standardowym formacie, taka, jaką niektóre gry zapisują dla własnych zapisów albo jako zabezpieczenie przed kopiowaniem: komórki tak, jak leżą na ścieżce, pierwsza w najstarszym bicie pierwszego bajtu.

Aby otrzymać dyskietkę w takim stanie, w jakim zostawiła ją gra, weź zaimportowany obraz i zastąp sektory, które zawiera plik. Ścieżki komórek bitowych nie mają miejsca w pliku ADF.

Wersja 1 tego układu nie miała formy 3: zawierała każdą zmienioną ścieżkę sektorów w całości. Ramona nadal ją odczytuje. Wersja Ramony, która zna tylko wersję 1, odrzuca plik w wersji 2 i informuje, że jest on za nowy.

## Co jest przechowywane w jakiej formie i dlaczego

**Dyskietki na zapisy to całe pliki ADF.** Dyskietka na zapisy została utworzona w Ramonie, więc wszystko, co na niej jest, należy do ciebie, a plik ADF to forma, z której mogą korzystać inne programy. Jeśli gra zapisała na dyskietce na zapisy ścieżkę we własnym formacie, plik ADF ma w tym miejscu zera, a ścieżka jest w pliku `.tracks` obok niego.

**Z dyskietek gier przechowywane są tylko zmienione sektory.** Dyskietka gry to w większości sama gra, a gry nie możesz przekazywać dalej w pliku zapisów. Maszyna zapisuje dyskietkę ścieżka po ścieżce, więc Ramona porównuje każdą zapisaną ścieżkę z zaimportowanym obrazem i umieszcza w pliku tylko sektory, które się różnią. Aby znów stała się dyskietką, potrzebny jest zaimportowany obraz.

Dwa przypadki są inne. Ścieżka, która nie jest w standardowym formacie, nie ma sektorów do porównania, więc jest przechowywana w całości, jako komórki bitowe. A jeśli gra została usunięta z biblioteki, ale to, co zapisała, zostało zachowane, jej obrazu już nie ma i nic nie wskazuje, które sektory się różnią: takie ścieżki są przechowywane w całości, w formie 1.

**Zapisy stanu są własnym formatem Ramony.** Plik `.state` to stan emulowanej maszyny w formacie rdzenia emulacji Ramony, z własnym numerem wersji i własną sumą kontrolną. Przydaje się tylko Ramonie, a w wersjach zapoznawczych przed wersją 1.0 późniejsza wersja Ramony może go odrzucić. Zapis stanu zawiera pamięć maszyny z danej chwili, a więc także wszystko, co gra do niej wczytała. Zawiera też w całości ścieżki, które maszyna zapisała na dyskietkach w swoich stacjach.

## Co robi import

- Ramona najpierw odczytuje i sprawdza cały plik. Jeśli cokolwiek jest nie tak, nic nie zostaje zaimportowane. W przeciwnym razie wszystko jest zapisywane w jednym kroku.
- Każda gra z pliku jest dopasowywana do gry z biblioteki według sum kontrolnych jej obrazów dyskietek.
- Nic, co już istnieje, nie jest nadpisywane. To, co identyczne, nie jest przechowywane dwukrotnie. Zapis stanu, który różni się od zapisów gry, jest dodawany jako miejsce, oznaczone jako zaimportowane. Zmienione ścieżki, które różnią się od zawartości dyskietki, stają się drugą dyskietką gry z tym samym obrazem, z dopiskiem „imported” w nazwie, tak aby obie zostały zachowane.
- Zapisy, których gry nie ma w bibliotece, są wymieniane i zachowywane. Trafiają same do swojej gry, gdy zostaną zaimportowane jej obrazy dyskietek. Tak samo czekają dyskietki na zapisy z gry, którą usunięto z zachowaniem zapisów; do tego czasu są też w eksportowanym pliku. Sektory, których plik nie zawiera, są wtedy brane z tych obrazów.
