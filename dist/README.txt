GLASS LAUNCHER - Minecraft launcher written in Rust
===================================================

STANDARD EDITION (GlassLauncher-Setup.exe / GlassLauncher.exe)
  Double-click it. The setup window offers to:
    - install (default folder %LOCALAPPDATA%\GlassLauncher, you can pick another one),
    - update (when an older version is installed),
    - repair (when the same version is installed).
  Setup copies the launcher, creates the shortcuts you choose, registers glass:// links and adds the launcher to
  Windows Settings -> Apps. No admin rights needed. Uninstall it there; your data stays unless you tick the box.

POCKET EDITION (GlassLauncher-Pocket.exe)
  Nothing to install. Put it in its own folder (also on a USB stick) and run it. Needs the Microsoft Edge WebView2
  Runtime: https://developer.microsoft.com/microsoft-edge/webview2/ (included in Windows 11 and recent Windows 10).

REQUIREMENTS
  - Windows 10/11 64-bit.
  - Modrinth works out of the box. Browsing CurseForge needs a free API key
    (Settings -> Pack sources -> console.curseforge.com).

DATA
  Minecraft, Java, mods, settings and logs all live in "data" next to the program. Move the launcher folder in
  Settings -> Data and diagnostics -> Launcher location.
  An exe placed next to an existing "data" folder runs as a portable copy.

UPDATES
  The launcher checks GitHub Releases once after start (Settings -> Data and diagnostics -> About) and offers
  to update. The download is verified with SHA-256, only the exe is replaced, "data" is never touched.

PROJECT
  https://github.com/MDevSolutions/glass-launcher  (MIT license)
