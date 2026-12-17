GLASS LAUNCHER - portable Minecraft launcher (Rust)
===================================================

RUNNING
  Double-click GlassLauncher.exe. A small setup window offers to:
    - install (default folder %LOCALAPPDATA%\GlassLauncher, you can pick another one),
    - update (when an older version is installed),
    - repair (when the same version is installed).
  Setup copies the launcher, creates / refreshes the desktop shortcut and starts it. No admin rights needed.

REQUIREMENTS
  - Windows 10/11 64-bit.
  - Microsoft Edge WebView2 Runtime (included in Windows 11 and recent Windows 10).
    If the launcher reports it missing: https://developer.microsoft.com/microsoft-edge/webview2/
  - Modrinth works out of the box. Browsing CurseForge needs a free API key
    (Settings -> Pack sources -> console.curseforge.com).

DATA
  Minecraft, Java, mods, settings, logs and UI data all live in "data" inside the install folder. Nothing is written to
  the registry or the Start menu. Move the launcher folder in Settings -> Data & diagnostics -> Launcher location.
  An exe placed next to an existing "data" folder runs as a portable copy.

UPDATES
  The launcher checks GitHub Releases once after start (Settings -> Data & diagnostics -> About) and offers
  to update. The download is verified with SHA-256, only the exe is replaced, "data" is never touched.

PROJECT
  https://github.com/MDevSolutions/glass-launcher  (MIT license)
