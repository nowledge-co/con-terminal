# Remote terminal on mobile

Opening con on a paired phone should return to the same surface without
moving desktop focus. The phone can view an entire workspace from an
explicit host-level grant, while the desktop can also grant access to one
surface. Reading, typing and inspecting a pane's files are distinct
capabilities. A terminal-control grant operates with the same privileges
as that terminal's shell.

## Live session

- The desktop issues a short-lived one-time invitation. The phone requests pairing. The desktop shows the
  requested permission, verified email when using Access, and the same six digits
  as the phone. Confirm that the codes match and allow access on the
  desktop. Only the original browser can exchange that approved invitation
  for a scoped, expiring session credential. The service is off by default
  and the existing con control socket stays private.
- Use stable IDs for windows, tabs, panes and surfaces. Reordering and
  moving a pane preserve its identity. A new PTY incarnation gets a new
  stream epoch. The selected surface ID is saved in the private desktop session
  snapshot. Workspace profiles omit it. Restarting a PTY or restoring a workspace
  keeps the navigation identity but requires a fresh takeover. Session metadata
  is separate from terminal bytes.
- A binary checkpoint comes from the same native parser and lock as the
  next observed PTY output. Frame order covers bytes and resize events.
  A reconnect uses a short replay ring when possible. A gap or new epoch
  sends a new checkpoint. A phone never sends terminal query replies to
  the PTY. The desktop owns those effects.
- Browser libghostty-vt reads the checkpoint and provides render state.
  Batch VT feeds by time and size. Paint on the frame clock, using dirty
  rows and batched glyphs, with selection and accessibility presented as
  local state. Snapshot version negotiation is independent of library ABI.
  A full checkpoint includes scrollback within the transport budget. If it
  would exceed the budget, the host sends the validated renderable prefix
  through Ghostty's READY marker plus complete visible image records that fit. This preserves the active grid, cursor and
  unfinished parser state. In that case, the phone can scroll through new
  output and older scrollback stays on the desktop. The browser reuses Ghostty's Kitty
  placements for direct images and Unicode placeholders. Images beyond
  the 4 MiB checkpoint can be missing after reconnect. Live transfers use
  a 10 MB per-screen image limit and a 2.5 megapixel visible texture budget.
  The browser entry point targets wasm32-wasi for graphics support and
  provides PNG decoding with the pinned Wuffs module. It requires zero
  host imports and never reads desktop paths from terminal output.
- The cover screen favors one surface. iPad or a wide inner display keeps
  the session list beside the selected terminal. Where the browser reports
  viewport segments, book posture places the list and terminal on opposite
  sides of the hinge. Tabletop posture keeps the terminal and the on-demand
  list above the hinge, with input controls below. These changes preserve
  selection and stream. Viewing never resizes the desktop PTY.

## Interactive ownership

Desktop key activity takes control immediately. A paired device can take
control by an explicit action and receives a lease bound to its device and
the live surface. The desktop performs the target and lease check at
dispatch. A reconnect retains that lease when the desktop still owns the
same state, with input IDs providing idempotent acknowledgments. When a
write cannot be confirmed across a lease or process change, show its
uncertain status. Preserve pending drafts on the phone.

Scroll the terminal to read the history retained by Ghostty. New output
can arrive while the selected scrollback stays in view. **Back to live**
returns to the newest output. Sending input also returns to live. Scrolling
changes only the phone's viewport.

**Select text** opens a local, read-only copy of the current terminal grid,
including a view into history.
The browser provides touch selection and copies the chosen passage or the
whole screen to the phone clipboard. Ghostty supplies graphemes and soft
line wraps. Concealed cells are excluded. The snapshot clears when leaving
the surface, restarting the stream, or backgrounding the page.

Report semantic keys, committed text, paste, selection and terminal mouse
as different operations. While controlling a terminal, a tap on the active
grid clicks a cell when the program has enabled terminal mouse tracking.
The host checks the current grid and mode, then sends the press and release
together through Ghostty. Two-finger swipes and vertical wheel gestures over
a live, mouse-tracking TUI send bounded wheel steps to its current grid. A
gesture can use the existing control lease or request one without opening the
keyboard. Swipes in history or in a regular terminal scroll the phone viewport.
Pinch remains a zoom gesture. History cells cannot send clicks or wheel events
to the live program. A pasted or picked image gets a
local preview.
**Insert path** sends PNG, JPEG, WebP or GIF bytes through a bounded upload
and pastes a quoted desktop path into the selected terminal. It does not
submit the command or change the system clipboard.

Codex can turn the pasted image path into a composer attachment. Claude Code
accepts image paths in a prompt. This keeps the attachment in the selected
terminal and avoids modifying a clipboard shared by other desktop apps.
The Kitty clipboard protocol can carry MIME data to clients that opt in.
Codex's native clipboard-image shortcut currently reads the host clipboard
through a different path.

[Codex clipboard implementation](https://github.com/openai/codex/blob/main/codex-rs/tui/src/clipboard_paste.rs)
· [Claude Code image workflows](https://code.claude.com/docs/en/common-workflows#work-with-images)
· [Kitty clipboard protocol](https://sw.kovidgoyal.net/kitty/clipboard/)

The upload is bound to the device, surface and live input lease. The host
checks the image header and dimensions, writes a private temporary file,
and returns a single-use ticket. Its input sequence deduplicates transport
retries. Undelivered tickets expire after two minutes. A delivered file
stays available for up to 30 minutes so the user can submit the command.
Closing or replacing the terminal, revoking the device, or stopping mobile
access releases the associated files.

## Loopback origin

The HTTP service binds only to IPv4 loopback. Its configured public
HTTPS origin must match the browser's Origin header. When configured, every operation
also verifies the Cloudflare Access assertion against a current trusted
key set. The host fetches the configured team's published JWKS over HTTPS,
with redirects disabled and a bounded response and deadline. Concurrent
cache misses share a refresh. Unknown key IDs can trigger a refresh at
most once per cooldown. An unsuccessful refresh preserves the last
valid set only until its existing expiry. A stream cannot outlive the
key set used for its initial verification. An invitation binds its first
claimant to a random browser proof and, with Access, to the signed subject. Tunnel-only grants are bound to the origin in a separate store namespace.
The desktop approval applies to that claim and permission alone. The phone
then receives a Secure, HttpOnly, SameSite=Strict cookie. Responses use
`Cache-Control: no-store`.

The workspace endpoint returns the published window, tab, pane and surface
order for the authenticated device. It omits closed and unpublished
surfaces. A surface-only grant hides siblings and ancestor titles. The
browser resolves selection by surface ID after a move. If that surface
disappears, selection becomes unavailable and key input cannot fall through
to the terminal that takes its former position.

The desktop registers each input endpoint. Lease issuance and input
delivery check the requested surface and the device grant. Local writes
invalidate the mobile lease under the same lock used to deliver remote
input. A failed endpoint write invalidates the lease because its effect
may be uncertain. HTTP retries use the same sequence and lease and receive
a duplicate acknowledgment without applying the input twice.

The browser opens a binary WebSocket with the `con-terminal-v1` subprotocol.
The upgrade verifies the same Access identity, device cookie and origin as
the HTTP API. Its resume cursor carries an epoch and decimal sequence.
The socket sends a checkpoint for a new epoch or an expired cursor,
then emits ordered output and resize records. The socket sends keepalive
pings while idle and closes on revocation. The loopback HTTP output route
remains available to integration tests. Cloudflare Tunnel can buffer plain
HTTP streaming responses, so the browser uses WebSocket for live output.
The browser closes its socket when the page goes into the background or
the back/forward cache. It retains the painted canvas, Ghostty instance and
last applied cursor across connections. A network-online event interrupts retry
backoff without restarting an active socket. iOS tries one reload if the OS
terminates the WebKit content process. The browser validates each record before
passing it to libghostty. An interrupted record never advances that
cursor. The origin bounds concurrent streams and replay batches, honors
response backpressure, checks the view grant before each record, and wakes
idle subscribers on revocation or source replacement. A desktop output
source wakes subscribers only after committing the matching parser update.
On the portable backend, the first viewer starts the replay journal for a
single live parser. Unviewed terminals do not record output. It holds a weak reference to that parser and cannot keep a
closed terminal alive. Creating another share starts a new journal.

[Cloudflare Tunnel streaming documentation](https://developers.cloudflare.com/tunnel/troubleshooting/#cloudflare-tunnel-is-buffering-my-streaming-response-instead-of-streaming-it-live)

The input endpoint must complete writes synchronously and avoid a callback into
the origin. Integration with the desktop must observe these semantics at
the point of terminal input, including local paste and key handling.

## Mobile web surface

The origin serves the paired interface and local Ghostty engine from the same
origin. The portable desktop build embeds the size-optimized Ghostty WASM
engine built from the same pinned source as its native VT parser. Narrow screens show the selected terminal with an on-demand
session list. iPad keeps the same focus layout and fits the selected pane to the available width. Wide desktop browsers show the list beside the terminal. Browsers
exposing viewport segments keep the terminal and its controls clear of the hinge.
The inventory groups terminals by window and tab. Phones group tabs into tinted tiles inside each window. The current tab uses
a green fill, with separate contrast for its selected surface. A floating
toolbar returns to the selected terminal and opens settings. Refresh belongs to the session list header. The session list and
terminal share one navigation bar, and settings open as a bottom sheet.
On phones a single navigation bar holds the accessible session switch, active
terminal heading and view tools. The terminal fills the width while the
controls and text inset respect device safe areas. The opaque session panel
covers the terminal while focus is in the list. Only the list content animates
on open, with motion disabled when the browser requests reduced motion.
The terminal header gives the surface title the most space, with its tab context
beneath it and labeled Phosphor controls for selection and width. Connection status stays in the header, with live status readable by assistive
technology on phones and reconnecting status shown visually. The Type action
requests a lease and focuses an inline input target in the same gesture, so
WebKit can raise the keyboard without reserving a separate input area. Input
committed while the claim is pending is staged in order. The local editor
and terminal shortcuts are available from Terminal options. While the
input is open, the phone shell uses the visual viewport's height and vertical
position at normal zoom. Return stays outside the scrollable key strip so it
remains reachable on the foldable cover screen. The live grid keeps its painted
cursor visible, and browsing scrollback retains its position as output continues.
The terminal draws at device scale within a bounded pixel budget and offers
fit-to-width without resizing the desktop PTY. It waits for OpenMono before
painting the first frame, including pane previews. Opening or browsing a
terminal does not claim a lease.

Live keys can pipeline up to eight packets over the terminal WebSocket without
waiting for a network round trip between packets. The host applies them in
order and acknowledges only after dispatch. A timeout, reconnect or missing
acknowledgment can retry the same sequences under the existing lease. A new
epoch, revoked grant or desktop takeover invalidates those writes. Hosts that
do not advertise socket input use the acknowledged HTTP path.

The local composer renders text immediately. Live TUI output still reflects the
actual program and network delay. A native terminal view can improve keyboard
integration, shaping and paint cost. To evaluate it, measure dispatch to
acknowledgment and dispatch to painted echo separately. Drafts are retained in the page when a session
switch or loss of control interrupts input. The standalone web app
manifest uses the con app icon and a fixed start URL, so a Home Screen
shortcut never retains a pairing secret. The browser restores the
selected surface from local storage and verifies access again on launch. When
Access redirects an expired login, the browser hides the terminal and provides a
sign-in action on the original site. Unsent text is available to copy before
leaving the page.

The page starts the terminal modules and OpenMono Nerd load in parallel.
Ghostty instantiates and replays the checkpoint while the font loads. The first
visible frame waits for a font result. On failure, terminal text uses the
monospace fallback. Program marks use a stable terminal icon until OpenMono is
available, including when it fails to load. The browser can revalidate the font
by content hash without downloading its body again. Device and terminal data
continue to use no-store.
The native iOS and Android packages include the OpenMono WOFF2 and terminal
artwork. Android serves package assets for the paired origin's visual resource
requests. iOS advertises its bundled visuals to compatible desktop hosts. WebKit uses
a local scheme for illustrations and receives the font and icon-mask bytes
from the app before the first terminal paint.
Remote terminal data and the version-matched engine remain on the paired
origin. The WOFF2 file is a compressed copy of the desktop TTF under the same OFL, with its full character map and
single-cell Nerd glyph metrics. The browser synthesizes bold and italic.
Regenerate it from the bundled original with FontTools and Brotli:

```sh
fonttools ttLib.woff2 compress assets/fonts/openmono/OpenMonoNerd-Regular.ttf
```

Ghostty supplies the foreground, background, ANSI palette and cursor color.
The mobile browser shell follows the phone's appearance independently, so a
terminal using a desktop theme such as Flexoki Light keeps that theme even on
a dark phone.

The browser compiles the Ghostty WASM module once per page. Each live terminal
mirror gets its own instance and parser state. Canvas redraws Ghostty's dirty
rows and uses the packed scalar for single-codepoint cells. It asks Ghostty for
UTF-8 when a cell contains a grapheme cluster. Each glyph keeps its reported
column, and paint reuses the assigned Canvas font and color. With DEC mode 2027 enabled, a joined emoji is one glyph
draw spanning the native cell width. When that mode is off, the browser
preserves the separate cells and their positions.

Linux CI exercises the packaged WASM with fresh checkpoints from the native
VT library built in the same Cargo invocation. The Canvas test covers CJK
cell widths, a color sequence split at a viewport checkpoint, and cursor
visibility. Run it with Node.js on PATH:

```sh
cargo test --locked -p con-ghostty --lib packaged_mobile_engine_restores_native_checkpoints -- --ignored
```

On macOS, add `--features vt-tests` before `--lib` to build the portable
native parser alongside the embedded one.

## Portable desktop preview

See the [Mobile Access guide](../mobile-access.md) for the user-facing setup.

On Windows and Linux, point a Cloudflare Tunnel to `http://127.0.0.1:7846`. In **Settings → General →
Mobile Access**, enter the public HTTPS URL. Access users can also supply the team and AUD. Use the same local port in con and the Tunnel route.
[Cloudflare Access setup](https://developers.cloudflare.com/cloudflare-one/access-controls/applications/http-apps/self-hosted-public-app/).

The same fields are available in [con's configuration file](configuration.md):

```ini
con.version = 1
con.mobile.origin = "https://mobile.example.com"
con.mobile.access_team = "example-team"
con.mobile.access_audience = "replace-with-the-application-aud-tag"
con.mobile.port = 7846
```

Open con and choose **Pair Phone (View Only)…** or **Pair Phone (Control)…**
from the command palette. Control still requires an explicit takeover on
the phone. Desktop input invalidates the previous mobile lease at the PTY
writer. Remote text and keys go through Ghostty's normal input paths. A
paste that requires desktop confirmation is held as a draft on the phone.
Tap **Ctrl**, then type a letter or tap a terminal key to send a Control
combination. The modifier clears after one key and stays out of paste and IME.
The terminal-key row scrolls on narrow screens while **Return** stays visible.

The command starts the loopback listener and shows a one-use QR code. Scan it
with your phone, or use **Copy link**, then sign in through Access and choose
**Pair this device**. The same desktop window shows the verified account and
a six-digit code. Choose **Allow** only after matching the code on your phone.
Closing the window cancels an invitation that still needs approval. All ordinary windows contribute their live terminal surfaces. Detached panes
and tabs retain surface IDs. A replaced PTY retains its surface ID and starts
a new output epoch. **Stop Mobile Access** closes the listener, revokes
devices and releases all capture journals. **Reconnect on Launch** is off by
default. Turn it on to resume mobile access only when an approved device is
still valid. With this preference off, choose **Start Mobile Access** after
restarting con to reconnect previous devices without scanning another code.
Workspace grants last up to 30 days from approval and remain bound to
the same origin and authentication mode. With Access, grants also bind to the
application and signed account. Changing the Access application
invalidates the saved approvals. Single-terminal grants stay tied to the live
host instance. Saving changed connection settings stops the previous listener.

Open **Mobile Devices…** in the desktop command palette to review active
pairings. The list shows the verified account, what the device can access,
and the matching code shown during pairing. **Revoke access** ends that
device's output and input without disconnecting other paired devices.

## Notifications

In **Sessions → Mobile settings → Notifications**, turn on alerts for this paired device. On
iPhone and iPad, first add con to the Home Screen and open it from there.
Supported Android browsers can subscribe directly. The browser asks for
permission when you turn alerts on.

The host sends generic notices for terminal attention requests and for
explicit program reports that move from working to waiting or finished.
A device viewing the same live terminal receives no push. The host spaces
notices from a terminal at least five seconds apart. Text contains neither
the transcript nor project paths, and selecting the notification opens the
surface through normal authentication. Revoking a device or stopping mobile
access also removes its host subscription.

The desktop stores a separate local Web Push signing key. An opted-in
subscription reconnects with its approved device after a desktop restart.
If the signing key changes or the device pairs again, turn alerts on again. Push
delivery is independent of the Tunnel. A push provider can display a notice
only after the host has sent it, so a sleeping desktop cannot originate alerts.

## macOS embedded surface boundary

macOS embeds the full Ghostty surface. Its PTY reader, parser and renderer
live within that surface. The published embedding API offers text and size
queries. The VT snapshot encoder is available in the same Ghostty source
revision through the standalone VT API, whose handle owns a different
parser. A text query or a separate parser fed with recent PTY bytes cannot
represent the live surface's modes, partial control sequence, alternate
screen and cursor.

The pinned mobile interface is an opt-in output observer plus a bounded
checkpoint operation on an embedded surface:

- Install or remove observation with the surface owner. Observe PTY data at
  the end of `Termio.processOutputLocked` and the accepted grid size after
  `Termio.resize` changes the parser. Both observations already share the
  renderer-state mutex. Invalidate the replay cursor on output-affecting
  changes that cannot be represented as records, such as an explicit palette
  reconfiguration.
- Encode the live surface's terminal state **and parser continuation** while
  that mutex is held. Publish the checkpoint and its journal cursor before
  releasing the lock. A client must either receive all events after the
  checkpoint or request another one. In particular, a snapshot followed by
  separately reading the latest cursor can skip a write that occurred
  between the two calls. At first attach, retry at a parser boundary if
  continuation tracking did not observe the start of an unfinished sequence.
- Keep the observer synchronous and bounded. It can copy records or
  invalidate a cursor and signal a waker. It cannot call desktop UI,
  re-enter Ghostty or perform network I/O. Serialize detach with callbacks,
  remove the observer before releasing its userdata, and keep off-thread
  consumers on owned records rather than a raw surface pointer.
- Dispatch input on the owning window. Committed text goes directly to the
  PTY so bracketed-paste mode does not wrap each typed chunk. Semantic keys
  use Ghostty's native encoder for press and release, without entering the
  desktop binding or pending key sequence paths. Explicit paste and image
  paths use the protected paste entry point. A denied paste is a rejected
  operation. TUI taps check the current mode and both renderer and parser
  grid dimensions before queuing one combined mouse report.
- Recheck the device grant, lease, live surface instance and desktop input
  generation at dispatch. macOS queues authorized claims and writes for
  the GPUI owner with a bounded capacity. The network task releases the
  state mutex before waiting and the owner rechecks Access expiry, the
  device grant and the lease before applying input. Canceled work is
  discarded before application. The response is sent after the native
  boundary completes.

Validate against one embedded surface emitting an incomplete CSI or UTF-8
sequence across the checkpoint boundary, concurrent output and resize,
alternate-screen entry and exit, surface reparenting, and close during a
checkpoint or queued write. The browser should reconstruct the visible grid
and cursor from the checkpoint plus records and a local key must take
precedence over an older remote claim. Compare remote and local input paths
for bracketed paste, mode-dependent keys and an agent accepting an image
path. An isolated embedded-library experiment produced a checkpoint after
a real PTY wrote the first half of a color CSI. The current browser WASM
restored that snapshot, applied the next resize and completed the CSI from
the following output record. The text after the cut rendered in red at the
resized grid dimensions. A checkpoint taken in the alternate screen restored
the primary screen on exit. Changing the native palette and resetting the
terminal each invalidated the old cursor, and the browser restored the changed
color and cleared screen from replacement snapshots. A synchronous writer
cancellation returned the corresponding cursor without advancing it.
Detaching the observer stopped callbacks. The WebSocket integration test
covers reconnecting from an invalidated cursor within the same surface epoch,
even with no later PTY output. A separate native PTY probe checked the
exact bytes for committed Chinese text, application cursor mode, Return,
Kitty key press and release, and bracketed paste. It also verified that
unsafe multiline paste was denied outside bracketed-paste mode and a
configured close-surface binding could be identified before sending a key.
The probe exercises the native input calls in isolation. The terminal-only
ABI also passed a PTY test with Ctrl+W configured as a desktop close binding,
an SGR mouse press and release, and a stale-grid tap that produced no bytes.
The application endpoint checks the native owner thread, live surface
incarnation and local input generation before invoking these calls.

The loopback control fixture paired a Chromium touch viewport against the
Rust origin. An isolated AppKit surface applied each accepted operation on
its owner thread and a real PTY checked the exact bytes for committed text,
arrow keys, Return, Ctrl+W, bracketed paste and a tap. The protected paste
returned 422 after the PTY disabled bracketed paste. After a desktop
takeover in the origin, an old lease returned 409 before dispatch. The test
used a local Access assertion fixture and a separate native surface process.

A separate loopback fixture relayed live AppKit/PTY captures through the Rust
origin, using an Access assertion fixture and a narrow Chromium viewport.
It verified entry from an alternate-screen checkpoint, primary-screen replay
from the PTY, palette and reset resnapshots within one epoch, and clearing the
view after the native surface was removed. A second browser attached after
output had advanced and restored the older checkpoint followed by its replay.
Applying the palette also emitted
a resize at the existing grid size. The reset checkpoint carried the actual
native cursor after that resize rather than an inferred next sequence. The
fixture relays the native captures in distinct phases.

The Rust capture adapter owns the native registration while the terminal is
alive. A checkpoint call holds the surface lifetime guard without taking the
journal lock. The native output callback takes only the journal lock. Closing
the terminal waits for an in-flight native read, synchronously unregisters
the callbacks and clears the handle before Ghostty can free the surface. An
older client observes closure without retaining the native terminal. Native
event cursors are preserved when resizing, invalidating or dropping an
oversized event. The next eligible replay or checkpoint covers the gap.

The adapter is covered by lifecycle and snapshot-budget tests and was linked
against the embedded API prototype for output, resize, reset and detach on a
real PTY. The desktop terminal publishes the output only when its Ghostty headers
provide the full capture ABI, whose callback and writer layouts are checked
during the build. Registration stays idle until the first reader asks for a
checkpoint. A macOS build with that ABI uses the embedded library to validate
snapshot prefixes and builds the WASM engine separately. The release build
does not link a second native Ghostty library. The settings, command
palette, launch restore and notification paths use the same mobile host
capability. On macOS that capability requires capture, terminal-only input
and the packaged WASM engine. The mobile branch pins the public
[embedded capture and input commit](https://github.com/wey-gu/ghostty/commit/3ffb220637f3a28c5ab334502e389a6328f2f6a1).
The pin is based on [upstream `9807565491`](https://github.com/ghostty-org/ghostty/commit/9807565491241b825ac3c01b2dce4d89bea3d8d9).
Return to official Ghostty when an equivalent ordered capture and terminal-only
input API is available alongside the OSC interfaces already tracked by con.

[Ghostty embedding C API](https://github.com/ghostty-org/ghostty/blob/main/include/ghostty.h)
· [Ghostty VT snapshot API](https://lib.ghostty.org/vt/group__snapshot.html)

## Implementation status

The current work has a shared frame journal, a VT checkpoint and replay
adapter for the portable backend, a libghostty-vt WASM replay and Canvas renderer prototype,
and device and input-lease state machines with fixture tests. The browser
input adapter separates committed text, control keys, paste and image
selection. Loss of the old lease separates ambiguous and unsent input.
Image attachments are staged as size-bounded private files with one-use
tickets scoped to the device, surface and input lease. The loopback origin connects
Access verification, pairing and ordered input to a registered fixture.
The origin also streams output from a registered source and the browser
client passes those records to the Ghostty renderer. A WebSocket sends its
applied-cursor target after replay reaches the live stream, including when
nothing changed while the phone was asleep. The browser checks that cursor
and renders it before enabling input. Text entered during a gap becomes a
local draft. Native VT output has been exercised through a paired loopback subscription. The portable desktop preview publishes live workspaces and supports
desktop-approved pairing and connection settings. Chromium received a real
Web Push notification, and an Android emulator opened the targeted terminal
from the system notification. iOS Home Screen push and physical device tests
remain. The mobile branch uses the pinned embedded checkpoint, ordered output
and terminal input interfaces on macOS.

[Cloudflare Access JWT and key rotation documentation](https://developers.cloudflare.com/cloudflare-one/access-controls/applications/http-apps/authorization-cookie/validating-json/)

Exercise a live full-screen TUI over a real tunnel. Pair and reconnect after sleeping, resizing and network changes,
paste text and an image while an agent is waiting, and revoke a connected
device during output and during input. Measure first usable frame, bytes
sent, and input-to-paint p50/p95 separately. Include iPhone, iPad split view,
and the narrow, book and tabletop postures of Android foldables.
