# Dock visual correction 1.1.4

Based on 1.1.3. The native DWM blur was applied to the entire window; this change uses the existing transparent-gradient composition mode specifically for Dock and keeps the CSS capsule tint. This is simulated translucent glass, not true localized backdrop blur. Native rendering must be verified on Windows. The saved Dock size, zoom, margin and tint are reset once to the V6 defaults, preserving pinned apps and other settings. Other widgets keep their existing blur behavior. Dock window uses its custom region rather than automatic DWM rounding. Recalculate frame after shell mode changes. Existing single-monitor taskbar replacement restriction remains for safety.

Windows compilation and actual DWM behavior have not been tested in this environment.
