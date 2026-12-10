# Featherpaper 1.2.6 — rounded frosted wallpaper material

- Replaces the failed 1.2.5 Windows Composition backdrop with an ordinary CSS background on the widget `.wrap`. No additional HWND, native blur, live desktop capture, or foreground overlay. Existing transparent tint-only host is retained.
- Uses the configured Featherpaper wallpaper thumbnail for the selected monitor, otherwise a supported still image or the Windows wallpaper cache/registry. A smooth gradient is used if unavailable. Wallpaper material is a static approximation, not live blur of windows or moving video. It is intentionally opaque underneath the configurable tint to avoid showing sharp desktop details.
- Images are downsampled and blurred once per widget/source, encoded as small JPEG, and reused; position updates are debounced after drag/resize. CSS clips the material to the same radius as the panel. Existing native corner hit region remains slightly looser to preserve CSS antialiasing.
- Dock and monitor instances remain tint-only; Dock Manager is a separate widget. Its own preview tint is capped at 80% to make the material visible; Dock popup opacity settings are unchanged.
- Custom image-only mini tiles retain their transparent appearance. The expanded rack and standard mini tiles use frosted material. Prior lock, dock, and taskbar fixes retained.

## Install
Close all Featherpaper processes using its normal exit controls. Overwrite source files with the cumulative patch, then build Release and use the newly staged binaries AND widgets directory together. Enable `Blur pada widget kaca` and reopen the widgets. No need to delete configuration or widget data.

## Checks and limitations
JavaScript syntax and headless Chromium rendering with a simulated host were checked. Actual Windows Rust compilation, WebView2 native window composition, multi-monitor wallpaper sampling, and performance were not tested here. The Rust image crate adds JPEG/BMP codec features. The previous `backdrop.rs` file is overwritten with a retired-module comment so a patch does not leave an active legacy implementation.
