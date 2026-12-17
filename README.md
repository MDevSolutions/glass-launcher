<div align="center">

# 🧊 Glass Launcher

**Przenośny launcher Minecrafta w szklanym stylu.** Paczki CurseForge i Modrinth, własne instancje, synchronizacja światów przez prywatne repo GitHub. Bez instalatora, bez praw administratora, wszystko w jednym folderze.

[![Release](https://img.shields.io/github/v/release/MDevSolutions/glass-launcher?style=for-the-badge&color=7c5cff)](https://github.com/MDevSolutions/glass-launcher/releases/latest)
[![Pobrania](https://img.shields.io/github/downloads/MDevSolutions/glass-launcher/total?style=for-the-badge&color=4de3d0)](https://github.com/MDevSolutions/glass-launcher/releases)
[![CI](https://img.shields.io/github/actions/workflow/status/MDevSolutions/glass-launcher/ci.yml?branch=main&style=for-the-badge&label=CI)](https://github.com/MDevSolutions/glass-launcher/actions/workflows/ci.yml)
![Rust](https://img.shields.io/badge/Rust-2021-orange?style=for-the-badge&logo=rust)
![Windows](https://img.shields.io/badge/Windows-10%2F11%20x64-0078d4?style=for-the-badge&logo=windows)
[![Licencja](https://img.shields.io/badge/licencja-MIT-lightgrey?style=for-the-badge)](LICENSE)

[**⬇ Pobierz najnowszą wersję**](https://github.com/MDevSolutions/glass-launcher/releases/latest) · [Funkcje](#-funkcje) · [Bezpieczeństwo](#-bezpieczeństwo) · [Build](#-budowanie-ze-źródeł) · [English](#english)

<img src="docs/screenshots/h01-biblioteka-grupy.png" alt="Biblioteka instancji" width="860">

</div>

## 🚀 Szybki start

1. Pobierz **`GlassLauncher-win-x64.zip`** z [najnowszego wydania](https://github.com/MDevSolutions/glass-launcher/releases/latest) i rozpakuj **cały folder** (np. na Pulpit albo pendrive).
2. Uruchom `GlassLauncher.exe` (plik `WebView2Loader.dll` musi leżeć obok).
3. Wybierz **Odkrywaj**, znajdź paczkę, kliknij **Zainstaluj**. Launcher sam pobierze Javę, Minecrafta, loader i mody.

**Wymagania:** Windows 10/11 64-bit i Microsoft Edge WebView2 Runtime (jest w Windows 11 i nowszych Windows 10). Modrinth działa od razu; do przeglądania CurseForge potrzebny jest darmowy klucz API (Ustawienia → Źródła paczek).

> Nic nie jest zapisywane w `AppData`, rejestrze ani Menu Start. Wszystko trafia do folderu `data/` obok programu, więc cały launcher możesz skopiować na inny komputer.

## ✨ Funkcje

| | |
|---|---|
| 📦 **Paczki** | CurseForge i Modrinth (`.mrpack`), wybór wersji, weryfikacja plików przed każdym startem, aktualizacje paczek z migawką „na wszelki wypadek". |
| 🧩 **Mody** | Dodawanie pojedynczych modów, shaderów i zasobów z automatycznymi zależnościami, zaznaczanie wielu naraz, changelogi, aktualizacje. |
| 🛠 **Własne instancje** | Pusta instancja z wybraną wersją MC i loaderem (Vanilla / Fabric / Quilt / Forge / NeoForge). |
| ☁️ **Zapisy w chmurze** | Dwukierunkowa synchronizacja światów przez **prywatne** repo GitHub, z wykrywaniem konfliktów i kopiami zapasowymi. |
| ⬇ **Pobieranie** | Pasek postępu z **prędkością pobierania (MB/s)**, ilością pobranych danych, ponawianiem i anulowaniem. |
| 🔄 **Aktualizator** | Launcher sam sprawdza wydania w GitHub, weryfikuje SHA-256 i podmienia tylko pliki programu. Dane zostają nietknięte. |
| 🧰 **Dla graczy** | Opcje uruchamiania (rozdzielczość, własna Java, zmienne), profil JVM, diagnoza crashy, rekomendacja RAM, ulubione serwery, czas gry, galeria zrzutów, kolejka zadań. |
| 🌍 **Język i dostępność** | Interfejs PL / EN, wysoki kontrast, nawigacja klawiaturą, redukcja animacji. |

<table>
<tr>
<td><img src="docs/screenshots/f08-zapisy.png" alt="Zapisy w chmurze"><br><sub>Synchronizacja światów</sub></td>
<td><img src="docs/screenshots/f11-gra-przygotowanie.png" alt="Przygotowanie gry"><br><sub>Przygotowanie gry i postęp</sub></td>
</tr>
<tr>
<td><img src="docs/screenshots/i04-pasek-predkosc.png" alt="Prędkość pobierania"><br><sub>Prędkość pobierania na pasku zadań</sub></td>
<td><img src="docs/screenshots/i02-okno-aktualizacji.png" alt="Aktualizacja launchera"><br><sub>Aktualizacja launchera z opisem zmian</sub></td>
</tr>
<tr>
<td><img src="docs/screenshots/g05-migawki.png" alt="Migawki"><br><sub>Migawki instancji</sub></td>
<td><img src="docs/screenshots/g10-crash.png" alt="Diagnoza crasha"><br><sub>Diagnoza crasha</sub></td>
</tr>
</table>

## 🔐 Bezpieczeństwo

- **Repo z zapisami musi być prywatne.** Launcher odmawia pracy z publicznym repo przy każdej operacji i proponuje je uprywatnić.
- **Nigdy nie tracisz zapisów:** przed nadpisaniem lokalnych światów powstaje kopia zapasowa, nie ma force-pusha, a błąd w trakcie cofa zmiany.
- **Token GitHub** jest szyfrowany DPAPI (przypisany do konta Windows), nigdy nie trafia do logów ani do interfejsu.
- **Cały ruch sieciowy** (CurseForge, Modrinth, GitHub, Mojang) idzie przez silnik Chromium (WebView2), więc działa tam, gdzie działa przeglądarka: proxy, certyfikaty firmowe, filtry.
- **Zawartość z zewnątrz jest niezaufana:** ścieżki z paczek są walidowane (path traversal), a eksportowane i importowane instancje nie przenoszą własnej Javy, zmiennych środowiska ani poleceń przed/po grze.
- **Aktualizator** pobiera wyłącznie z wydań tego repozytorium, wymaga zgodnej sumy SHA-256, sprawdza nagłówek pliku wykonywalnego i w razie błędu wraca do poprzedniej wersji.

> Launcher nie jest podpisany certyfikatem, więc Windows SmartScreen może przy pierwszym uruchomieniu zapytać o zgodę („Więcej informacji → Uruchom mimo to").

## 🔄 Wydania i autoaktualizacja

Każdy push do `main` z **nową wersją w `Cargo.toml`** uruchamia workflow [Release](.github/workflows/release.yml): buduje program, tworzy tag `vX.Y.Z` i publikuje wydanie z plikami `GlassLauncher-win-x64.zip` oraz `.sha256`. Zwykłe commity bez podbicia wersji niczego nie publikują.

Uruchomiony launcher pyta raz po starcie o najnowsze wydanie (można to wyłączyć w Ustawienia → Dane i diagnostyka → O launcherze) i proponuje aktualizację. Nic nie jest instalowane bez Twojej zgody.

## 🛠 Budowanie ze źródeł

```bash
# testy (Linux/macOS/Windows; na Linuksie potrzebne libwebkit2gtk-4.1-dev i libgtk-3-dev)
cargo test

# build Windows x64 (np. z Linuksa)
sudo apt install mingw-w64
rustup target add x86_64-pc-windows-gnu
cargo build --release --target x86_64-pc-windows-gnu
```

Wynik: `target/x86_64-pc-windows-gnu/release/GlassLauncher.exe`. Plik `WebView2Loader.dll` powstaje podczas budowania w `target/.../build/webview2-com-sys-*/out/x64/`. Pełną paczkę składa workflow [Release](.github/workflows/release.yml).

**Struktura:** `src/` (Rust: sieć, instalacja, loadery, synchronizacja, aktualizator), `ui/` (interfejs HTML/CSS/JS osadzony w programie), `tests/` (testy integracyjne z lokalnymi serwerami zamiast prawdziwej sieci).

## English

**Glass Launcher** is a portable Minecraft launcher written in Rust with a glassmorphism UI (WebView2). It installs CurseForge and Modrinth modpacks (Java, Minecraft and loaders included), manages custom instances and individual mods, syncs worlds across PCs through a **private** GitHub repository, shows download speed, and updates itself from GitHub Releases (SHA-256 verified, data folder untouched). No installer, no admin rights: everything lives in the `data/` folder next to the executable. The interface is available in Polish and English (Settings → Game). Download the latest `GlassLauncher-win-x64.zip` from [Releases](https://github.com/MDevSolutions/glass-launcher/releases/latest).

## 📄 Licencja

[MIT](LICENSE) © MDevSolutions. Minecraft jest znakiem towarowym Mojang AB / Microsoft; projekt nie jest z nimi powiązany.
