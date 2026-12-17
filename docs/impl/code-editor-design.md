# Code Editor and Left Sidebar

Status: Implemented
Scope: editor pane surface, left sidebar tools, file explorer, search,
vertical-tab coexistence, keybinding/focus integration.

## Current Model

The code editor is a normal pane surface inside the workspace `PaneTree`. It is
not a separate top-level editor area and there is no standalone `con-editor`
crate. Terminal panes, editor panes, the input bar, and the agent panel all
share the existing workspace layout and close/focus machinery.

On macOS, editor panes use the terminal card's shared `pane_card_geometry`,
concentric corner radii and edge color. GPUI draws the editor fill and its fine
edge in one `card_material` quad, over one flat chrome backing. Do not use
`PaneSurround` here: its complementary SVG cutouts belong to native terminal
hosts, and overlap a GPUI quad's independently antialiased curve. The pane owns
the background; the file-tab row, editor root, empty state and status row must
not paint square fills over its corners. File content stays between the tab
and status rows, including image and Markdown previews. Retain the same frame
when zooming or closing a file.
Closing the last file in a zoomed editor must also invalidate surviving native
terminal layout and restore visibility after the replacement layout. Clearing
the tree's zoom ID alone does not reveal NSViews hidden by the zoomed editor.
Windows/Linux retain their existing pane presentation until their terminal
card treatment is aligned separately; macOS native layer code is not reused
for GPUI editor content.

File names, toolbar tooltips and status information use the system UI font;
source text and line numbers remain monospace. A neutral tab fill identifies
the active file without a theme-dependent accent, and temporary titles stay
italic. File and pane controls use component buttons that stop title-drag
propagation and restore editor focus. The status row separates the truncatable
path (full path on hover) from cursor/image details.

File tabs, ordinary terminal titles and pane-local surface tabs share one
24-point header metric at the default UI size. Increase it with UI density and
label line height, not the terminal/code font size. Surface tabs replace the
terminal title in that row; they never add a second row above the terminal.
Keep scrolling tabs separate from the trailing pane controls so long names
cannot obscure zoom or close. File and surface tabs use the same compact
rounded fill, UI label metrics and component close-button sizing.

Single-clicking a file-tree row previews the file in the tab's shared editor
pane. Double-clicking the same row keeps that file open, just like double-clicking
its editor tab; later browsing may replace only another unkept preview. The
separate open-in-editor-tab action still creates or selects a window-level tab.

The left side of the window has two tab-orientation modes:

- horizontal tabs: file/search is the left sidebar panel,
- vertical tabs: the left sidebar has one rail and one active panel; Files,
  Search, and Sessions switch that panel without overlaying terminal content.

Hiding the left sidebar removes all left chrome. Unhiding restores the selected
tab orientation, the previous vertical-tab folded/unfolded mode, and the active
file/search slot.

## Left Sidebar

`crates/con-app/src/activity_bar.rs` owns the compact section switcher.
`ActivitySlot::Files` shows the file explorer and `ActivitySlot::Search` shows
workspace search. Clicking a different icon switches content and opens the
panel. In vertical-tabs mode the same section choices are surfaced in
`SessionSidebar` so the rail remains a single navigation surface.

`Cmd+B` is bound to `ToggleLeftPanel` and the user-facing label is "Toggle Left
Sidebar". The top bar sidebar button remains a first-class toggle for the same
left panel. The toggle hides or unhides the whole sidebar so terminal-only
workflows can keep a clean pane area.

The panel width is stored as `left_panel_width` in session state; old
`vertical_tabs_width` session files load through a serde alias. The vertical tab
folded/unfolded state persists as `vertical_tabs_pinned`. The active resize
gesture is owned by the workspace because it needs the full window width, agent
panel width, and pane layout constraints. While resizing, `render.rs` installs a
capture overlay so mouse movement and mouse-up events end the drag even if the
cursor leaves the handle.

## File Explorer

`FileTreeView` has an optional root. The workspace keeps it in sync with the
active focus:

- Terminal focus uses the active terminal cwd.
- Editor focus uses the active editor file's parent directory.
- If an editor file is inside the existing root, the root is preserved.
- If the root is missing at render time, the workspace performs a fallback sync
  from the currently focused pane.

Opening a file from the explorer routes through
`ConWorkspace::open_path_in_active_editor`, which reuses the active tab's shared
editor pane when possible.

## Search Panel

`SidebarSearchView` searches below the same root used by the file explorer. The
query input auto-grows from one to three lines and supports case-sensitive and
regular-expression modes.

Search intentionally has bounded work:

- `MAX_SEARCH_FILES = 800`
- `MAX_FILE_BYTES = 512 KiB`
- `MAX_RESULTS = 200`
- `MAX_MATCHES_PER_FILE = 20`

Results are grouped by file, show a per-file match count, and highlight the
matched text. The result list uses a real vertical scrollbar; it only becomes
visually relevant when the result content overflows.

## Editor Pane

`EditorView` is a lightweight multi-file editor pane:

- `EditorTab` pairs a `PathBuf`, `EditorBuffer`, and render cache.
- `EditorBuffer` owns text, cursor, selection, undo/redo, and revision state.
- Rendering uses GPUI `uniform_list` so only visible rows are laid out.
- Syntax highlighting is provided by `editor_syntax`.
- Basic language-server diagnostics are provided by `editor_lsp` when a server
  is available.
- Font family and size follow the terminal/code font settings instead of using
  a separate editor default.

The editor supports long single lines with horizontal scrolling. Cursor movement
and line-boundary actions scroll the cursor into view, including `Ctrl+A` and
`Ctrl+E`. The current cursor line renders with a subtle background, and double
click selects the word under the cursor.

Closing follows the pane model: `Cmd+W` closes editor files one by one. When the
last editor file in an editor pane closes, the pane is closed instead of
rendering a "No file open" placeholder.

Closing a modified file from its tab, middle-click, pane control or `Cmd+W`
prompts for Save, Don't Save or Cancel. The prompt includes the path to
distinguish files with the same name. The prompt owns keyboard focus until
dismissed. While the prompt is open, a terminal notification may bring
that window forward but cannot switch its tab or pane. Check pending
editor prompts as well as GPUI overlays because native sheets are
tracked separately. Closing a background file leaves the active file and its scroll
position unchanged. A failed save keeps the buffer open.

## Markdown Preview

Markdown tabs (`language_for_path == "markdown"`) can switch in place between
source editing and a rendered preview. The toggle lives at the right end of the
editor tab bar (eye/code phosphor icon) and on `Cmd+Shift+V`
(`EditorTogglePreview`, scoped to `EditorView` like the other editor bindings).

- Preview state is per `EditorTab` and session-only — it is not serialized into
  workspace layouts, and the pane tree is untouched.
- The rendered view reuses the agent panel's markdown renderer
  (`chat_markdown.rs`) through `render_parsed_chat_markdown_file_preview`,
  wrapped in a scroll container by `editor_preview.rs`. Whole-document
  rendering, no block virtualization.
- Reparsing is live: `schedule_preview_parse` debounces 300 ms, parses on the
  background executor, and caches the result per tab keyed on the buffer
  `revision`. A generation counter drops stale results, mirroring the LSP
  did-change debounce. The render pass reschedules whenever the cached revision
  lags the buffer.
- Local images render inline: `mdast::Node::Image` parses into a dedicated
  `MarkdownInline::Image`, and a paragraph holding a single image renders as a
  GPUI `img()` element with the path resolved against the markdown file's
  directory (`resolve_image_source`). Remote `http(s)` images also render
  inline through GPUI's async image asset loader (alt text shows while
  loading and as the failure fallback); only `data:` and empty URLs degrade
  to alt text. Everything keeps degrading to alt text when no base dir is
  set — so agent panel rendering is unchanged.
- Raw HTML renders structurally instead of leaking source text: block-level
  HTML goes through `html5ever` (`parse_html_blocks` — headings, paragraphs,
  lists, quotes, `<pre>`, and linked `<img>` badges map onto markdown blocks),
  while inline HTML arrives as single tag tokens and is reconstructed with a
  container stack in `parse_inline_nodes` (`<strong>`/`<em>`/`<s>`/`<code>`/
  `<kbd>`/`<a>`/`<img>`/`<br>`; `<script>`/`<style>` content is dropped and
  unknown tags degrade to their text).
- Preview mode is read-only: text mutation methods (`insert_text`,
  `delete_*`, `cut_selection`, `undo`) no-op, and editor mouse hit-testing is
  skipped while a preview is showing.

## HTML Browser Action

HTML tabs (`.html` or `.htm`, case-insensitive) show an "Open in browser"
button at the right end of the merged editor tab bar. It opens the active
file on disk in the default web browser without saving or changing the editor
buffer. The button stays available when pane title bars are hidden. Failed
launches display a notification. See [the action contract](html-browser-action.md)
for platform behavior and validation scope.

## Image Viewer

Files with an image extension (`png`, `jpg`, `jpeg`, `gif`, `webp`, `svg`,
`avif`, `bmp`, `tiff`, `tif`, `tga`, `ico` — `editor_syntax::is_image_path`)
open in a read-only viewer instead of the text editor. `open_file` routes by
extension before the text read: image tabs are created synchronously with an
empty buffer and `save_enabled = false`; the file itself is never read up
front. GPUI's `img` element streams it from disk through the shared asset
cache (`Resource::Path`), which decodes raster + SVG on the background
executor and caches by path hash — the same pipeline the markdown preview's
inline images use, so a file shown in both places decodes once.

- The viewer body centers the image with `object_fit(Contain)` capped at the
  viewport (`max_w_full`/`max_h_full`), with loading/error placeholders while
  the asset is fetched.
- Large images are refused up front: `open_file` caches file size plus
  header-declared dimensions before creating the tab. Files over 20 MB
  (`IMAGE_SIZE_LIMIT`), over 16,384 px on either axis, or over ~64 MP total
  open with an `image_too_large` flag — the body shows a "Image too large"
  placeholder instead of handing the file to GPUI, which would decode at full
  resolution and keep a `w×h×4` RGBA buffer in memory regardless of the
  on-screen size. Raster dimensions come from header-only `imagesize` probing;
  SVG dimensions are read from a bounded prefix containing the root `viewBox` /
  `width` / `height` declaration; if the root `<svg>` tag is not reachable in
  that prefix, the viewer treats the file as unsafe to decode and shows the
  placeholder.
- Image files dragged onto the editor pane open in the viewer, mirroring the
  terminal's drop handling in `ghostty_view.rs` (`drag_over::<ExternalPaths>`
  + `on_drop`). Non-image drops keep their existing behavior (the editor
  ignores them; the terminal pane pastes shell-escaped paths).
- Image tabs are inert: text mutations, undo, cut, save, and the markdown
  preview toggle are all no-ops (the same guard used by preview mode); LSP is
  skipped (`ensure_lsp_for_path` bails on image paths); text hit-testing and
  cursor/selection dragging are skipped; the cursor blink task skips re-renders
  for the active image tab.
- The status bar shows the image file size and declared dimensions cached when
  the tab opens instead of line/cursor position, keeping image-tab renders
  side-effect-free.
- The file explorer shows a dedicated image icon (`phosphor/image.svg`) for
  image files.
- The viewer never edits the file: no save button, no dirty state, closing
  follows the normal tab flow.

## Temporary file tabs

File-browser rows and search results use a temporary file tab in the editor
pane. Each pane has at most one replaceable tab. A temporary title is italic;
double-clicking the tab, editing its buffer or successfully saving makes it
permanent. Undoing an edit does not make the tab replaceable again. Temporary
file tabs are independent of the Markdown source/preview toggle.

Replacement keeps the tab's position and releases its old LSP resources, text
selection and pending Markdown parsing. Dirty buffers are never replaced, even
if their temporary flag has not yet been updated. Images and read-error tabs
use the same temporary slot.

Asynchronous browser reads must still match the latest navigation generation
when they finish. Selecting a file tab cancels a pending browser navigation,
even when selecting the already-active tab. Explicit opens remain permanent:
their completion must also keep an existing temporary tab for the same file
without replacing its buffer or stealing focus from a newer selection.

## Open in Editor Tab

Each file row in the file explorer shows an "open in editor tab" icon (arrow-square-out phosphor icon) on hover. Directories do not show the icon — only files.

Clicking the icon emits `OpenFileInEditorTab`, which is distinct from the regular `OpenFile` event emitted when clicking the row itself. This ensures the icon click never triggers a terminal pane file open.

Editor-only tabs render with a file-code icon (distinct from terminal tabs) in both the horizontal tab strip and the vertical sidebar, and the tab title follows the active file name via the `ActiveFileChanged` subscription on each editor view.

**Tab reuse logic** (`reusable_editor_tab_index`):

- If the last active editor-only tab still exists, reuse it by stable tab id.
- Otherwise, if the active tab is editor-only, reuse it.
- Otherwise, scan from the active tab forward, wrapping around, and reuse the
  first editor-only tab.
- If no editor-only tab exists, create a new editor tab
  (`ConWorkspace::new_editor_tab`).

Editor-only means the tab has no terminal panes. A normal terminal tab with an
embedded editor pane from row-click is intentionally not reused by this action.

**Multiple files**: Each subsequent "open in editor tab" action adds a new `EditorTab` to the active editor pane's tab bar. Clicking the same file twice while it is already open switches to that tab's page instead of reopening it (handled by `EditorView::open_file`).

**File tree sync**: When an editor tab gains focus, `sync_file_tree_from_active_focus` updates the file explorer root to the editor's active file's parent directory, preserving the existing root if it already contains the file.

**Fallback on last close**: When the last editor file in an editor pane is closed, the pane itself is closed, and focus falls back to the next available pane (typically the last active terminal tab).

**Icon visibility**: The icon uses `opacity(0.0)` by default and `opacity(1.0)` on hover. It renders in the list item's muted foreground color and is visible in both light and dark themes.

## Focus and Keybindings

Editor text-editing bindings are scoped to `EditorView` so terminal keys such as
Enter and Backspace are not intercepted globally. App-level shortcuts remain
global by default so `Cmd+T`, `Cmd+W`, tab navigation, command palette, and
left-sidebar toggles still work when an editor pane is focused or when a tab
contains only an editor pane.

See `docs/impl/keybindings.md` for the binding-spec table and scope rules.

## Code Map

```text
crates/con-app/src/activity_bar.rs
  File/search section switcher and slot events.

crates/con-app/src/sidebar.rs
  Folded/unfolded vertical tabs, tab hover cards, drag/drop, and tab actions.

crates/con-app/src/file_tree_view.rs
  File explorer rows and OpenFile events.

crates/con-app/src/sidebar_search_view.rs
  Sidebar search query/options/results rendering and bounded filesystem scan.

crates/con-app/src/editor_buffer.rs
  Text, cursor, selection, undo/redo, and line movement primitives.

crates/con-app/src/editor_view.rs
  Multi-file editor pane, tabs, hit-testing, scrolling, rendering, LSP events.

crates/con-app/src/editor_syntax.rs
  File type detection, image-path detection, and syntax highlight runs.

crates/con-app/src/editor_lsp.rs
  Best-effort language-server process integration and diagnostics parsing.

crates/con-app/src/editor_preview.rs
  Scrollable markdown preview body on top of the chat markdown renderer.

crates/con-app/src/workspace/editor_actions.rs
  Editor action dispatch and text-key fallback handling.

crates/con-app/src/workspace/render.rs
  Activity rail, left panel layout, resize overlay, editor pane composition.
```

## Validation

Relevant checks:

- `cargo check -p con`
- `cargo test -p con workspace -- --nocapture`
- `cargo test -p con sidebar_search -- --nocapture`
- `cargo test -p con editor_view -- --nocapture`
