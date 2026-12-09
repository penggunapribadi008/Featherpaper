# Native migration — stage 1 (experimental)

The original engine and management UI are already Rust (eframe/glow). Existing widgets use WebView2, including the dock. They are preserved to avoid data loss. This archive does not claim to remove WebView2 from all widgets.

Changes in the existing dock: compact tray, hidden scrollbars, horizontal mouse-wheel overflow, popup anchor offsets (including Win32 region), separate notification and tray entry panels, and links to native Wi-Fi/Bluetooth settings. Tray and notification panels are launchers to Windows rather than a real enumeration/history provider. No simulated system data is passed off as real. Existing taskbar hiding and restore logic retained. The liquid animation in the existing HTML dock is demo-only pending native window-region testing.

Experimental Rust-only renderer: `cargo run --release --features native-dock --bin featherpaper-native-dock` on Windows with Rust MSVC build tools. Uses existing eframe/glow dependency, no WebView2 feature. It is a visual pilot, not a replacement taskbar: icons are placeholders, no system enumeration, no real desktop backdrop blur. It has independent glass and icon geometry, 900 ms cubic-bezier(.42,0,.58,1) hide/reveal, and idle repaint on demand. Test: `cargo test --features native-dock --bin featherpaper-native-dock`.

Existing dock build: `cargo build --release --features widgets,dock,taskbar,lnk --bin featherpaper-widget`.

Verification: JavaScript syntax checked with Node. Rust compilation and Windows tests not performed (toolchain absent). No installer or executable included. Next migration stages: real shell/tray/audio/network/notifications adapters, native desktop dock renderer and safe recovery, then notes/todo/pomodoro/journal/rak native UI and data migration. Do not delete original widget storage.
