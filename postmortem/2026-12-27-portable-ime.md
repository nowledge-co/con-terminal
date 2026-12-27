# Portable IME queries lost preedit context

The input handler exposed the length and selection of marked text while
returning an empty string for every surrounding-text query. An empty
commit also cleared the mark without requesting a redraw. Windows rebuilt
a VT snapshot for candidate positioning even when a rendered grid existed.

Return only the requested UTF-16 slice of the preedit, expand partial
surrogate pairs to valid characters, and invalidate on cancellation.
Read the last Windows frame without waiting for the renderer or parsing
PTY output. Keep text-producing key routing in one shared helper.

Test composition and AltGr separately from repeated navigation. GPUI
event replay cannot establish native IME behavior on every desktop.
