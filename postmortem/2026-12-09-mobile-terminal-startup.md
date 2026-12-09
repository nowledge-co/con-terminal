# Mobile terminal startup and font fallback

Program icons represented by font glyphs could render through the system fallback while OpenMono was still loading. The canvas had the opposite problem. Its renderer waited for the font before instantiating Ghostty, so checkpoint decoding and font loading ran serially.

Program glyphs now keep a stable terminal icon until OpenMono is ready. Ghostty can instantiate and replay before the font resolves. Only the first visible frame waits for the result. Browser font responses can be revalidated by content hash, while native clients continue to use the packaged font. The iOS document script starts installation when the page root becomes available. If WebKit reclaims its renderer, the app retries the current page once.

Keep the current canvas and replay cursor for a normal background-to-foreground transition. Bypass backoff when the network comes back. Review render work separately from transport and font latency. The canvas can read a single scalar directly from an exported Ghostty cell. Preserve cell boundaries and the full Ghostty grapheme path for composed text.

The regression fixture delayed the font, failed its request, and injected the packaged font in both WebKit and Chromium. It also verified that a background round trip kept the canvas and reconnected with the same replay cursor and a single WASM request.
