# Featherpaper — Floating Dock rework (development build)

This is an incremental source rework of Featherpaper 1.1.2. It is not a compiled Windows installer or a completed shell replacement.

## Changes
- New capsule UI in `widgets/dock.html` and `widgets/dock.css`: app launcher, app grouping, custom app actions and window chooser, clock/calendar, quick system links, theme setting, horizontal overflow and subtle icon magnification.
- `src/widget/main.rs`: dock-only bridge for monitor limits, native rounded popup/bar regions and shell actions. Popups expand the host window without permanently reserving popup height. Native fullscreen handling remains from the original application.
- `src/widget/taskbar.rs`: single-monitor replacement only, persisted original taskbar state, recovery after Explorer recreation, AppBar registration failure reporting, native shortcuts/settings, foreground activation errors. The Windows shell remains running.
- `widgets/dock-manager.html`: new defaults for new configurations; old saved configuration stays readable. Existing `Dock/dock.json` schema remains v1. Dragging desktop items no longer moves them by default for new configurations; existing explicit preferences are respected.
- Release CI requires the taskbar feature instead of silently dropping it; shortcut (`lnk`) fallback retained.

## Build on Windows
Use Windows x64 with the Rust MSVC toolchain, Visual Studio Build Tools (Desktop development with C++), and WebView2 runtime. From the repository root:

```powershell
cargo build --release --bin featherpaper-widget --features widgets,dock,taskbar,lnk
Copy-Item -Recurse -Force widgets target/release/
.\target\release\featherpaper-widget.exe dock
```

For the full app/installer use the existing README and GitHub Actions release workflow. Back up your current installation and `%APPDATA%\Featherpaper` before replacing executables; keep the original `Documents\Featherpaper\Dock` data. Start with replacement disabled. Enable via the + button > Pengaturan Dock > Jadikan taskbar utama. Close normally or select Kembalikan taskbar Windows to restore. Emergency:

```powershell
.\target\release\featherpaper-widget.exe --restore-taskbar
```

If a forced kill leaves the bar hidden, run that command or restart Explorer. Existing UI forced-stop recovery is retained. There is not yet an independent crash watchdog.

## Verification and limitations
- JavaScript syntax checked with Node; Chromium demo exercised launcher search, multi-window chooser, custom context menu, calendar navigation, Escape dismissal, quick panel and light/dark theme. These use demo data and do not verify Win32 or WebView2.
- Native Rust build and Windows shell behavior are NOT verified in this Linux environment (no Rust/Windows build environment). Test actual Win32 activation, scaling, popup clipping/hit-testing, maximize work area, Explorer restart, full-screen games, taskbar restoration and monitor changes before releasing. The first Windows build may require API-binding adjustments.
- Not yet equivalent to the Windows taskbar: notification-area icons and their own menus, live window thumbnail previews, volume/brightness/Wi-Fi toggles, UWP/AUMID identity, global Win-key replacement, keyboard shortcuts, and per-monitor bars are incomplete. Quick settings, notification center, task view, and the original Start fallback call Windows, not simulated services. The replacement is opt-in and restricted to single-monitor setups for now.
- No unrelated widgets redesigned. Original source files and build workflow remain present.

## V6 compact / Liquid Glass update
- Uses the original Featherpaper architecture (Rust host + WebView2 widgets); no native UI migration.
- Compact tray, centered launcher, anchored popup regions, hidden scrollbars, horizontally scrolling app lane, grouped running apps.
- Liquid auto-hide is on by default in taskbar replacement mode, configurable under + > Pengaturan Dock. After 700 ms idle it animates for 900 ms in either direction with CSS cubic-bezier(.42,0,.58,1). The glass flattens independently of the icons; a 6 px central edge strip is used to reveal it. The animation is limited to the dock's width plus 24 px, not the entire monitor. Auto-hide disables AppBar space reservation.
- Hidden icons and Notifications have independent panels but real notification-area icons and notification lists are not implemented. Wi-Fi/Bluetooth open the relevant Windows Settings page; no simulated system state is presented. Quick Settings symbols are static shortcuts, not status indicators.
- Chromium smoke test (standalone inline demo): hide/reveal, hidden icon panel, centered launcher, notification panel, quick settings, compact 470px viewport with scrollable app lane; no JS errors. Node syntax check passed. Native Windows compile, animation/compositor behavior, taskbar restoration and region hit testing are unverified.
