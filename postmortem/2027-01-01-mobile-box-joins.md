# Broken terminal borders on mobile

A TUI frame drawn with OpenMono showed horizontal gaps between rows. The
mobile canvas can add up to 30% leading to fit the viewport. A font outline
cannot span this additional space, even when the intended font is loaded.

Draw solid Unicode box arms and rounded corners in backing pixels using the
same cell edges as the background. Keep the VT text, dashed and diagonal
glyphs, ASCII punctuation and composed text unchanged. Each cell owns its
strokes so repainting one row never relies on overdraw from a neighbor.

The WASM checkpoint regression tests three viewport sizes, including
fractional scaling, and changes the middle row's color independently.
Check both full and partial paints when changing grid metrics.
