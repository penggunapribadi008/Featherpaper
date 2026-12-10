# Featherpaper 1.2.1 — native acrylic + Windows taskbar

Based on the supplied Featherpaper 1.2.0 source archive. No user data or layout presets are changed.

- Replace the silently failing Windows Composition visual path with native Windows acrylic via WCA_ACCENT_POLICY (state 4) on the actual widget HWND. Keep normal window redirection for WebView2. Use existing window regions to clip to the Dock and panel shapes; no auxiliary background HWND or screenshot. The existing tint controls remain independent. Acrylic failures are logged to `%APPDATA%\Featherpaper\widgets\error.log`. The native accent API is undocumented and may behave differently by Windows version or system transparency settings.
- Panel blur is requested for the full lifetime of the panel, including its entrance and exit, independently of dock animation. The same HWND shares one native acrylic policy for the dock and popup; CSS continues to provide separate tint values.
- Replace the hardcoded minimum 160px readiness check with a property set after successful native dockframe. Retain the requirement that each assigned monitor has its own initialized dock. A compact dock or 8px auto-hide strip is valid.
- Use the primary Shell_TrayWnd HWND when sending ABM_SETSTATE, verify the actual visibility of primary and secondary taskbars, retry pending shell operations, and reapply hiding after Explorer recreates its windows. Preserve the original taskbar state and recovery path. Native tray overflow may temporarily show the Windows taskbar intentionally.

## Build
Extract over the source repository and build the existing GitHub Actions Release workflow (beta-v1.2.1), or run `cargo build --release --features widgets,dock,taskbar,lnk --bin featherpaper-widget` in a Windows Rust environment. Update the installed widget executable and dock HTML from the new build. Close all old Dock instances before upgrading. This is source, not an installer or EXE.

## Verification
- Node syntax check on dock.html and dock-manager.html inline scripts: passed.
- Cargo.toml parsed and version confirmed. Existing Windows native frame test extended to check the readiness property; not run here.
- Windows compiler and DWM are unavailable in this environment. Native compilation, acrylic clipping and appearance, taskbar hide/restore on one and two monitors, Explorer restart, and auto-hide animation remain to be verified on Windows. For a visible acrylic effect, enable Windows Transparency effects and Featherpaper blur; reduce panel darkness (e.g. 35–55%) if nearly opaque.
- Emergency recovery: close/disable Dock (including its secondary monitor instances), then run `featherpaper-widget.exe --restore-taskbar` from the installed directory. If Explorer is restarting, retry after Explorer is ready.
