# Strony pomocy

## Pierwsze kroki

1. Dodaj ROM Kickstartu w widoku [ROM-y](view:roms). Kickstart to oprogramowanie startowe Amigi. Ramona go nie zawiera. [Przewodnik po ROM-ach](#rom-guide) mówi, który plik pasuje do której maszyny i gdzie trzyma go Amiga Forever.
2. Dodaj swoje gry w widoku [Biblioteka](view:library): wybierz obrazy dyskietek albo upuść na stronę pliki lub cały folder.
3. Naciśnij „Graj”. Obraz otworzy się w widoku [Maszyna](view:machine). Kliknij go, a klawiatura i mysz będą należeć do maszyny.
4. Aby wyjść, naciśnij „Wyjdź do biblioteki”. Ramona zapamiętuje miejsce, w którym przerwano grę, a gra proponuje potem „Kontynuuj”.

Aby sprawdzić, czy Kickstart działa, nie potrzeba dyskietki: naciśnij „Uruchom” w widoku Maszyna przy pustych stacjach. Po kilku sekundach Kickstart pokaże własny obraz z prośbą o dyskietkę.

Stare gry mogą zawierać migające obrazy i wzory. Jeśli źle je znosisz, zachowaj ostrożność: Ramona pokazuje to, co rysuje gra, i niczego nie łagodzi.

## Instalowanie Ramony

Ramona działa w karcie przeglądarki, a instalacja jest nieobowiązkowa. Zainstalowana Ramona ma własną ikonę i własne okno bez pasków przeglądarki, a tak jak strona uruchamia się bez sieci.

- **Chrome:** naciśnij przycisk instalacji na prawym końcu paska adresu albo otwórz menu Chrome'a i wybierz „Zainstaluj stronę jako aplikację” w „Przesyłaj, zapisuj i udostępniaj”. Inne przeglądarki zbudowane tak jak Chrome mają w menu podobną pozycję. Aplikacja korzysta z tej samej pamięci co karta: są w niej twoje ROM-y, gry i zapisy.
- **Safari na Macu:** wybierz „Dodaj do Docka” w menu Plik. Wymaga to systemu macOS Sonoma lub nowszego.

**W Safari aplikacja w Docku ma własną pamięć.** Nie dostaje tego, co Ramona przechowuje w karcie Safari: ROM-y i gry trzeba w aplikacji dodać ponownie. Jeśli więc chcesz mieć Ramonę w Docku, najpierw dodaj ją tam, a dopiero potem swoje pliki. Zapisy można przenieść: „Eksportuj zapisy” w widoku [Dane](view:storage) w karcie, a potem „Importuj zapisy” w aplikacji.

Aby usunąć aplikację, użyj sposobu, w jaki przeglądarka usuwa aplikacje internetowe. Jeśli pojawi się pytanie, czy usunąć także jej dane, chodzi o twoje ROM-y, gry i zapisy: jeśli chcesz zachować zapisy, najpierw je wyeksportuj.

## Wybór maszyny

Ramona ma Amigę 500, Amigę 500 Plus i Amigę 1200.

- Gry uruchamiają się na Amidze 500. Jeśli któraś się nie uruchamia albo nie wygląda tak, jak powinna, „Spróbuj na Amidze 500 Plus” pod obrazem uruchomi ją na drugiej maszynie, a biblioteka to zapamięta. Ta propozycja pojawia się, gdy przechowywany jest Kickstart drugiej maszyny. Maszyna gry jest podana także w jej szczegółach.
- Amiga 500 Plus potrzebuje Kickstartu 2.04. [Przewodnik po ROM-ach](#rom-guide) podaje nazwę pliku.
- Amiga 500 Plus ma zegar podtrzymywany baterią. Pokazuje on datę i godzinę twojego komputera. Amiga 500 nie ma zegara.
- Amiga 1200 jest przeznaczona dla gier oznaczonych AGA lub „A1200”. Potrzebuje Kickstartu 3.1. Jest nowa i mało sprawdzona: spodziewaj się gier, które jeszcze nie działają. Nie ma dysku twardego ani gniazda kart.
- Najdokładniejsze obrazy Amigi 500 Plus i Amigi 1200 (Super High Resolution) są pokazywane tak, że dwa piksele tworzą jeden. Obrazy dla specjalnych monitorów są przycinane do rozmiaru obrazu telewizyjnego.

## Importowanie gier

Ramona odczytuje pliki ADF, czyli obrazy dyskietek Amigi, pliki ADZ, czyli skompresowane pliki ADF, archiwa ZIP zawierające pliki ADF oraz pakiety RP9. Inne formaty są pomijane, a raport po imporcie mówi, które pliki i dlaczego.

Pakiet RP9 pochodzi z Amiga Forever i zawiera jeden tytuł. Ramona bierze z niego dyskietki oraz, jeśli pakiet je ma, tytuł, maszynę i obraz. Wiele tytułów RP9 jest jednak na dysku twardym, którego Ramona nie ma: są one pomijane, a raport to mówi.

Plik ADF zawiera zwykłe dane dyskietki i nic więcej. Wiele oryginalnych gier ukazało się na dyskietkach z zabezpieczeniem przed kopiowaniem, którego plik ADF nie może przechować, więc obraz zrobiony z takiej dyskietki może się nie uruchomić albo zatrzymać się później. Pliki IPF je przechowują, ale Ramona jeszcze ich nie odczytuje. Jeśli gra nie działa, spróbuj innego jej obrazu, zanim obwinisz maszynę.

- Dyskietki jednej gry są łączone według nazw plików, takich jak „Game (Disk 1 of 2).adf”. Jeśli coś pójdzie nie tak, otwórz szczegóły gry: dyskietki można przenosić i odłączać, a gry scalać.
- Ramona przechowuje kopie w tej przeglądarce. Twoje własne pliki nie są zmieniane i nie będą już potrzebne.
- To, co gra zapisuje na dyskietce, jest przechowywane obok obrazu, a sam obraz pozostaje bez zmian. „Przywróć oryginalną dyskietkę” usuwa to, co zostało zapisane.
- Każda gra pamięta własną maszynę, Kickstart, pamięć, stacje i sterowanie. Wszystko to jest w szczegółach gry.

## Dyskietki na zapisy

Niektóre gry wymagają osobnej dyskietki na zapisy. Otwórz szczegóły gry i przejdź do „Dyskietka na zapisy”. Są dwa rodzaje:

- **Sformatowana dyskietka** jest gotowa do użycia: jest pusta i ma nazwę, którą jej nadasz. Wybierz ją dla Workbencha i dla gier, które zapisują zwykłe pliki. Nazwa może mieć do 30 znaków i nie może zawierać żadnego ze znaków : / # ?
- **Czysta dyskietka** nie ma na sobie niczego, jak dyskietka prosto z pudełka. Wybierz ją dla gry, która sama formatuje swoją dyskietkę na zapisy. Jeśli gra albo Workbench mówi, że to nie jest dyskietka DOS, potrzebna jest sformatowana.

W trakcie gry włóż dyskietkę do stacji w sekcji „Dyskietki” nakładki, gdy gra o nią poprosi. „Pobierz jako ADF” zapisuje całą dyskietkę jako plik, a „Eksportuj zapisy” ją obejmuje.

## Szybkie wczytywanie

Ramona wczytuje tak wolno jak prawdziwa maszyna. „Szybkie wczytywanie z dyskietek” skraca czekanie: gdy maszyna czyta dyskietkę, działa tak szybko, jak pozwala twoje urządzenie. Domyślnie jest wyłączone i włącza się je osobno dla każdej gry: w szczegółach gry, w sekcji „Dźwięk, sterowanie i obraz” w widoku Maszyna albo w „Ustawieniach” nakładki, także w trakcie gry.

- Gdy maszyna wczytuje, wszystko w niej działa szybko. Muzyka brzmi pośpiesznie i się rwie, a animacje i zegary w grze się spieszą.
- Prędkość pod obrazem pokazuje, jak szybko to idzie, i po zakończeniu wczytywania wraca do około 100 %.
- Wyłącz je dla gry, która wczytuje dane w trakcie rozgrywki, bo wtedy gra przyspiesza ci pod rękami, oraz dla gry, która podczas wczytywania się zatrzymuje albo zaczyna działać źle.

## Szybciej niż prawdziwa Amiga

„Prędkość 1×” w widoku Maszyna i w nakładce uruchamia maszynę dwa albo cztery razy szybciej niż prawdziwa, na długie wczytywanie i czekanie. Każde naciśnięcie przełącza na kolejną prędkość, a po 4× znów jest 1×. [Mapa klawiatury](#keyboard) podaje do tego także skrót.

- Wszystko w maszynie działa szybciej: muzyka, animacje, zegary w grze, a także przeciwnicy.
- Powyżej 1× nie ma dźwięku.
- Urządzenie, które nie jest dość szybkie, uruchamia maszynę tak szybko, jak może. Prędkość pod obrazem mówi, ile to jest.
- Każda gra zaczyna z prędkością 1×, także gdy ją kontynuujesz. Prędkość nie jest zapamiętywana.

## Płynny ruch

Obraz europejskiej Amigi zmienia się 50 razy na sekundę, a większość ekranów pokazuje 60 obrazów na sekundę. Dlatego co kilka obrazów jeden jest pokazywany dłużej i płynne przewijanie może wyglądać na lekko nierówne. Nie świadczy to o błędzie gry ani twojego komputera: Ramona dba o właściwą prędkość i dźwięk i godzi się na to. Na ekranie, który można ustawić na 50 lub 100 Hz, ruch jest równy.

## Twoja biblioteka

Naciśnij „Szczegóły” przy grze, aby zobaczyć wszystko, co jej dotyczy.

- **Obraz:** gra pokazuje obraz swojego ostatniego zapisu. W „Szczegółach” możesz wybrać obraz innego zapisu albo własny plik z obrazem, a także wrócić do obrazu automatycznego. W trakcie gry „Użyj obrazu z ekranu” w sekcji „Zapisy” bierze to, co widzisz.
- **Ulubione i notatki:** oznacz grę jako „Ulubiona”, a „Pokaż tylko ulubione” ukryje pozostałe. Twoją notatkę do gry, na przykład o tym, który klawisz ją uruchamia, znajdzie wyszukiwanie, a w trakcie gry jest pokazywana w sekcji „Sterowanie”.
- **Własna konfiguracja:** „Zapisz tę konfigurację” na końcu widoku [Maszyna](view:machine) tworzy nową pozycję z maszyną, sterowaniem i dyskietkami w pierwszych dwóch stacjach w ich obecnym stanie. Nowa pozycja ma własne dyskietki, więc obie się nie mieszają.
- **Zrzuty ekranu:** „Zapisz zrzut ekranu” nad obrazem oraz w sekcji „Zapisy” nakładki zapisuje obraz jako plik PNG.

## Nierozpoznane ROM-y

Jeśli plik wygląda jak ROM Kickstartu, a Ramona go nie zna, raport w widoku [ROM-y](view:roms) pokazuje jego rozmiar i sumę kontrolną SHA-1. Możesz go zachować, a potem wybrać w polu „Kickstart” w widoku Maszyna albo w szczegółach gry. Ramona nigdy sama nie wybiera takiego ROM-u i nie potrafi powiedzieć, czy maszyna z nim działa.

## Sterowanie

- Mysz jest w porcie 1, a joystick w porcie 2, oba jednocześnie. Zmieniają to „Port kontrolera 1” i „Port kontrolera 2” w sekcji „Dźwięk, sterowanie i obraz”: w każdym porcie może być mysz, nic albo joystick z profilem. „W porcie 2 gra się przez” mówi, czy tym joystickiem jest klawiatura, gamepad, czy oba naraz.
- Kliknij obraz, aby grać myszą. Esc oddaje mysz i wtedy nie trafia do gry. Aby mimo to wysłać Esc do gry, użyj jego skrótu z [mapy klawiatury](#keyboard) albo przycisku „Esc” z „Pokaż klawisze Amigi pod obrazem”. Gra, która nie potrzebuje myszy, może mieć w porcie 1 ustawione „Nic”: wtedy obraz w ogóle nie przejmuje myszy.
- Joystick jest na klawiszach strzałek, a spacja jest przyciskiem ognia. Inne układy oraz wybrane przez ciebie klawisze są w profilu.
- Gamepad również jest joystickiem. Podłącz go i naciśnij jeden z jego przycisków: przeglądarki zgłaszają gamepad dopiero wtedy.
- Profil mówi, co robią gamepad i klawiatura. „Automatycznie” pasuje do większości gier. Gotowe profile są dla gier platformowych, gier na mysz, pinballi na klawiaturze i dla dwóch joysticków w jednym gamepadzie. Własne robi się w widoku [Profile](view:profiles).
- W wielu grach skacze się „w górę”. „Dodatkowy klawisz w górę” przypisuje ten kierunek do wybranego klawisza, a „w górę” może być też przyciskiem gamepada.
- Niektóre gry używają drugiego przycisku ognia. Jest on na klawiszu End i na dwóch przyciskach ramion gamepada. Jeśli twoja klawiatura nie ma klawisza End albo inny klawisz jest wygodniejszy, możesz to zmienić w „Klawisz drugiego przycisku ognia”. Cztery przyciski po prawej stronie gamepada pozostają zwykłym przyciskiem ognia.
- Gamepad porusza też myszą: prawa gałka to wskaźnik, lewy spust to lewy przycisk myszy, a prawy spust prawy. We własnym profilu możesz ustawić „Prawa gałka” na „Nic” dla gier, które nie potrzebują myszy, a „Szybkość myszy” zwalnia lub przyspiesza wskaźnik.
- Można grać bez klawiatury. Przycisk start gamepada (Options na kontrolerze PlayStation, Menu lub Start na innych) otwiera nakładkę. Krzyżak lub lewa gałka przechodzą wtedy od przycisku do przycisku, dolny przycisk (A lub krzyżyk) wybiera, a prawy (B lub kółko) cofa, jak Esc. Przycisk start prowadzi z powrotem do gry. Gdy nakładka ma gamepad, gra nie dostaje żadnego z jego przycisków.
- Kontroler PlayStation działa w każdej przeglądarce przez standardowy układ. Gdy jest podłączony, Ramona nazywa jego przyciski tak jak on: krzyżyk, kółko, kwadrat, trójkąt, L1, R1, L2, R2, Create, L3 i R3. Jego panel dotykowy, pasek świetlny i czujniki ruchu nie są używane: przeglądarki nie przekazują ich stronie.
- Gra pamięta swoje sterowanie. „Sterowanie” w nakładce pokazuje, jak teraz steruje się grą, w którą grasz.
- W trakcie gry przesuń wskaźnik do dolnej części obrazu albo dotknij obrazu, aby otworzyć nakładkę z pauzą, zapisami, dyskietkami i ustawieniami.
- Diody pod obrazem pokazują, która stacja dyskietek pracuje, także na pełnym ekranie.

[Mapa klawiatury i skróty](#keyboard) mają własną sekcję.

## Profile

Widok [Profile](view:profiles) pokazuje twoje profile i te, które są w Ramonie. Profile z Ramony pozostają takie, jakie są: „Zrób kopię do zmiany” daje ci własny. „Nowy profil” jest na początku taki jak „Standardowy”. Każda zmiana zapisuje się od razu i działa w każdej grze, która używa profilu, także w tej, która jest włączona.

- **Gamepad:** każdy przycisk, krzyżak i obie gałki mogą być joystickiem, myszą, klawiszem Amigi, na przykład F1, albo niczym. „Każdy kierunek osobno” zamienia krzyżak lub gałkę w cztery przyciski. Naciśnij coś na gamepadzie, a jego wiersz się zaznaczy.
- **Joystick na klawiaturze:** klawisze, które są joystickiem, dodatkowy klawisz w górę i klawisz drugiego przycisku ognia.
- **Mapowanie klawiszy:** „Dodaj klawisz”, naciśnij klawisz swojej klawiatury i wybierz klawisz Amigi, który ma zastąpić. „Nic” wyłącza klawisz.
- **Wybór automatyczny:** profil może być tym, co „Automatycznie” oznacza dla klawiatury, kontrolerów PlayStation albo innych gamepadów.

Profil dla „Portu kontrolera 1” i „Portu kontrolera 2” wybierz w widoku Maszyna albo w szczegółach gry, która go wtedy pamięta. „Dwa joysticki w jednym gamepadzie” używa obu portów, więc mysz nie jest wtedy podłączona.

## Rozwiązywanie problemów

**Maszyna pokazuje obraz Kickstartu, a nie grę.** Dyskietki nie ma w DF0 albo maszyna nie może z niej wystartować. Włóż pierwszą dyskietkę gry w widoku Maszyna i zresetuj maszynę.

**Gra startuje, a potem się zatrzymuje albo wygląda źle.** Ramona jest wersją zapoznawczą i nie uruchamia wszystkiego. Warto spróbować kilku rzeczy: drugiej maszyny, drugiego standardu telewizyjnego, innej ilości pamięci albo jednej stacji dyskietek. Wszystko to ustawia się w widoku Maszyna, gdy maszyna jest wyłączona.

**Nie ma dźwięku.** Przeglądarki pozwalają na dźwięk dopiero po kliknięciu albo naciśnięciu klawisza na stronie: kliknij obraz. Potem sprawdź „Wycisz” i głośność w widoku Maszyna. Powyżej 1× nie ma dźwięku: „Prędkość” po 4× wraca do 1×.

**Klawiatura nic nie robi.** Kliknij obraz: maszyna ma klawiaturę tylko wtedy, gdy obraz jest oznaczony ramką. Klawisze strzałek i spacja należą do joysticka, dopóki nie wyłączysz klawiszy joysticka.

**Klawisz nie dociera do maszyny.** Niektóre klawisze należą do przeglądarki albo systemu. [Mapa klawiatury](#keyboard) pokazuje dla nich skrót, a „Pokaż klawisze Amigi pod obrazem” udostępnia je jako przyciski.

**Muzyka i animacja są za szybkie podczas wczytywania gry.** Dla tej gry jest włączone „Szybkie wczytywanie z dyskietek”. Sekcja „Szybkie wczytywanie” powyżej mówi, gdzie je wyłączyć.

**Działa za wolno.** Prędkość jest pokazana pod obrazem. Zamknij inne obciążające karty i programy i nie pozwól urządzeniu przejść w tryb oszczędzania energii.

**Gry albo zapisy zniknęły.** Są przechowywane w tej przeglądarce, na tym urządzeniu, dla tego adresu. Okno prywatne, inna przeglądarka i inne urządzenie mają każde własną pamięć. Widok [Dane](view:storage) mówi, czy przeglądarka zgodziła się zachować dane, a „Eksportuj zapisy” tworzy kopię poza przeglądarką.

- Jeśli Ramona stwierdzi, że czegoś brakuje, przy następnym uruchomieniu powie, czego. Jeśli przeglądarka wyczyściła wszystko, nie zostało nic, co mogłoby o tym powiedzieć, i biblioteka jest po prostu pusta.
- Dodaj ponownie Kickstart, a potem zaimportuj ponownie te same obrazy dyskietek. Zapisy, które wciąż są w przeglądarce, wrócą do swoich gier.
- Jeśli masz wyeksportowany plik, użyj „Importuj zapisy” w widoku Dane.
- Ramona przypomina w bibliotece, gdy kilku zapisów nie ma w żadnym wyeksportowanym pliku. Przełącznik tego przypomnienia jest w widoku Dane.

**Coś innego nie działa.** „Kopiuj diagnostykę” na tej stronie kopiuje tekst, który pomaga w zgłoszeniu. Nic nie jest wysyłane samo.

## Informacje prawne

- Ramona nie zawiera Kickstartu, Workbencha ani żadnej gry i nie prowadzi do nich żadnych odnośników.
- ROM-y Kickstartu są oprogramowaniem chronionym prawem autorskim. [Przewodnik po ROM-ach](#rom-guide) mówi, który plik jest który. To, czy możesz tu użyć danego pliku, zależy od umowy, z którą go otrzymano: sprawdź ją. Ramona nie może tego ocenić za ciebie.
- To samo dotyczy gier i innych dyskietek: importuj tylko pliki, do których używania masz prawo. To, co importujesz, jest twoją własną decyzją.
- Ramona nie jest powiązana z właścicielami znaków towarowych Amiga, firmą Cloanto ani Hyperion Entertainment i nie jest przez nich wspierana.
