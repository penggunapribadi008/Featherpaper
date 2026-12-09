# 1.1.7 — Dock scaling and shortcuts
- Default dock height 78 CSS px, application slot 56 px (48 px art), Start/Search 26 px, tray 18 px, larger clock and popups. Existing old size defaults migrate once.
- Browser requests shell icons at 256 px; cache version bumped, monitor-scale detection enabled. Actual shell icons may be lower resolution.
- New Dock additions create .lnk files when available or retain target-path references. No original file copy/move from Dock drag/drop or Manager. Existing moved files are not automatically restored.
- Import Windows taskbar .lnk files via Manager, alphabetical (not Explorer order); modern packaged app pins may be missing. Drag ordering remains persisted.
- Experimental legacy Windows overflow ToolbarWindow32 reader retrieves actual icon PNGs. Read-only preview; use native tray for actions. Windows 11 XAML tray is not supported by this reader.
- Browser tests: six panels, centered launcher, drag, power confirmation, auto-hide/reveal, Wi-Fi/Bluetooth/audio panel navigation, JS syntax. Windows compilation, native DPI, shortcut creation and tray reader have NOT been tested.
