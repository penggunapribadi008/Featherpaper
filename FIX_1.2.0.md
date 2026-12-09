# Featherpaper 1.2.0 — dock behavior and dual-monitor support

Baseline: Featherpaper 1.1.9 Master Design. Existing widgets and their data remain untouched.

## Changes
- Stable native WebView2 envelope per monitor, sized to monitor width (up to 3000 CSS pixels) and a maximum height of 680 CSS pixels. The input/paint region changes with panel visibility but the host dimensions no longer change just to open or close a panel.
- Context menus use the clicked application's center relative to the dock center. Start/Search remain centered. Removed redundant headings in the five specified panels.
- Hidden tray icons 20 CSS px in 36 px cells, compact panel, removed duplicate "Tampilkan taskbar Windows" row; restoring the taskbar remains available in Dock settings/manager.
- Browser click-outside, Escape, WebView focus loss and native outside-mouse timer while a panel is open. Closing animation retains its region until finished.
- Separate Dock and panel density controls: 10% = 1.1.9 dock base alpha .44; 95% panel default = .9594. Dark/light palette unchanged. The old single tint is no longer the Dock opacity source.
- Explicit auto-hide, hide delay, animation enable, and duration settings. Default duration 900ms, ease-in-out; independent glass melt and icon translation; panel enter and exit animations. App animation toggle can disable animations.
- Main dock launches secondary dock processes, one per other connected monitor. Shared pins/settings are read from the existing Dock/dock.json. Native taskbar ownership stays in the primary dock, which waits for dock windows on all assigned monitors. Original taskbars are restored on detected missing dock windows and on normal shutdown; existing UI supervisor remains a crash recovery fallback. Each process can reserve its own monitor area.

## Validation performed
- Node syntax check for both HTML inline scripts.
- Headless Chromium 1440x900: opened Start, Search, Hidden Icons, Quick Settings, Calendar, Notifications; closed each by click outside; right-click menus for 3 different apps centered over their triggers (error < 0.01 CSS px); redundant headers hidden; 900ms auto-hide shrank glass to 3 CSS px with app lane translated below viewport; reveal succeeded; no JS exceptions.
- Simulated WebView bridge at 1436x680: identical native frame width/height across 15 frame requests covering six panel open/close cycles, existing app nodes retained; simulated native outside event dismissed every panel; independently changed density controls; manager showed all new settings; no JS exceptions. This test is not a Windows host test.

## Native limitations / acceptance tests still required
- Rust/Windows toolchain is unavailable in the editing environment. No Windows build or native runtime tests were performed. Test actual click flicker, DPI, mixed-DPI monitor positions, taskbar hide and restore on two monitors, hot-plug, fullscreen and crash recovery before marking those behaviors verified.
- Hidden tray still uses the earlier experimental legacy Explorer toolbar integration, not the Windows 11 XAML tray. This release changes its UI, not its ability to enumerate modern tray icons.
- True desktop backdrop blur is unchanged from 1.1.9 and depends on native composition. The CSS opacity controls do not implement Windows compositor blur.
- Auto-hide follows the existing taskbar replacement mode; enable both replacement and auto-hide to use the bottom-edge reveal.
- If taskbar remains visible after upgrading, re-enable "Sembunyikan taskbar Windows" in Dock Manager (previous builds could clear it on two monitors). The dock waits until the secondary instances are ready. To restore the original taskbar, turn off this setting or close Dock; emergency command: featherpaper-widget.exe --restore-taskbar after stopping Dock.
