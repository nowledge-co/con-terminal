# Mobile gestures could not scroll inside terminal programs

Two-finger swipes moved only the browser's local terminal history. A fullscreen
program can own its scroll position while the terminal has no history to move.
The mobile input protocol had a grid-aware click operation, but no wheel report.

The mobile page now distinguishes local history from the live mouse-tracking
grid. A vertical gesture over the live grid sends signed, bounded wheel steps
through the existing input lease. The host checks the grid and its current
mouse mode before dispatch. Ghostty encodes the wheel in the current mouse
protocol. Pinch remains available and swiping does not open the keyboard.

Programs that keep history in the normal terminal viewport continue to use
local scrolling. Programs that do not enable mouse reports receive no wheel
input. The fallback for applications that expect alternate-screen cursor keys
needs a host-side mode check before it can be added safely.

The page and wire protocol ship from the desktop host. Companion-only
distribution is appropriate for native wrapper changes.
