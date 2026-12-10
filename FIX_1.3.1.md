# Featherpaper 1.3.1

Cumulative update from 1.3.0.
- Live video plays at normal rate, with clock polling separated from media presentation. New clock samples only; tolerate short stale reads, correct sustained drift with a five-second seek cooldown. Keep the existing video visible during ordinary synchronization. Apply 4px blur only to a panel-sized overscan crop.
- Mini rack: keep old tile dimensions while native resize is pending; animate rounded clip rather than fading the whole panel to zero. Use native old/new window offset for expansion anchor. Keep live video layer eligible in collapsed built-in tile.
- Drag suspension, 4px blur, hidden locked icon, dock without blur, all previous fixes retained.
- JS syntax and ZIP integrity checked. Windows Rust build, actual frame pacing, and native window resize flash not verified here. Independent video decoding per widget still uses GPU resources; unsupported video fallback retains existing capture path.
