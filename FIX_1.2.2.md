# Featherpaper 1.2.2 — Windows 10 + Windows 11 native glass

Supersedes 1.2.1. This cumulative source patch can be applied over 1.2.0 or 1.2.1. Keeps the multi-monitor Windows taskbar hide/restore changes from 1.2.1.

- Removes all three Windows 11-only gates from the widget glass setup and update path. Glass settings and transparent WebView2 are retained.
- Native acrylic (accent state 4) is attempted on Windows 10 1809/build 17763 or newer, including 22H2/build 19045, and Windows 11. If Windows version detection fails, the API is tried directly.
- If acrylic is not attempted or the API rejects it, try legacy native blur (accent state 3). If that also fails, retain transparent composition (state 2). API success does not guarantee that DWM actually renders the visual blur.
- No extra background window, screenshot, or wallpaper capture; the actual existing widget HWND receives the effect. Existing dock and panel region clipping and separate tint settings are retained.
- The native accent API is undocumented; Windows transparency settings, battery saver, graphics driver, remote desktop, window resize and OS build can affect appearance. No guarantee of identical Windows 10/11 appearance.

## Install / build
Close existing Dock processes. Extract the cumulative patch over the Featherpaper project, replacing files. Use the existing GitHub Actions Release workflow for beta-v1.2.2, or build on Windows with `cargo build --release --features widgets,dock,taskbar,lnk --bin featherpaper-widget`. Update the installed widget executable and widget HTML from the new build. This archive contains source, not an EXE/installer.

On Windows 10: Settings > Personalization > Colors > Transparency effects = On. Enable glass blur in Featherpaper settings. Restart widgets after changing the global blur setting. Test panel darkness around 35–55%. Test hide Windows taskbar with both monitors, then turn it off again to verify restoration. If needed, close Dock and run `featherpaper-widget.exe --restore-taskbar`.

## Verification
Static checks: all Windows 11-only gates removed from glass path, version and ZIP integrity checked, inline JavaScript syntax checked, taskbar implementation unchanged from 1.2.1. No Rust toolchain or Windows/DWM runtime available here: compile and visual/taskbar runtime tests remain unverified. Native glass API failures are logged in `%APPDATA%\Featherpaper\widgets\error.log`.
