<div align="center">

# 🧊 Glass Launcher

**A portable Minecraft launcher with a glassmorphism UI.** CurseForge and Modrinth modpacks, custom instances, world sync through a private GitHub repository. One `.exe`, no installer, no admin rights, everything in a single folder.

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

1. Download **`GlassLauncher.exe`** from the [latest release](https://github.com/MDevSolutions/glass-launcher/releases/latest) and run it.
2. A small setup window appears:
   - **not installed yet** → *Install* (default folder `%LOCALAPPDATA%\GlassLauncher`, changeable),
   - **an older version is installed** → *Update*,
   - **the same version is installed** → *Repair*.

   Setup creates the folder, copies the launcher and creates / refreshes the desktop shortcut. Your data (`data/` inside the install folder) is never touched by update or repair.
3. Open **Discover**, pick a modpack, press **Install**. The launcher downloads Java, Minecraft, the loader and the mods by itself.

<p align="center"><img src="docs/screenshots/installer.png" alt="Setup window" width="360"></p>

**Linux and macOS (experimental):** download `GlassLauncher-linux-x86_64.tar.gz` or `GlassLauncher-macos-arm64.tar.gz` / `GlassLauncher-macos-x86_64.tar.gz` from the release, extract it and run `./GlassLauncher`. There is no installer: the launcher keeps its `data/` folder next to the binary, so put it in its own folder. Linux still needs WebKitGTK 4.1 (linked by the legacy web interface) (Debian/Ubuntu: `sudo apt install libwebkit2gtk-4.1-0`; Fedora: `sudo dnf install webkit2gtk4.1`). On macOS the file is not notarized: run `xattr -cr GlassLauncher` once. These builds are tested in CI and under a virtual display only; the Windows build is the one that gets real-world use. The launcher self-updates on all three systems.

**Requirements (Windows):** Windows 10/11 64-bit and the Microsoft Edge WebView2 Runtime (shipped with Windows 11 and recent Windows 10). Modrinth works immediately; browsing CurseForge needs a free API key (Settings → Pack sources).

> Nothing is written to the registry or the Start menu, and no admin rights are needed. Everything lives in the install folder (`data/` next to the exe); the launcher location can be changed later in Settings → Data & diagnostics → Launcher location (the whole folder is copied and verified first). An exe that is placed next to an existing `data/` folder keeps working as a portable copy.

## ✨ Features

| | |
|---|---|
| 📦 **Modpacks** | CurseForge and Modrinth (`.mrpack`), version picker, file verification before every launch, pack updates with an automatic safety snapshot. |
| 🧩 **Mods** | Add single mods, shaders and resource packs with automatic dependencies, bulk actions, changelogs, updates. |
| 🛠 **Custom instances** | An empty instance with the Minecraft version and loader you choose (Vanilla / Fabric / Quilt / Forge / NeoForge). |
| ☁️ **Cloud saves** | Two-way world sync through a **private** GitHub repository with conflict detection and local backups. Sign in with one click (GitHub device flow) – no token to copy. |
| ⬇ **Downloads** | Progress bar with **download speed (MB/s)**, downloaded size, retries and cancel. |
| 🔄 **Self-update** | Checks GitHub Releases, verifies SHA-256 and replaces only the program file. Your data stays untouched. |
| 🧰 **For players** | Launch options (resolution, own Java, env), JVM profile, crash diagnosis, RAM recommendation, favourite servers, playtime, screenshot gallery, task queue. |
| 🌍 **Language & a11y** | English and Polish UI, high contrast, keyboard navigation, reduced motion. |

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
- **Native interface (3.0):** the whole interface is written in Rust (egui), with no embedded web page. The only web component left is a hidden Chromium (WebView2) view that acts as the network adapter on Windows. The legacy web interface is still available with `--web` as a fallback.
- **All network traffic** (CurseForge, Modrinth, GitHub, Mojang) goes through the Chromium engine (WebView2) on Windows, so it works wherever your browser works: proxies, corporate certificates, filters. Linux and macOS use the regular system network stack.
- **External content is untrusted:** paths from packs are validated (path traversal), and exported or imported instances never carry a custom Java path, environment variables or pre/post-launch commands.
- **The updater** downloads only from this repository's releases, requires a matching SHA-256, checks the executable header and rolls back on failure.

> The executable is not code-signed, so Windows SmartScreen may ask for confirmation on first run ("More info → Run anyway").

## 🔄 Releases and auto-update

Every push to `main` that bumps the **version in `Cargo.toml`** triggers the [Release](.github/workflows/release.yml) workflow: it builds on Windows, Linux and macOS runners, creates the tag `vX.Y.Z` and publishes a release with `GlassLauncher.exe`, `GlassLauncher-linux-x86_64`, `GlassLauncher-macos-arm64`, `GlassLauncher-macos-x86_64` (plus `.tar.gz` archives for browsers) and a `.sha256` for each. Commits without a version bump publish nothing.

A running launcher asks GitHub once after start (can be disabled in Settings → Data & diagnostics → About) and offers the update. Nothing is installed without your consent.

## 🛠 Building from source

```bash
# tests (Linux/macOS/Windows; on Linux install libwebkit2gtk-4.1-dev and libgtk-3-dev)
cargo test

# Windows x64 build; the MSVC target links the WebView2 loader statically = a single exe
cargo build --release
```

**Layout:** `src/` (Rust: networking, installation, loaders, sync, updater), `ui/` (HTML/CSS/JS interface embedded in the program), `tests/` (integration tests against local mock servers instead of the real network).

## 📄 License

[MIT](LICENSE) © MDevSolutions. Minecraft is a trademark of Mojang AB / Microsoft; this project is not affiliated with them.
