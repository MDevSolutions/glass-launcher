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
        p!(r"^(\d+) modpacks?$", |c| format!("{} {}", n(c, 1), pl(n(c, 1), "paczka", "paczki", "paczek")));
        p!(r"^Played (\d+) days ago$", |c| format!("Grano {} {} temu", n(c, 1), if n(c, 1) == 1 { "dzień" } else { "dni" }));
        p!(r"^Played (\d{4}-\d\d-\d\d)$", |c| format!("Grano {}", g(c, 1)));
        p!(r"^(.*) · (\d+)h (\d+)m played in total$", |c| format!("{} · łącznie {} h {} min gry", g(c, 1), g(c, 2), g(c, 3)));
        p!(r"^Upload all \((\d+)\)$", |c| format!("Wyślij wszystkie ({})", g(c, 1)));
        p!(r"^Download all \((\d+)\)$", |c| format!("Pobierz wszystkie ({})", g(c, 1)));
        p!(r"^↑ (\d+) to upload$", |c| format!("↑ {} do wysłania", g(c, 1)));
        p!(r"^↓ (\d+) to download$", |c| format!("↓ {} do pobrania", g(c, 1)));
        p!(r"^The code is valid for (\d+:\d\d)$", |c| format!("Kod jest ważny jeszcze {}", g(c, 1)));
        p!(r"^Selected: (\d+)$", |c| format!("Zaznaczono: {}", g(c, 1)));
        p!(r"^A new version of “(.*)” is available: (.+)\.$", |c| format!("Jest nowa wersja paczki „{}”: {}.", g(c, 1), g(c, 2)));
        p!(r"^New versions are waiting for (\d+) modpacks\.$", |c| format!("{} {} nową wersję.", n(c, 1), if pl(n(c, 1), "a", "b", "c") == "b" { "paczki mają" } else { "paczek ma" }));
        p!(r"^Now installed: (.+)$", |c| format!("Teraz zainstalowane: {}", g(c, 1)));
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
        p!(r"^Installed “(.*)”, but (\d+) file\(s\) need to be downloaded manually\.$", |c| format!("Zainstalowano „{}”, ale {} {} trzeba pobrać ręcznie.", g(c, 1), n(c, 2), pl(n(c, 2), "plik", "pliki", "plików")));
        // 4.0
        p!(r"^(.+) has a new version of “(.*)”\.$", |c| format!("{} ma nową wersję „{}”.", g(c, 1), g(c, 2)));
        p!(r"^(.+) has a new version of this pack$", |c| format!("{} ma nową wersję tej paczki", g(c, 1)));
        p!(r"^Added: (.+)\.$", |c| format!("Dodano: {}.", g(c, 1)));
        p!(r"^Not added, look for it in Discover: (.+)\.$", |c| format!("Nie dodano, poszukaj w Odkrywaj: {}.", g(c, 1)));
        p!(r"^Adding mods: (.+)$", |c| format!("Dodawanie modów: {}", g(c, 1)));
        p!(r"^Sharing: (.+)$", |c| format!("Udostępnianie: {}", g(c, 1)));
        p!(r"^Updating: (.+)$", |c| format!("Aktualizacja: {}", g(c, 1)));
        p!(r"^World: (.+)$", |c| format!("Świat: {}", g(c, 1)));
        p!(r"^Memory: (.+)$", |c| format!("Pamięć: {}", g(c, 1)));
        p!(r"^Starting the server: (.+)$", |c| format!("Uruchamianie serwera: {}", g(c, 1)));
        p!(r"^Delete the server “(.*)”\?$", |c| format!("Usunąć serwer „{}”?", g(c, 1)));
        p!(r"^Update from (.+)$", |c| format!("Aktualizacja od: {}", g(c, 1)));
        p!(r"^Shared by (.+) \(GitHub account\), version (\d+)$", |c| format!("Udostępnia {} (konto GitHub), wersja {}", g(c, 1), g(c, 2)));
        p!(r"^Friends have to add these files themselves, because they do not come from Modrinth or CurseForge: (.*)\.$", |c| format!("Te pliki znajomi muszą dodać sami, bo nie pochodzą z Modrinth ani CurseForge: {}.", g(c, 1)));
        p!(r"^These files are not on Modrinth or CurseForge – ask your friend for them: (.*)\.$", |c| format!("Tych plików nie ma na Modrinth ani CurseForge – poproś o nie znajomego: {}.", g(c, 1)));
        p!(r"^The server is ready\. Mods left out, because they only work in the game: (\d+)\.$", |c| format!("Serwer jest gotowy. Mody pominięte, bo działają tylko w grze: {}.", g(c, 1)));
        p!(r"^World “(.*)” is in the instance now\.$", |c| format!("Świat „{}” jest już w instancji.", g(c, 1)));
        p!(r"^The server “(.*)” stopped with an error\. The reason is in its console\.$", |c| format!("Serwer „{}” zatrzymał się z błędem. Powód jest w jego konsoli.", g(c, 1)));
        p!(r"^Port (\d+) is taken by another program \(maybe another server\)\. Stop it or choose a different port\.$", |c| format!("Port {} zajmuje inny program (może inny serwer). Zatrzymaj go albo wybierz inny port.", g(c, 1)));
        p!(r"^Minecraft (\S+) has no server to download\.$", |c| format!("Minecraft {} nie ma serwera do pobrania.", g(c, 1)));
        p!(r"^Cannot start Java \((.*?)\): (.*)$", |c| format!("Nie można uruchomić Javy ({}): {}", g(c, 1), g(c, 2)));
        // 3.7
        p!(r"^(\d+)\. (Account|Memory|Import|First pack)$", |c| format!("{}. {}", g(c, 1), g(c, 2)));
        p!(r"^Signed in as (.*)\.$", |c| format!("Zalogowano jako {}.", g(c, 1)));
        p!(r"^This computer has (.*) of memory\.$", |c| format!("Ten komputer ma {} pamięci.", g(c, 1)));
        p!(r"^(\d+) worlds?$", |c| format!("{} {}", n(c, 1), pl(n(c, 1), "świat", "światy", "światów")));
        p!(r"^“(.*)” is ready to play\.$", |c| format!("„{}” jest gotowe do gry.", g(c, 1)));
        p!(r"^Remembered (\d+) settings\. Every new instance will start with them\.$", |c| format!("Zapamiętane ustawienia: {}. Każda nowa instancja zacznie z nimi.", g(c, 1)));
        // 3.6
        p!(r"^(\d+) (?:copy|copies)$", |c| format!("{} {}", n(c, 1), pl(n(c, 1), "kopia", "kopie", "kopii")));
        p!(r"^last copy: (.*)$", |c| format!("ostatnia kopia: {}", g(c, 1)));
        p!(r"^“(.*)” disappears from the game\. A copy.*$", |c| format!("„{}” zniknie z gry. Kopia obecnego stanu zostanie, więc możesz go przywrócić z tej karty.", g(c, 1)));
        p!(r"^“(.*)” will go back to its state from (.*)\. The current state is copied first\.$", |c| format!("„{}” wróci do stanu z: {}. Najpierw powstanie kopia obecnego stanu.", g(c, 1), g(c, 2)));
        p!(r"^The target instance has Minecraft (.*)\. A world opened in another version may change for good.*$", |c| format!("Docelowa instancja ma Minecrafta {}. Świat otwarty w innej wersji może się zmienić na stałe, więc kopiowanie jest bezpieczniejsze niż przeniesienie.", g(c, 1)));
        p!(r"^Before pack update to (.*)$", |c| format!("Przed aktualizacją paczki do {}", g(c, 1)));
        p!(r"^Before changing the version to (.*)$", |c| format!("Przed zmianą wersji na {}", g(c, 1)));
        p!(r"^work as they are: (\d+)$", |c| format!("działają bez zmian: {}", g(c, 1)));
        p!(r"^will be updated: (\d+)$", |c| format!("do aktualizacji: {}", g(c, 1)));
        p!(r"^no version: (\d+)$", |c| format!("bez wersji: {}", g(c, 1)));
        p!(r"^unknown: (\d+)$", |c| format!("nieznane: {}", g(c, 1)));
        p!(r"^The version is changed\. Files updated: (\d+)\.$", |c| format!("Wersja zmieniona. Zaktualizowane pliki: {}.", g(c, 1)));
        p!(r"^Switched off, because there is no version for them: (\d+)\.$", |c| format!("Wyłączone, bo nie mają wersji: {}.", g(c, 1)));
        p!(r"^Checking mods: (.*)$", |c| format!("Sprawdzanie modów: {}", g(c, 1)));
        p!(r"^Changing version: (.*)$", |c| format!("Zmiana wersji: {}", g(c, 1)));
        p!(r"^Uploading saves: (.*)$", |c| format!("Wysyłanie zapisów: {}", g(c, 1)));
        p!(r"^World: (.*)$", |c| format!("Świat: {}", g(c, 1)));
        p!(r"^Downloaded newer saves from the cloud: (.*)$", |c| format!("Pobrano nowsze zapisy z chmury: {}", g(c, 1)));
        p!(r"^Newer saves were not downloaded by themselves: (.*)$", |c| format!("Nowsze zapisy nie pobrały się same: {}", g(c, 1)));
        p!(r"^Saves uploaded to the cloud: (.*)$", |c| format!("Zapisy wysłane do chmury: {}", g(c, 1)));
        p!(r"^These saves need your decision \(too big or changed on both sides\): (.*)$", |c| format!("Te zapisy czekają na twoją decyzję (za duże albo zmienione po obu stronach): {}", g(c, 1)));
        // 3.5
        p!(r"^“(.*)” goes to the trash with its worlds.*$", |c| format!("„{}” trafi do kosza razem ze światami, modami i konfiguracją. Przez 30 dni możesz ją przywrócić, potem znika na dobre.", g(c, 1)));
        p!(r"^“(.*)” is in the trash for 30 days\.$", |c| format!("„{}” leży w koszu przez 30 dni.", g(c, 1)));
        p!(r"^Could not move the instance to the trash – .* \((.*)\)$", |c| format!("Nie udało się przenieść instancji do kosza – pewnie jakiś plik jest otwarty w innym programie. Nic nie usunięto. ({})", g(c, 1)));
        p!(r"^Shortcut “(.*)” is on the desktop\.$", |c| format!("Skrót „{}” jest na pulpicie.", g(c, 1)));
        p!(r"^Could not create the shortcut: (.*)$", |c| format!("Nie udało się utworzyć skrótu: {}", g(c, 1)));
        p!(r"^Found in Downloads and added: (\d+) files?\.$", |c| format!("Znaleziono w Pobranych i dodano: {} {}.", n(c, 1), pl(n(c, 1), "plik", "pliki", "plików")));
        p!(r"^Repaired files: (\d+)\. Everything is in order now\.$", |c| format!("Naprawione pliki: {}. Teraz wszystko jest w porządku.", g(c, 1)));
        p!(r"^Files added: (\d+)\.$", |c| format!("Dodane pliki: {}.", g(c, 1)));
        p!(r"^Files missing from this instance: (\d+)\.$", |c| format!("Brakujące pliki w tej instancji: {}.", g(c, 1)));
        p!(r"^Not a mod, shader or resource pack: (.*)$", |c| format!("To nie jest mod, shader ani paczka zasobów: {}", g(c, 1)));
        p!(r"^The authors of these files do not allow .* put it into “(.*)” by itself\.$", |c| format!("Autorzy tych plików nie pozwalają innym programom ich pobierać. Otwórz stronę, kliknij Download, a launcher sam znajdzie plik w folderze Pobrane i włoży go do „{}”.", g(c, 1)));
        p!(r"^(\d+) files? could not be downloaded – the game may not work properly\.$", |c| format!("Nie udało się pobrać: {} {} – gra może nie działać poprawnie.", n(c, 1), pl(n(c, 1), "plik", "pliki", "plików")));
        p!(r"^No connection to the Microsoft account – starting offline as (.*)\. Online servers will not let you in\.$", |c| format!("Brak połączenia z kontem Microsoft – uruchamiam offline jako {}. Serwery online cię nie wpuszczą.", g(c, 1)));
        p!(r"^days left: (\d+)$", |c| format!("zostało dni: {}", g(c, 1)));
        p!(r"^(\d+) worlds?$", |c| format!("{} {}", n(c, 1), pl(n(c, 1), "świat", "światy", "światów")));
        p!(r"^Trash \((\d+)\)$", |c| format!("Kosz ({})", g(c, 1)));
        p!(r"^Adding files: (.*)$", |c| format!("Dodawanie plików: {}", g(c, 1)));
        p!(r"^World not found: (.*)$", |c| format!("Nie znaleziono świata: {}", g(c, 1)));
        v
    })
}

/// Patterns shared with the web interface (assets/i18n_pl_patterns.json): `[regex, text it must contain, template]`.
/// A regex is built only when its text shows up, so a cold start and strings that match nothing stay cheap.
struct Pattern {
    re: String,
    needle: String,
    template: String,
    built: OnceLock<Option<Regex>>,
}

fn shared() -> &'static Vec<Pattern> {
    static LIST: OnceLock<Vec<Pattern>> = OnceLock::new();
    LIST.get_or_init(|| {
        let raw: Vec<[String; 3]> = serde_json::from_str(include_str!("../../assets/i18n_pl_patterns.json")).unwrap_or_default();
        raw.into_iter().map(|[re, needle, template]| Pattern { re, needle, template, built: OnceLock::new() }).collect()
    })
}

/// `{1}` = the captured text, `{1:t}` = the same, translated, `{1|plik|pliki|plików}` = the form matching the number.
fn fill(template: &str, c: &regex::Captures, depth: u8) -> String {
    let mut out = String::new();
    let mut rest = template;
    while let Some(a) = rest.find('{') {
        let Some(len) = rest[a..].find('}') else { break };
        out.push_str(&rest[..a]);
        let token = &rest[a + 1..a + len];
        let digits = token.chars().take_while(|x| x.is_ascii_digit()).count();
        let i = token[..digits].parse().unwrap_or(0);
        let forms: Vec<&str> = token[digits..].split('|').collect();
        if forms.len() == 4 {
            let k = n(c, i);
            out.push_str(if k == 1 { forms[1] } else if pl(k, "", "few", "") == "few" { forms[2] } else { forms[3] });
        } else if token.ends_with(":t") && depth < 3 {
            out.push_str(&lookup(g(c, i), depth + 1).unwrap_or_else(|| g(c, i).to_string()));
        } else {
            out.push_str(g(c, i));
        }
        rest = &rest[a + len + 1..];
    }
    out + rest
}

fn lookup(s: &str, depth: u8) -> Option<String> {
    let t = s.trim();
    if t.is_empty() {
        return None;
    }
    let hit = dict().get(t).cloned().or_else(|| {
        shared().iter().filter(|p| t.contains(&p.needle)).find_map(|p| {
            let re = p.built.get_or_init(|| Regex::new(&p.re).ok()).as_ref()?;
            re.captures(t).map(|c| fill(&p.template, &c, depth))
        })
    });
    let hit = hit.or_else(|| pats().iter().find_map(|(re, f)| re.captures(s).map(|c| f(&c))));
    // the spaces around the text belong to the layout
    hit.map(|h| if t.len() == s.len() || h.starts_with(' ') { h } else { s.replacen(t, &h, 1) })
}

/// Translates `s` when Polish is active; otherwise returns it unchanged.
pub fn tr(s: &str) -> Cow<'_, str> {
    if !is_polish() || s.is_empty() || !s.chars().any(|c| c.is_ascii_alphabetic()) {
        return Cow::Borrowed(s);
    }
    if let Some(t) = dict().get(s) {
        return Cow::Borrowed(t.as_str());
    }
    let cache = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Some(t) = cache.lock().unwrap().get(s) {
        return if t == s { Cow::Borrowed(s) } else { Cow::Owned(t.clone()) };
    }
    let out = lookup(s, 0).unwrap_or_else(|| s.to_string());
    let mut cg = cache.lock().unwrap();
    if cg.len() > 4000 {
        cg.clear();
    }
    cg.insert(s.to_string(), out.clone());
    if out == s { Cow::Borrowed(s) } else { Cow::Owned(out) }
}

/// Strings that exist only in the native interface.
const EXTRA: &[(&str, &str)] = &[
    ("GitHub repositories", "Repozytoria GitHub"),
    ("This version is already in the instance.", "Ta wersja jest już w instancji."),
    ("This version is in the instance, but it is turned off.", "Ta wersja jest w instancji, ale jest wyłączona."),
    ("Added to the instance.", "Dodano do instancji."),
    ("Version changed.", "Zmieniono wersję."),
    ("New version", "Nowa wersja"),
    ("in the instance", "w instancji"),
    ("Needed for browsing CurseForge and for packs from GitHub whose mods come from CurseForge. The key is free and is stored only in the launcher folder.", "Potrzebny do przeglądania CurseForge i do paczek z GitHuba, których mody pochodzą z CurseForge. Klucz jest darmowy i zapisuje się wyłącznie w folderze launchera."),
    ("Add a public repository with modpacks – yours or a friend’s. Its packs appear in Discover under GitHub. Packs can contain any mods, so add only repositories of people you trust.", "Dodaj publiczne repozytorium z paczkami modów – swoje albo znajomego. Paczki pojawią się w Odkrywaj, w źródle GitHub. Paczka może zawierać dowolne mody, więc dodawaj tylko repozytoria osób, którym ufasz."),
    ("owner/name or a GitHub address", "właściciel/nazwa albo adres z GitHuba"),
    ("Remove from the list", "Usuń z listy"),
    ("Not available", "Niedostępne"),
    ("Checking…", "Sprawdzanie…"),
    ("How to make your own repository", "Jak przygotować własne repozytorium"),
    ("Repository added. Its packs are in Discover.", "Dodano repozytorium. Jego paczki są w Odkrywaj."),
    ("Ready-made modpacks, mods, shaders and resource packs from CurseForge, Modrinth and GitHub repositories.", "Gotowe paczki modów, mody, shadery i paczki zasobów z CurseForge, Modrinth i repozytoriów GitHub."),
    ("No repositories yet", "Brak repozytoriów"),
    ("Add a GitHub repository with modpacks and its packs will appear here.", "Dodaj repozytorium GitHub z paczkami modów, a jego paczki pojawią się tutaj."),
    ("Add a repository", "Dodaj repozytorium"),
    ("Enter a repository as owner/name or paste its GitHub address.", "Podaj repozytorium jako właściciel/nazwa albo wklej jego adres z GitHuba."),
    ("This repository is already on the list.", "To repozytorium jest już na liście."),
    ("The list of repositories is full. Remove one first.", "Lista repozytoriów jest pełna. Najpierw usuń któreś."),
    ("This repository was not found. Check the name; private repositories are not supported.", "Nie znaleziono tego repozytorium. Sprawdź nazwę; prywatne repozytoria nie są obsługiwane."),
    ("GitHub is limiting requests from your network. Try again in an hour.", "GitHub ogranicza zapytania z Twojej sieci. Spróbuj ponownie za godzinę."),
    ("There are no modpacks in this repository: it has neither a modpacks.json file nor releases with .zip or .mrpack files.", "W tym repozytorium nie ma paczek modów: brakuje pliku modpacks.json i wydań z plikami .zip lub .mrpack."),
    ("The modpacks.json file in this repository has no list of packs.", "Plik modpacks.json w tym repozytorium nie zawiera listy paczek."),
    ("This repository uses a newer list format. Update the launcher to use it.", "To repozytorium używa nowszego formatu listy. Zaktualizuj launcher, aby z niego korzystać."),
    ("This pack is no longer in the repository.", "Tej paczki nie ma już w repozytorium."),
    ("This version is no longer in the repository.", "Tej wersji nie ma już w repozytorium."),
    ("The mods of this pack come from CurseForge, which needs a free API key. Add it in Settings → Pack sources.", "Mody z tej paczki pochodzą z CurseForge, który wymaga darmowego klucza API. Dodaj go w Ustawieniach → Źródła paczek."),
    ("This file is not a CurseForge or Modrinth pack (it has neither manifest.json nor modrinth.index.json).", "Ten plik nie jest paczką CurseForge ani Modrinth (nie ma w nim manifest.json ani modrinth.index.json)."),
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
    ("Checking", "Sprawdzanie"),
    ("Downloading", "Pobieranie"),
    ("Uploading", "Wysyłanie"),
    ("Verifying", "Weryfikowanie"),
    ("The launcher is up to date.", "Launcher jest aktualny."),
    ("Microsoft returned an unexpected response.", "Microsoft zwrócił nieoczekiwaną odpowiedź."),
    ("Connect GitHub and the launcher creates a private repository for your worlds.", "Połącz GitHuba, a launcher założy prywatne repozytorium na Twoje światy."),
    ("Choose the java executable", "Wybierz plik java.exe"),
    ("Choose the new launcher folder", "Wybierz nowy folder launchera"),
    ("Account settings", "Ustawienia konta"),
    ("no loader", "bez loadera"),
    ("this one", "ten"),
    ("Update now", "Zaktualizuj"),
    ("Release", "Stabilna"),
    ("Beta", "Beta"),
    ("Alpha", "Alfa"),
    ("Search… (or paste a link)", "Szukaj… (lub wklej link)"),
    ("Vanilla", "Vanilla"),
    ("Changed on both computers – choose which version to keep", "Zmieniony na obu komputerach – wybierz, którą wersję zachować"),
    // installer and uninstaller
    ("Glass Launcher Setup", "Instalator Glass Launcher"),
    ("Install Glass Launcher", "Zainstaluj Glass Launcher"),
    ("The launcher is installed for your user account only – no administrator rights are needed.", "Launcher instaluje się tylko dla Twojego konta – uprawnienia administratora nie są potrzebne."),
    ("Update Glass Launcher", "Zaktualizuj Glass Launcher"),
    ("An older version is installed. The update replaces only the program file – your instances, worlds and settings stay untouched.", "Zainstalowana jest starsza wersja. Aktualizacja podmienia tylko plik programu – instancje, światy i ustawienia pozostają nietknięte."),
    ("Repair Glass Launcher", "Napraw Glass Launcher"),
    ("This version is already installed. Repair restores the program file, the shortcuts and the Windows registration. Your data stays untouched.", "Ta wersja jest już zainstalowana. Naprawa przywraca plik programu, skróty i wpisy w systemie Windows. Twoje dane pozostają nietknięte."),
    ("A newer version is installed", "Zainstalowana jest nowsza wersja"),
    ("The installed Glass Launcher is newer than this file. You can start it, or install this older version over it.", "Zainstalowany Glass Launcher jest nowszy niż ten plik. Możesz go uruchomić albo zainstalować w jego miejsce tę starszą wersję."),
    ("Install this older version", "Zainstaluj tę starszą wersję"),
    ("Start installed version", "Uruchom zainstalowaną wersję"),
    ("Update", "Aktualizuj"),
    ("Repair", "Napraw"),
    ("Installing…", "Instalowanie…"),
    ("Updating…", "Aktualizowanie…"),
    ("Repairing…", "Naprawianie…"),
    ("Uninstalling…", "Odinstalowywanie…"),
    ("Installed", "Zainstalowano"),
    ("Updated", "Zaktualizowano"),
    ("Repaired", "Naprawiono"),
    ("Install location", "Miejsce instalacji"),
    ("Installed in", "Zainstalowano w"),
    ("Change…", "Zmień…"),
    ("Choose the install folder", "Wybierz folder instalacji"),
    ("Desktop shortcut", "Skrót na pulpicie"),
    ("Start menu shortcut", "Skrót w menu Start"),
    ("Start Glass Launcher when finished", "Uruchom Glass Launcher po zakończeniu"),
    ("glass:// links will open the launcher, and it can be removed in Windows Settings → Apps.", "Linki glass:// będą otwierać launcher, a odinstalujesz go w Ustawieniach Windows → Aplikacje."),
    ("Glass Launcher is ready. You will find it in the Start menu.", "Glass Launcher jest gotowy. Znajdziesz go w menu Start."),
    ("Start Glass Launcher", "Uruchom Glass Launcher"),
    ("Uninstall Glass Launcher", "Odinstaluj Glass Launcher"),
    ("Uninstall", "Odinstaluj"),
    ("The program, its shortcuts and the glass:// links will be removed from this computer.", "Program, jego skróty i obsługa linków glass:// zostaną usunięte z tego komputera."),
    ("Also delete my worlds, instances and settings", "Usuń też moje światy, instancje i ustawienia"),
    ("Everything in the “data” folder will be deleted permanently. Worlds that are not in the cloud cannot be recovered.", "Cała zawartość folderu „data” zostanie trwale usunięta. Światów, których nie ma w chmurze, nie da się odzyskać."),
    ("The “data” folder stays where it is – a later installation in the same place will find it again.", "Folder „data” zostanie na swoim miejscu – późniejsza instalacja w tym samym miejscu znów go użyje."),
    ("Delete everything permanently", "Usuń wszystko na stałe"),
    ("Uninstalled", "Odinstalowano"),
    ("Glass Launcher was removed. Your worlds and settings are still in this folder:", "Glass Launcher został usunięty. Twoje światy i ustawienia nadal są w tym folderze:"),
    ("Glass Launcher was removed from this computer.", "Glass Launcher został usunięty z tego komputera."),
    ("Glass Launcher is running. Close it and try again.", "Glass Launcher jest uruchomiony. Zamknij go i spróbuj ponownie."),
    ("This link points to an instance that does not exist here.", "Ten link wskazuje instancję, której tu nie ma."),
    ("Details", "Szczegóły"),
    ("No group", "Bez grupy"),
    ("Hue", "Odcień"),
    ("Choose a version and loader", "Wybierz wersję i loader"),
    ("Let’s get playing", "Zaczynamy grę"),
    ("Pick a ready-made modpack from CurseForge or Modrinth, or build your own instance from scratch. The launcher downloads Minecraft, Java and everything else for you.", "Wybierz gotowy modpack z CurseForge lub Modrinth albo zbuduj własną instancję od zera. Launcher sam pobierze Minecrafta, Javę i całą resztę."),
    ("Worlds go to a PRIVATE repository on your account. The launcher refuses to work with a public repository. The token is stored only in the launcher folder (encrypted with your Windows account).", "Światy trafiają do PRYWATNEGO repozytorium na Twoim koncie. Launcher odmawia pracy z publicznym repozytorium. Token jest zapisany tylko w folderze launchera (zaszyfrowany Twoim kontem Windows)."),
    // 3.5
    ("Files", "Pliki"),
    ("Undo", "Cofnij"),
    ("Trash", "Kosz"),
    ("Restore", "Przywróć"),
    ("Delete permanently", "Usuń na stałe"),
    ("Delete permanently?", "Usunąć na stałe?"),
    ("Deleted instances stay here for 30 days with everything they had, worlds included. After that they are removed for good.", "Usunięte instancje leżą tu przez 30 dni ze wszystkim, co miały, także ze światami. Potem znikają na dobre."),
    ("The instance is back in your library.", "Instancja wróciła do biblioteki."),
    ("This instance is no longer in the trash.", "Tej instancji nie ma już w koszu."),
    ("Create desktop shortcut", "Utwórz skrót na pulpicie"),
    ("Desktop folder not found.", "Nie znaleziono folderu pulpitu."),
    ("Could not create the shortcut: the program file was not found.", "Nie udało się utworzyć skrótu: nie znaleziono pliku programu."),
    ("This shortcut points to an instance that does not exist here.", "Ten skrót prowadzi do instancji, której tu nie ma."),
    ("Files to download by hand", "Pliki do pobrania ręcznie"),
    ("Watching the Downloads folder…", "Obserwuję folder Pobrane…"),
    ("Done", "Gotowe"),
    ("Show files", "Pokaż pliki"),
    ("All files are in place.", "Wszystkie pliki są na miejscu."),
    ("the file was removed from CurseForge", "plik usunięto z CurseForge"),
    ("Everything is in order – no file needed repairing.", "Wszystko w porządku – żaden plik nie wymagał naprawy."),
    ("Some files have to be downloaded manually.", "Część plików trzeba pobrać ręcznie."),
    ("The game is still running", "Gra wciąż działa"),
    ("The launcher counts your play time, finds the cause when the game crashes and reminds you about unsent saves. If you close it now, this session is not counted. The game itself keeps running either way.", "Launcher liczy czas gry, szuka przyczyny, gdy gra się wysypie, i przypomina o niewysłanych zapisach. Jeśli teraz go zamkniesz, ta sesja nie zostanie policzona. Sama gra działa dalej tak czy inaczej."),
    ("Minimise", "Zminimalizuj"),
    ("Close anyway", "Zamknij mimo to"),
    ("Add files to an instance", "Dodaj pliki do instancji"),
    ("Starting straight into a world works from Minecraft 1.20 – pick the world in the game menu.", "Start prosto w świat działa od Minecrafta 1.20 – wybierz świat w menu gry."),
    ("Any Minecraft version", "Każda wersja Minecrafta"),
    ("Any loader", "Każdy loader"),
    ("Clear filters", "Wyczyść filtry"),
    ("Try a different phrase, other filters or the other source.", "Spróbuj innego hasła, innych filtrów albo drugiego źródła."),
    ("Adding to:", "Dodajesz do:"),
    ("Stop adding to this instance", "Przestań dodawać do tej instancji"),
    ("Back to the instance", "Wróć do instancji"),
    ("Installed", "Zainstalowane"),
    ("Copying files…", "Kopiowanie plików…"),
    ("Copying the world…", "Kopiowanie świata…"),
    ("Recognising mods…", "Rozpoznawanie modów…"),
    // 4.0
    ("Your own server for friends, and favourite servers with one-click join.", "Własny serwer dla znajomych i ulubione serwery, na które wchodzisz jednym kliknięciem."),
    ("Your own server", "Własny serwer"),
    ("Play together on your computer: the launcher sets up a server with the same mods as your instance. Friends in the same network just join.", "Grajcie razem na Twoim komputerze: launcher przygotuje serwer z tymi samymi modami co w Twojej instancji. Znajomi w tej samej sieci po prostu dołączają."),
    ("Runs on this computer. Closing the launcher saves the worlds and stops the servers.", "Działa na tym komputerze. Zamknięcie launchera zapisuje światy i zatrzymuje serwery."),
    ("Create a server", "Stwórz serwer"),
    ("Create a server from it…", "Stwórz z niej serwer…"),
    ("Creating a server", "Tworzenie serwera"),
    ("Creating…", "Tworzenie…"),
    ("Server settings", "Ustawienia serwera"),
    ("Server settings…", "Ustawienia serwera…"),
    ("Server name", "Nazwa serwera"),
    ("Same game and mods as", "Ta sama gra i mody co w"),
    ("World", "Świat"),
    ("A new world", "Nowy świat"),
    ("Copy of", "Kopia"),
    ("Difficulty", "Poziom trudności"),
    ("Peaceful", "Pokojowy"),
    ("Easy", "Łatwy"),
    ("Normal", "Normalny"),
    ("Hard", "Trudny"),
    ("Port", "Port"),
    ("Only bought copies of Minecraft", "Tylko kupione kopie Minecrafta"),
    ("Every player is checked by Microsoft, so nobody can pretend to be someone else.", "Microsoft sprawdza każdego gracza, więc nikt nie podszyje się pod kogoś innego."),
    ("Careful: without this check anyone who knows the address can enter under any nickname, also yours. Fine at home, not for a server open to the internet.", "Uwaga: bez tego każdy, kto zna adres, wejdzie pod dowolnym nickiem, także Twoim. W domu to wystarczy, ale nie na serwerze otwartym na internet."),
    ("Friends in the same network join with the address shown on the list. Windows may ask whether Java can use the network – allow private networks. For friends from outside you need to open the port on your router; the launcher does not do that by itself.", "Znajomi w tej samej sieci dołączają przez adres z listy. Windows może zapytać, czy Java może korzystać z sieci – zezwól dla sieci prywatnych. Dla znajomych spoza domu trzeba otworzyć port na routerze; launcher sam tego nie robi."),
    ("I accept the Minecraft EULA (Mojang requires it to run a server)", "Akceptuję umowę EULA Minecrafta (Mojang wymaga jej do serwera)"),
    ("Read the EULA", "Przeczytaj EULA"),
    ("To run a server you have to accept Minecraft's EULA.", "Aby uruchomić serwer, musisz zaakceptować umowę EULA Minecrafta."),
    ("The server is ready. Press Start.", "Serwer jest gotowy. Naciśnij Start."),
    ("Start", "Start"),
    ("Stop", "Zatrzymaj"),
    ("Send", "Wyślij"),
    ("running", "działa"),
    ("stopped", "zatrzymany"),
    ("starting…", "startuje…"),
    ("stopping…", "zatrzymuje się…"),
    ("The server is starting…", "Serwer startuje…"),
    ("Start the server to see what it does.", "Uruchom serwer, aby zobaczyć, co robi."),
    ("Command, e.g. op Nickname or say Hello", "Komenda, np. op Nick albo say Cześć"),
    ("Copy the address", "Kopiuj adres"),
    ("Address copied. It works in your home network.", "Adres skopiowany. Działa w Twojej sieci domowej."),
    ("Copy the world to the instance", "Skopiuj świat do instancji"),
    ("Open the server folder", "Otwórz folder serwera"),
    ("Delete the server…", "Usuń serwer…"),
    ("Delete forever", "Usuń na zawsze"),
    ("Its world and settings are deleted for good – this cannot be undone. If you want to keep the world, first use “Copy the world to the instance”.", "Jego świat i ustawienia zostaną usunięte na stałe – tego nie da się cofnąć. Jeśli chcesz zachować świat, najpierw użyj „Skopiuj świat do instancji”."),
    ("I understand that the world of this server will be gone", "Rozumiem, że świat z tego serwera przepadnie"),
    ("The server was deleted.", "Serwer usunięty."),
    ("Stop the server and close?", "Zatrzymać serwer i zamknąć?"),
    ("Your server is running. Closing the launcher saves its world and disconnects everyone who plays on it.", "Twój serwer działa. Zamknięcie launchera zapisze jego świat i rozłączy wszystkich, którzy na nim grają."),
    ("Stop and close", "Zatrzymaj i zamknij"),
    ("Stop the server first.", "Najpierw zatrzymaj serwer."),
    ("Stop your servers first.", "Najpierw zatrzymaj swoje serwery."),
    ("Server not found.", "Nie znaleziono serwera."),
    ("This server is already running.", "Ten serwer już działa."),
    ("This server is not running.", "Ten serwer nie działa."),
    ("This server has no world yet. Start it once.", "Ten serwer nie ma jeszcze świata. Uruchom go raz."),
    ("The instance of this server no longer exists.", "Instancja tego serwera już nie istnieje."),
    ("The port must be a number from 1024 to 65535.", "Port musi być liczbą od 1024 do 65535."),
    ("Servers for Quilt are not supported yet. Fabric, Forge, NeoForge and a server without mods work.", "Serwery dla Quilt nie są jeszcze obsługiwane. Działają Fabric, Forge, NeoForge i serwer bez modów."),
    ("Preparing the server…", "Przygotowywanie serwera…"),
    ("Downloading the server…", "Pobieranie serwera…"),
    ("Installing the server (this may take a few minutes)…", "Instalowanie serwera (może potrwać kilka minut)…"),
    ("Choosing mods for the server…", "Wybieranie modów dla serwera…"),
    ("The installer finished, but the server was not found.", "Instalator zakończył pracę, ale nie znaleziono serwera."),
    ("Fabric did not say which server to download.", "Fabric nie podał, który serwer pobrać."),
    ("Share with friends", "Udostępnij znajomym"),
    ("Share with friends…", "Udostępnij znajomym…"),
    ("Friends get a link. Their launcher shows what is in the pack and downloads the same mods straight from Modrinth and CurseForge. When you change something later, they can update with one click.", "Znajomi dostają link. Ich launcher pokazuje, co jest w paczce, i pobiera te same mody prosto z Modrinth i CurseForge. Gdy później coś zmienisz, zaktualizują się jednym kliknięciem."),
    ("The list of mods is kept on your own GitHub account, so there is nothing to pay for and nobody in between. Connect GitHub first – it takes a minute.", "Lista modów leży na Twoim koncie GitHub, więc nic nie płacisz i nie ma pośredników. Najpierw połącz GitHub – to minuta."),
    ("Connect GitHub", "Połącz GitHub"),
    ("Link for friends", "Link dla znajomych"),
    ("A friend pastes the link in the launcher: Library → Import. In a browser the link also works.", "Znajomy wkleja link w launcherze: Biblioteka → Import. Link działa też w przeglądarce."),
    ("What is new? (optional, friends will see it)", "Co nowego? (opcjonalnie, znajomi to zobaczą)"),
    ("A few words about the pack (optional, friends will see it)", "Kilka słów o paczce (opcjonalnie, znajomi to zobaczą)"),
    ("Include mod settings (the config folder)", "Dołącz ustawienia modów (folder config)"),
    ("Careful: some mods keep passwords or private server addresses in their settings, and everyone with the link can read them.", "Uwaga: niektóre mody trzymają w ustawieniach hasła albo prywatne adresy serwerów, a każdy z linkiem może je przeczytać."),
    ("The list is public: the name of the pack, its mods and your GitHub name are visible to anyone. Worlds, screenshots and your nickname are never sent.", "Lista jest publiczna: nazwę paczki, jej mody i Twoją nazwę na GitHubie może zobaczyć każdy. Światy, zrzuty ekranu i Twój nick nigdy nie są wysyłane."),
    ("Create a link", "Utwórz link"),
    ("Send changes to friends", "Wyślij zmiany znajomym"),
    ("Sharing…", "Udostępnianie…"),
    ("Stop sharing", "Przestań udostępniać"),
    ("Link copied.", "Link skopiowany."),
    ("The pack is shared.", "Paczka jest udostępniona."),
    ("The pack is no longer shared. Friends keep what they have.", "Paczka nie jest już udostępniana. Znajomi zachowują to, co mają."),
    ("Uploading the pack…", "Wysyłanie paczki…"),
    ("Link from a friend, e.g. glass://pack/name/pack", "Link od znajomego, np. glass://pack/nazwa/paczka"),
    ("Show pack", "Pokaż paczkę"),
    ("Pack from a friend", "Paczka od znajomego"),
    ("Looking at the pack…", "Sprawdzanie paczki…"),
    ("You already have this pack. Installing it again makes a second, separate copy.", "Masz już tę paczkę. Ponowna instalacja utworzy drugą, osobną kopię."),
    ("Open the one I have", "Otwórz tę, którą mam"),
    ("Open", "Otwórz"),
    ("Install only packs from people you trust: a mod is a program with full access to your computer. The files come only from Modrinth and CurseForge, and each one is checked.", "Instaluj paczki tylko od osób, którym ufasz: mod to program z pełnym dostępem do komputera. Pliki pochodzą wyłącznie z Modrinth i CurseForge, a każdy jest sprawdzany."),
    ("You will see what changes first. Your worlds, settings and own mods stay, and a snapshot is taken before updating.", "Najpierw zobaczysz, co się zmieni. Twoje światy, ustawienia i własne mody zostają, a przed aktualizacją powstaje migawka."),
    ("New", "Nowe"),
    ("Newer versions", "Nowsze wersje"),
    ("Going away", "Znikną"),
    ("Not now", "Nie teraz"),
    ("The mods stay the same, only settings or versions of the game change.", "Mody zostają te same, zmieniają się tylko ustawienia albo wersja gry."),
    ("A snapshot is taken first, so you can always go back.", "Najpierw powstaje migawka, więc zawsze możesz wrócić."),
    ("The pack is up to date with your friend’s.", "Paczka jest już taka jak u znajomego."),
    ("Before an update from a friend", "Przed aktualizacją od znajomego"),
    ("Before performance mods", "Przed modami na wydajność"),
    ("This is not a link to a shared pack.", "To nie jest link do udostępnionej paczki."),
    ("This is not a pack shared from Glass Launcher.", "To nie jest paczka udostępniona z Glass Launcher."),
    ("This pack was shared from a newer launcher. Update Glass Launcher and try again.", "Tę paczkę udostępniono z nowszego launchera. Zaktualizuj Glass Launcher i spróbuj ponownie."),
    ("This pack was not found. Its author may have stopped sharing it, or there is a typo in the link.", "Nie znaleziono tej paczki. Autor mógł przestać ją udostępniać albo w linku jest literówka."),
    ("This pack has too many files to share.", "Ta paczka ma za dużo plików, aby ją udostępnić."),
    ("This instance does not come from a shared pack.", "Ta instancja nie pochodzi z udostępnionej paczki."),
    ("The settings in this shared pack are damaged.", "Ustawienia w tej udostępnionej paczce są uszkodzone."),
    ("The settings of the mods in this pack are too big to share. Share the pack without them.", "Ustawienia modów w tej paczce są za duże, aby je udostępnić. Udostępnij paczkę bez nich."),
    ("Connect your GitHub account first (Saves → Connect). The pack is kept on your own account.", "Najpierw połącz konto GitHub (Zapisy → Połącz). Paczka leży na Twoim własnym koncie."),
    ("GitHub did not allow this. The token may only have access to the saves repository – disconnect GitHub in Saves and sign in again with the button.", "GitHub na to nie pozwolił. Token może mieć dostęp tylko do repozytorium zapisów – odłącz GitHub w Zapisach i zaloguj się ponownie przyciskiem."),
    ("Your GitHub repository “glass-packs” is private, so friends could not see the pack. Make it public on GitHub and try again.", "Twoje repozytorium „glass-packs” na GitHubie jest prywatne, więc znajomi nie zobaczyliby paczki. Zmień je na publiczne na GitHubie i spróbuj ponownie."),
    ("More FPS", "Więcej FPS"),
    ("More FPS…", "Więcej FPS…"),
    ("Well-known mods that make the game run smoother without changing how it plays. You can also use them when playing on servers, and remove them at any time.", "Znane mody, dzięki którym gra działa płynniej, a rozgrywka się nie zmienia. Możesz ich używać też na serwerach i usunąć je w każdej chwili."),
    ("Checking what fits your version of the game…", "Sprawdzanie, co pasuje do Twojej wersji gry…"),
    ("Draws the world much faster", "Dużo szybciej rysuje świat"),
    ("Faster game logic (animals, blocks, chunks)", "Szybsza logika gry (zwierzęta, bloki, chunki)"),
    ("Uses less memory", "Zużywa mniej pamięci"),
    ("Does not draw what you cannot see", "Nie rysuje tego, czego nie widać"),
    ("Faster interface, text and particles", "Szybszy interfejs, tekst i cząsteczki"),
    ("Quicker start and less memory", "Szybszy start i mniej pamięci"),
    ("installed", "zainstalowany"),
    ("no version for this game", "brak wersji dla tej gry"),
    ("Add selected", "Dodaj wybrane"),
    ("Choose at least one mod.", "Wybierz przynajmniej jeden mod."),
    ("Everything is already in this instance.", "Wszystko już jest w tej instancji."),
    ("Performance mods need a mod loader. Choose “Change Minecraft or loader version…” in the menu of this instance and add Fabric – your worlds stay.", "Mody na wydajność potrzebują loadera. Wybierz „Zmień wersję Minecrafta lub loadera…” w menu tej instancji i dodaj Fabric – światy zostają."),
    ("Add the missing mod", "Dodaj brakujący mod"),
    ("Add the missing mods", "Dodaj brakujące mody"),
    ("Go back to the last snapshot", "Wróć do ostatniej migawki"),
    ("Copy report", "Kopiuj raport"),
    ("Report copied. Your names, folders and addresses were removed from it.", "Raport skopiowany. Usunięto z niego Twoje nazwy, foldery i adresy."),
    // 3.7
    ("Choose a file (a Glass export .zip, .mrpack, a CurseForge pack .zip) or an instance folder of another launcher – or simply drag it onto the launcher window. Instances found automatically (CurseForge App, Modrinth App, Prism, MultiMC, GDLauncher, .minecraft) appear below. They are copied, the originals stay untouched.", "Wybierz plik (eksport Glass .zip, .mrpack, paczkę CurseForge .zip) albo folder instancji z innego launchera – lub po prostu przeciągnij go na okno. Poniżej są instancje znalezione automatycznie (CurseForge App, Modrinth App, Prism, MultiMC, GDLauncher, .minecraft). Launcher je kopiuje, oryginały zostają nietknięte."),
    ("Account", "Konto"),
    ("Memory", "Pamięć"),
    ("First pack", "Pierwsza paczka"),
    ("Import and continue", "Importuj i dalej"),
    ("Install and finish", "Zainstaluj i zakończ"),
    ("Finish", "Zakończ"),
    ("Next", "Dalej"),
    ("Back", "Wstecz"),
    ("Skip all", "Pomiń wszystko"),
    ("Welcome!", "Witaj!"),
    ("A few short questions and you can play. Everything can be changed later in Settings.", "Kilka krótkich pytań i możesz grać. Wszystko zmienisz później w Ustawieniach."),
    ("or play offline (single-player) under a nick:", "albo graj offline (jeden gracz) pod nickiem:"),
    ("Nick (3–16 characters)", "Nick (3–16 znaków)"),
    ("Memory for the game", "Pamięć dla gry"),
    ("The launcher has already chosen a good value for this computer. Too much is as bad as too little: the system needs memory as well.", "Launcher wybrał już dobrą wartość dla tego komputera. Za dużo jest tak samo złe jak za mało: system też potrzebuje pamięci."),
    ("Bring your worlds and mods", "Zabierz swoje światy i mody"),
    ("Instances found in other launchers. They are copied – the originals stay where they are and keep working.", "Instancje znalezione w innych launcherach. Zostaną skopiowane – oryginały zostają na miejscu i dalej działają."),
    ("Nothing to import", "Nie ma czego importować"),
    ("No other launcher was found on this computer. You can also import later from the Library.", "Na tym komputerze nie ma innego launchera. Importować możesz też później z Biblioteki."),
    ("What would you like to play?", "W co chcesz zagrać?"),
    ("Three packs that are good to start with. Thousands more wait in Discover.", "Trzy paczki dobre na początek. Tysiące kolejnych czekają w Odkrywaj."),
    ("The recommended packs could not be loaded. You will find them in Discover when the connection is back.", "Nie udało się wczytać polecanych paczek. Znajdziesz je w Odkrywaj, gdy wróci połączenie."),
    ("Ordinary Minecraft, but faster and prettier. Works on weak computers too.", "Zwykły Minecraft, tylko szybszy i ładniejszy. Działa też na słabych komputerach."),
    ("Minecraft with Pokémon: catch, train and battle.", "Minecraft z Pokémonami: łap, trenuj i walcz."),
    ("A big RPG adventure: bosses, classes, magic and a story. Needs a strong computer.", "Wielka przygoda RPG: bossowie, klasy, magia i fabuła. Wymaga mocnego komputera."),
    ("Reading the instance…", "Czytanie instancji…"),
    ("Copying files…", "Kopiowanie plików…"),
    ("Could not tell which Minecraft version this is. Start the instance once in the Modrinth App and try again.", "Nie wiadomo, jaka to wersja Minecrafta. Uruchom tę instancję raz w Modrinth App i spróbuj ponownie."),
    ("Microsoft accounts", "Konta Microsoft"),
    ("Click to switch", "Kliknij, aby przełączyć"),
    ("Add another account", "Dodaj kolejne konto"),
    ("Skin and cape", "Skórka i peleryna"),
    ("Changes the look of your Microsoft account everywhere you play.", "Zmienia wygląd twojego konta Microsoft wszędzie, gdzie grasz."),
    ("Show my skin", "Pokaż moją skórkę"),
    ("Arms", "Ręce"),
    ("Classic", "Zwykłe"),
    ("Slim", "Wąskie"),
    ("Upload a skin…", "Wgraj skórkę…"),
    ("Choose a skin (.png)", "Wybierz skórkę (.png)"),
    ("No cape", "Bez peleryny"),
    ("This is not a Minecraft skin. It must be a PNG picture of 64×64 (or 64×32) pixels.", "To nie jest skórka Minecrafta. Musi to być obrazek PNG 64×64 (lub 64×32) pikseli."),
    ("Minecraft limits how often the skin can be changed. Try again in a few minutes.", "Minecraft ogranicza, jak często można zmieniać skórkę. Spróbuj za kilka minut."),
    ("Minecraft rejected this skin file.", "Minecraft odrzucił ten plik skórki."),
    ("Shared game settings", "Wspólne ustawienia gry"),
    ("Keys, volume, field of view, mouse and language. Set them once in the game, take them from that instance, and every new one starts with them.", "Klawisze, głośność, pole widzenia, mysz i język. Ustaw je raz w grze, pobierz z tej instancji, a każda nowa zacznie z nimi."),
    ("First install or create an instance.", "Najpierw zainstaluj lub utwórz instancję."),
    ("Take settings from it", "Pobierz z niej ustawienia"),
    ("Give it my settings", "Daj jej moje ustawienia"),
    ("Use in new instances", "Używaj w nowych instancjach"),
    ("In a modpack only your habits (keys, sound, mouse, language) replace the settings of the pack.", "W paczce modów tylko twoje przyzwyczajenia (klawisze, dźwięk, mysz, język) zastępują jej ustawienia."),
    ("The instance has your game settings now.", "Instancja ma teraz twoje ustawienia gry."),
    ("This instance has no game settings yet. Start it once and set everything in the game.", "Ta instancja nie ma jeszcze ustawień gry. Uruchom ją raz i ustaw wszystko w grze."),
    ("First choose the instance to take the settings from.", "Najpierw wybierz instancję, z której pobrać ustawienia."),
    // 3.6
    ("Worlds", "Światy"),
    ("Loading worlds…", "Wczytywanie światów…"),
    ("No worlds yet", "Nie ma jeszcze światów"),
    ("Create a world in the game and it will show up here – with copies, history and one-click play.", "Utwórz świat w grze, a pojawi się tutaj – z kopiami, historią i startem jednym kliknięciem."),
    ("Deleted worlds", "Usunięte światy"),
    ("Starts the game straight in this world (Minecraft 1.20 and newer)", "Uruchamia grę od razu w tym świecie (Minecraft 1.20 i nowsze)"),
    ("Survival", "Przetrwanie"),
    ("Creative", "Kreatywny"),
    ("Adventure", "Przygodowy"),
    ("Spectator", "Obserwator"),
    ("Hardcore", "Hardcore"),
    ("Copies and history…", "Kopie i historia…"),
    ("Save a copy now", "Zapisz kopię teraz"),
    ("Copy or move to another instance…", "Kopiuj lub przenieś do innej instancji…"),
    ("Add a data pack…", "Dodaj paczkę danych…"),
    ("Open world folder", "Otwórz folder świata"),
    ("Delete world…", "Usuń świat…"),
    ("Delete this world?", "Usunąć ten świat?"),
    ("Restore this world?", "Przywrócić ten świat?"),
    ("The launcher copies worlds by itself before a modpack update, a version change and every restore. Restoring always copies the current state first, so nothing is lost.", "Launcher sam kopiuje światy przed aktualizacją paczki, zmianą wersji i każdym przywróceniem. Przywracanie najpierw kopiuje obecny stan, więc nic nie ginie."),
    ("On this computer", "Na tym komputerze"),
    ("In the cloud (GitHub)", "W chmurze (GitHub)"),
    ("No copies yet.", "Nie ma jeszcze kopii."),
    ("Delete this copy", "Usuń tę kopię"),
    ("Target instance", "Instancja docelowa"),
    ("Move instead of copying", "Przenieś zamiast kopiować"),
    ("Move", "Przenieś"),
    ("Copy", "Kopiuj"),
    ("A copy of the world is saved.", "Kopia świata zapisana."),
    ("The world is back in the chosen state. The previous one is among the copies.", "Świat wrócił do wybranego stanu. Poprzedni jest wśród kopii."),
    ("The world was deleted. A copy is kept – you can restore it below.", "Świat usunięty. Kopia została – możesz ją przywrócić poniżej."),
    ("The world is in its new place.", "Świat jest w nowym miejscu."),
    ("Data pack added. It starts working the next time you open the world.", "Paczka danych dodana. Zacznie działać przy następnym otwarciu świata."),
    ("This file is not a data pack (it has no pack.mcmeta with a data folder).", "Ten plik nie jest paczką danych (nie ma pack.mcmeta z folderem data)."),
    ("Choose a data pack (.zip)", "Wybierz paczkę danych (.zip)"),
    ("This world copy no longer exists.", "Tej kopii świata już nie ma."),
    ("This copy is damaged (it has no level.dat). The world was not changed.", "Ta kopia jest uszkodzona (nie ma level.dat). Świat nie został zmieniony."),
    ("Manual copy", "Kopia ręczna"),
    ("Before restoring", "Przed przywróceniem"),
    ("Before deleting", "Przed usunięciem"),
    ("Before downloading from the cloud", "Przed pobraniem z chmury"),
    ("Restoring the world…", "Przywracanie świata…"),
    ("Change Minecraft or loader version…", "Zmień wersję Minecrafta lub loadera…"),
    ("Change version", "Zmień wersję"),
    ("First the launcher checks which mods support the version you choose. Nothing changes until you confirm the list.", "Najpierw launcher sprawdza, które mody obsługują wybraną wersję. Nic się nie zmieni, dopóki nie zatwierdzisz listy."),
    ("Check mods", "Sprawdź mody"),
    ("Choose a Minecraft version.", "Wybierz wersję Minecrafta."),
    ("Checking which mods support the new version…", "Sprawdzanie, które mody obsługują nową wersję…"),
    ("There is no version for the new Minecraft or loader", "Brak wersji dla nowego Minecrafta lub loadera"),
    ("The launcher cannot check these (added by hand)", "Tych launcher nie umie sprawdzić (dodane ręcznie)"),
    ("Will be updated", "Zostaną zaktualizowane"),
    ("Switch off mods that have no version (otherwise the game will probably not start)", "Wyłącz mody bez wersji (inaczej gra raczej nie wystartuje)"),
    ("A snapshot and copies of all worlds are made first. A world opened in a newer Minecraft cannot go back to an older one – then you restore its copy from the Worlds tab.", "Najpierw powstaje migawka i kopie wszystkich światów. Świat otwarty w nowszym Minecrafcie nie cofnie się do starszego – wtedy przywracasz jego kopię z karty Światy."),
    ("Which save do you want to play?", "Na którym zapisie chcesz grać?"),
    ("These worlds changed both on this computer and in the cloud since the last sync. Whatever you choose, the other version is not lost: it stays among the copies or in the cloud history.", "Te światy zmieniły się i na tym komputerze, i w chmurze od ostatniej synchronizacji. Cokolwiek wybierzesz, druga wersja nie zginie: zostaje wśród kopii albo w historii chmury."),
    ("this computer", "ten komputer"),
    ("cloud", "chmura"),
    ("From the cloud", "Z chmury"),
    ("From this computer", "Z tego komputera"),
    ("Do not play", "Nie graj"),
    ("Automatic cloud", "Automatyczna chmura"),
    ("Before a game the launcher downloads newer worlds, after it uploads the changes. When a world changed on both sides, it asks. Worlds over 1.5 GB and changes over 300 MB wait for you.", "Przed grą launcher pobiera nowsze światy, a po niej wysyła zmiany. Gdy świat zmienił się po obu stronach, pyta. Światy ponad 1,5 GB i zmiany ponad 300 MB czekają na ciebie."),
    ("Checking the cloud…", "Sprawdzanie chmury…"),
    ("The cloud could not be checked – playing with the saves from this computer.", "Nie udało się sprawdzić chmury – grasz na zapisach z tego komputera."),
    ("The saves could not be uploaded to the cloud. They are safe on this computer – try again in Saves.", "Nie udało się wysłać zapisów do chmury. Są bezpieczne na tym komputerze – spróbuj ponownie w Zapisach."),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_shared_pattern_compiles_and_contains_its_text() {
        assert!(shared().len() > 140);
        for p in shared() {
            assert!(Regex::new(&p.re).is_ok(), "bad pattern: {}", p.re);
        }
    }

    #[test]
    fn dynamic_texts_are_translated() {
        let t = |s: &str| lookup(s, 0).unwrap_or_else(|| s.to_string());
        assert_eq!(t("by jellysquid"), "autor: jellysquid");
        assert_eq!(t("20,3 mln downloads"), "20,3 mln pobrań");
        assert_eq!(t("1,204 downloads"), "1,204 pobrań");
        assert_eq!(t(" · 27 h 13 min played in total"), " · łącznie 27 h 13 min gry");
        assert_eq!(t("Installed: 3.3.4 · This file: 3.4.0"), "Zainstalowano: 3.3.4 · Ten plik: 3.4.0");
        assert_eq!(t("“Sodium” is already installed in this version."), "„Sodium” jest już w tej instancji, w tej samej wersji.");
        assert_eq!(t("A new version of “Thermosphere” is available: Thermosphere 1.2."), "Jest nowa wersja paczki „Thermosphere”: Thermosphere 1.2.");
        assert_eq!(t("New versions are waiting for 3 modpacks."), "3 paczki mają nową wersję.");
        assert_eq!(t("New versions are waiting for 5 modpacks."), "5 paczek ma nową wersję.");
        assert_eq!(t("Now installed: [1.21.4] Fabric API"), "Teraz zainstalowane: [1.21.4] Fabric API");
        assert_eq!(t("3 lines"), "3 linie");
        assert_eq!(t("5 mods, disabled: 2"), "5 modów, wyłączone: 2");
        assert_eq!(t("3 instances ready to play."), "3 instancje gotowe do gry.");
        assert_eq!(t("22 files · 4.0 MB"), "22 pliki · 4.0 MB");
        assert_eq!(t("Sodium"), "Sodium");
    }
}
