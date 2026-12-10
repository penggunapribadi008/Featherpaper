# Featherpaper 1.3.2 — Live glass and mini shelf timing

Cumulative from 1.3.1. Dock remains unblurred; widget blur remains 4 CSS px; locked icons, rounded corners, move suspend/resume and existing features are preserved.

- The mpv worker samples its clock every 100 ms while requested, timestamps at the IPC midpoint and ignores excessively delayed running-clock samples. Widgets poll the video clock at 120 ms, independently of frame presentation.
- Video phase controller smooths clock jitter, applies rate corrections bounded to ±4% and spaced at least 400 ms apart during steady playback; large persistent drift may cause a seek. No new frame-rate cap. Avoid permanent screenshot fallback on a transient post-start video buffer stall.
- Mini rack morph uses a compositor transform instead of animated clip-path; it does not animate opacity to zero. Resize happens once, item refresh waits until the animation ends, and nonessential clock seeks are suppressed during the morph.
- Optional local diagnostic: focus a glass widget and press Ctrl+Shift+F to toggle estimated presented video FPS, frame delay relative to the sampled mpv clock, and dropped video frames. No telemetry is sent. Fallback mode does not report video FPS.

Limitations: each WebView still decodes a separate video stream; exact frame synchronization, actual display refresh, and actual smoothness are not guaranteed. Unsupported codecs still use the older JPEG fallback. The transform temporarily scales the panel and its wallpaper crop during the morph. Windows native resize may still cause a compositor blink. No Windows build/runtime test was available. Chromium test did not complete. Node mock tests exercise the phase controller and rack ordering but not real GPU performance.
