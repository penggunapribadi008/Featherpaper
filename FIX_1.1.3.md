# Featherpaper 1.1.3 — Dock V6 and desktop session repair

Baseline: Featherpaper-Dock-V6.zip (not the abandoned native migration). Existing widget HTML/data and native Windows host are retained.

## Dock
- Default app slot 36 CSS px (30 px icon), 51 px dock height, 32% tint with blur enabled (55% without blur). Old 42 px default maps to 36 px; other custom sizes and tint are retained. Actual physical size depends on display scaling.
- Fixed compact tray, remove persistent plus when applications exist, manager remains available by right click / Quick Settings. Dynamic width, hidden scrollbar, overflow buttons and wheel scrolling.
- Keep V6 panel layout and independent 900 ms Easy Ease glass/icon auto-hide.

## Startup and widget lifecycle
- Installer stops old UI/supervisor before engine/widgets only when installation begins. Restore saved wallpaper/widgets in original user's session after installing; UI launch and Windows autostart use same restore path. A named mutex avoids overlapping restoration. Explicit UI wallpaper stop is persisted; older configuration restores valid assigned wallpaper by default.
- Dedicated lightweight `featherpaper-ui.exe --widget-supervisor` checks enabled widgets every 3 seconds independently of management UI. Starts sequentially, retries absent windows with 15-second / 120-second backoff; explicit X-close marker prevents recovery. Does not supervise wallpaper process continuously or restart a window that is present but hung. Existing autostart registry option remains.
- Stop captures original window's process handle, rather than searching same title after a delay. Opening Widget page no longer silently deletes imported copies or stops widgets. Config saves via temp/rename; explicit OFF persisted before stop.
- Fullscreen suspension now checks foreground non-maximized window; background windows and ordinary maximize no longer trigger suspension. Preview browser profile separated. Widget errors/panics logged.
- Installer build fails rather than silently distributing a package without widget executable; taskbar marker recovery is attempted if dock disappears.

## Validation
Chromium test of actual dock HTML/CSS/JS (local inline demo): 51px height, 36px slot, 30px icon, no persistent plus, tray remains inside narrow viewport, six popup panels open/close, Start/Search centered, hide/reveal works, no JS errors. The demo uses placeholder app icons; Windows uses existing icon bridge.
Rust/Win32 code and Inno Setup changes are source-only and not compiled or run on Windows in this environment. No guarantee that all WebView2 crashes are solved; log paths below. Wi-Fi/Bluetooth still launch Windows settings; native tray and notification data integration remain incomplete from V6.

## Diagnostic files
- `%APPDATA%\Featherpaper\widgets\run\session.log` (restore/retry)
- `%APPDATA%\Featherpaper\widgets\run\wallpaper.log` (engine stderr)
- `%APPDATA%\Featherpaper\widgets\error.log` (widget host)

## Windows acceptance test
1. Back up old source; build full Windows package (Cargo version 1.1.3). Keep existing appdata/Documents.
2. Apply a valid wallpaper; enable two or more widgets; upgrade using installer with optional open UI unchecked. Wallpaper and enabled widgets should return without manual Apply or toggling.
3. Close a widget via X, ensure it stays off. Turn widget on again; rapidly off/on; ensure the new instance survives. End a widget process in Task Manager; check supervisor recovery (allow backoff if it fails repeatedly).
4. Open a maximized normal app with dock replacement enabled, then minimize it; dock and widgets should not disappear due to false fullscreen detection. Test true fullscreen, then exit fullscreen.
5. Test native dock size, popup positions and Liquid Glass on actual Windows with DPI scaling. If an error occurs, capture logs and GitHub Actions error. Do not consider this a verified Windows installer until these checks pass.
