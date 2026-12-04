# Mobile Safari terminal font fallback

A native Ghostty checkpoint containing Chinese text rendered correctly in the
macOS Safari preview. In iOS 26.3 Simulator, the same cells were rendered as
missing-glyph boxes on the terminal canvas. The selection view still contained
the original Unicode text.

The canvas specified a monospace stack with no CJK family. On the simulated
iPhone, that stack did not supply the Chinese glyphs. Explicitly listing
PingFang SC fixed the Chinese output while retaining the existing monospace
metrics and Ghostty's cell positions. The selection view uses the same fallback.

The iOS fixture also copied a selected Chinese passage through a test clipboard.
Emoji were preserved in the copied text. Emoji appeared as missing glyphs in
both Canvas and ordinary HTML in this simulator runtime, so emoji drawing still
needs physical device coverage. The WASM test verifies emoji grapheme boundaries
and column positions independently of the system fonts.

Narrow desktop previews cover layout. Include iOS WebKit and representative
terminal glyphs when validating mobile font changes.
