<div align="center">

# 🧊 Glass Launcher

**A Minecraft launcher with a glassmorphism UI, written in Rust from the window to the network.** CurseForge and Modrinth modpacks, custom instances, world sync through a private GitHub repository. Installs without admin rights, or runs from a USB stick as the Pocket edition.

[![Release](https://img.shields.io/github/v/release/MDevSolutions/glass-launcher?style=for-the-badge&color=7c5cff)](https://github.com/MDevSolutions/glass-launcher/releases/latest)
[![Downloads](https://img.shields.io/github/downloads/MDevSolutions/glass-launcher/total?style=for-the-badge&color=4de3d0)](https://github.com/MDevSolutions/glass-launcher/releases)
[![CI](https://img.shields.io/github/actions/workflow/status/MDevSolutions/glass-launcher/ci.yml?branch=main&style=for-the-badge&label=CI)](https://github.com/MDevSolutions/glass-launcher/actions/workflows/ci.yml)
![Rust](https://img.shields.io/badge/Rust-2021-orange?style=for-the-badge&logo=rust)
![Windows](https://img.shields.io/badge/Windows-10%2F11%20x64-0078d4?style=for-the-badge&logo=windows)
![Linux](https://img.shields.io/badge/Linux-x64%20(experimental)-fcc624?style=for-the-badge&logo=linux&logoColor=black)
![macOS](https://img.shields.io/badge/macOS-Apple%20Silicon%20%26%20Intel%20(experimental)-999999?style=for-the-badge&logo=apple)
[![License](https://img.shields.io/badge/license-MIT-lightgrey?style=for-the-badge)](LICENSE)

[**⬇ Download the latest version**](https://github.com/MDevSolutions/glass-launcher/releases/latest) · [Features](#-features) · [Security](#-security) · [Building](#-building-from-source)

<img src="docs/screenshots/library.png" alt="Instance library" width="860">

</div>

## 🚀 Quick start

| Edition | File | For whom |
|---|---|---|
| **Standard** | `GlassLauncher-Setup.exe` | Normal use. Real installer and uninstaller, shortcuts, `glass://` links. 100% native Rust: no Chromium, no WebView2, no web page inside. |
| **Pocket** | `GlassLauncher-Pocket.exe` | USB stick or a computer where nothing may be installed. Runs where it lies, keeps `data/` next to itself, writes nothing to Windows. Its requests go through WebView2, which helps behind strict filters and corporate proxies. |

1. Download **`GlassLauncher-Setup.exe`** from the [latest release](https://github.com/MDevSolutions/glass-launcher/releases/latest) and run it.
2. The setup window appears:
   - **not installed yet** → *Install* (default folder `%LOCALAPPDATA%\GlassLauncher`, changeable),
   - **an older version is installed** → *Update*,
   - **the same version is installed** → *Repair*.

   Setup creates the folder, copies the launcher, creates the shortcuts you choose (desktop, Start menu), registers `glass://` links and adds the launcher to Windows Settings → Apps, where it can be uninstalled. Your data (`data/` inside the install folder) is never touched by update or repair, and uninstalling keeps it unless you tick the box. To move over from a portable copy, choose its folder as the install folder.
3. Open **Discover**, pick a modpack, press **Install**. The launcher downloads Java, Minecraft, the loader and the mods by itself.

<p align="center"><img src="docs/screenshots/installer.png" alt="Setup window" width="360"></p>

**Linux and macOS (experimental):** download `GlassLauncher-linux-x86_64.tar.gz` or `GlassLauncher-macos-arm64.tar.gz` / `GlassLauncher-macos-x86_64.tar.gz` from the release, extract it and run `./GlassLauncher`. There is no installer: the launcher keeps its `data/` folder next to the binary, so put it in its own folder. On macOS the file is not notarized: run `xattr -cr GlassLauncher` once. These builds are tested in CI and under a virtual display only; the Windows build is the one that gets real-world use. The launcher self-updates on all three systems.

**Requirements (Windows):** Windows 10/11 64-bit. Only the Pocket edition also needs the Microsoft Edge WebView2 Runtime (shipped with Windows 11 and recent Windows 10). Modrinth works immediately; browsing CurseForge needs a free API key (Settings → Pack sources).

### `glass://` links

The Standard edition opens from links such as `glass://library`, `glass://discover`, `glass://saves`, `glass://servers`, `glass://settings`, `glass://github`, `glass://instance/<id>` and `glass://pack/<GitHub user>/<pack>` (a pack shared by a friend: the launcher shows what is in it, and you decide). A link only shows a screen of the launcher; it can never install, start or delete anything (only a desktop shortcut you create in the launcher can start a game). When the launcher is already running, its window comes to the front.

> No admin rights are needed: Setup writes only to your own account (`HKEY_CURRENT_USER`). Game data lives in the install folder (`data/` next to the exe); the launcher location can be changed later in Settings → Data & diagnostics → Launcher location (the whole folder is copied and verified first). An exe that is placed next to an existing `data/` folder keeps working as a portable copy.

## ✨ Features

| | |
|---|---|
| 📦 **Modpacks** | CurseForge and Modrinth (`.mrpack`), version picker, file verification before every launch, pack updates with an automatic safety snapshot and copies of your worlds. |
| 🛟 **Nothing gets lost** | Deleted instances wait 30 days in a trash with one-click undo, a Microsoft account also works without internet, files that must be downloaded by hand are picked up from your Downloads folder, and closing the launcher during a game asks first. |
| 🚚 **Easy to move in** | A short first-run guide, import from CurseForge App, Modrinth App, Prism, MultiMC, GDLauncher and `.minecraft` (copied, never changed), game settings (keys, sound, language) shared with every new instance. |
| 👤 **Accounts** | Several Microsoft accounts and offline nicks, switching with one click, skin and cape change. |
| 🌍 **Worlds** | Every instance has a Worlds tab: one-click play straight into a world (1.20+), copies with history, restoring deleted worlds, moving between instances, data packs. |
| 🔁 **Version change** | Move an instance to another Minecraft or loader version: first a list of what supports it, then a snapshot, world copies and the update. |
| 🧩 **Mods** | Add single mods, shaders and resource packs with automatic dependencies, filters by version and loader, drag and drop of your own files, bulk actions, changelogs, updates. |
| 🛠 **Custom instances** | An empty instance with the Minecraft version and loader you choose (Vanilla / Fabric / Quilt / Forge / NeoForge). |
| ☁️ **Cloud saves** | Two-way world sync through a **private** GitHub repository with conflict detection, local backups and a history of every world. Optionally automatic: newer worlds are downloaded before a game and uploaded after it. Sign in with one click (GitHub device flow) – no token to copy. |
| 🤝 **With friends** | Share a pack with a link: friends see what is in it, install it, and later get your changes with one click – their own mods, settings and worlds stay. The list of mods lives in a public `glass-packs` repository on your GitHub; no mod files are uploaded. |
| 🖥 **Your own server** | A server made from an instance (vanilla, Fabric, Forge, NeoForge) with the mods that work on a server, optionally with a copy of a world. Console, settings and one-click join; you accept Minecraft's EULA yourself. |
| 🩺 **One-click help** | After a crash: add the missing mod, turn off the suspect, give more memory, go back to a snapshot, or copy a report without personal data. "More FPS" adds well-known performance mods that fit your version. |
| ⬇ **Downloads** | Progress bar with **download speed (MB/s)**, downloaded size, retries and cancel. |
| 🔄 **Self-update** | Checks GitHub Releases, verifies SHA-256 and replaces only the program file. Your data stays untouched. |
| 🧰 **For players** | Launch options (resolution, own Java, env), JVM profile, crash diagnosis, RAM recommendation, favourite servers, desktop shortcuts that start an instance or join a server, playtime, screenshot gallery, task queue. |
| 🗣 **Language** | English and Polish UI. |

<table>
<tr>
<td><img src="docs/screenshots/cloud-saves.png" alt="Cloud saves"><br><sub>World sync</sub></td>
<td><img src="docs/screenshots/instance.png" alt="Instance page"><br><sub>Instance page</sub></td>
</tr>
<tr>
<td><img src="docs/screenshots/download-speed.png" alt="Download speed"><br><sub>Download speed in the task bar</sub></td>
<td><img src="docs/screenshots/launcher-update.png" alt="Launcher update"><br><sub>Launcher update with release notes</sub></td>
</tr>
<tr>
<td><img src="docs/screenshots/snapshots.png" alt="Snapshots"><br><sub>Instance snapshots</sub></td>
<td><img src="docs/screenshots/settings-about.png" alt="About and updates"><br><sub>Settings → About, update check</sub></td>
</tr>
</table>

## 🔐 Security

- **The saves repository must be private.** The launcher refuses to work with a public repo on every operation and offers to make it private.
- **You never lose saves:** a backup is made before any local world is overwritten, there is no force-push, and a failure rolls changes back.
- **Your GitHub sign-in** uses the OAuth device flow (no client secret, nothing to paste). The resulting token – or a personal access token, if you prefer one – is encrypted with Windows DPAPI (bound to your Windows account) and never reaches logs or the UI. On Linux and macOS there is no DPAPI, so the token is only obfuscated and protected by file permissions (owner-only) – keep the launcher folder private.
- **Native, no web layer:** the Standard edition contains no browser component at all; CI fails if one gets in. Only the Pocket edition carries a hidden WebView2 view as its network adapter and the legacy web interface (`--web`).
- **Network traffic** uses the TLS and the certificate store of the system and its proxy settings. In the Pocket edition on Windows it goes through the Chromium engine (WebView2), so it works wherever your browser works.
- **External content is untrusted:** paths from packs are validated (path traversal), and exported or imported instances never carry a custom Java path, environment variables or pre/post-launch commands.
- **Shared packs** are treated as coming from a stranger: only Modrinth and CurseForge addresses, a checksum for every file, only the content folders, and no scripts, Java options or commands. A mod is still a program, so install packs only from people you trust.
- **The updater** downloads only from this repository's releases, requires a matching SHA-256, checks the executable header and rolls back on failure.

> The executable is not code-signed, so Windows SmartScreen may ask for confirmation on first run ("More info → Run anyway").

## 🔄 Releases and auto-update

Every push to `main` that bumps the **version in `Cargo.toml`** triggers the [Release](.github/workflows/release.yml) workflow: it builds on Windows, Linux and macOS runners, creates the tag `vX.Y.Z` and publishes a release with `GlassLauncher-Setup.exe` (also as `GlassLauncher.exe` for the updater), `GlassLauncher-Pocket.exe`, `GlassLauncher-linux-x86_64`, `GlassLauncher-macos-arm64`, `GlassLauncher-macos-x86_64` (plus `.tar.gz` archives for browsers) and a `.sha256` for each. Commits without a version bump publish nothing.

A running launcher asks GitHub once after start (can be disabled in Settings → Data & diagnostics → About) and offers the update. Nothing is installed without your consent.

## 🛠 Building from source

```bash
# tests (Linux/macOS/Windows; on Linux install libgtk-3-dev)
cargo test

# Standard edition
cargo build --release

# Pocket edition (on Linux it also needs libwebkit2gtk-4.1-dev); save it as GlassLauncher-Pocket.exe
cargo build --release --features pocket
```

**Layout:** `src/` (Rust: networking, installation, loaders, sync, updater), `src/native/` (the interface), `ui/` (legacy HTML/CSS/JS interface, Pocket edition only), `tests/` (integration tests against local mock servers instead of the real network).

## 📄 License

[MIT](LICENSE) © MDevSolutions. Minecraft is a trademark of Mojang AB / Microsoft; this project is not affiliated with them.
