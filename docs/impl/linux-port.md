# Linux Port — Plan and Status

con ships on macOS, has a working Windows beta, and now has a real
Linux preview built around Unix PTY + `libghostty-vt` + a GPUI-owned
cached glyph grid. The same `con` binary that runs on
macOS now opens on Linux with client-side decorations (no native WM
titlebar stacked on top of the GPUI shell), a transparent ARGB
window with rounded corners, the same caption cluster Windows
ships, IoskeleyMono-shaped styled cells, the user's theme palette,
and per-pane / per-surface opacity composited by the desktop.
This document is the Linux single-source-of-truth equivalent of
`docs/impl/windows-port.md`: it captures the upstream constraints,
the recommended architecture, and the staged path from today's
preview pane to a fully shippable Linux terminal backend (the
remaining work includes desktop input validation and packaging).

This is a planning document, not an implementation log. The live issue
tracker is GitHub issue #18. The deeper architecture notes live in
`docs/study/linux-port-feasibility.md`,
`docs/study/ghostty-linux-embed-gap.md`, and
`docs/study/gpui-linux-interop-gap.md`.

## Building today

Current platform state:

| Target | UI binary | Terminal pane | Control socket | Agent / settings / CLI |
|:-------|:---------:|:-------------:|:--------------:|:----------------------:|
| macOS  | ✅ real   | ✅ libghostty + Metal | `/tmp/con.sock` | ✅ |
| Windows | ✅ real  | ✅ libghostty-vt + ConPTY + D3D11/DirectWrite | `\\.\pipe\con` | ✅ |
| Linux  | ✅ real   | ✅ Unix PTY + `libghostty-vt` + GPUI atlas glyphs on a fixed cell grid | `/tmp/con.sock` | ✅ |

On Linux today:

```bash
cargo build -p con --release
```

### Desktop terminal contract

The installed desktop entry advertises Con as an `xdg-terminal-exec`
provider. Desktop launchers and compositors can therefore open a shell in a
specific directory or run a TUI without wrapping the request in a shell:

```bash
con --dir "/path/with spaces"
con --app-id=org.example.editor --title="Editor" -e nvim -- notes.md
```

A desktop shell such as Mandara can supply process-local defaults before
`-e`. For example, with the requested font already installed:

```bash
con --terminal-only --default-font "CaskaydiaCove Nerd Font Mono" --dir "$HOME"
```

`--terminal-only` starts windows with the agent panel and input bar hidden.
Opening either restores access to the agent and allows the normal model
catalogue refresh. The flag preserves saved visibility preferences and
does not disable other networking or act as a sandbox.

`--default-font` supplies a family when the user has not set one. An
explicit font (including Ioskeley Mono) or a config-file include takes
precedence. If the requested family is not installed, con uses its built-in
font, as it does without the flag. Saving unrelated preferences leaves the
font implicit. The launcher does not install fonts or override the text
shaper. The default font features remain active, subject to terminal cell
boundaries.

`-e` consumes the remaining arguments as one command invocation. Con preserves
argument boundaries, starts that command exactly once in the first pane, and
does not add login-shell flags. `--working-directory` is the canonical spelling;
`--dir` is supported for launcher compatibility. A positional path retains its
existing meaning as a Con workspace profile, and cannot be mixed with a command
or working-directory request.

The tarball and Flatpak desktop entries carry the same `X-TerminalArgExec`,
`X-TerminalArgDir`, `X-TerminalArgTitle`, and `X-TerminalArgAppId` declarations.
The one-line installer rewrites only `Exec` and `TryExec` to the selected install
location, so the capability metadata stays intact.

What that gives you:

- GPUI window shell on Linux with **client-side decorations by default** (no
  xfwm4 / mutter / kwin titlebar stacked on top of the GPUI shell);
  the in-app top bar carries the same minimize / maximize / close
  caption cluster Windows uses. On native Wayland, Niri defaults to
  requesting compositor decorations. See [frame overrides](../install.md#wayland-window-frames).
  Keep the caption and corner decisions based on the negotiated decoration
  mode, since the compositor can decline the request.
- tabs, sidebar, agent panel, settings, command palette
- Unix-domain control socket at `/tmp/con.sock`
- `con-cli` and all portable crates working
- a real Linux terminal pane backed by Unix PTY + `libghostty-vt` and
  rendered through one GPUI text canvas per grid. Shaped spans and color
  runs remain cached per row. ASCII cells are batched;
  non-ASCII native cells are shaped independently with complete graphemes
  and positioned using Ghostty's cell widths. SGR colors, bold (`FontWeight::BOLD`), italic
  (`FontStyle::Italic`), underline, strikethrough, inverse, and a
  block cursor (fg/bg swap on the cursor cell) all survive
- terminal text selection with left-drag, `Ctrl+C` copy-and-clear
  semantics, and `Ctrl+Shift+C` clipboard copy. Plain `Ctrl+C` still
  sends interrupt when no text is selected.
- terminal mouse reporting through the shared Ghostty encoder: left, middle,
  and right buttons, drag/hover motion, and vertical/horizontal wheel reports.
  Legacy, UTF-8, SGR, URXVT, and SGR-pixel formats follow the child's modes;
  Ctrl/Alt modifiers and physical grid coordinates reach the encoder. Shift
  starts local selection instead, without dropping releases for an already
  captured terminal gesture.
- terminal-local Tab / Shift+Tab capture, so shell completion and TUI
  focus/navigation keys reach the Linux pane instead of being swallowed
  by GPUI focus traversal
- terminal C0 control chords for both letters and defined ASCII punctuation,
  including `Ctrl+]` -> GS (`0x1d`), `Ctrl+/` -> US (`0x1f`), and
  `Ctrl+@` / `Ctrl+Space` -> NUL (`0x00`). Interactive `Ctrl+1..9` stays
  reserved for tab switching on Linux; the surface-control parser still accepts
  legacy `ctrl-2..8` aliases for automation.
- IoskeleyMono shaping (the user-facing display name `"Ioskeley
  Mono"` is normalized to the registered TTF family `"IoskeleyMono"`
  before lookup so GPUI's CosmicTextSystem resolves the embedded
  font instead of falling back to a system proportional sans)
- the user's `TerminalColors` (foreground / background / 16-color
  ANSI palette) plumbed into `VtScreen::set_theme` at session spawn
  and live whenever the user picks a theme in settings
- OSC 7 cwd updates are captured by Con's Rust VT wrapper instead of
  relying on libghostty-vt's terminal-only stream handler, so Linux
  pane/session state can follow shell-reported directory changes
- transparent ARGB window with rounded corners (14 px on Linux, no
  corners from `NSWindow` or DWM here so we use a transparent GPUI
  toplevel and clip the workspace frame itself). The top-level
  GPUI `Root` must stay transparent; otherwise the clipped workspace
  still sits over an opaque rectangular app fill and the outer
  corners read as square. Per-pane / per-surface opacity composites
  through to the desktop
- Linux backdrop blur is intentionally not enabled yet. KWin exposes
  `org_kde_kwin_blur`, but GPUI's current Wayland hook commits blur
  for the whole surface instead of a rounded region, which makes the
  window look rectangular even when the app paint is clipped. Shape
  correctness wins until the platform layer can set a rounded blur
  region. On X11 / mutter / sway there is no portable backdrop-blur
  protocol anyway
- a snappy paint pipeline: redundant per-tick snapshot refreshes
  and `Vec<Cell>` deep-equality compares were removed, PTY output now
  wakes the Linux terminal view directly instead of waiting for the
  workspace's idle poll loop to discover new output, the view caches
  per-row text spans and shaped layouts. Changed VT generations still
  check every visible row for alternate-screen restore correctness, but
  unchanged spans retain their shaped layouts. The placeholder
  for "Waiting for shell prompt…" only ever shows before the first
  prompt — alt-screen TUIs (htop, vim, less, fzf) no longer flash
  the placeholder during their startup gap

What it still does **not** give you:

- native packaging artifacts (`.deb`, AppImage, Flatpak, …); the
  current release pipeline already ships a tarball, one-line installer,
  `co.nowledge.con.desktop` launcher identity, icon install, appcast,
  and notify-only updater

### Grid geometry contract

The Linux view counts columns and rows in logical pixels inside its terminal
padding, using the same effective font size and cell metrics as painting.
Do not divide the whole pane by rounded physical cell sizes: fractional-scale
rounding accumulates across a row and can report cells outside the visible pane.
PTY pixel dimensions exclude the padding, while selection autoscroll measures
the whole pane. Libghostty-vt still receives the existing physical cell metrics
for Kitty image placement. Native Linux CI runs the view's grid, resize,
selection and image regression tests. See issues #485 and #486 for the sizing
fix and the separate pointer-coordinate follow-up.

Row height comes from the terminal font's own ascent and descent, so every
font keeps the spacing its designer chose. The view refreshes it before sizing
the PTY grid and before painting. Pass the same value to every consumer: grid,
paint, pointer mapping, wheel, IME and Kitty images. GPUI does not expose the
font's line gap, so fonts that declare one get slightly shorter rows than in
Ghostty. Cell width is still a fixed ratio of the font size.

### Scrollback contract

The wheel goes to the application only while it tracks the mouse
(`mouse_tracking_active()`) and Shift is not held. Decide from that mode, not
from whether a report was written: a press over the padding writes nothing and
must not scroll Con's view under a tracking application. Otherwise
`LinuxPtySession::scroll_viewport_or_alt_screen` scrolls the scrollback, or on
the alternate screen with alt-scroll mode (DECSET 1007) sends cursor keys.
Convert wheel deltas with the painted logical row height, as in the grid
geometry contract above. GPUI's X11 and Wayland backends move a Shift+wheel onto
the horizontal axis, so with Shift held the vertical amount arrives on `x`. The row remainder and cursor-key helpers live in
`con-ghostty/src/scroll.rs`, shared with Windows.

Shift+PgUp/PgDn page Con's view on the primary screen and go to the application
on the alternate screen. The overlay thumb uses the shared geometry in
`con-app/src/terminal_scrollbar.rs`. To check scrolling by hand against an
isolated profile, run `scripts/linux/scrollback-repro.sh <con> <con-cli>` (issue
#497).

Current verification note:

- ChromeOS/Crostini is acceptable for Linux build/startup smoke checks.
- The Linux preview has been verified end-to-end on an XFCE +
  software-Vulkan (llvmpipe) cloud-VM session — full launch flow,
  styled output, transparent rounded chrome, htop in the
  alternate screen — so the paint path is proven on a real Linux
  desktop session, not just a headless harness. Validation on a
  hardware-accelerated Wayland / X11 native session and on
  multiple desktop environments (GNOME, KDE) is still the next
  useful step before the Linux preview comes off "preview" on the
  tracker.

The Linux CI job already installs the GPUI runtime dependencies on
`ubuntu-latest` (`libxcb-*`, `libxkbcommon-x11-dev`, `libwayland-dev`,
`libvulkan-dev`, `libfreetype-dev`, `libfontconfig1-dev`) and verifies
that the workspace still compiles there. The local Linux backend
also requires Zig so `con-ghostty` can build `libghostty-vt`, just like
the Windows backend does.

Linux release builds pass an explicit generic Zig target to the
`libghostty-vt` build (`x86_64-linux-gnu` and `aarch64-linux-gnu`
for the two artifacts) instead of relying on Zig's native host target. This keeps the
static VT archive from inheriting CI-runner CPU extensions that may not
exist inside WSL, older desktops, or virtualized Linux environments. Use
`CON_GHOSTTY_VT_TARGET` only when intentionally testing a different Zig
target triple.

## Upstream status

### GPUI / Zed on Linux

Zed's upstream Linux backend is real and production-grade:

- `gpui_linux` selects a native client at runtime: Wayland when
  `WAYLAND_DISPLAY` is present, X11 when `DISPLAY` is present, and
  headless otherwise.
- Linux rendering goes through GPUI's own GPU path, not an embedded GTK
  widget. The backend uses `WgpuRenderer` against Wayland/X11 raw window
  handles.
- Text goes through `CosmicTextSystem`.
- Window kinds on Linux are `Normal`, `PopUp`, `Floating`, `Dialog`,
  plus Wayland-only `LayerShell`.

Important consequence for con:

- GPUI Linux gives us a real host app shell, clipboard, menus, input,
  and top-level windows.
- It does **not** currently give con a "host an arbitrary foreign Linux
  surface/widget inside the view tree" API analogous to the macOS
  `NSView` embedding boundary.

### Ghostty on Linux

Ghostty itself has real Linux support upstream:

- the Linux application runtime is GTK-based
- the Linux renderer is OpenGL-based
- Ghostty's own PTY/runtime path works on Linux already

That means Linux is not in the same place as Windows. We do not need to
assume "Ghostty has no Linux runtime."

But con does not consume Ghostty as a standalone GTK app. It consumes the
**embedded C API** via `con-ghostty`, and that is the critical boundary:

- the public `ghostty.h` platform enum still only exposes `MACOS` and
  `IOS`
- the embedded runtime's `Platform` union still only accepts macOS/iOS
  host views

So from con's point of view today, upstream Ghostty Linux support exists
but is not yet exposed through the embedding interface con uses on macOS.

One more important detail from the feasibility study: Ghostty's OpenGL
renderer already contains an `apprt.embedded` code path, but it is
explicitly stubbed out today for non-Darwin embedding and comments mark
rendering there as broken. So the Linux embed gap is not just "missing a
Linux enum tag in the C header"; it also includes real embedded-renderer
work upstream.

## Design conclusion

Linux is **closer to macOS in upstream capability** than Windows was:
Ghostty already owns PTY, terminal runtime, and renderer on Linux.

Linux is **not yet equivalent to macOS in embedding shape**:

- con is a GPUI app, not a GTK app
- Ghostty's embeddable C API does not yet expose a Linux host surface
- GPUI Linux does not currently expose a child/foreign-surface embedding
  primitive inside the view tree

We no longer need a split-brain Linux plan. The architecture decision is
now frozen:

- **con will ship a local Linux backend**
- **we will not block Linux on upstream Ghostty or GPUI embed work**

Upstream improvements remain welcome future optimizations, but they are
not the delivery plan.

## Terminal integration options

### Option A — upstream-first Linux embedding

Extend Ghostty's embedded C API so Linux is a first-class platform, then
teach con to host that Linux surface inside its GPUI shell.

What this would require:

- upstream Ghostty embedded-platform additions for Linux
- a Linux host-surface contract that works on Wayland and X11
- either:
  - GPUI support for embedding/interop with a foreign Linux-rendered
    surface, or
  - an offscreen-texture/export path that GPUI can paint directly

Why this is attractive:

- maximum reuse of Ghostty's real Linux PTY/runtime/renderer stack
- best long-term semantic alignment with macOS
- fewer duplicated terminal behaviors in con

Why this is risky:

- depends on upstream API work in Ghostty
- may also require upstream GPUI work
- Wayland/X11 host-surface semantics are more fragmented than AppKit

### Option B — local Linux backend in con

Build a real Linux backend inside `con-ghostty`, using a Unix PTY plus a
GPUI-native render path, in the same spirit as the Windows backend.

Likely ingredients:

- Unix PTY session management (`forkpty` / `openpty`)
- either `libghostty-vt` or another bounded terminal-state contract
- GPUI/wgpu rendering on Linux
- Linux clipboard, keyboard, mouse, selection, and resize plumbing

Why this is attractive:

- no upstream blocker to start implementation
- predictable ownership boundaries
- shares some shape with the existing Windows backend architecture

Why this is less attractive than macOS-style embedding:

- duplicates more terminal integration locally
- gives up the advantage of Ghostty's existing Linux application/runtime
  work

### Architecture decision

Linux now follows the same delivery principle that worked on Windows:

- choose the long-term-correct local architecture
- do not wait on upstream platform hooks to become available

Concretely, that means:

- Unix PTY ownership lives in `con-ghostty/src/linux/`
- terminal rendering will be GPUI-owned on Linux
- Ghostty's Linux runtime remains relevant study material, but not a
  ship blocker for con

This preserves control over schedule and keeps Linux aligned with con's
actual product boundary: a GPUI application with a terminal backend it
can ship.

## Staged plan

| Phase | Goal | Deliverable | Exit criteria | Status |
|---|---|---|---|---|
| 0 | Portable groundwork | Linux CI smoke test, stub backend, Unix socket transport | `cargo build -p con` works on Linux with a placeholder pane | ✅ landed |
| 1 | Architecture freeze | `docs/impl/linux-port.md`, tracker refresh, upstream constraints written down, Linux-specific placeholder module boundaries | Linux plan is explicit and no longer piggy-backs on the Windows plan | ✅ landed |
| 2a | Ghostty feasibility spike | confirm exact upstream delta needed for Linux embed (`ghostty_platform_*` additions, host-surface contract) | bounded upstream worklist exists, or path is ruled out | ✅ landed |
| 2b | GPUI feasibility spike | confirm whether con needs foreign-surface embedding, texture interop, or neither | bounded GPUI worklist exists, or path is ruled out | ✅ landed |
| 2c | Architecture decision | pick Linux backend lane | one recommended implementation path, no split-brain plan | ✅ landed |
| 3 | Linux backend scaffold | `con-ghostty/src/linux/` plus `con-app/src/linux_view.rs` (or equivalent) with real lifecycle types | Linux no longer routes through the generic stub path conceptually | ✅ landed |
| 4 | First real terminal surface | PTY spawn, resize, exit, `libghostty-vt` state, GPUI-owned pane paint, real product chrome (no native WM titlebar), embedded mono font, transparent + rounded window | VT-backed Linux pane compiles and displays live shell state with SGR colors / bold / italic / underline / strikethrough / inverse, cursor block, theme palette synced from settings, IoskeleyMono shaping, client-side titlebar with min/max/close caption cluster, transparent ARGB window with rounded corners and per-pane / per-surface opacity, fast paint pipeline (16 ms keystroke-echo round-trip), no placeholder flash on alt-screen TUIs | ✅ landed (preview) |
| 5 | Input + selection + glyph-atlas grid renderer | keyboard, mouse, clipboard, bracketed paste, DECCKM, CJK IME text/preedit input, selection, plus the long-term GPUI-owned glyph-atlas grid renderer matching the D3D11/DirectWrite path Windows uses | vim/tmux/fzf/less usable on Linux at full speed | 🚧 in progress (DECCKM, bracketed paste, CJK IME text/preedit input, terminal-local Tab / Shift+Tab capture, mouse reporting, basic left-drag text selection, scrollback wheel, Shift+PgUp/PgDn and the scrollbar are wired; desktop IME validation remains) |
| 6 | Packaging | one-line installer, tarball release, desktop entry, icon integration, appcast / notify-only updater, plus native artifact strategy (`.deb`, AppImage, Flatpak, etc.) | tarball installer exists; runtime Linux app id, desktop-file basename, and `StartupWMClass` are aligned as `co.nowledge.con`; native package format decision remains | 🚧 partially landed |

## Immediate next work

With phase 4 landed (preview), the remaining Linux tasks are:

1. Measure glyph submission under full-screen scroll and mixed-script
   redraws. The grid caches logical glyph positions, identifiers, font
   and baseline metrics for single-style spans. GPUI owns device-specific
   atlas entries. Decorated and mixed runs retain the full text painter.
   Keep cell boundaries intact even when adjacent codepoints could shape
   together. Validate both paths at fractional scale.
2. Finish Linux input correctness: drag-to-scroll selection polish, and a real
   desktop/IME validation matrix across Wayland and X11. DECCKM,
   bracketed paste, basic left-drag text selection, and CJK IME
   commit/preedit input are already wired through `libghostty-vt`
   mode tracking plus GPUI's text-input path; Tab / Shift+Tab now use
   a terminal-local key context so shell completion and reverse focus
   traversal are not intercepted by GPUI's app-level focus navigation.
3. Validate on hardware-accelerated native Linux desktops (Wayland
   on KDE Plasma, GNOME / sway, and X11 on each major WM to confirm
   the transparency / rounded-CSD / caption-cluster fallback paths).
   The cloud-VM XFCE + llvmpipe + Xvfb-style display has covered the
   software path end to end (full launch flow, styled output,
   transparent rounded chrome, htop in the alternate screen,
   keystroke-echo benchmark), but the hardware path still wants a
   real-desktop pass before we drop the "preview" label.
4. Packaging: the tarball + one-line installer + `co.nowledge.con.desktop`
   launcher entry + icon + notify-only appcast path is landed. The remaining
   packaging decision is whether to add `.deb`, AppImage, Flatpak, or another
   native artifact for Linux distributions.

## Tracker shape for issue #18

Issue #18 should mirror the Windows tracker:

- concise TL;DR at the top
- explicit "Done" vs "Pending"
- architecture conclusion called out directly
- links to the Linux plan doc and the Windows tracker where relevant
- phase-based progress rather than a flat brainstorm list

### Status updates mirrored to issue #18

Per-PR status updates land on issue #18 directly. We also keep
the same write-up in this directory, dated and named after the
landed milestone, so the rationale survives outside of GitHub. Keep
this list in chronological order:

- `docs/impl/linux-port-tracker-updates/2026-04-23-styled-cell-renderer.md` — phase 4 milestone landing. Covers the styled-cell paint over `libghostty-vt`, theme plumbing, block cursor, env-bootstrap notes for a fresh Ubuntu cloud VM, plus the seven follow-on fixes that got the preview to ship-ready state: client-side decorations + caption cluster, IoskeleyMono normalization, transparent + rounded window, KWin Wayland blur, the 16 ms → 8 ms paint-loop tightening (keystroke echo 32.6 ms → 16.6 ms mean), and the alt-screen `seen_any_output` placeholder fix. Corresponds to merged PR #58.
- `docs/impl/linux-port-tracker-updates/2026-04-23-release-pipeline.md` — full milestone summary covering both #58 (runtime backend) and #59 (release pipeline). One-liner installer (`install.sh` Unix dispatcher), tarball release script, `release-linux.yml` workflow, and the notify-only updater extension (Sparkle-shaped appcast XML + `apply_update_in_place` re-runs install.sh with `CON_INSTALL_VERSION` so beta-channel users never get silently downgraded to stable). Corresponds to PR #59.
- `docs/impl/linux-port-tracker-updates/2026-04-26-render-latency-followup.md` — post-preview latency and correctness follow-up. Covers PR #65 row-level `StyledText` cache, PR #68 direct PTY wake / shared profiling, and the final htop/vim stale-row fix that rebuilds visible rows on each VT generation update.

## References

- Linux tracker: issue #18
- Windows tracker: issue #34
- Windows plan: `docs/impl/windows-port.md`
- Linux feasibility study: `docs/study/linux-port-feasibility.md`
- Ghostty embed gap study: `docs/study/ghostty-linux-embed-gap.md`
- GPUI interop gap study: `docs/study/gpui-linux-interop-gap.md`
- GPUI Linux backend: `3pp/zed/crates/gpui_linux/`
- Ghostty embedded runtime: `3pp/ghostty/src/apprt/embedded.zig`
- Ghostty GTK runtime: `3pp/ghostty/src/apprt/gtk/`

### Measuring scroll layout reuse

With `CON_GHOSTTY_PROFILE=1`, compare `vt_snapshot` and `linux_row_cache`
on the same workload. The latter reports refreshed rows, layout matches,
full invalidations and elapsed microseconds, excluding actual GPU submission.
A row may reuse a nearby layout only when its full spans, style runs and
columns match. New backgrounds and overlays still come from the current
snapshot. Changes to font metrics, colors or grid size invalidate reuse.
Test scroll in both directions, cursor blink and exiting an alternate screen.
