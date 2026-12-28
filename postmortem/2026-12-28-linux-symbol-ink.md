# Linux clipped symbols in single cells

Mandara reported cropped arrows and circles in beta.247 (#664).
Ioskeley Mono Regular advances 600 font units for the right arrow, but its
outline reaches x=1143. Con used the advance for placement and correctly
clipped the span at the next cell. The renderer lost the arrowhead.

Cache horizontal ink extents with the Linux font resolution. Scale and
center overflowing isolated symbols within the original cell. Preserve
ASCII shaping, grapheme boundaries, box drawing, wide cells and masks.

Check the bundled font at several logical widths. Include neighbours in
visual checks. Changing the cell advance or disabling clipping would shift
columns or allow symbols to overpaint adjacent text.
