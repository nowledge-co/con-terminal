# Mobile launch and window edges

A saved session reopened into a default web view before the page had themed
itself. The page also exposed the pairing card before checking the saved
credential, and every navigation downloaded the terminal engine again. On
iPad, the native safe area and web layout contributed separate window edges.

The companion now paints its launch and inset background to match the device.
On iOS the web view fills the container and the document owns its layout
insets. The page waits for the host to report that pairing is required
before showing setup. A failed workspace request can be retried.

The public Ghostty WASM starts loading alongside terminal output and may be
cached privately with revalidation. Its content hash changes with the binary,
so the client still uses the engine matching its desktop. Session and API
responses retain their no-store policy.
