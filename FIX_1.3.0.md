# 1.3.0 — Smoother, lighter live glass and hidden position lock

- Normal path: each widget plays the configured local wallpaper video in a clipped, muted HTML video background; the WebView compositor schedules media frames, without a per-frame JPEG IPC loop. The engine samples mpv time-pos every 200 ms while requested. Clock correction is gradual for small drift, seeking only for larger errors. Actual presentation depends on source frame rate, monitor refresh, codec support, GPU load and WebView; this is not exact frame-locked synchronization with mpv or its FPS filter. Extra video decoding per widget can increase GPU/RAM usage.
- Unsupported media or failed playback falls back to the old shared frame transport, with reduced blur sigma. The fallback cannot guarantee smooth full-refresh animation. Static wallpaper uses a reduced blur sigma as well.
- Live video blur is 4 CSS pixels. Rounded clip and existing tint remain. During native drag, playback pauses and the blurred layer is hidden until resynchronized at the new position.
- Locked icons are hidden at rest, revealed on header/tile hover or keyboard focus, retaining access to unlock. Rack context menus remain available.
- Dock remains blur-free; 1.2.9 animation and prior fixes retained.
- Validation: JavaScript syntax and archive integrity only. Browser navigation in the test environment was blocked by policy; Windows WebView2 runtime, Rust build, synchronization and actual FPS not verified.
