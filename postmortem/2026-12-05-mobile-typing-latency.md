# Remote typing fell behind on a slow connection

Each committed character waited for its own authenticated HTTP request and acknowledgment. At 200 ms per round trip the old queue could drain only five characters a second, even when the browser received input much faster. Native input dispatch and live screen output are event-driven. Neither needs to wait for the workspace inventory refresh.

Send ordinary committed text immediately. While a request is outstanding, combine adjacent waiting text into bounded writes. Keep key events, pastes, attachments and taps in order, and leave the exact unacknowledged packet available for duplicate-safe replay. A composition commit still waits for the browser’s final input event. The terminal continues to draw the host echo, including when an application deliberately disables echo.

Measure single-key feedback separately from the time needed to catch up after a burst. This change reduces the latter. An isolated transport benchmark with 20 characters, 40 ms between characters and a 200 ms acknowledgment interval required five requests instead of twenty. Device networking, host load and rendering can still affect the first echo.
