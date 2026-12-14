# Tablet terminal edge disappeared beneath the canvas

A rounded, scrollable shell clipped the smaller corners of an inner scroll
surface. The sticky canvas also covered the inset shadow along the right
edge when the terminal was wider than the viewport.

Keep the shell square. Give the viewport and screen the same curve and
paint the hairline above scrolling content without intercepting gestures.
In light mode, fractional tablet scaling also exposed seams between rows.
Round the shared row edges in backing pixels before converting to canvas units.

Compare all four corners with Sessions open and closed, including an oversized
canvas and a light fit-to-width terminal. Verify the painted grid dimensions
stay unchanged and adjacent fills meet on whole backing pixels.
