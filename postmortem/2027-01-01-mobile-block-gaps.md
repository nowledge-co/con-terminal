# Gaps in mobile terminal bars

TUI progress bars could show background between adjacent solid blocks.
The canvas renderer used individual font outlines, so side bearings and
fractional backing pixel coordinates could expose a seam even with the
bundled font loaded.

Render solid blocks and eighths from the cell geometry. Adjacent fills share
rounded backing-pixel edges, including stretched rows. Keep the underlying
text for selection and leave normal glyph shaping alone.

The native checkpoint and WASM regression checks a fractional display size,
the foreground, shared boundaries and selectable text. Test raster output at
non-integral scales when changing terminal metrics.
