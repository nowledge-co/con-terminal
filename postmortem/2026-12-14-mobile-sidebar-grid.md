# Hiding Sessions left a blank terminal on wide screens

On an 841 × 701 viewport, hiding Sessions reduced the terminal from 589 CSS
pixels to zero. The connection stayed live but the toggle also became unreachable.

The hidden rule removed the list from grid placement. The tablet animation
kept two tracks and collapsed the first to zero. Auto-placement put the only
remaining child in that first track. The same failure affected iPad layouts.

Anchor the terminal to the final explicit column when hidden. This works with
both the animated two-track layout and the single track used for a hinge.
Exercise hide and reopen through the actual toggle and check the terminal
width, not just the expanded attribute. Keep the live canvas mounted.
