# O Amidze

Dla każdego, kto nigdy nie miał Amigi: maszyny, na których działa Ramona, do czego służyły ich diody i gniazda, i trochę historii.

## Maszyny w Ramonie

Amiga to rodzina komputerów domowych, które firma Commodore produkowała od 1985 do 1994 roku. Ramona ma trzy z nich.

| Maszyna | Premiera | Procesor | Chipset | Pamięć w Ramonie |
|---|---|---|---|---|
| Amiga 500 | 1987 | 68000, około 7 MHz | OCS | 512 KB pamięci chip i 512 KB pamięci slow |
| Amiga 500 Plus | 1991 | 68000, około 7 MHz | ECS | 1 MB pamięci chip |
| Amiga 1200 | 1992 | 68EC020, około 14 MHz | AGA | 2 MB pamięci chip |

**Amiga 500** to Amiga, którą miała większość rodzin, zwłaszcza w Europie: klawiatura z całym komputerem w środku, podłączana do telewizora albo monitora. Jej grafika i dźwięk stereo znacznie wyprzedzały większość ówczesnych komputerów domowych, więc stała się jedną z wielkich maszyn do gier. Większość właścicieli dokładała do 512 KB pamięci z fabryki kolejne 512 KB, bo potrzebowało ich wiele gier. Amiga 500 w Ramonie ma tę dodatkową pamięć standardowo.

**Amiga 500 Plus** wygląda tak samo jak Amiga 500. W środku ma nowsze układy ECS, 1 MB pamięci chip, zegar podtrzymywany baterią i Kickstart 2.04. Sprzedawano ją tylko krótko. Kilka starszych gier na niej nie działa, dlatego Ramona uruchamia gry najpierw na Amidze 500.

**Amiga 1200** ma smuklejszą obudowę, szybszy procesor i układy AGA, które pokazują do 256 kolorów naraz zamiast 32. Gry dla niej często mają oznaczenie „AGA” albo „A1200”. Miała miejsce na mały dysk twardy w środku i gniazdo kart z boku. Amiga 1200 w Ramonie nie ma żadnego z nich.

Widok [Maszyna](view:machine) pokazuje, na jakiej maszynie działa gra, a rozdział „Wybór maszyny” w pomocy mówi, kiedy wybrać którą.

## Diody i przełączniki

### Dioda zasilania

W prawym górnym rogu obudowy Amiga ma diodę zasilania. Świeci, gdy maszyna jest włączona.

Na Amidze 1200 i na wszystkich płytach Amigi 500 poza najwcześniejszymi ta dioda ma drugie zadanie. Dźwięk przechodzi przez filtr, który łagodzi wysokie tony, a programy mogą ten filtr wyłączyć. Podręcznik Commodore „Amiga Hardware Reference Manual” mówi, że jeden bit sterujący robi obie rzeczy: omija filtr i „steruje jasnością” diody zasilania. Schematy Amigi 1200 pokazują to samo. Na prawdziwej Amidze oznacza to:

- **Jasna dioda:** filtr jest włączony. To zwykły stan.
- **Przygaszona dioda:** program wyłączył filtr, a dźwięk jest jaśniejszy i ostrzejszy. Niektóre gry i programy muzyczne robią to celowo.

Widok [Maszyna](view:machine) pokazuje diodę zasilania jednym z trzech słów:

- **świeci:** maszyna działa, a dioda świeci jasno.
- **przygaszona:** maszyna działa, a program wyłączył filtr.
- **zgaszona:** maszyna nie działa.

Ramona pokazuje diodę tak, jak ustawia ją maszyna. Dźwięk w Ramonie się przy tym nie zmienia, bo Ramona nie stosuje tego filtra.

### Pozostałe diody

- **Dioda stacji** obok diody zasilania świeci, gdy stacja dyskietek czyta albo zapisuje: wtedy nigdy nie wyjmuj dyskietki. Ramona pokazuje diodę każdej stacji pod obrazem i w widoku Maszyna.
- **Dioda Caps Lock** jest w klawiszu Caps Lock. Świeci, gdy Caps Lock jest włączony, i miga, jeśli klawiatura wykryje usterkę przy starcie maszyny. Ramona jej nie pokazuje.
- **Dioda dysku twardego** Amigi 1200 świeci, gdy dysk twardy pracuje. Ramona nie ma dysku twardego, więc nie ma też tej diody.

### Zasilanie i reset

Wszystkie trzy maszyny mają osobny zasilacz, pudełko na kablu, i to na nim jest wyłącznik. W Ramonie tę rolę pełni przycisk „Uruchom” w widoku Maszyna.

Nie ma przycisku resetu. Żeby uruchomić maszynę od nowa, przytrzymaj razem **Ctrl i oba klawisze Amiga**. Ramona ma do tego skrót, opisany na [mapie klawiatury](#keyboard).

### Gniazda i złącza

- **Porty myszy i joysticka:** dwa 9-stykowe gniazda z tyłu. W porcie 1 zwykle jest mysz, w porcie 2 joystick.
- **Złącze zewnętrznej stacji:** dla dodatkowych stacji dyskietek.
- **Port równoległy:** głównie dla drukarek, także dla samplerów dźwięku.
- **Port szeregowy:** dla modemów, interfejsów MIDI i innych urządzeń.
- **Obraz:** gniazdo RGB dla monitora. Amiga 500 potrzebowała przejściówki do kolorowego telewizora, Amiga 1200 ma do niego gniazdo antenowe.
- **Dźwięk:** dwa gniazda, lewe i prawe, dla dźwięku stereo.
- **Klapka od spodu:** złącze dla kart pamięci, a w Amidze 1200 także dla kart z szybszym procesorem. Amiga 500 ma jeszcze złącze rozszerzeń na lewym boku, pod zaślepką.
- **Tylko Amiga 1200:** gniazdo kart na lewym boku i złącze w środku dla małego dysku twardego.

Ramona ma porty myszy i joysticka, do czterech stacji dyskietek i pamięć każdej maszyny. Nie ma dysku twardego ani gniazda kart, a do portów równoległego i szeregowego nic nie jest podłączone.

## ROM, Kickstart, Workbench i ADF

**ROM** (pamięć tylko do odczytu) to układ, którego zawartość ustalono w fabryce. Pamięta ją bez zasilania.

**Kickstart** to oprogramowanie startowe Amigi, zapisane w ROM-ie wewnątrz maszyny. Zawiera też rdzeń systemu Amigi: działanie kilku programów naraz, grafikę, okna i obsługę dyskietek. Po włączeniu Kickstart sprawdza maszynę, a potem pokazuje własny obraz, który prosi o dyskietkę. Pierwsza Amiga, Amiga 1000, wczytywała jeszcze swój Kickstart z dyskietki przy każdym starcie.

**Workbench** to pulpit Amigi: okna, ikony, szuflady na pliki i wskaźnik myszy. Jest na dyskietce i z niej się uruchamia. Jego wersja idzie w parze z Kickstartem: 1.3 dla Amigi 500, 2.04 dla Amigi 500 Plus, 3.0 lub 3.1 dla Amigi 1200.

**W porównaniu z dzisiejszym komputerem:** nowoczesny komputer ma w układzie mały program startowy, a cały system operacyjny na dysku. W Amidze duża część samego systemu operacyjnego jest w układzie.

**Dlaczego gry nie potrzebują Workbencha:** gdy w pierwszej stacji (DF0) jest dyskietka, Kickstart uruchamia ją bezpośrednio. Większość gier była na własnych dyskietkach, startowała prosto z nich i przejmowała całą maszynę. Workbench służył do programów i własnych plików.

Ramona nie zawiera Kickstartu. Przynosisz własny, na przykład z Amiga Forever, które Cloanto sprzedaje z licencjonowanymi ROM-ami Kickstartu. Sprawdź umowę dołączoną do twojego pliku. [Przewodnik po ROM-ach](#rom-guide) mówi, który plik pasuje do której maszyny, a dodajesz go w widoku [ROM-y](view:roms).

**Plik ADF** to obraz dyskietki Amigi: wszystko, co jest na dyskietce, w jednym pliku. Zwykła dyskietka Amigi mieści 880 KB, więc większość plików ADF ma dokładnie taki rozmiar. Plik **ADZ** to skompresowany ADF, a archiwum **ZIP** może zawierać kilka plików ADF. Ramona czyta wszystkie trzy w widoku [Biblioteka](view:library).

## Klawiatury

We wszystkich trzech maszynach klawiatura jest częścią komputera: komputer siedzi w obudowie klawiatury. Amiga 500 i Amiga 500 Plus mają tę samą obudowę i klawiaturę. Amiga 1200 ma niższą obudowę i własną klawiaturę.

Układ klawiszy jest we wszystkich trzech taki sam:

- **Dziesięć klawiszy funkcyjnych,** od F1 do F10, w rzędzie u góry, z Esc po lewej.
- **Del i Help,** dwa osobne klawisze nad czterema strzałkami.
- **Dwa klawisze Amiga,** po jednym z każdej strony spacji. Programy używają ich do skrótów, a Ctrl z oboma klawiszami Amiga uruchamia maszynę od nowa.
- **Klawiatura numeryczna** po prawej.
- **Klawiatury międzynarodowe** mają o dwa klawisze więcej niż amerykańskie: jeden obok lewego Shiftu i jeden obok Return, z literami lub znakami danego kraju.

[Mapa klawiatury](#keyboard) w Ramonie pokazuje klawiaturę Amigi 500. Klawisz twojej klawiatury działa jak klawisz Amigi w tym samym miejscu, a ta sama mapa pasuje do wszystkich trzech maszyn.

## Co można było podłączyć

**Mysz.** Każdy komputer Amiga miał w zestawie dwuprzyciskową mysz, a Workbench jej potrzebuje. Wiele gier obsługuje się myszą, zwłaszcza logiczne, strategiczne i przygodowe. Ramona ma mysz.

**Joystick.** Najpopularniejszy kontroler do gier, z tą samą 9-stykową wtyczką co joysticki Atari i Commodore 64. Jest cyfrowy: zna kierunki i przycisk ognia, ale nie to, jak mocno wychylono drążek. Ramona ma joystick, obsługiwany klawiaturą albo gamepadem.

**Drugi joystick.** Każdy z dwóch graczy mógł mieć własny joystick, jeden zamiast myszy. Gry sportowe i wyścigowe były za to uwielbiane.

**Pad CD32.** Pad do gier Amigi CD32, z większą liczbą przycisków. Niektóre gry na komputerach też go obsługują. Niezbyt popularny.

**Paddle i analogowe joysticki,** które mówią, jak daleko je obrócono lub wychylono. Rzadkie.

**Pióra świetlne i pistolety świetlne,** które mówią maszynie, w które miejsce ekranu celują. Rzadkie.

**Przejściówki dla czterech graczy.** Mała wtyczka do portu równoległego z dwoma dodatkowymi gniazdami joysticka. Używało jej tylko kilka gier.

**Zewnętrzne stacje dyskietek.** Bardzo popularne. Z drugą stacją rzadziej trzeba zmieniać dyskietki, a podłączyć można do czterech stacji. Ramona ma do czterech stacji.

**Rozszerzenia pamięci.** Bardzo popularne, przede wszystkim karta z pół megabajtem pod klapkę Amigi 500. Ramona daje każdej maszynie jej pamięć.

**Dyski twarde i akceleratory** (karty z szybszym procesorem). Popularne wśród poważnych użytkowników, rzadsze wśród graczy. Ramona nie ma żadnego z nich.

**Drukarki, modemy i interfejsy MIDI.** Drukarki podłączano do portu równoległego, modemy i interfejsy MIDI do klawiatur muzycznych do portu szeregowego. Dość popularne; wielu muzyków używało Amig. Ramona nie ma żadnego z nich.

**Genlocki, digitizery obrazu i samplery dźwięku.** Genlock nakłada obraz Amigi na wideo, na przykład napisy na domowy film, i dzięki temu Amiga była popularna przy pracy z wideo. Digitizery i samplery zamieniają obraz z kamery albo dźwięk na pliki. Ramona nie ma żadnego z nich.

## OCS, ECS, AGA, CD32 i reszta

**Chipset** to zestaw specjalnych układów, które zajmują się grafiką, dźwiękiem i dyskietkami Amigi, żeby nie musiał tego robić procesor. Dzielą z procesorem część pamięci, pamięć chip. Są trzy:

- **Agnus** (w Amidze 1200: **Alice**) pobiera z pamięci dane obrazu, dźwięku i dyskietki, i zawiera Copper i Blitter.
- **Denise** (w Amidze 1200: **Lisa**) zamienia te dane w obraz, z jego kolorami i ruchomymi obiektami (sprite’ami).
- **Paula** odtwarza cztery kanały dźwięku oraz czyta i zapisuje dyskietkę.

**Copper** to malutki procesor pomocniczy, który zmienia ustawienia układów w wybranych miejscach obrazu, na przykład inny kolor w każdej linii. **Blitter** bardzo szybko kopiuje i łączy bloki danych obrazu, a także rysuje linie i wypełnia kształty.

Były trzy generacje:

- **OCS** (Original Chip Set), od 1985 roku: do 32 kolorów naraz z 4096, więcej w trybach specjalnych. Amiga 500.
- **ECS** (Enhanced Chip Set), od około 1990 roku: więcej pamięci chip i dokładniejsze tryby obrazu, używane częściej przez programy niż przez gry. Amiga 500 Plus.
- **AGA** (Advanced Graphics Architecture), od 1992 roku: do 256 kolorów naraz z ponad 16 milionów. Amiga 1200.

**CDTV** (1991) to Amiga 500 w obudowie do salonu, z napędem CD i pilotem. **Amiga CD32** (1993) to konsola do gier z napędem CD, zbudowana jak Amiga 1200. Ramona nie ma żadnej z nich.

**68000** to procesor Motoroli w pierwszych Amigach: 32 bity w środku, 16 bitów do pamięci. **68EC020** to tańsza wersja szybszego procesora Motoroli 68020, użyta w Amidze 1200 i w CD32.

## Krótka historia

- **1982:** Mała firma z Kalifornii, wkrótce nazwana Amiga Corporation, zaczyna pracę nad nowym komputerem. Jego układy projektuje zespół, którym kieruje Jay Miner.
- **1984:** Commodore kupuje Amiga Corporation.
- **1985:** W lipcu w Nowym Jorku zostaje zaprezentowana Amiga 1000.
- **1987:** Amiga 500 do domu i Amiga 2000 do biur i studiów. Amiga 500 staje się zdecydowanie najlepiej sprzedającą się Amigą.
- **1990:** Amiga 3000.
- **1991:** Amiga 500 Plus i CDTV.
- **1992:** Amiga 600, Amiga 1200 i Amiga 4000.
- **1993:** Amiga CD32, ostatnia Amiga Commodore.
- **1994:** W kwietniu Commodore bankrutuje.

Od tego czasu nazwa, prawa i oprogramowanie Amigi przeszły przez kilka firm, wśród nich Escom w 1995 roku i Gateway 2000 w 1997 roku. Dziś Cloanto sprzedaje Amiga Forever z licencjonowanymi ROM-ami Kickstartu i dyskietkami Workbencha, a Hyperion Entertainment wydaje nowsze wersje AmigaOS.

## Czy schematy są otwarte?

Firma Commodore drukowała schematy swoich maszyn, czyli rysunki połączeń między częściami, w instrukcjach serwisowych i dokumentacji technicznej, a ich skany łatwo dziś znaleźć. Nadal są jednak utworami Commodore chronionymi prawem autorskim i nigdy nie zostały udostępnione na licencji open source.

Ramona korzysta z opublikowanej dokumentacji, także ze schematów, wyłącznie jako ze źródła faktów: co jest z czym połączone i jak zachowuje się maszyna. Kod Ramony jest pisany od zera i niczego z niej nie kopiuje.

## Dalsza lektura

Opublikowane książki i podręczniki, z których korzystali autorzy Ramony. Nakład większości z nich dawno się wyczerpał.

**Od Commodore**

- **Amiga Hardware Reference Manual,** wydanie trzecie (Commodore-Amiga, Addison-Wesley, 1991). Specjalne układy, porty i klawiatura. Główne źródło Ramony.
- **Amiga ROM Kernel Reference Manual: Devices,** wydanie trzecie (Commodore-Amiga, Addison-Wesley, 1991). Jak system korzysta z dyskietek i innych urządzeń.
- **The AmigaDOS Manual,** wydanie trzecie (Commodore-Amiga, Bantam, 1991). Jak AmigaDOS zapisuje pliki na dyskietce.
- **Service Manual A500 Plus** (Commodore, 1991). Amiga 500 Plus i jej karta pamięci, ze schematem płyty.
- **Schematy Amigi 1200** (Commodore, 1992). Jak połączona jest Amiga 1200.

**Książki**

- **Amiga Disk Drives Inside and Out,** Grote, Gelfand i Abraham (Abacus, 1988). Dyskietki Amigi i sposób zapisu danych na nich.
- **Amiga Intern,** Kuhnert, Maelger i Schemmel (Abacus, 1992). System i sprzęt, dla programistów.
- **Amiga Hardware ... auf einen Schlag,** J. Schimanski (1996, po niemiecku). Gruba książka o sprzęcie, jedno z niewielu drukowanych źródeł o układach AGA.
- **Amiga Spiele selber programmieren, Band 2,** Niki Laber (Verlag Gabriele Lechner, 1996, po niemiecku). Pisanie gier, z przykładami dla układów AGA.

**Od Hyperion Entertainment**

- **Native Developer Kit 3.2.** Pliki nagłówkowe i opisy dla programistów dzisiejszego AmigaOS: nazwy i adresy rejestrów AGA.

**Od producentów układów**

- **M68000 8-/16-/32-Bit Microprocessors User's Manual,** wydanie dziewiąte (Motorola, 1993), oraz **karta katalogowa MC68000** (Motorola, 1983). Procesor Amigi 500, aż po czas wykonania każdej instrukcji.
- **M68000 Family Programmer's Reference Manual** (Motorola, 1992). Każda instrukcja rodziny 68000.
- **MC68020/MC68EC020 Microprocessors User's Manual,** wydanie pierwsze (Motorola, 1992). Procesor Amigi 1200.
- **1982 MOS Technology Data Catalog** (MOS Technology, 1982). Karta katalogowa układu 6526, z którego wywodzą się układy portów i liczników 8520 w Amidze.
- **Karta katalogowa MSM6242B** (OKI Semiconductor, 2002). Układ zegara Amigi 500 Plus.

**Udostępnione przez programistów**

- **How to Code,** numer 7 (1993). Tekst, który programiści demosceny Amigi swobodnie sobie przekazywali, z uwagami o układach AGA.
