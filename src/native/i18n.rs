//! EN → PL translation layer for the native interface. The UI is written in English; when Polish is selected,
//! exact strings come from the shared dictionary (assets/i18n_pl.json, generated from ui/i18n.js) and the most
//! common dynamic strings are handled by the patterns below. Anything missing stays in English.
use std::borrow::Cow;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};

use regex::Regex;

static PL: AtomicBool = AtomicBool::new(false);
static DICT: OnceLock<HashMap<String, String>> = OnceLock::new();
static PATS: OnceLock<Vec<(Regex, fn(&regex::Captures) -> String)>> = OnceLock::new();
static CACHE: OnceLock<Mutex<HashMap<String, String>>> = OnceLock::new();

pub fn set_polish(on: bool) {
    PL.store(on, Ordering::Relaxed);
}
pub fn is_polish() -> bool {
    PL.load(Ordering::Relaxed)
}

fn dict() -> &'static HashMap<String, String> {
    DICT.get_or_init(|| {
        let mut m: HashMap<String, String> = serde_json::from_str(include_str!("../../assets/i18n_pl.json")).unwrap_or_default();
        for (k, v) in EXTRA {
            m.entry(k.to_string()).or_insert_with(|| v.to_string());
        }
        m
    })
}

/// Polish plural: 1 / 2–4 / 5+.
pub fn pl(n: i64, one: &'static str, few: &'static str, many: &'static str) -> &'static str {
    if n == 1 {
        one
    } else if (2..=4).contains(&(n % 10)) && !(12..=14).contains(&(n % 100)) {
        few
    } else {
        many
    }
}

fn n(c: &regex::Captures, i: usize) -> i64 {
    c.get(i).and_then(|m| m.as_str().replace([',', ' ', '\u{a0}'], "").parse().ok()).unwrap_or(0)
}
fn g<'a>(c: &'a regex::Captures, i: usize) -> &'a str {
    c.get(i).map(|m| m.as_str()).unwrap_or("")
}

fn pats() -> &'static Vec<(Regex, fn(&regex::Captures) -> String)> {
    PATS.get_or_init(|| {
        let mut v: Vec<(Regex, fn(&regex::Captures) -> String)> = Vec::new();
        macro_rules! p {
            ($re:expr, $f:expr) => {
                v.push((Regex::new($re).unwrap(), $f));
            };
        }
        p!(r"^(\d+) instances? ready to play\.$", |c| format!("{} {} gotowe do gry.", n(c, 1), pl(n(c, 1), "instancja", "instancje", "instancji")));
        p!(r"^Played (\d+) days ago$", |c| format!("Grano {} {} temu", n(c, 1), if n(c, 1) == 1 { "dzień" } else { "dni" }));
        p!(r"^Played (\d{4}-\d\d-\d\d)$", |c| format!("Grano {}", g(c, 1)));
        p!(r"^(.*) · (\d+)h (\d+)m played in total$", |c| format!("{} · łącznie {} h {} min gry", g(c, 1), g(c, 2), g(c, 3)));
        p!(r"^by (.+)$", |c| format!("od {}", g(c, 1)));
        p!(r"^([\d.,]+[KMB]?) downloads · (.+)$", |c| format!("{} pobrań · {}", g(c, 1), g(c, 2)));
        p!(r"^([\d.,]+[KMB]?) downloads$", |c| format!("{} pobrań", g(c, 1)));
        p!(r"^Upload all \((\d+)\)$", |c| format!("Wyślij wszystkie ({})", g(c, 1)));
        p!(r"^Download all \((\d+)\)$", |c| format!("Pobierz wszystkie ({})", g(c, 1)));
        p!(r"^↑ (\d+) to upload$", |c| format!("↑ {} do wysłania", g(c, 1)));
        p!(r"^↓ (\d+) to download$", |c| format!("↓ {} do pobrania", g(c, 1)));
        p!(r"^The code is valid for (\d+:\d\d)$", |c| format!("Kod jest ważny jeszcze {}", g(c, 1)));
        p!(r"^Selected: (\d+)$", |c| format!("Zaznaczono: {}", g(c, 1)));
        p!(r"^Add to “(.*)”$", |c| format!("Dodaj do „{}”", g(c, 1)));
        p!(r"^Load more \((\d+) of (\d+)\)$", |c| format!("Pokaż więcej ({} z {})", g(c, 1), g(c, 2)));
        p!(r"^Version (.+) is available\.$", |c| format!("Dostępna jest wersja {}.", g(c, 1)));
        p!(r"^You have the latest version \((.+)\)\.$", |c| format!("Masz najnowszą wersję ({}).", g(c, 1)));
        p!(r"^New version (.+)$", |c| format!("Nowa wersja {}", g(c, 1)));
        p!(r"^Current version: (.+?)(?: · download (.+))?$", |c| format!("Obecna wersja: {}{}", g(c, 1), c.get(2).map(|m| format!(" · pobieranie {}", m.as_str())).unwrap_or_default()));
        p!(r"^A new launcher version is available: (.+)\.$", |c| format!("Dostępna jest nowa wersja launchera: {}.", g(c, 1)));
        p!(r"^Version (.+) installed\. Restart the launcher to use it\.$", |c| format!("Zainstalowano wersję {}. Uruchom launcher ponownie, aby jej użyć.", g(c, 1)));
        p!(r"^Done! “(.*)” is waiting in your library\.$", |c| format!("Gotowe! „{}” czeka w bibliotece.", g(c, 1)));
        p!(r"^Done! “(.*)” is ready – add mods or start playing right away\.$", |c| format!("Gotowe! „{}” jest gotowa – dodaj mody albo od razu zacznij grać.", g(c, 1)));
        p!(r"^Imported “(.*)”\.$", |c| format!("Zaimportowano „{}”.", g(c, 1)));
        p!(r"^Created “(.*)”\.$", |c| format!("Utworzono „{}”.", g(c, 1)));
        p!(r"^Uploaded (\d+) world\(s\)\.$", |c| format!("Wysłano {} {}.", n(c, 1), pl(n(c, 1), "świat", "światy", "światów")));
        p!(r"^Done: (.+) \((.+)\)\.$", |c| format!("Gotowe: {} ({}).", g(c, 1), g(c, 2)));
        p!(r"^(\d+) changed files? \((.+)\) to upload$", |c| format!("{} {} ({}) do wysłania", n(c, 1), pl(n(c, 1), "zmieniony plik", "zmienione pliki", "zmienionych plików"), g(c, 2)));
        p!(r"^No instance matches “(.*)”\.$", |c| format!("Żadna instancja nie pasuje do „{}”.", g(c, 1)));
        p!(r"^(\d+)/(\d+) players · (\d+) ms$", |c| format!("{}/{} graczy · {} ms", g(c, 1), g(c, 2), g(c, 3)));
        p!(r"^(\d+) of (\d+) lines$", |c| format!("{} z {} linii", g(c, 1), g(c, 2)));
        p!(r"^Export: (.+)$", |c| format!("Eksport: {}", g(c, 1)));
        p!(r"^Total (.+)$", |c| format!("Łącznie {}", g(c, 1)));
        p!(r"^Instances (.+)$", |c| format!("Instancje {}", g(c, 1)));
        p!(r"^Set (.+) of RAM\. Try launching the game again\.$", |c| format!("Ustawiono {} pamięci RAM. Spróbuj ponownie uruchomić grę.", g(c, 1)));
        p!(r"^  · (\d+) queued$", |c| format!("  · w kolejce: {}", g(c, 1)));
        p!(r"^● Game running: (.+)$", |c| format!("● Gra działa: {}", g(c, 1)));
        p!(r"^(\d+) (mods|shaders|resource packs)(, disabled: (\d+))?$", |c| {
            let w = match g(c, 2) { "mods" => pl(n(c, 1), "mod", "mody", "modów"), "shaders" => pl(n(c, 1), "shader", "shadery", "shaderów"), _ => pl(n(c, 1), "paczka zasobów", "paczki zasobów", "paczek zasobów") };
            format!("{} {}{}", n(c, 1), w, c.get(4).map(|m| format!(", wyłączone: {}", m.as_str())).unwrap_or_default())
        });
        p!(r"^(\d+) (world|worlds)$", |c| format!("{} {}", n(c, 1), pl(n(c, 1), "świat", "światy", "światów")));
        p!(r"^ · (\d+) (world|worlds)$", |c| format!(" · {} {}", n(c, 1), pl(n(c, 1), "świat", "światy", "światów")));
        p!(r"^(.+) · (\d+) mods · (.+)$", |c| format!("{} · modów: {} · {}", g(c, 1), g(c, 2), g(c, 3)));
        p!(r"^New world – not in the cloud yet · (.+)$", |c| format!("Nowy świat – jeszcze nie ma go w chmurze · {}", g(c, 1)));
        p!(r"^Only in the cloud · (.+)$", |c| format!("Tylko w chmurze · {}", g(c, 1)));
        p!(r"^(.+) · (\d+) files?$", |c| format!("{} · {} {}", g(c, 1), n(c, 2), pl(n(c, 2), "plik", "pliki", "plików")));
        p!(r"^You have (.+) of memory\. Larger modpacks usually need 6–8 GB\. Each instance can be set separately\.$", |c| format!("Masz {} pamięci. Większe modpacki zwykle potrzebują 6–8 GB. Każdą instancję można ustawić osobno.", g(c, 1)));
        p!(r"^Empty = the launcher uses its own Java (\d+) downloaded to the data folder\.$", |c| format!("Puste = launcher używa własnej Javy {} pobranej do folderu danych.", g(c, 1)));
        p!(r"^(\w+) version$", |c| format!("Wersja {}", g(c, 1)));
        p!(r"^(.+)   · latest version$", |c| format!("{}   · najnowsza wersja", g(c, 1)));
        p!(r"^(.+)   · snapshot$", |c| format!("{}   · snapshot", g(c, 1)));
        p!(r"^(.+)   · recommended$", |c| format!("{}   · zalecana", g(c, 1)));
        p!(r"^(.+)   · beta version$", |c| format!("{}   · wersja beta", g(c, 1)));
        p!(r"^(.+) does not support Minecraft (.+)$", |c| format!("{} nie obsługuje Minecrafta {}", g(c, 1), g(c, 2)));
        p!(r"^Newer version from (.+?) · (\d+) files? \((.+)\)$", |c| format!("Nowsza wersja z {} · {} {} ({})", if g(c, 1) == "the cloud" { "chmury" } else { g(c, 1) }, n(c, 2), pl(n(c, 2), "plik", "pliki", "plików"), g(c, 3)));
        p!(r"^Installed “(.*)”, but (\d+) file\(s\) need to be downloaded manually \(see the Console\)\.$", |c| format!("Zainstalowano „{}”, ale {} plik(ów) trzeba pobrać ręcznie (zobacz Konsolę).", g(c, 1), g(c, 2)));
        v
    })
}

/// Translates `s` when Polish is active; otherwise returns it unchanged.
pub fn tr(s: &str) -> Cow<'_, str> {
    if !is_polish() || s.is_empty() || !s.chars().any(|c| c.is_ascii_alphabetic()) {
        return Cow::Borrowed(s);
    }
    if let Some(t) = dict().get(s) {
        return Cow::Owned(t.clone());
    }
    let trimmed = s.trim();
    if trimmed != s {
        if let Some(t) = dict().get(trimmed) {
            return Cow::Owned(s.replace(trimmed, t));
        }
    }
    let cache = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Some(t) = cache.lock().unwrap().get(s) {
        return if t == s { Cow::Borrowed(s) } else { Cow::Owned(t.clone()) };
    }
    let mut out = s.to_string();
    for (re, f) in pats() {
        if let Some(c) = re.captures(s) {
            out = f(&c);
            break;
        }
    }
    let mut cg = cache.lock().unwrap();
    if cg.len() > 4000 {
        cg.clear();
    }
    cg.insert(s.to_string(), out.clone());
    if out == s { Cow::Borrowed(s) } else { Cow::Owned(out) }
}

/// Strings that exist only in the native interface.
const EXTRA: &[(&str, &str)] = &[
    ("Sign in to play on online servers", "Zaloguj się, aby grać na serwerach online"),
    ("Not signed in", "Niezalogowany"),
    ("Signed in", "Zalogowano"),
    ("OFFLINE NICKS", "NICKI OFFLINE"),
    ("MICROSOFT ACCOUNT", "KONTO MICROSOFT"),
    ("Single-player", "Gra jednoosobowa"),
    ("Online play", "Gra online"),
    ("Custom instance", "Własna instancja"),
    ("Never played", "Nigdy nie grano"),
    ("Played today", "Grano dzisiaj"),
    ("Played yesterday", "Grano wczoraj"),
    ("1 mod", "1 mod"),
    ("1 problem", "1 problem"),
    ("Sign in with GitHub", "Zaloguj przez GitHub"),
    ("Release page", "Strona wydania"),
    ("Update now", "Aktualizuj teraz"),
    ("Restart now", "Uruchom ponownie"),
    ("Later", "Później"),
    ("Close", "Zamknij"),
    ("Cancel", "Anuluj"),
    ("Refresh", "Odśwież"),
    ("Join", "Dołącz"),
    ("Add", "Dodaj"),
    ("Delete", "Usuń"),
    ("Restore", "Przywróć"),
    ("Save", "Zapisz"),
    ("Install", "Zainstaluj"),
    ("Open page", "Otwórz stronę"),
    ("Try again", "Spróbuj ponownie"),
    ("Popular", "Popularne"),
    ("Most downloaded", "Najczęściej pobierane"),
    ("Recently updated", "Ostatnio aktualizowane"),
    ("Modpacks", "Modpacki"),
    ("Mods", "Mody"),
    ("Shaders", "Shadery"),
    ("Resource packs", "Paczki zasobów"),
    ("Screenshots", "Zrzuty ekranu"),
    ("Snapshots", "Migawki"),
    ("Settings", "Ustawienia"),
    ("Servers", "Serwery"),
    ("Saves", "Zapisy"),
    ("Console", "Konsola"),
    ("Library", "Biblioteka"),
    ("Discover", "Odkrywaj"),
    ("Game", "Gra"),
    ("Loading…", "Ładowanie…"),
    ("checking…", "sprawdzanie…"),
    ("offline", "offline"),
    ("Name (optional)", "Nazwa (opcjonalnie)"),
    ("Address, e.g. mc.example.com", "Adres, np. mc.example.com"),
    ("Last played instance", "Ostatnio grana instancja"),
    ("No favourite servers", "Brak ulubionych serwerów"),
    ("Add a server address above – you will see whether it is online and how many players are on it.", "Dodaj adres serwera powyżej – zobaczysz, czy działa i ilu graczy jest online."),
    ("Favourite servers with a status preview and one-click join.", "Ulubione serwery z podglądem statusu i dołączaniem jednym kliknięciem."),
    ("Your worlds from all instances. Upload them to a private GitHub repository and keep playing on another computer.", "Twoje światy ze wszystkich instancji. Wyślij je do prywatnego repozytorium GitHub i graj dalej na innym komputerze."),
    ("Ready-made modpacks, mods, shaders and resource packs from CurseForge and Modrinth.", "Gotowe modpacki, mody, shadery i paczki zasobów z CurseForge i Modrinth."),
    ("What is happening", "Co się dzieje"),
    ("Game output", "Wyjście gry"),
    ("Game output will appear here.", "Wyjście gry pojawi się tutaj."),
    ("Full console", "Pełna konsola"),
    ("Game folder", "Folder gry"),
    ("Stop game", "Zatrzymaj grę"),
    ("Cancel launch", "Anuluj uruchamianie"),
    ("Show", "Pokaż"),
    ("You are in the game", "Jesteś w grze"),
    ("Minecraft is loading…", "Minecraft się ładuje…"),
    ("Starting Java…", "Uruchamianie Javy…"),
    ("Checking and preparing files…", "Sprawdzanie i przygotowywanie plików…"),
    ("File check", "Sprawdzanie plików"),
    ("Starting Java", "Uruchamianie Javy"),
    ("Loading Minecraft", "Ładowanie Minecrafta"),
    ("Game running", "Gra działa"),
    ("Java, Minecraft, loader and mods are fine", "Java, Minecraft, loader i mody są w porządku"),
    ("Game process started", "Proces gry uruchomiony"),
    ("The game window will appear shortly", "Okno gry pojawi się za chwilę"),
    ("Resources and mods loaded", "Zasoby i mody załadowane"),
    ("Have fun! The Minecraft window is open", "Miłej gry! Okno Minecrafta jest otwarte"),
    ("Waiting for the Minecraft window", "Czekam na okno Minecrafta"),
    ("Loading mods and resources – with large modpacks this can take several minutes", "Ładowanie modów i zasobów – przy dużych modpackach może to potrwać kilka minut"),
    ("time since launch", "czas od uruchomienia"),
    ("preparing the game", "przygotowywanie gry"),
    ("New instance", "Nowa instancja"),
    ("Create instance", "Utwórz instancję"),
    ("1. Minecraft version", "1. Wersja Minecrafta"),
    ("2. Mod loader", "2. Loader modów"),
    ("3. Instance name", "3. Nazwa instancji"),
    ("Show snapshots", "Pokaż snapshoty"),
    ("Delete instance?", "Usunąć instancję?"),
    ("Duplicate instance", "Duplikuj instancję"),
    ("Duplicate", "Duplikuj"),
    ("Appearance and group", "Wygląd i grupa"),
    ("Instance settings", "Ustawienia instancji"),
    ("Tools", "Narzędzia"),
    ("Save changes", "Zapisz zmiany"),
    ("Unsaved changes", "Niezapisane zmiany"),
    ("Folder", "Folder"),
    ("Add mods", "Dodaj mody"),
    ("Add shaders", "Dodaj shadery"),
    ("Add resource packs", "Dodaj paczki zasobów"),
    ("Filter list…", "Filtruj listę…"),
    ("Enable", "Włącz"),
    ("Disable", "Wyłącz"),
    ("Deselect", "Odznacz"),
    ("No snapshots", "Brak migawek"),
    ("Take a snapshot now", "Zrób migawkę teraz"),
    ("Instance snapshots", "Migawki instancji"),
    ("Export", "Eksportuj"),
    ("Import instance", "Importuj instancję"),
    ("Choose file…", "Wybierz plik…"),
    ("Choose folder…", "Wybierz folder…"),
    ("Open drop folder", "Otwórz folder wrzutki"),
    ("The game crashed", "Gra się zawiesiła"),
    ("Crash report", "Raport awarii"),
    ("End of the game log", "Koniec logu gry"),
    ("Roll back changes (snapshots)", "Cofnij zmiany (migawki)"),
    ("No worlds yet", "Brak światów"),
    ("Sync is turned off", "Synchronizacja jest wyłączona"),
    ("Set up", "Skonfiguruj"),
    ("Everything is in sync", "Wszystko zsynchronizowane"),
    ("Sync pending", "Synchronizacja oczekuje"),
    ("Upload", "Wyślij"),
    ("Download", "Pobierz"),
    ("Sign out", "Wyloguj"),
    ("Disconnect", "Rozłącz"),
    ("Connect", "Połącz"),
    ("Backups folder", "Folder kopii zapasowych"),
    ("Copy code", "Kopiuj kod"),
    ("Open GitHub", "Otwórz GitHub"),
    ("Make private", "Ustaw jako prywatne"),
    ("Save and check", "Zapisz i sprawdź"),
    ("Open data folder", "Otwórz folder danych"),
    ("Check for updates", "Sprawdź aktualizacje"),
    ("Connection test", "Test połączenia"),
    ("Source code on GitHub", "Kod źródłowy na GitHubie"),
    ("Save key", "Zapisz klucz"),
    ("Paste API key", "Wklej klucz API"),
    ("Ready", "Gotowe"),
    ("Account", "Konto"),
    ("Cloud saves", "Zapisy w chmurze"),
    ("Pack sources", "Źródła paczek"),
    ("Data and diagnostics", "Dane i diagnostyka"),
    ("Back", "Wstecz"),
];
