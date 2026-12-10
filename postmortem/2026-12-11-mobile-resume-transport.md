# Mobile terminal reconnect and pending input

The iOS companion could return to an apparently open socket after suspension.
The page relied on visibility changes, and the handshake timeout stopped once
replay caught up. WebSocket control-frame pings were invisible to the page.
When the socket stopped delivering messages, the renderer and an outstanding
input confirmation could sit on different sides of a reconnect.

The iOS scene now signals the paired page on return to active. The shared page
replaces only the transport and resumes the existing renderer from its cursor.
A negotiated heartbeat detects idle sockets that stop delivering frames. A
legacy client still receives the original handshake and WebSocket pings.

Input confirmation is bounded and an interrupted flush can hand off to the new
transport. Retrying uses the original lease and sequence. An expired lease
still follows the saved-input path instead of replaying against a new lease.
The pending status and its optional retry action share a wrapping layout.

The browser regression fixture interrupted a socket with an input awaiting
confirmation, then checked that the replacement sent the same packet and kept
the terminal visible. This simulates the wake signal without depending on iOS
suspension timing.
