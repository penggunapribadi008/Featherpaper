# 1.2.8 — Wallpaper-rate frosted glass, suspend during drag

Based on 1.2.7. Build and reinstall the wallpaper engine AND widgets. Keep rounded CSS, tint, position locks, and the Dock's no-blur configuration.

- Remove fixed 200 ms polling and adaptive 2x capture delay. Target the configured mpv FPS filter, otherwise estimated-vf-fps/container-fps, capped by display-fps when available. Default to 30 FPS until the player reports its cadence. Shared worker publishes target FPS to widgets via an adjacent .fps file.
- Capture and publish serially per monitor; no overlapping captures or catch-up bursts. Widgets subtract request/decode time from their target interval. Actual output can be slower than the target: mpv screenshot IPC, full-size JPEG capture, CPU blur, file I/O, and WebView decoding have finite throughput. This is not a frame-perfect GPU pipeline.
- On drag request, hide the wallpaper texture immediately in CSS, retaining the rounded translucent tint. Native WM_ENTERSIZEMOVE/WM_EXITSIZEMOVE confirms the move state; no widget frame requests while moving, discard pre-drag responses, restore after requesting the correct new position. The native bridge also rejects frost requests while moving. The worker may continue for other widgets and expires the existing demand heartbeat when none request frames.
- No additional native blur or HWND. Static wallpapers remain static. External wallpaper players are not supported by this live path.
- Validation: all widget JS parses; mocked WebView bridge verifies 24/30/60 FPS target cadence, suspension, stale-frame rejection, new-position resume, duplicate events and hidden pause. Windows Rust build and runtime performance not tested.
