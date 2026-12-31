# Linux terminal rows were taller than the font asks for

**Date**: 2026-12-31

## What happened

On Linux, terminal rows were spaced further apart than in Ghostty with the same
font and size. JetBrains Mono at 16 px got 23 px rows, while its own metrics
ask for 21 px. Fewer rows fit in a pane, and changing the font did not help.

## Root cause

`linux_view.rs` computed the row height as 1.45 times the font size for every
font. That ratio dates from the first Linux grid estimate and never read the
font. JetBrains Mono asks for 1.32 and the bundled Ioskeley Mono for 1.25.
Windows already sizes rows from the font's metrics, and macOS leaves it to
Ghostty.

## Fix applied

The view now reads the ascent and descent of the terminal font from GPUI's
text system and uses their sum as the row height. The same value feeds the PTY
grid, painting, pointer mapping, wheel scrolling, IME placement and Kitty
images. 1.45 remains only as a fallback when a font reports unusable metrics.

## What we learned

- Row height is a property of the font. A ratio that suits one font is wrong
  for the next.
- GPUI's Linux backend reports the descent as a negative number, although its
  documentation describes a distance. Use the magnitude, or rows come out too
  short.
- The PTY grid and the painter must share one row height. Changing only one of
  them makes full-screen programs overflow the pane or leave a gap.
- GPUI does not expose the line gap, so fonts that declare one still differ
  slightly from Ghostty.
