# Co nowego

Wersje przed 1.0 są wersjami zapoznawczymi: spodziewaj się rzeczy, które nie działają, oraz zapisów stanu, których późniejsza wersja nie wczyta.

## Wersja 0.1.2

W aplikacji nic się nie zmieniło. Ta wersja sprawdza, czy aktualizacja zachowuje Twoje ROM-y i gry.

## Wersja 0.1.1

Poprawki, w większości dotyczące zapisów i biblioteki.

- Wyeksportowany plik zapisów zawsze da się z powrotem zaimportować. Jeśli czegoś nie można umieścić w pliku, Ramona o tym mówi.
- Dwie dyskietki z pliku zapisów nie trafiają już na jedną dyskietkę w bibliotece.
- Jeśli usuniesz grę i zachowasz jej zapisy, dyskietki, na których zapisywała, wrócą razem z nią, gdy zaimportujesz ją ponownie. Do tego czasu pokazuje je widok „Dane”. Dotyczy to gier usuniętych od tej wersji.
- Ramona może być otwarta w dwóch kartach: nie nadpisują już sobie nawzajem biblioteki.
- „Cofnij wczytanie” działa tylko w grze, w której wczytano zapis, i nie zastępuje już maszyny innej gry.
- Gdy na plik brakuje pamięci, maszyna działa dalej, a odrzucany jest tylko plik.
- Przy pierwszej wizycie „Gotowe do pracy offline” dotyczy także otwartej strony.
- AltGr wpisuje znaki, zamiast otwierać nakładkę albo zapisywać stan.
- Obrazy dyskietek o nazwach w starym zestawie znaków archiwów ZIP mają poprawne nazwy, a uszkodzone lub wrogie archiwa nie zatrzymują już strony.
- Przytrzymane klawisze, joysticki i przyciski pozostają wciśnięte po wyłączeniu i włączeniu maszyny.
- Sama Amiga: dźwięki zaczynają się bez cichego trzasku, prawa krawędź obrazu NTSC jest równa, bardzo krótkie linie obrazu nie zatrzymują już obrazu, a dwa błędy procesora Amigi 1200 zniknęły.
- Obraz dyskietki zapisany, gdy jest ona w stacji, nie zawiera już sektorów, które gra zastąpiła własnym formatem.

## Wersja 0.1.0

Pierwsza publiczna wersja zapoznawcza. Wypróbowano na niej dopiero kilka gier.

- Amiga 500 z 256 lub 512 KB pamięci chip, do 1,5 MB pamięci slow, PAL lub NTSC i maksymalnie czterema stacjami dyskietek. Uruchamia się z ROM-u Kickstartu, który dodajesz.
- Amiga 500 Plus z układami Enhanced Chip Set i 1 MB pamięci chip, dla Kickstartu 2.04, który dodajesz. Grę można jednym przyciskiem wypróbować na drugiej maszynie. Zegar podtrzymywany baterią pokazuje datę i godzinę twojego komputera.
- Pierwsza wersja Amigi 1200 z układami AGA i 2 MB pamięci chip, dla Kickstartu 3.1, który dodajesz. Jest mało sprawdzona i nie ma dysku twardego ani gniazda kart.
- Szybkie wczytywanie z dyskietek, włączane osobno dla każdej gry.
- Maszyna dwa albo cztery razy szybsza, bez dźwięku, na długie wczytywanie i czekanie. Każda gra zaczyna z prędkością prawdziwej Amigi.
- Dyskietki na zapisy: sformatowane, z wybraną przez ciebie nazwą, albo czyste.
- Biblioteka na twoje gry: import plików ADF i ADZ, archiwów ZIP, pakietów RP9 z dyskietkami i całych folderów. To, co gra zapisuje na swoich dyskietkach, jest przechowywane obok zaimportowanego obrazu.
- Własne pozycje: zapisanie konfiguracji z widoku Maszyna jako nowej pozycji, oznaczanie ulubionych, notatka do gry i wybór jej obrazu z dowolnego zapisu, z ekranu albo z pliku.
- Zapisy stanu: szybki zapis, nazwane miejsca i punkt powrotu zapisywany przy wychodzeniu z gry. Zapisy można wyeksportować do pliku, a Ramona przypomina, gdy kilku z nich nie ma w żadnym pliku; przypomnienie można wyłączyć.
- Nakładka nad obrazem, także na pełnym ekranie, z pauzą, zapisami, dyskietkami, dźwiękiem i ustawieniami.
- Obraz bez ramki albo z ramką, we właściwych proporcjach, oraz obrazy z przeplotem składane z obu półobrazów.
- Klawiatura, mysz, joystick na klawiaturze w kilku układach oraz gamepady. Każda gra pamięta, co jest w obu portach, a „w górę” może mieć własny klawisz albo przycisk. Gry, które używają drugiego przycisku ognia, mają go na klawiszu End i na przyciskach ramion gamepada. Gamepad porusza też myszą prawą gałką, a jego przycisk start otwiera nakładkę, którą wtedy obsługuje, więc w grę można grać bez klawiatury. Przyciski kontrolera PlayStation mają swoje własne nazwy. Profile sterowania mają własny widok „Profile”: mówią, co robi każda część gamepada, które klawisze są joystickiem i które klawisze zastępują inne klawisze Amigi. Kilka jest w Ramonie, możesz zrobić własne, a każdy port kontrolera w grze ma swój. „Sterowanie” w nakładce pokazuje, jak steruje się grą. Klawisze Amigi pod obrazem dla tego, co przeglądarka zatrzymuje dla siebie.
- Diody stacji dyskietek są widoczne pod obrazem także na pełnym ekranie.
- Obraz można zapisać do pliku przyciskiem „Zapisz zrzut ekranu”.
- Pliki ROM można upuszczać na dowolny widok. Jeśli grze brakuje Kickstartu, „Graj” pokazuje, którego pliku brakuje.
- ROM, którego Ramona nie zna, można zachować i wybrać ręcznie.
- Ramonę można zainstalować jako aplikację. Pomoc mówi, jak to zrobić i co jest inaczej w Safari.
- Jeśli przechowywane gry, ROM-y albo zapisy zniknęły z przeglądarki, Ramona mówi, które.
- Po pierwszej wizycie wszystko działa bez sieci, a nic nie jest nigdzie wysyłane.
- Nowsza wersja jest wyszukiwana w tle i uruchamia się, gdy się zgodzisz, albo przy następnym otwarciu Ramony.
