'use strict';
/* Glass Launcher – warstwa tłumaczeń PL → EN. Interfejs jest pisany po polsku; po wybraniu angielskiego
   teksty (węzły tekstowe i atrybuty) są podmieniane według słownika i wzorców. Czego nie ma w słowniku, zostaje po polsku. */
(() => {
const EN = {
// nawigacja / ogólne
'Gra': 'Game', 'Biblioteka': 'Library', 'Odkrywaj': 'Discover', 'Zapisy': 'Saves', 'Serwery': 'Servers', 'Konsola': 'Console', 'Ustawienia': 'Settings',
'Błąd': 'Error', 'Szczegóły': 'Details', 'Nieznany błąd': 'Unknown error', 'Anuluj': 'Cancel', 'Zamknij': 'Close', 'Zapisz': 'Save', 'Usuń': 'Delete', 'Gotowe': 'Done', 'Dalej': 'Next',
'Odśwież': 'Refresh', 'Więcej': 'More', 'Więcej opcji': 'More options', 'Pokaż': 'Show', 'Kopiuj': 'Copy', 'Wyczyść': 'Clear', 'Cofnij': 'Undo', 'Zastosuj': 'Apply', 'Folder': 'Folder',
'Minimalizuj': 'Minimize', 'Maksymalizuj': 'Maximize', 'Nawigacja': 'Navigation',
// konto
'Gracz': 'Player', 'Konto i nicki': 'Account and nicknames', 'Ustawienia konta': 'Account settings', 'Gra online': 'Online play', 'Gra jednoosobowa': 'Single-player',
'Nicki offline': 'Offline nicknames', 'Brak zapisanych nicków.': 'No saved nicknames.', 'Dodaj nick': 'Add nickname', 'Dodaj i użyj': 'Add and use', 'Nowy nick': 'New nickname',
'Nowy nick (3–16 znaków)': 'New nickname (3–16 characters)', 'Usuń z listy': 'Remove from list',
'O launcherze': 'About', 'Sprawdź aktualizacje': 'Check for updates', 'Sprawdzam…': 'Checking…', 'Zobacz i zaktualizuj': 'View and update', 'Zaktualizuj teraz': 'Update now', 'Później': 'Later', 'Zamknij': 'Close', 'Uruchom ponownie': 'Restart', 'Strona wydania': 'Release page', 'Brak opisu zmian.': 'No release notes.', 'Kod źródłowy na GitHub': 'Source code on GitHub', 'Sprawdzaj aktualizacje przy starcie': 'Check for updates on startup', 'Sprawdzaj aktualizacje': 'Check for updates', 'Jedno zapytanie do GitHub po uruchomieniu. Nic nie jest instalowane bez Twojej zgody.': 'One request to GitHub after startup. Nothing is installed without your consent.', 'Pobieram i sprawdzam paczkę… postęp widać na dolnym pasku.': 'Downloading and verifying the package… progress is shown in the bottom bar.', 'Anulowano. Nic nie zostało zmienione.': 'Cancelled. Nothing was changed.', 'To wydanie nie ma zweryfikowalnej paczki, więc launcher nie zainstaluje go sam. Pobierz je ręcznie ze strony wydania.': 'This release has no verifiable package, so the launcher will not install it by itself. Download it manually from the release page.', 
'Konto': 'Account', 'Konto Microsoft': 'Microsoft account', 'Niezalogowany': 'Not signed in', 'Aktywne konto': 'Active account', 'Tryb offline': 'Offline mode', 'Wyloguj': 'Sign out', 'Zaloguj przez Microsoft': 'Sign in with Microsoft',
'Potrzebne do gry na serwerach online. Do gry jednoosobowej wystarczy nick offline.': 'Needed to play on online servers. For single-player an offline nickname is enough.',
'Zapisz kilka nicków i przełączaj je jednym kliknięciem. Tak samo działa menu pod awatarem w lewym panelu.': 'Save several nicknames and switch between them with one click. The avatar menu in the left rail works the same way.',
// biblioteka
'Twoje instancje Minecrafta w jednym miejscu.': 'Your Minecraft instances in one place.', 'Importuj': 'Import', 'Znajdź paczkę': 'Find a pack', 'Nowa instancja': 'New instance',
'Zacznijmy grać': "Let's start playing", 'Wybierz gotową paczkę modów z CurseForge albo Modrinth, albo zbuduj własną instancję od zera. Launcher sam pobierze Minecrafta, Javę i resztę.': 'Pick a ready-made modpack from CurseForge or Modrinth, or build your own instance from scratch. The launcher downloads Minecraft, Java and everything else.',
'Utwórz własną instancję': 'Create your own instance', 'Szukaj instancji…': 'Search instances…', 'Szukaj instancji': 'Search instances', 'Ostatnio grane': 'Recently played', 'Nazwa A–Z': 'Name A–Z', 'Czas gry': 'Play time', 'Data utworzenia': 'Date created',
'Wybierz wersję i loader': 'Choose a version and loader', 'Nic nie pasuje': 'Nothing matches', 'Wyczyść wyszukiwanie': 'Clear search', 'Bez grupy': 'No group', 'Aktualizacja': 'Update', 'Dostępna nowa wersja paczki': 'New pack version available',
'Gra działa': 'Game running', 'Jeszcze nie grano': 'Not played yet', 'Grano dziś': 'Played today', 'Grano wczoraj': 'Played yesterday', 'Własna instancja': 'Custom instance', 'Vanilla': 'Vanilla',
'Paczki': 'Packs', 'Mody': 'Mods', 'Shadery': 'Shaders', 'Zasoby': 'Resources', 'Zrzuty': 'Screenshots', 'Migawki': 'Snapshots',
'Graj': 'Play', 'Zamknij grę': 'Close game', 'Usunąć tę instancję?': 'Delete this instance?', 'Usunięto instancję.': 'Instance deleted.', 'Usuń instancję': 'Delete instance',
'Ustawienia instancji': 'Instance settings', 'Wygląd i grupa…': 'Appearance and group…', 'Duplikuj…': 'Duplicate…', 'Otwórz folder gry': 'Open game folder', 'Sprawdź i napraw pliki': 'Check and repair files',
'Migawki i cofanie zmian': 'Snapshots and undo', 'Eksportuj instancję…': 'Export instance…', 'Wszystkie pliki są na miejscu.': 'All files are in place.',
// strona instancji
'Mody pobieraj tylko ze sprawdzonych źródeł (CurseForge, Modrinth), bo plik .jar ma pełny dostęp do Twojego komputera.': 'Only download mods from trusted sources (CurseForge, Modrinth) – a .jar file has full access to your computer.',
'Filtruj listę…': 'Filter list…', 'Filtruj listę': 'Filter list', 'Nic nie pasuje do filtra.': 'Nothing matches the filter.', 'Aktualizacje': 'Updates',
'Ta instancja nie ma loadera (czysty Minecraft), więc mody w niej nie zadziałają. Utwórz nową instancję z Fabric, Quilt, Forge lub NeoForge.': "This instance has no loader (plain Minecraft), so mods won't work in it. Create a new instance with Fabric, Quilt, Forge or NeoForge.",
'Shadery wymagają moda Iris (Fabric/Quilt) albo Oculus (Forge) – dodaj go w zakładce Mody.': 'Shaders need the Iris mod (Fabric/Quilt) or Oculus (Forge) – add it in the Mods tab.',
'Tu jeszcze nie ma modów': 'No mods here yet', 'Brak shaderów': 'No shaders', 'Brak paczek zasobów': 'No resource packs',
'Możesz je wyszukać w CurseForge lub Modrinth — launcher dobierze wersje pasujące do tej instancji i doda wymagane zależności.': 'Search CurseForge or Modrinth – the launcher picks versions that fit this instance and adds required dependencies.',
'Przeglądaj': 'Browse', 'Akcje dla zaznaczonych': 'Actions for selected', 'Włącz': 'Enable', 'Wyłącz': 'Disable', 'Odznacz': 'Deselect', 'Zaznacz wszystkie widoczne': 'Select all visible',
'Pliki zostaną usunięte z dysku. Mody pobrane z CurseForge i Modrinth możesz dodać ponownie, pliki dodane ręcznie – nie.': 'Files will be deleted from disk. Mods from CurseForge and Modrinth can be re-added; manually added files cannot.',
'Usunąć plik?': 'Delete file?', 'Otwórz stronę projektu': 'Open project page', 'Dodany automatycznie, bo wymaga go inny mod': 'Added automatically because another mod requires it', 'zależność': 'dependency',
'Pliku nie ma na dysku. Użyj „Sprawdź i napraw pliki”.': 'The file is missing from disk. Use “Check and repair files”.', 'brak pliku': 'missing file',
'Strona projektu': 'Project page', 'Pobieram opis…': 'Loading description…', 'Brak opisu.': 'No description.', 'Opis pochodzi od autora projektu i jest w jego oryginalnym języku (często angielskim).': "The description comes from the project's author and is in its original language (often English).",
// ustawienia instancji
'Pochodzenie': 'Origin', 'Nazwa': 'Name', 'Pamięć RAM': 'RAM', 'Dodatkowe argumenty Javy': 'Extra Java arguments', 'Puste = ustawienia globalne': 'Empty = global settings',
'Rozdzielczość okna gry': 'Game window resolution', 'Pełny ekran': 'Fullscreen', 'Puste pola = domyślny rozmiar okna Minecrafta.': "Empty fields = Minecraft's default window size.", 'Szerokość okna': 'Window width', 'Wysokość okna': 'Window height',
'Własna Java (opcjonalnie)': 'Custom Java (optional)', 'Wybierz…': 'Choose…', 'Domyślnie: wbudowana Java launchera': "Default: the launcher's own Java", 'Ścieżka do java.exe': 'Path to java.exe',
'Zaawansowane: zmienne środowiskowe i polecenia': 'Advanced: environment variables and commands',
'Polecenia przed startem i po zamknięciu gry wykonują się na Twoim komputerze z Twoimi uprawnieniami. Wpisuj tylko to, co rozumiesz – nigdy poleceń od osoby, której nie znasz. Te pola nie są przenoszone w eksporcie ani importowanych instancjach.': "Commands before launch and after exit run on your computer with your permissions. Only enter what you understand – never commands from someone you don't know. These fields are not carried over in exports or imported instances.",
'Zmienne środowiskowe (jedna na linię: NAZWA=wartość)': 'Environment variables (one per line: NAME=value)', 'Zmienne środowiskowe': 'Environment variables',
'Polecenie przed startem gry (max 60 s, błąd przerywa start)': 'Command before launch (max 60 s, failure aborts launch)', 'Polecenie po zamknięciu gry (max 120 s)': 'Command after exit (max 120 s)', 'Polecenie przed startem': 'Command before launch', 'Polecenie po zamknięciu': 'Command after exit',
'Zapisz zmiany': 'Save changes', 'Wygląd i grupa': 'Appearance and group', 'Duplikuj': 'Duplicate', 'Narzędzia': 'Tools', 'Eksportuj': 'Export',
'Sprawdzenie porównuje wszystkie pliki Minecrafta, Javy, loadera i modów z oryginałami i dociąga to, czego brakuje. Odbywa się też automatycznie przed każdym startem gry.': 'The check compares all Minecraft, Java, loader and mod files with the originals and downloads whatever is missing. It also runs automatically before every launch.',
// wygląd / duplikacja
'Kolor': 'Color', 'Odcień': 'Hue', 'Ikona (emoji), gdy paczka nie ma własnej': "Icon (emoji) when the pack has none of its own", 'Grupa (porządkuje bibliotekę)': 'Group (organizes the library)', 'Grupa': 'Group',
'Domyślny wygląd': 'Default look', 'Zapisano wygląd.': 'Appearance saved.', 'Emoji instancji': 'Instance emoji',
'Duplikuj instancję': 'Duplicate instance', 'Nazwa kopii': 'Copy name', 'Skopiuj też światy (zajmie więcej miejsca)': 'Also copy worlds (takes more space)',
'Kopia dostaje te same mody, konfigurację i opcje gry – dobra do testowania nowych modów bez ryzyka dla oryginału. Logi i zrzuty ekranu nie są kopiowane.': 'The copy gets the same mods, config and game options – great for testing new mods without risking the original. Logs and screenshots are not copied.',
// zrzuty
'Pokaż więcej': 'Show more', 'Folder zrzutów': 'Screenshots folder', 'Otwórz w przeglądarce obrazów': 'Open in image viewer', 'Wczytuję zrzuty…': 'Loading screenshots…', 'Brak zrzutów ekranu': 'No screenshots',
'Zrobisz je w grze klawiszem F2 – pojawią się tutaj, a kliknięcie otworzy pełny obraz.': 'Take them in-game with F2 – they appear here, and clicking opens the full image.', 'Nie udało się wczytać zrzutów.': 'Could not load screenshots.',
// odkrywaj
'Popularne': 'Popular', 'Najczęściej pobierane': 'Most downloaded', 'Ostatnio aktualizowane': 'Recently updated', 'Gotowe paczki, mody, shadery i zasoby z CurseForge i Modrinth.': 'Ready-made packs, mods, shaders and resources from CurseForge and Modrinth.',
'Pokazujemy treści zgodne z tą instancją; wymagane zależności dodamy za Ciebie.': 'We show content compatible with this instance; required dependencies are added for you.',
'Tylko zgodne z instancją': 'Only compatible with instance', 'Tylko zgodne': 'Only compatible', 'Wyjdź z instancji': 'Leave instance', 'Szukaj paczek albo wklej link do CurseForge / Modrinth…': 'Search packs or paste a CurseForge / Modrinth link…', 'Szukaj': 'Search',
'Nie udało się pobrać listy.': 'Could not load the list.', 'CurseForge wymaga darmowego klucza API. Dodaj go w ustawieniach albo przełącz się na Modrinth, który działa bez klucza.': 'CurseForge needs a free API key. Add it in settings or switch to Modrinth, which works without one.',
'Użyj Modrinth': 'Use Modrinth', 'Spróbuj ponownie': 'Try again', 'Nic nie znaleziono': 'Nothing found', 'Spróbuj innej frazy lub przełącz źródło.': 'Try another phrase or switch the source.', 'Ładuję…': 'Loading…',
'Zainstalowano': 'Installed', 'Pobieram listę wersji…': 'Loading versions…', 'Ta paczka nie ma plików do pobrania.': 'This pack has no downloadable files.', 'Inna wersja': 'Other version', 'Brak plików': 'No files', 'Nazwa instancji': 'Instance name',
'Wersja paczki': 'Pack version', 'Zainstaluj': 'Install', 'Powstanie nowa instancja z Minecraftem, Javą, loaderem i wszystkimi modami tej paczki.': 'A new instance will be created with Minecraft, Java, the loader and all mods from this pack.',
'Utwórz instancję z loaderem': 'Create an instance with a loader', 'Najpierw potrzebujesz instancji, do której można to dodać.': 'First you need an instance to add this to.', 'Utwórz instancję': 'Create instance', 'Dodaj do instancji': 'Add to instance', 'Wersja': 'Version', 'Otwórz stronę': 'Open page',
'Czysty Minecraft, bez modów.': 'Plain Minecraft, no mods.', 'Lekki i szybko aktualizowany – najlepszy do nowych wersji.': 'Lightweight and updated quickly – best for new versions.', 'Fork Fabrica; uruchamia też większość modów Fabric.': 'A Fabric fork; also runs most Fabric mods.',
'Klasyczny loader z największą bazą starszych modów.': 'The classic loader with the biggest library of older mods.', 'Następca Forge dla nowszych wersji (1.20.1+).': 'Forge successor for newer versions (1.20.1+).', 'Pobieram listę wersji Minecrafta…': 'Loading Minecraft versions…',
'bez modów': 'no mods', 'Pokaż snapshoty': 'Show snapshots', '2. Loader modów': '2. Mod loader', '3. Nazwa instancji': '3. Instance name', 'Pusta instancja z wybraną wersją Minecrafta i opcjonalnym loaderem. Mody dodasz później jednym kliknięciem.': 'An empty instance with the chosen Minecraft version and an optional loader. You can add mods later with one click.',
// konsola
'Dziennik launchera': 'Launcher log', 'Dziennik instalacji i wyjście gry. Przyda się, gdy coś pójdzie nie tak.': 'Install log and game output. Handy when something goes wrong.', 'Folder logów': 'Logs folder', 'Skopiowano dziennik.': 'Log copied.',
// zapisy
'Zsynchronizowane': 'Synced', 'Zmiany do wysłania': 'Changes to upload', 'Nowsze w chmurze': 'Newer in the cloud', 'Konflikt': 'Conflict', 'Tylko na tym komputerze': 'Only on this computer', 'Tylko w chmurze': 'Only in the cloud', 'Nie sprawdzono': 'Not checked',
'Twoje światy z wszystkich instancji. Wysyłaj je do prywatnego repozytorium GitHub i graj dalej na innym komputerze.': 'Your worlds from all instances. Upload them to a private GitHub repository and keep playing on another computer.',
'Synchronizacja jest wyłączona': 'Sync is off', 'Dodaj nazwę użytkownika i token GitHub – launcher założy prywatne repozytorium na Twoje światy.': 'Add your GitHub username and token – the launcher will create a private repository for your worlds.', 'Skonfiguruj': 'Set up',
'Nie udało się sprawdzić chmury': 'Could not check the cloud', 'Sprawdzam chmurę…': 'Checking the cloud…', 'Porównuję światy z repozytorium.': 'Comparing worlds with the repository.', 'Kliknij Odśwież, aby porównać z chmurą.': 'Click Refresh to compare with the cloud.',
'Wszystko jest zsynchronizowane': 'Everything is in sync', 'Możesz spokojnie przesiąść się na drugi komputer.': 'You can safely move to another computer.', 'Są światy wymagające decyzji': 'Some worlds need a decision', 'Czeka synchronizacja': 'Sync pending',
'Poniżej widzisz, co zostanie wysłane lub pobrane. Każdy świat synchronizujesz jednym kliknięciem.': 'Below you see what will be uploaded or downloaded. Sync each world with one click.',
'Gra jest uruchomiona – synchronizacja jest zablokowana, dopóki jej nie zamkniesz.': 'The game is running – sync is blocked until you close it.', 'Nie ma jeszcze żadnych światów': 'No worlds yet', 'Zagraj w dowolnej instancji – świat pojawi się tutaj i będzie można go zsynchronizować.': 'Play in any instance – the world will show up here and can be synced.',
'Pobierz': 'Download', 'Wyślij': 'Upload', 'Rozwiąż': 'Resolve', 'Otwórz folder zapisów': 'Open saves folder', 'Wymuś wysłanie mojej wersji': 'Force upload my version', 'Usuń z chmury…': 'Delete from cloud…', 'Usuń z chmury': 'Delete from cloud', 'Usunięto z chmury.': 'Deleted from the cloud.',
'Ten komputer': 'This computer', 'Zachowaj obie wersje': 'Keep both versions', 'Użyj wersji z chmury': 'Use the cloud version', 'Użyj wersji z tego komputera': 'Use this computer’s version', 'Wyślij i nadpisz': 'Upload and overwrite', 'Zastąp': 'Replace', 'Pobrać świat?': 'Download world?', 'Pobrać i zastąpić?': 'Download and replace?',
'Duża wysyłka': 'Large upload', 'Do której instancji?': 'Which instance?', 'Nic do wysłania.': 'Nothing to upload.', 'Najpierw utwórz instancję, do której trafi ten świat.': 'First create an instance for this world.',
'Nazwa użytkownika GitHub': 'GitHub username', 'Użytkownik GitHub': 'GitHub user', 'Nazwa repozytorium': 'Repository name', 'Repozytorium': 'Repository', 'Wklej token (PAT)': 'Paste token (PAT)', 'Nazwa komputera': 'Computer name', 'Nazwa tego komputera, np. PC-dom': 'This computer’s name, e.g. Home-PC',
'Łączę…': 'Connecting…', 'Połączono – utworzyłem prywatne repozytorium.': 'Connected – created a private repository.', 'Połączono z repozytorium (prywatne ✓).': 'Connected to the repository (private ✓).', 'Zapisz i sprawdź': 'Save and check', 'Połącz': 'Connect', 'Ustaw jako prywatne': 'Make private', 'Połączono': 'Connected',
'Synchronizacja zapisów (GitHub)': 'Save sync (GitHub)', 'Użytkownik': 'User', 'Token dostępu (PAT)': 'Access token (PAT)', 'Folder kopii zapasowych': 'Backups folder', 'Odłącz i usuń token': 'Disconnect and remove token', 'Jak zdobyć token?': 'How to get a token?', 'Utwórz token na GitHub': 'Create a token on GitHub',
'Odłączono. Token usunięty z launchera; światy i repozytorium bez zmian.': 'Disconnected. Token removed from the launcher; worlds and repository unchanged.',
// ustawienia globalne
'Zapisy w chmurze': 'Cloud saves', 'Źródła paczek': 'Pack sources', 'Dane i diagnostyka': 'Data and diagnostics', 'Sekcje ustawień': 'Settings sections', 'Wydajność': 'Performance', 'Domyślna pamięć RAM': 'Default RAM', 'Domyślnie: -XX:+UseG1GC …': 'Default: -XX:+UseG1GC …', 'Argumenty Javy': 'Java arguments',
'Flagi JVM': 'JVM flags', 'Zoptymalizowane (zalecane)': 'Optimized (recommended)', 'Podstawowe': 'Basic', 'Podstawowe flagi JVM': 'Basic JVM flags',
'Zoptymalizowany zestaw (G1GC) zmniejsza przycinki w grach z wieloma modami. Gdy dana Java go nie lubi, przełącz na podstawowy. Własne argumenty powyżej mają pierwszeństwo.': 'The optimized set (G1GC) reduces stutter in heavily modded games. If a given Java dislikes it, switch to basic. Custom arguments above take priority.',
'Zachowanie': 'Behavior', 'Zminimalizuj launcher po starcie gry': 'Minimize launcher when the game starts', 'Okno wróci samo, gdy zamkniesz Minecrafta.': 'The window comes back when you close Minecraft.', 'Język interfejsu / Interface language': 'Interface language / Język interfejsu',
'Komunikaty techniczne z procesu głównego i opisy projektów mogą pozostać w oryginalnym języku.': 'Technical messages from the core process and project descriptions may stay in their original language.', 'Polski': 'Polski', 'English': 'English',
'Wklej klucz API': 'Paste API key', 'Pokaż lub ukryj klucz': 'Show or hide key', 'Działa od razu, bez klucza i bez konfiguracji.': 'Works right away, no key or setup needed.', 'Potrzebny tylko do przeglądania CurseForge. Klucz jest darmowy i zapisuje się wyłącznie w folderze launchera.': 'Only needed to browse CurseForge. The key is free and is stored only in the launcher folder.',
'Zapisano klucz.': 'Key saved.', 'Zapisz klucz': 'Save key', 'Otwórz konsolę CurseForge': 'Open CurseForge console', 'Jak zdobyć klucz?': 'How to get a key?', 'Liczę rozmiar…': 'Calculating size…', 'Testuję…': 'Testing…', 'Wszystkie połączenia działają.': 'All connections work.', 'Test połączenia': 'Connection test',
'Dane launchera': 'Launcher data', 'Wszystko – Java, Minecraft, mody i światy – leży w jednym folderze obok launchera. Żeby przenieść go na inny komputer lub pendrive, skopiuj cały folder.': 'Everything – Java, Minecraft, mods and worlds – lives in one folder next to the launcher. To move it to another computer or a USB stick, copy the whole folder.',
'Otwórz folder danych': 'Open data folder', 'Diagnostyka': 'Diagnostics', 'Gdy wyszukiwanie albo pobieranie nie działa, uruchom test sieci – opisze w Konsoli, co dokładnie zawodzi.': 'When search or downloads fail, run the network test – it describes in the Console exactly what is failing.',
'Szczegółowe logowanie w Konsoli': 'Verbose console logging', 'Pokazuje każde żądanie sieciowe. Do pliku logu trafia ono zawsze.': 'Shows every network request. It always goes to the log file.', 'Szczegółowe logowanie': 'Verbose logging', 'Gotowe ': 'Ready',
// pasek zadań / gra
'Logowanie': 'Sign-in', 'Pobranie paczki': 'Pack download', 'Java i Minecraft': 'Java and Minecraft', 'Konfiguracja': 'Configuration', 'Skanowanie': 'Scanning', 'Wysyłanie plików': 'Uploading files', 'Commit': 'Commit', 'Łączenie': 'Connecting', 'Pobieranie plików': 'Downloading files', 'Zapisywanie': 'Saving',
'Łączenie z GitHub': 'Connecting to GitHub', 'Porównywanie światów': 'Comparing worlds', 'Loader': 'Loader', 'Pliki Minecrafta': 'Minecraft files', 'Anuluj start': 'Cancel launch', 'Usuń z kolejki': 'Remove from queue',
'Jesteś w grze': "You're in the game", 'Minecraft się wczytuje…': 'Minecraft is loading…', 'Uruchamiam Javę…': 'Starting Java…', 'Sprawdzam i przygotowuję pliki…': 'Checking and preparing files…', 'Start': 'Start', 'Sprawdzenie plików': 'File check', 'Java, Minecraft, loader i mody w porządku': 'Java, Minecraft, loader and mods are fine', 'Trwa weryfikacja…': 'Verifying…',
'Proces gry uruchomiony': 'Game process started', 'Za chwilę pojawi się okno gry': 'The game window will appear shortly', 'Ładowanie modów i zasobów — przy dużych paczkach to nawet kilka minut': 'Loading mods and resources – with big packs this can take several minutes', 'Zasoby i mody wczytane': 'Resources and mods loaded',
'Miłej gry! Okno Minecrafta jest otwarte': 'Have fun! The Minecraft window is open', 'Tu pojawi się komunikat gry, gdy tylko wystartuje.': 'Game output will appear here once it starts.', 'Co się dzieje': "What's happening", 'Komunikaty gry': 'Game messages', 'Pełna konsola': 'Full console', 'Folder gry': 'Game folder',
'Po zakończeniu gry wejdź w „Zapisy” i wyślij światy do chmury, żeby kontynuować na innym komputerze.': 'After playing, open “Saves” and upload your worlds to the cloud to continue on another computer.', 'mniej niż minuta': 'less than a minute',
// aktualizacje / migawki / eksport / crash
'Zobacz zmiany': 'See changes', 'Ta instancja nie pochodzi z paczki, którą da się aktualizować.': "This instance doesn't come from an updatable pack.", 'Zaktualizuj do': 'Update to', 'Najpierw pokażemy listę zmian – nic nie zostanie zmienione, dopóki nie zatwierdzisz.': "We'll show the list of changes first – nothing changes until you confirm.", 'Sprawdź zmiany': 'Check changes',
'Pobieram nową wersję paczki i porównuję mody…': 'Downloading the new pack version and comparing mods…', 'usunięte': 'removed', 'Twoje zostają': 'Yours stay', 'Nowe': 'New', 'Zaktualizowane': 'Updated', 'Usunięte z paczki': 'Removed from pack',
'Nadpisz też moje zmiany w konfiguracji ustawieniami z nowej wersji': 'Also overwrite my config changes with settings from the new version', 'Twoje własne mody, światy i opcje gry zostają. Przed zmianą launcher zrobi migawkę, którą można przywrócić jednym kliknięciem.': 'Your own mods, worlds and game options stay. Before changing anything the launcher takes a snapshot you can restore with one click.',
'Zaktualizuj paczkę': 'Update pack', 'Aktualizacja paczki': 'Pack update', 'Sprawdzam, czy są nowsze wersje modów…': 'Checking for newer mod versions…', 'Aktualizacje modów': 'Mod updates', 'Wszystko jest aktualne': 'Everything is up to date', 'Nic nie zaktualizowano.': 'Nothing updated.', 'Co nowego': "What's new",
'Nie udało się sprawdzić aktualizacji.': 'Could not check for updates.', 'Przywrócono migawkę.': 'Snapshot restored.', 'Wczytuję migawki…': 'Loading snapshots…', 'Migawki instancji': 'Instance snapshots', 'Nowa migawka': 'New snapshot', 'Migawka zapisana.': 'Snapshot saved.', 'Zapisz migawkę': 'Save snapshot', 'Zrób migawkę teraz': 'Take a snapshot now',
'Brak migawek': 'No snapshots', 'Pojawią się tu automatycznie przy pierwszej aktualizacji.': 'They appear here automatically on the first update.', 'Usuń migawkę': 'Delete snapshot', 'Migawka': 'Snapshot', 'ręczna': 'manual', 'Przywrócić tę migawkę?': 'Restore this snapshot?', 'Przywróć': 'Restore',
'Dołącz światy (zapisy)': 'Include worlds (saves)', 'Lekki plik – bez modów, które da się pobrać z internetu': 'Light file – without mods that can be downloaded from the internet',
'Szukam plików do zaimportowania…': 'Looking for files to import…', 'Nic tu jeszcze nie ma': 'Nothing here yet', 'Użyj „Wybierz plik…” albo przeciągnij paczkę na okno launchera.': 'Use “Choose file…” or drag a pack onto the launcher window.', 'Import instancji': 'Import instance', 'Wybierz plik…': 'Choose file…', 'Wybierz folder…': 'Choose folder…', 'Folder importu': 'Import folder',
'Wybierz plik (.zip z eksportu Glass, .mrpack, paczka CurseForge .zip) albo folder instancji Prism/MultiMC – możesz też po prostu przeciągnąć go na okno launchera. Znalezione automatycznie instancje Prism/MultiMC pojawią się poniżej.': 'Choose a file (.zip from a Glass export, .mrpack, CurseForge .zip) or a Prism/MultiMC instance folder – or simply drag it onto the launcher window. Automatically found Prism/MultiMC instances appear below.',
'Zaimportować przeciągnięty element?': 'Import the dropped item?', 'Mod wyłączony. Spróbuj uruchomić grę ponownie.': 'Mod disabled. Try launching the game again.', 'Usunięto własne argumenty Javy.': 'Custom Java arguments removed.', 'Gra się wywaliła': 'The game crashed',
'Nie znalazłem konkretnej przyczyny. Poniżej koniec logu gry.': "Couldn't find a specific cause. The end of the game log is below.", 'Koniec logu gry': 'End of game log', 'Raport awarii': 'Crash report', 'Cofnij zmiany (migawki)': 'Undo changes (snapshots)', 'Masz tyle ustawione': 'Already set to this',
'Najpierw utwórz instancję, którą uruchomię.': "First create an instance for me to launch.", 'Najpierw utwórz instancję.': 'First create an instance.',
// serwery
'Brak ulubionych serwerów': 'No favorite servers', 'Dodaj adres serwera powyżej – zobaczysz, czy działa i ilu jest graczy, a „Dołącz” uruchomi grę i wejdzie od razu na serwer.': 'Add a server address above – you’ll see whether it’s up and how many players are on, and “Join” launches the game straight into the server.',
'Dołącz': 'Join', 'Odśwież status': 'Refresh status', 'Ostatnio grana instancja': 'Last played instance', 'Ulubione serwery z podglądem statusu i wejściem jednym kliknięciem.': 'Favorite servers with live status and one-click join.', 'Importuj z gry': 'Import from game', 'Dodaj': 'Add',
'Nazwa (opcjonalnie)': 'Name (optional)', 'Adres, np. mc.example.pl lub mc.example.pl:25566': 'Address, e.g. mc.example.com or mc.example.com:25566', 'sprawdzam…': 'checking…', 'Wszystkie serwery z tej instancji są już na liście.': 'All servers from this instance are already on the list.',
'Anuluj ': 'Cancel',
};
const PATTERNS = [
  [/^(\d+) (mod|mody|modów)$/, (m, n) => `${n} ${n == 1 ? 'mod' : 'mods'}`],
  [/^(\d+) (zrzut|zrzuty|zrzutów)$/, (m, n) => `${n} ${n == 1 ? 'screenshot' : 'screenshots'}`],
  [/^(\d+) (problem|problemy|problemów)$/, (m, n) => `${n} ${n == 1 ? 'problem' : 'problems'}`],
  [/^(\d+) (świat|światy|światów)$/, (m, n) => `${n} ${n == 1 ? 'world' : 'worlds'}`],
  [/^(\d+) (plik|pliki|plików)$/, (m, n) => `${n} ${n == 1 ? 'file' : 'files'}`],
  [/^(\d+) instancj\w+ gotow\w+ do gry\.$/, (m, n) => `${n} ${n == 1 ? 'instance' : 'instances'} ready to play.`],
  [/^Grano (\d+) dni temu$/, (m, n) => `Played ${n} days ago`],
  [/^Grano (.+)$/, (m, d) => `Played ${d}`],
  [/^ · łącznie (.+) gry$/, (m, t) => ` · ${t.replace(/ godz\./g, ' h').replace(/ min/g, ' min')} played in total`],
  [/^(\d[\d\s,.\u00a0kM]*) pobrań$/, (m, n) => `${n} downloads`],
  [/^Zaznaczono: (\d+)$/, (m, n) => `Selected: ${n}`],
  [/^Usunąć zaznaczone \((\d+)\)\?$/, (m, n) => `Delete selected (${n})?`],
  [/^W kolejce \((\d+)\)$/, (m, n) => `Queued (${n})`],
  [/^Pokaż więcej \((\d+)\)$/, (m, n) => `Show more (${n})`],
  [/^Wyślij wszystko \((\d+)\)$/, (m, n) => `Upload all (${n})`],
  [/^Pobierz wszystko \((\d+)\)$/, (m, n) => `Download all (${n})`],
  [/^Zaktualizuj \((\d+)\)$/, (m, n) => `Update (${n})`],
  [/^Dodaj do „(.+)”$/, (m, n) => `Add to “${n}”`],
  [/^Dodaj (mody|shadery|zasoby)$/, (m, k) => `Add ${{ mody: 'mods', shadery: 'shaders', zasoby: 'resources' }[k]}`],
  [/^Gra działa: (.+)$/, (m, n) => `Game running: ${n}`],
  [/^Konto: (.+)$/, (m, n) => `Account: ${n}`],
  [/^Otwórz instancję (.+)$/, (m, n) => `Open instance ${n}`],
  [/^Usuń (.+)$/, (m, n) => `Delete ${n}`],
  [/^Włącz (.+)$/, (m, n) => `Enable ${n}`],
  [/^Wyłącz (.+)$/, (m, n) => `Disable ${n}`],
  [/^Zaznacz (.+)$/, (m, n) => `Select ${n}`],
  [/^Szczegóły: (.+)$/, (m, n) => `Details: ${n}`],
  [/^Usuń z kolejki: (.+)$/, (m, n) => `Remove from queue: ${n}`],
  [/^Usunięto „(.+)”\.$/, (m, n) => `Deleted “${n}”.`],
  [/^Utworzono „(.+)”\.$/, (m, n) => `Created “${n}”.`],
  [/^Zaimportowano „(.+)”\.$/, (m, n) => `Imported “${n}”.`],
  [/^Zainstalowano „(.+)”\.?$/, (m, n) => `Installed “${n}”.`],
  [/^(Włączono|Wyłączono|Usunięto): (\d+)\.(.*)$/, (m, a, n, r) => `${{ Włączono: 'Enabled', Wyłączono: 'Disabled', Usunięto: 'Deleted' }[a]}: ${n}.${r.replace(' Nie udało się:', ' Failed:')}`],
  [/^Dostępne aktualizacje: (\d+)\..*$/, (m, n) => `Updates available: ${n}. Versions are matched to your Minecraft version and loader. A snapshot is taken before any change.`],
  [/^Obecna wersja: (.*)$/, (m, v) => `Current version: ${v}`],
  [/^Krok (\d+) z (\d+)$/, (m, a, b) => `Step ${a} of ${b}`],
  [/^Dostępna nowa wersja launchera: (.+?)\.?$/, (m, v) => `New launcher version available: ${v}`],
  [/^Masz (.+)\. Aktualizacja nie rusza.*$/, (m, v) => `You have ${v}. Updating does not touch your worlds, instances or settings.`],
  [/^Nowa wersja (.+)$/, (m, v) => `New version ${v}`],
  [/^Aktualna wersja: (.+?)( · pobranie (.+))?$/, (m, v, x, sz) => `Current version: ${v}${sz ? ` · download ${sz}` : ''}`],
  [/^Zainstalowano wersję (.+)\. Uruchom ponownie.*$/, (m, v) => `Version ${v} installed. Restart the launcher to use it.`],
  [/^Masz najnowszą wersję \((.+)\)\.$/, (m, v) => `You have the latest version (${v}).`],
  [/^Dostępna wersja (.+)\.$/, (m, v) => `Version ${v} is available.`],
  [/^Glass Launcher (.*)\. Aktualizacja podmienia.*$/, (m, v) => `Glass Launcher ${v}. Updating replaces only the program files – the data/ folder is left untouched.`],
  [/^Czas: (.+)$/, (m, t) => `Time: ${t.replace(' · pobrano ', ' · downloaded ')}`],
  [/^Razem (.+)$/, (m, t) => `Total ${t}`], [/^Instancje (\d.+)$/, (m, t) => `Instances ${t}`],
  [/^Masz (.+) pamięci\. Większe paczki zwykle potrzebują 6–8 GB\. Każdą instancję można ustawić osobno\.$/, (m, t) => `You have ${t} of memory. Bigger packs usually need 6–8 GB. Each instance can be set separately.`],
  [/^Dla (\d+) \S+ i (.+) pamięci komputera zalecamy (.+)\.$/, (m, n, t, r) => `For ${n} mods and ${t} of system memory we recommend ${r}.`],
  [/^Dla czystej gry zalecamy (.+)\.$/, (m, r) => `For vanilla we recommend ${r}.`],
  [/^Puste = launcher użyje własnej Javy (\d+) pobranej do folderu danych\..*$/, (m, v) => `Empty = the launcher uses its own Java ${v} downloaded to the data folder. Only point to a java.exe if you know what you need.`],
  [/^Dodano (\d+) (serwer|serwery|serwerów) z „(.+)”\.$/, (m, n, w, i) => `Added ${n} ${n == 1 ? 'server' : 'servers'} from “${i}”.`],
  [/^(\d+)\/(\d+) graczy · (\d+) ms$/, (m, a, b, p) => `${a}/${b} players · ${p} ms`],
  [/^Żadna instancja nie pasuje do „(.+)”\.$/, (m, q) => `No instance matches “${q}”.`],
  [/^Otwórz zrzut z (.+)$/, (m, d) => `Open screenshot from ${d}`],
  [/^Ustawiono (.+) RAM\.$/, (m, g) => `Set RAM to ${g}.`],
  [/^Zaktualizowano (\d+) (mod|mody|modów)\.$/, (m, n) => `Updated ${n} ${n == 1 ? 'mod' : 'mods'}.`],
  [/^Paczka zaktualizowana do (.+)\.$/, (m, v) => `Pack updated to ${v}.`],
];
const ATTRS = ['placeholder', 'title', 'aria-label', 'data-tip', 'alt'];
const cache = new Map();
function tr(str) {
  if (!str) return str;
  const t = str.trim();
  if (!t || !/[A-Za-ząćęłńóśźżĄĆĘŁŃÓŚŹŻ]/.test(t)) return str;
  let out = cache.get(t);
  if (out === undefined) {
    out = EN[t];
    if (out === undefined) for (const [re, fn] of PATTERNS) { const m = re.exec(t); if (m) { out = fn(...m); break; } }
    if (out === undefined) out = t;
    if (cache.size > 4000) cache.clear();
    cache.set(t, out);
  }
  if (out === t) return str;
  const lead = str.slice(0, str.indexOf(t)), trail = str.slice(str.indexOf(t) + t.length);
  return lead + out + trail;
}
let on = false, obs = null;
function node(n) {
  if (n.nodeType === 3) { const v = tr(n.nodeValue); if (v !== n.nodeValue) n.nodeValue = v; return; }
  if (n.nodeType !== 1) return;
  if (n.tagName === 'SCRIPT' || n.tagName === 'STYLE' || n.tagName === 'PRE' || n.id === 'log') return;
  for (const a of ATTRS) { if (n.hasAttribute(a)) { const v = n.getAttribute(a), t = tr(v); if (t !== v) n.setAttribute(a, t); } }
  for (const c of n.childNodes) node(c);
}
function start() {
  if (obs) return;
  obs = new MutationObserver((list) => {
    obs.disconnect();
    for (const m of list) {
      if (m.type === 'characterData') node(m.target);
      else if (m.type === 'attributes') node(m.target);
      else m.addedNodes.forEach(node);
    }
    obs.observe(document.body, { subtree: true, childList: true, characterData: true, attributes: true, attributeFilter: ATTRS });
  });
  obs.observe(document.body, { subtree: true, childList: true, characterData: true, attributes: true, attributeFilter: ATTRS });
}
window.I18N = {
  tr,
  set(lang) {
    on = lang === 'en';
    document.documentElement.lang = on ? 'en' : 'pl';
    if (on) { node(document.body); start(); } else if (obs) { obs.disconnect(); obs = null; }
  },
  get lang() { return on ? 'en' : 'pl'; },
  size: Object.keys(EN).length,
};
})();
