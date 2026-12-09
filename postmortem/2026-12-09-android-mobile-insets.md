# Excess top spacing on Android mobile

On Pixel Fold, the pairing screen and terminal could start well below the status bar. The native pairing form added its own outer and heading padding on top of the platform inset. The terminal wrapper padded for the system bars and cutout, then dispatched those same values to WebView, whose layout also uses CSS safe areas.

The pairing screen now uses one compact top inset and a centered form with a bounded width. The terminal frame continues to own the top and sides and clears those edges before forwarding the insets. The bottom edge and IME keep the version-specific WebView fallbacks. Inset dispatch continues through fold and keyboard changes.

When changing edge-to-edge layout, check the native frame and the embedded page together. Verify both Fold displays and inspect both appearances for status bar contrast.
