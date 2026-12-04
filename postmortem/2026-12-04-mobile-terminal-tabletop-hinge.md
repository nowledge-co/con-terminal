# Mobile terminal tabletop hinge

Fold emulation showed the terminal stretching across a horizontal hinge. The
mobile layout handled side-by-side segments but kept using the ordinary
tablet layout when the display separated into top and bottom segments.

The terminal view and input controls now have separate layout containers.
In tabletop posture the terminal and the session overlay end before the
hinge. Controls start below it. The same terminal DOM, surface, control
lease and WebSocket are retained when posture changes.

Chrome fold emulation verified the bounds and a single WebSocket across the
cover, book, tabletop and unsegmented tablet layouts. The iPadOS 26.3
Simulator verified the unsegmented tablet rendering using Safari and a
native Ghostty checkpoint. Physical hinge and software keyboard behavior on
a foldable still need device testing.

[Viewport Segments API](https://developer.chrome.com/blog/viewport-segments-api-shipped)
