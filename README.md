<div align="center">

# 🧊 Glass Launcher

**A Minecraft launcher with a frosted-glass look, written in Rust from the window to the network.**<br>
Modpacks from CurseForge and Modrinth, worlds that follow you between computers, packs and servers to share with friends.

[![Release](https://img.shields.io/github/v/release/MDevSolutions/glass-launcher?style=for-the-badge&color=7c5cff)](https://github.com/MDevSolutions/glass-launcher/releases/latest)
[![Downloads](https://img.shields.io/github/downloads/MDevSolutions/glass-launcher/total?style=for-the-badge&color=4de3d0)](https://github.com/MDevSolutions/glass-launcher/releases)
[![CI](https://img.shields.io/github/actions/workflow/status/MDevSolutions/glass-launcher/ci.yml?branch=main&style=for-the-badge&label=CI)](https://github.com/MDevSolutions/glass-launcher/actions/workflows/ci.yml)
[![License](https://img.shields.io/badge/license-MIT-lightgrey?style=for-the-badge)](LICENSE)

[**⬇ Download**](#-download) · [Features](#-features) · [Security](#-security) · [Updates](#-updates-and-releases) · [Building](#-building-from-source)

<img src="docs/screenshots/library.webp" alt="Library with five instances" width="860">

</div>

## ⬇ Download

Everything is on the page of the [latest release](https://github.com/MDevSolutions/glass-launcher/releases/latest).

| System | File | What it is |
|---|---|---|
| **Windows 10/11, 64-bit** | `GlassLauncher-Setup.exe` | **Standard edition, for most people.** Installs for your account only, without admin rights. Native Rust: no Chromium and no web page inside. |
| Windows 10/11, 64-bit | `GlassLauncher-Pocket.exe` | **Pocket edition**, for a USB stick or a computer where nothing may be installed. Runs where it lies and keeps everything in `data/` next to itself. Its requests go through Microsoft Edge WebView2, which helps behind strict filters and company proxies. |
| Linux x64 *(experimental)* | `GlassLauncher-linux-x86_64.tar.gz` | Extract it into its own folder and run `./GlassLauncher`. |
| macOS *(experimental)* | `GlassLauncher-macos-arm64.tar.gz` (Apple Silicon)<br>`GlassLauncher-macos-x86_64.tar.gz` (Intel) | Extract it into its own folder, run `xattr -cr GlassLauncher` once (the file is not notarized), then `./GlassLauncher`. |

### First start on Windows

<img src="docs/screenshots/setup.webp" alt="Setup window" width="300" align="right">

1. Run **`GlassLauncher-Setup.exe`**. The file is not code-signed, so SmartScreen may ask first: *More info → Run anyway*.
2. Choose the folder (`%LOCALAPPDATA%\GlassLauncher` by default) and the shortcuts, and press **Install**. When the launcher is already there, the same file offers to **update** or **repair** it.
3. A short guide asks for the language, your account and the memory for the game, offers to import instances from other launchers, and suggests a first pack.
4. Later, open **Discover**, pick a modpack and press **Install**. Java, Minecraft, the mod loader and the mods are downloaded for you.

Good to know:

- Update and repair never touch your data. Uninstalling (Windows Settings → Apps) keeps it too, unless you tick the box.
- To turn a portable copy into an installed one, choose its folder in the setup window.
- The whole folder can be moved later in *Settings → Data and diagnostics → Launcher location*. Every file is copied and verified first.
- Modrinth works right away. Browsing CurseForge needs a free API key (*Settings → Pack sources*).
- The Pocket edition needs the [WebView2 Runtime](https://developer.microsoft.com/microsoft-edge/webview2/), which Windows 11 and recent Windows 10 already have.

<br clear="right">

**About Linux and macOS:** there is no installer, and `data/` is created next to the program. These builds are tested automatically, but only the Windows version gets real everyday use. The Linux file needs OpenSSL 3 (Ubuntu 22.04 or newer, or a similar system). If the newest release has no file for your Mac yet, take it from an earlier one – the launcher updates itself later.

## ✨ Features

### Modpacks and mods

<table>
<tr>
<td width="50%"><img src="docs/screenshots/discover.webp" alt="Discover: searching for modpacks"></td>
<td width="50%"><img src="docs/screenshots/mods.webp" alt="Mods of an instance"></td>
</tr>
</table>

- **Search CurseForge and Modrinth** for modpacks, mods, shaders and resource packs, filter them by Minecraft version and loader, or paste a link to a project.
- **Modpacks from GitHub:** add any public repository in *Settings → Pack sources* and its packs appear in Discover, with updates. [How to make your own](docs/pack-repositories.md).
- **Your own instances** with any Minecraft version: Vanilla, Fabric, Quilt, Forge or NeoForge.
- **Mods come with what they need:** dependencies are added by themselves, and what you already have is marked. Your own `.jar` and `.zip` files can be dropped on the window.
- **Updates** for single mods and whole packs. New versions of your packs are noticed while the launcher is open, also those from GitHub and from friends. For a pack you first see which mods will be added, changed or removed. A snapshot is taken before every update, so you can go back; before a pack update the worlds are copied too.
- **Another Minecraft or loader version** for an instance you already have: first you see which mods support it, then come a snapshot, copies of the worlds and the change.
- **Every start is checked:** missing or damaged files of the game, Java, the loader and the mods are downloaded again.
- **Files that must be downloaded by hand** get their own window. It opens the page and picks the file up from your Downloads folder.

### Worlds that do not get lost

<table>
<tr>
<td width="50%"><img src="docs/screenshots/worlds.webp" alt="Worlds of an instance"></td>
<td width="50%"><img src="docs/screenshots/world-history.webp" alt="History of a world: copies on the computer and in the cloud"></td>
</tr>
<tr>
<td width="50%"><img src="docs/screenshots/cloud-saves.webp" alt="Cloud saves"></td>
<td width="50%"><img src="docs/screenshots/import.webp" alt="Importing instances from other launchers"></td>
</tr>
</table>

- **All worlds of an instance in one tab:** start the game straight in a world (Minecraft 1.20 and newer), copy or move a world to another instance, add data packs.
- **Copies with history:** made automatically before a pack update, a version change and every restore, or by hand whenever you like. Deleted worlds can be brought back from them.
- **Cloud saves** through a **private** GitHub repository on your own account. Sign in with a short code, then upload and download worlds with one click, or let the launcher do it before and after each game. When a world changed on two computers, it asks which one to keep. Every version stays in the history.
- **A trash for instances:** a deleted one waits 30 days, with an *Undo* button right after deleting.
- **Easy to move in:** import from CurseForge App, Modrinth App, Prism, MultiMC, GDLauncher and the official launcher. Everything is copied; the originals are never changed.

### Playing with friends

<table>
<tr>
<td width="50%"><img src="docs/screenshots/share-pack.webp" alt="Preview of a pack shared by a friend"></td>
<td width="50%"><img src="docs/screenshots/servers.webp" alt="Your own server and favourite servers"></td>
</tr>
</table>

- **Share a pack with a link.** Friends see what is in it, install it, and later get your changes with one click – their own mods, settings and worlds stay. The list of mods is kept in a public `glass-packs` repository on your GitHub; the mods themselves are not uploaded.
- **Your own server** made from an instance (Vanilla, Fabric, Forge or NeoForge), with the mods that work on a server and, if you want, a copy of one of your worlds. It has a console, settings and one-click join. People in your home network can join right away; for friends from outside you have to open the port on your router yourself.
- **Favourite servers** show how many players are online and connect you with one click.

### Help when something goes wrong

<table>
<tr>
<td width="50%"><img src="docs/screenshots/crash-help.webp" alt="After a crash: add the missing mod"></td>
<td width="50%"><img src="docs/screenshots/more-fps.webp" alt="More FPS: performance mods for this instance"></td>
</tr>
</table>

- **After a crash** the launcher says what happened and offers a way out: add the missing mod, turn off the suspect, give the game more memory or go back to a snapshot. The report can be copied without your personal data.
- **More FPS** adds well-known performance mods that fit the version of your instance.
- **Memory advice** for every instance, based on its mods and your computer.

### And also

<img src="docs/screenshots/download.webp" alt="Progress of an installation with the download speed" width="430" align="right">

- Several Microsoft accounts and offline nicks, switched from the avatar menu. A Microsoft account also works without internet.
- Changing the skin and cape of a Microsoft account.
- Keys, sound, mouse and language taken from one instance and given to every new one.
- Downloads with progress, speed in MB/s, automatic retries and cancel.
- Desktop shortcuts (Windows) that start an instance, open a world or join a server.
- Play time, screenshot gallery, groups, colours and icons for instances.
- Window size, own Java, Java arguments, environment variables and commands for each instance.
- Export to `.mrpack` or to a `.zip` of its own, import of both and of CurseForge packs.
- English and Polish interface.

<br clear="right">

### `glass://` links

The Standard edition for Windows opens from links:

| Link | Opens |
|---|---|
| `glass://library`, `discover`, `saves`, `servers`, `settings`, `console` | that screen |
| `glass://instance/<id>` | the page of an instance |
| `glass://pack/<GitHub user>/<pack>` | a preview of a shared pack – you decide whether to install it |
| `glass://github` | cloud saves, right after approving the sign-in on GitHub |

A link only ever shows a screen. It can never install, start, change or delete anything.

## 🔐 Security

- **Cloud saves need a private repository.** The launcher refuses to work with a public one and offers to make it private.
- **Your worlds come first:** a copy is made before a local world is overwritten, the history on GitHub is never rewritten (no force-push), and a failed transfer is rolled back.
- **GitHub sign-in** uses the OAuth device flow, so there is no secret in the program and nothing to paste. A personal access token works too. Either one is encrypted with Windows DPAPI for your Windows account and never appears in logs or on the screen. Linux and macOS have no DPAPI: there it is only obfuscated and readable by your user alone, so keep the launcher folder private.
- **Packs are not trusted.** File paths are validated, and an exported or imported instance never carries its own Java path, environment variables or commands.
- **Packs from friends** may only use addresses of Modrinth and CurseForge, need a checksum for every file, can only fill the content folders, and cannot contain scripts, Java options or commands. A mod is still a program with full access to your computer, so install packs only from people you trust.
- **Network traffic** uses the TLS, certificates and proxy settings of your system. In the Pocket edition on Windows it goes through WebView2 instead.
- **The Standard edition has no web engine.** A release is not published if a web library gets into it.
- **The updater** takes files only from the releases of this repository, checks the SHA-256 and the type of the file, and puts the old program back if something fails.

## 🔄 Updates and releases

The launcher asks GitHub once after it starts whether there is a new version (it can be turned off in *Settings → Data and diagnostics → About*). It shows what is new and installs it only when you agree. Only the program file is replaced, `data/` stays as it is. This works on all three systems.

For maintainers: a push to `main` that changes the **version in `Cargo.toml`** starts the [Release](.github/workflows/release.yml) workflow. It builds on Windows, Linux and macOS, creates the tag `vX.Y.Z` and publishes the files with their SHA-256 sums. The message of that commit becomes the list of changes. Other pushes only run the [tests](.github/workflows/ci.yml).

<details>
<summary>All files of a release</summary>

| File | For |
|---|---|
| `GlassLauncher-Setup.exe`, `GlassLauncher.exe` | Standard edition. The same file under two names: the first for people, the second for the updater. |
| `GlassLauncher-Pocket.exe` | Pocket edition |
| `GlassLauncher-linux-x86_64`, `GlassLauncher-macos-arm64`, `GlassLauncher-macos-x86_64` | the updater on Linux and macOS |
| the same names with `.tar.gz` | downloading by hand on Linux and macOS |
| `GlassLauncher-win-x64.zip` | launchers older than 2.7, so that they can still update |
| `*.sha256` | checksums |

A release appears as soon as the Windows build is ready. When GitHub has no free Mac, the [Retry](.github/workflows/retry.yml) workflow tries again and adds the macOS files later.

</details>

## 🛠 Building from source

You need stable [Rust](https://rustup.rs). On Linux also install `pkg-config` and `libssl-dev`.

```bash
cargo test                                # all tests, against local mock servers
cargo build --release                     # Standard edition
cargo build --release --features pocket   # Pocket edition; save it as GlassLauncher-Pocket.exe
```

On Linux the Pocket edition also needs `libwebkit2gtk-4.1-dev`.

| Folder | What is inside |
|---|---|
| `src/` | the launcher itself: network, installation, loaders, worlds, cloud saves, sharing, servers, updater |
| `src/native/` | the interface (egui) and the setup window |
| `assets/` | fonts, icons and the Polish translation |
| `ui/` | the old web interface, only in the Pocket edition (`--web`) |
| `tests/` | integration tests |

## 📄 License

[MIT](LICENSE) © MDevSolutions. Minecraft is a trademark of Mojang AB and Microsoft; this project is not affiliated with them.

The screenshots show example data. The small pictures of worlds in them use [Pixel Perfection](https://github.com/Athemis/PixelPerfectionCE) textures by XSSheep and contributors, [CC BY-SA 4.0](https://creativecommons.org/licenses/by-sa/4.0/).
