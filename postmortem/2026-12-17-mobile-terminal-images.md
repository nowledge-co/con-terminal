# Mobile terminal image placeholders

A paired client painted Kitty Unicode placement cells as missing glyphs even
when the Mac showed the images. The freestanding build disabled Kitty graphics
despite exporting its C symbols. The Canvas adapter drew only cells, and
bounded snapshots stopped at READY before the visible pixel records.

Build the pinned Ghostty module with a browser entry point and its Wuffs
decoder, without WASI imports. Draw the resolved placements and suppress
placeholder graphemes. Keep complete viewport image records within the
existing cap, leaving history and partial records behind.

Exercise actual image transmission, virtual placeholders and deletion in
the packaged engine. Export names alone cannot verify that a feature works.
