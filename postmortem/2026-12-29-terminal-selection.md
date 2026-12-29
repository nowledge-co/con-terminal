# Selecting terminal output on touchscreens

The terminal paints pixels on Canvas. A browser long press could select
surrounding DOM text while the actual output was available only from a menu.

A stationary one-finger hold now opens the existing read-only text snapshot.
Map the painted row and column to a UTF-16 range while decoding Ghostty cells.
Keep wrapped lines, wide characters and invisible cells consistent with copy.
Movement, extra touches, cancellation and losing visibility cancel the hold.

Test selection against the painted frame, including local history with mouse
tracking disabled. Check that selecting output never sends a terminal tap.
