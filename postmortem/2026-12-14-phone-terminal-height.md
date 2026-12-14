# Phone terminal background extended past the painted grid

A 36-row desktop TUI mirrored at 17 CSS pixels per row ended 136 pixels
above the bottom of a 402 × 874 phone fixture. The outer surface already
filled the screen. Its fixed canvas and full gesture inset left unused space.

Use the observed content height to distribute extra leading across rows,
capped at 30% for short desktop splits. Share rounded row boundaries between
backgrounds and cursors. Do not stretch glyphs, resize the host or change
explicit fit-to-width. Bound the idle text inset while keeping fixed controls
inside the safe area.

Measure the actual canvas bottom after viewport contraction and restoration.
Check the final row with a native Ghostty checkpoint, including dirty repaints.
The phone fixture now leaves 14 CSS pixels below the grid.
