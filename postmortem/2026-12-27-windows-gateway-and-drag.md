# Windows event boundaries, 2026-12-27

## Scrollbar drag

The Windows thumb relied on pane-local movement. The pinned GPUI div
dispatches moves only while its hitbox is hovered. A quick drag past an
edge could stop short, and the outside release discarded the final position.

Use the same press anchor, clamping and track paging as Linux. During a
thumb drag capture window moves, consume only the held left gesture and
apply the release coordinate even when the pointer left the original pane.
Test the return trip across both endpoints. A release must not synthesize
a terminal selection or a link click.

## Independent CI failure

The Windows portable job for #652 failed in the Magpie test server before
the first HTTP header arrived. The nonblocking listener was deliberate,
but Winsock carried its mode over to accepted sockets. Reading immediately
returned WSAEWOULDBLOCK (10035) and disconnected the Rig client.

Restore blocking I/O with bounded read and write timeouts after accept.
Test headers and body arriving separately after the connection opens.
The production provider and its retry policy are unchanged.
