# 1.2.7 — Live frosted wallpaper

Based on 1.2.6 Build Hotfix. No CSS geometry, dock, lock or taskbar changes.

- Video/GIF played by Featherpaper mpv: shared, low-resolution, pre-blurred frame per monitor, up to 5 Hz, adaptive backoff, demand-driven.
- The wallpaper engine must be restarted along with the widgets; rebuild and install all binaries.
- No desktop screenshot, new window, or native backdrop. Uses mpv screenshot-to-file window command (player contents only), one outstanding request per monitor, background worker, atomic JPEG cache under LOCALAPPDATA. Temporary raw frame removed after use.
- Paused wallpaper retains its last frame; static images and HTML wallpapers use previous static fallback. External wallpaper players are not supported by the live path.
- Polling and decode-before-swap avoid overlapping widget refresh requests; preserves rounded CSS.
- Actual cadence depends on video size, hardware and mpv response. Not frame-perfect or 60 FPS.
- JS syntax and simulated bridge update checks pass. Rust/Windows runtime, mpv IPC performance and multi-monitor visuals are untested in this environment.
