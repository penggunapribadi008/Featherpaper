# Dock 1.1.6
Based on 1.1.5; existing wallpaper and other widgets retained.
- Default 59px dock, 38px icons; one-time upgrade of the prior 36px app slot setting.
- Drag reorder of pinned and running apps; stored appOrder in Dock/dock.json.
- Power menu in launcher and quick settings, confirmation for sign-out/restart/shutdown.
- Real system requests for WLAN scan and saved-profile connection via netsh; Bluetooth PnP listing via PowerShell (pairing still opens Windows settings).
- Audio endpoint listing and master volume via Core Audio COM helper; output switching uses undocumented IPolicyConfig and can fail on some Windows versions.
- WMI brightness for supported displays only. No shortcut to Windows notification panel for brightness.
- Slow system requests run on a worker thread; results returned on the host window thread. Frontend serializes system requests.
- Panel click handling uses composedPath so replacing panel contents does not close the new panel.
- Hidden tray enumeration, native notification retrieval, initial Explorer taskbar order sync, and Windows-key interception are NOT implemented. Existing Windows tray fallback remains. New Wi-Fi profile creation, direct Bluetooth pairing, external DDC/CI monitors, and native per-app mixer are not implemented.
- Chromium tests: dock layout, six main panels, narrow viewport, auto-hide/reveal, drag order, power confirmation/cancel, Wi-Fi/Bluetooth/audio panel navigation. Device data and native commands were not tested. No Rust/Windows compiler in this environment. Windows build and device testing required.
