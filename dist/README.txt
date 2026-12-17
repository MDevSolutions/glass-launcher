GLASS LAUNCHER - portable Minecraft launcher (Rust)
===================================================

RUNNING
  1. Put GlassLauncher.exe anywhere you can write files (Desktop, Documents, a USB stick).
     It is a single self-contained file. No installer, no administrator rights.
  2. Double-click it. Everything the launcher downloads or creates goes into a "data" folder next to the exe.

REQUIREMENTS
  - Windows 10/11 64-bit.
  - Microsoft Edge WebView2 Runtime (included in Windows 11 and recent Windows 10).
    If the launcher reports it missing: https://developer.microsoft.com/microsoft-edge/webview2/
  - Modrinth works out of the box. Browsing CurseForge needs a free API key
    (Settings -> Pack sources -> console.curseforge.com).

PORTABILITY
  Minecraft, Java, mods, settings, logs and UI data all live in "data" next to GlassLauncher.exe.
  Nothing is written to AppData, the registry or the Start menu. Copy the exe together with "data" to move
  everything to another PC; delete them to remove everything.

UPDATES
  The launcher checks GitHub Releases once after start (Settings -> Data & diagnostics -> About) and offers
  to update. The download is verified with SHA-256, only the exe is replaced, "data" is never touched.

PROJECT
  https://github.com/MDevSolutions/glass-launcher  (MIT license)
