//! Windows terminal view — drives the `con-ghostty` Windows backend
//! (`WindowsGhosttyApp` + `WindowsGhosttyTerminal` + a `RenderSession`
//! that owns the renderer, VT parser, and ConPTY for one pane).
//!
//! Same public type names as the macOS `ghostty_view` so the rest of
//! `con-app` (terminal_pane.rs, workspace/) compiles unchanged. The
//! `#[path]` selector in `main.rs` picks this file on Windows.
//!
//! Paint model:
//! - No child HWND. The renderer draws into an offscreen D3D11 texture
//!   and hands back BGRA bytes each dirty frame.
//! - Dirty readbacks replace disjoint strips of the cached frame, so
//!   a single-row update does not re-upload the entire pane. Translucent
//!   pixels replace old pixels. The terminal pane lives inside GPUI's
//!   DirectComposition tree so modals (settings, command palette) and
//!   newly-opened panes compose correctly — no z-order flashes, no
//!   "modal is 100% transparent over the pane".
//!
//! Lifecycle:
//!
//! 1. `GhosttyView::new(app, cwd, restored_screen_text, font_size, cx)` pre-allocates a
//!    `WindowsGhosttyTerminal` so `terminal_pane` can hold an Arc to
//!    it. No renderer/ConPTY yet — those are built lazily.
//! 2. `on_children_prepainted` captures the pane's bounds the first
//!    time they're known. At that point we spin up a `RenderSession`
//!    (Renderer + VT + ConPTY) sized to those physical pixels.
//! 3. Each subsequent prepaint: resize on geometry change, update DPI
//!    on scale-factor change, pump one `render_frame()`. When the
//!    frame is fresh we rebuild `cached_images` and `cx.notify()` so
//!    the next `render()` picks it up. Local user input marks the next
//!    render latency-critical so the freshest frame wins when the
//!    staging ring is otherwise clear, while resize/backlog frames stay
//!    non-blocking and may drop stale unread readbacks instead of
//!    stalling GPUI's thread.
//! 4. Drop releases the `RenderSession` and ends the child shell.

use std::collections::HashMap;
use std::ops::Range;
use std::sync::Arc;
use std::time::{Duration, Instant};

#[path = "windows_bands.rs"]
mod bands;
#[path = "windows_surface.rs"]
mod surface;
#[path = "windows_transfer.rs"]
mod transfer;
pub(crate) use transfer::configure as configure_frame_transfer;

use crate::terminal_find::{TerminalFind, TerminalFindDismissed, TerminalFindUpdated};
use crate::terminal_wake::OutputWake;
use con_ghostty::cursor::CursorBlink;
use con_ghostty::vt::{
    SelectionAutoscroll, SelectionAutoscrollUpdate, SelectionGeometry, SelectionPoint, VtKeyAction,
    VtKeyEvent, VtKeyModifiers, VtMouseButton, VtPasteResult, VtPasteSource,
};
use con_ghostty::{DesktopNotification, TerminalProgress};
use con_ghostty::{GhosttyApp, GhosttyScrollbar, GhosttySplitDirection, GhosttyTerminal};
use gpui::*;
use gpui_component::button::{Button, ButtonVariants as _};
use gpui_component::menu::ContextMenuExt;
use gpui_component::{ActiveTheme, Sizable as _};
use image::{Frame, RgbaImage};
use smallvec::SmallVec;

use crate::mouse_sequence::MouseButtonSequence;
use crate::terminal_ime::{TerminalImeInputHandler, TerminalImeView};
use crate::terminal_links::{self, TerminalLink};
use crate::terminal_paste::{
    TerminalPastePayload, copy_selection_to_clipboard, payload_from_clipboard,
    payload_from_external_paths, unsafe_paste_preview,
};
use crate::terminal_restore::restored_terminal_output;
use crate::terminal_scrollbar::{
    SCROLLBAR_INSET_PX, SCROLLBAR_WIDTH_PX, ThumbDrag, ThumbLayout, thumb_layout, track_click_rows,
};
use con_ghostty::windows::host_view::{MouseDownRoute, MouseEventMods, RenderSession};
use con_ghostty::windows::render::{FrameBgra, RenderOutcome};

const SELECTION_AUTOSCROLL_INTERVAL: Duration = Duration::from_millis(15);
const TERMINAL_PADDING_X_PX: f32 = 10.0;
const TERMINAL_PADDING_Y_PX: f32 = 8.0;

#[derive(Clone, Copy)]
struct MousePressRoute {
    shift: bool,
    local_selection: bool,
}

#[derive(Debug, Clone, Copy)]
struct ScrollbarCache {
    generation: u64,
    state: Option<GhosttyScrollbar>,
}

fn mouse_mods_from(modifiers: &Modifiers) -> MouseEventMods {
    MouseEventMods {
        shift: modifiers.shift,
        alt: modifiers.alt,
        control: modifiers.control,
    }
}

actions!(ghostty, [ConsumeTab, ConsumeTabPrev]);

pub struct GhosttyTitleChanged {
    pub content_changed: bool,
}
pub struct GhosttyBell;
pub struct GhosttyProcessExited;
pub struct GhosttyFocusChanged;
pub struct GhosttySplitRequested(pub GhosttySplitDirection);
pub struct GhosttyCwdChanged(pub Option<String>);
pub struct GhosttyProgressChanged;
pub struct GhosttyDesktopNotification(pub DesktopNotification);

impl EventEmitter<GhosttyTitleChanged> for GhosttyView {}
impl EventEmitter<GhosttyBell> for GhosttyView {}
impl EventEmitter<GhosttyProcessExited> for GhosttyView {}
impl EventEmitter<GhosttyFocusChanged> for GhosttyView {}
impl EventEmitter<GhosttySplitRequested> for GhosttyView {}
impl EventEmitter<GhosttyCwdChanged> for GhosttyView {}
impl EventEmitter<GhosttyProgressChanged> for GhosttyView {}
impl EventEmitter<GhosttyDesktopNotification> for GhosttyView {}

pub struct GhosttyView {
    app: Arc<GhosttyApp>,
    terminal: Option<Arc<GhosttyTerminal>>,
    terminal_find: Option<Entity<TerminalFind>>,
    focus_handle: FocusHandle,
    terminal_focused: bool,
    presentation_visible: std::cell::Cell<bool>,
    cursor_blink: CursorBlink,
    cursor_blink_task: Option<(Instant, Task<()>)>,
    render_hold_task: Option<(Instant, Task<()>)>,
    cursor_subscriptions: Vec<Subscription>,
    initial_cwd: Option<String>,
    profile_command: Option<String>,
    restored_screen_text: Option<Vec<String>>,
    initial_font_size: f32,
    initialized: bool,
    /// Latched after a `RenderSession::new` failure so we don't re-try
    /// on every layout pass (the same DXGI / D3D errors would fire ~60×/s
    /// otherwise). User has to recreate the pane to clear it.
    init_failed: bool,
    /// Emit `GhosttyProcessExited` exactly once on shell death.
    process_exit_emitted: bool,
    pub(crate) terminal_title: con_core::terminal_title::TerminalTitle,
    last_cwd: Option<String>,
    last_progress: Option<TerminalProgress>,
    /// Pane bounds in logical window pixels, captured during prepaint.
    pane_bounds: Option<Bounds<Pixels>>,
    scale_factor: f32,
    ime_marked_text: Option<String>,
    ime_selected_range: Option<Range<usize>>,
    /// Last physical-pixel size successfully applied by `session.resize`.
    /// Avoids resize churn when the logical bounds round to the same
    /// physical size frame-to-frame.
    last_physical_size: Option<(u32, u32)>,
    /// Last physical DPI successfully applied by `session.set_dpi`.
    last_dpi: u32,
    /// Current geometry synchronization failure, retained so a retry loop
    /// reports each failing stage once instead of warning every prepaint.
    geometry_sync_failure: Option<GeometrySyncFailure>,
    /// Untouched ranges share the last full readback. Each override is
    /// painted instead of (never on top of) that range of the base.
    cached_base: Option<Arc<RenderImage>>,
    cached_images: Vec<Option<Arc<RenderImage>>>,
    gpu_frame: Option<gpui::D3d11Surface>,
    gpu_bridge: surface::Bridge,
    gpu_mode: transfer::Mode,
    gpu_paint: Arc<transfer::Feedback>,
    gpu_retry: transfer::Retry,
    cached_image_size: Option<(u32, u32)>,
    /// `GHOSTTY_TERMINAL_DATA_SCROLLBAR` is an expensive VT query.
    /// Cache it by VT generation so render can draw the scrollbar
    /// without polling libghostty-vt every frame.
    scrollbar_cache: Option<ScrollbarCache>,
    /// Replaced images, kept live until the next prepaint so the paint
    /// that referenced them has finished. Dropped after via
    /// `Window::drop_image` to evict sprite-atlas tiles.
    images_to_drop: Vec<Arc<RenderImage>>,
    scrollbar_drag: Option<ThumbDrag>,
    terminal_left_mouse_sequence: MouseButtonSequence<MousePressRoute>,
    terminal_middle_mouse_sequence: MouseButtonSequence<MousePressRoute>,
    terminal_right_mouse_sequence: MouseButtonSequence<MousePressRoute>,
    /// Whether the most recent right-button press was captured by terminal
    /// mouse tracking. The context-menu builder suppresses Con's menu even
    /// when the active protocol legitimately emits no bytes for that press.
    terminal_mouse_right_consumed: Option<bool>,
    mouse_down_link: Option<TerminalLink>,
    suppress_link_mouse_up: bool,
    hovered_link: Option<TerminalLink>,
    last_mouse_position: Option<Point<Pixels>>,
    selection_autoscroll_epoch: u64,
    selection_autoscroll_active: bool,
    keys_awaiting_release: HashMap<String, crate::terminal_keys::TrackedVtKey>,
    pending_unsafe_paste: Option<(String, VtPasteSource)>,
    output_wake: OutputWake,
    first_wake_dispatch: Option<Instant>,
}

enum SyncRenderResult {
    Unchanged,
    Rendered { needs_followup_prepaint: bool },
    Pending,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum GeometrySyncFailure {
    SetDpi,
    Resize,
}

pub fn init(cx: &mut App) {
    // Tab is a focus-navigation key in GPUI Root. Bind it inside the
    // terminal context so shells receive completion requests instead of
    // the window moving focus away from the terminal.
    cx.bind_keys([
        KeyBinding::new("tab", ConsumeTab, Some("GhosttyTerminal")),
        KeyBinding::new("shift-tab", ConsumeTabPrev, Some("GhosttyTerminal")),
    ]);
}

impl GhosttyView {
    pub(crate) fn set_profile_command(&mut self, plan: &con_core::config::ProfileLaunch<'_>) {
        self.profile_command = Some(con_ghostty::windows::conpty::profile_command(
            plan.program.expect("explicit program"),
            &plan.args,
        ));
    }

    pub fn new(
        app: Arc<GhosttyApp>,
        cwd: Option<String>,
        restored_screen_text: Option<Vec<String>>,
        font_size: f32,
        cx: &mut Context<Self>,
    ) -> Self {
        let terminal = Arc::new(GhosttyTerminal::new());
        let (output_wake, mut wake_rx) = OutputWake::channel(perf_trace_enabled());
        cx.spawn(async move |this, cx| {
            while let Some(queued) = wake_rx.recv().await {
                if this
                    .update(cx, |view, cx| {
                        view.arm_render_hold(cx);
                        if !view.presentation_visible.get() {
                            return;
                        }
                        if let Some(queued) = queued {
                            let now = Instant::now();
                            view.first_wake_dispatch.get_or_insert(now);
                            log::info!(target: "con::perf", "win_output_wake queue_ms={:.3}",
                                now.duration_since(queued).as_secs_f64() * 1000.0);
                        }
                        cx.notify();
                    })
                    .is_err()
                {
                    return;
                }
            }
        })
        .detach();

        Self {
            app,
            terminal: Some(terminal),
            terminal_find: None,
            focus_handle: cx.focus_handle(),
            terminal_focused: false,
            presentation_visible: std::cell::Cell::new(true),
            cursor_blink: CursorBlink::default(),
            cursor_blink_task: None,
            render_hold_task: None,
            cursor_subscriptions: Vec::new(),
            initial_cwd: cwd,
            profile_command: None,
            restored_screen_text,
            initial_font_size: font_size,
            initialized: false,
            init_failed: false,
            process_exit_emitted: false,
            terminal_title: Default::default(),
            last_cwd: None,
            last_progress: None,
            pane_bounds: None,
            scale_factor: 1.0,
            ime_marked_text: None,
            ime_selected_range: None,
            last_physical_size: None,
            last_dpi: 0,
            geometry_sync_failure: None,
            cached_base: None,
            cached_images: Vec::new(),
            gpu_frame: None,
            gpu_bridge: surface::Bridge::default(),
            gpu_mode: transfer::mode(),
            gpu_paint: Arc::default(),
            gpu_retry: transfer::Retry::default(),
            cached_image_size: None,
            scrollbar_cache: None,
            images_to_drop: Vec::new(),
            scrollbar_drag: None,
            terminal_left_mouse_sequence: MouseButtonSequence::default(),
            terminal_middle_mouse_sequence: MouseButtonSequence::default(),
            terminal_right_mouse_sequence: MouseButtonSequence::default(),
            terminal_mouse_right_consumed: None,
            mouse_down_link: None,
            suppress_link_mouse_up: false,
            hovered_link: None,
            last_mouse_position: None,
            selection_autoscroll_epoch: 0,
            selection_autoscroll_active: false,
            keys_awaiting_release: HashMap::new(),
            pending_unsafe_paste: None,
            output_wake,
            first_wake_dispatch: None,
        }
    }

    pub fn terminal(&self) -> Option<&Arc<GhosttyTerminal>> {
        self.terminal.as_ref()
    }

    /// Keep layout fixtures independent of ConPTY, GPU setup and worker wakes.
    #[cfg(test)]
    pub(crate) fn prepare_for_layout_test(&mut self) {
        self.init_failed = true;
        self.terminal = None;
    }

    pub(crate) fn show_terminal_find(
        &mut self,
        needle: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(find) = self.terminal_find.as_ref() {
            find.update(cx, |find, cx| find.set_needle(needle, window, cx));
            return;
        }
        let Some(terminal) = self.terminal.clone() else {
            return;
        };
        let focus = self.focus_handle.clone();
        let find = cx.new(|cx| TerminalFind::new(terminal, focus, needle, window, cx));
        cx.subscribe(&find, |_, _, _: &TerminalFindUpdated, cx| cx.notify())
            .detach();
        cx.subscribe(&find, |this, _, _: &TerminalFindDismissed, cx| {
            this.terminal_find = None;
            cx.notify();
        })
        .detach();
        find.update(cx, |find, cx| find.focus(window, cx));
        self.terminal_find = Some(find);
        cx.notify();
    }

    pub fn write_or_queue(&mut self, data: &[u8]) {
        if !data.is_empty() {
            self.clear_restored_screen_text();
        }

        if let Some(terminal) = &self.terminal {
            terminal.write_to_pty(data);
        }
    }

    pub fn title(&self) -> Option<String> {
        self.terminal.as_ref().and_then(|t| t.title())
    }

    pub fn current_dir(&self) -> Option<String> {
        self.terminal
            .as_ref()
            .and_then(|t| t.current_dir())
            .or_else(|| self.initial_cwd.clone())
    }

    pub fn progress(&self) -> Option<TerminalProgress> {
        self.last_progress
    }

    pub fn is_alive(&self) -> bool {
        self.terminal.as_ref().is_some_and(|t| t.is_alive())
    }

    pub fn surface_ready(&self) -> bool {
        self.initialized
    }

    #[allow(dead_code)]
    pub fn selection_text(&self) -> Option<String> {
        self.terminal.as_ref().and_then(|t| t.selection_text())
    }

    pub fn release_mouse_selection(&mut self, cx: &mut Context<Self>) {
        let Some(position) = self.last_mouse_position else {
            return;
        };
        if self.finish_terminal_mouse_sequence(
            VtMouseButton::Left,
            position,
            MouseEventMods {
                shift: false,
                alt: false,
                control: false,
            },
        ) {
            cx.notify();
        }
    }

    pub fn shutdown_surface(&mut self, _window: Option<&mut Window>, _cx: &mut App) {
        self.release_tracked_keys();
        self.cancel_pointer_interactions();
        if let Some(terminal) = &self.terminal {
            terminal.request_close();
        }
        self.initialized = false;
        // Release our own Arcs. The sprite-atlas tiles will stay until
        // the window closes; no way to reach `Window::drop_image` from
        // here. A per-pane ~2×framebytes residue is acceptable.
        self.cached_base = None;
        self.cached_images.clear();
        self.cached_image_size = None;
        self.gpu_frame = None;
        self.gpu_bridge = surface::Bridge::default();
        self.scrollbar_cache = None;
        self.scrollbar_drag = None;
        self.terminal_left_mouse_sequence = MouseButtonSequence::default();
        self.terminal_middle_mouse_sequence = MouseButtonSequence::default();
        self.terminal_right_mouse_sequence = MouseButtonSequence::default();
        self.terminal_mouse_right_consumed = None;
        self.ime_marked_text = None;
        self.ime_selected_range = None;
        self.mouse_down_link = None;
        self.suppress_link_mouse_up = false;
        self.hovered_link = None;
        self.last_mouse_position = None;
        self.stop_selection_autoscroll();
        self.keys_awaiting_release.clear();
        self.pending_unsafe_paste = None;
        self.images_to_drop.clear();
        self.last_physical_size = None;
        self.geometry_sync_failure = None;
    }

    pub fn set_surface_focus_state(&mut self, focused: bool) {
        if !focused {
            self.release_tracked_keys();
            self.cancel_pointer_interactions();
        }
    }

    pub fn sync_terminal_focus(&mut self, window: &mut Window, _cx: &mut Context<Self>) {
        let focused = window.is_window_active() && self.focus_handle.is_focused(window);
        self.terminal_focused = focused;
        self.set_surface_focus_state(focused);
        if let Some(terminal) = &self.terminal {
            terminal.set_focus(focused);
        }
    }

    pub fn ensure_initialized_for_control(
        &mut self,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) {
        // Initialization is lazy inside `ensure_session` once a real
        // layout pass hands us bounds and DPI. Claiming initialized here
        // would lie about the RenderSession's existence.
    }

    pub fn sync_surface_layout_for_host(
        &mut self,
        bounds: Bounds<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let scale = window.scale_factor();
        let was_initialized = self.initialized;
        let bounds_changed = self.update_pane_bounds(bounds, scale);
        if was_initialized && !bounds_changed {
            return;
        }

        match self.sync_render(window) {
            SyncRenderResult::Pending | SyncRenderResult::Rendered { .. } => cx.notify(),
            SyncRenderResult::Unchanged if bounds_changed => cx.notify(),
            SyncRenderResult::Unchanged => {}
        }
    }

    pub fn set_visible(&self, visible: bool) {
        self.presentation_visible.set(visible);
    }

    pub fn sync_window_background_blur(&self) {
        // Windows uses DwmSetWindowAttribute(DWMWA_SYSTEMBACKDROP_TYPE)
        // at window-creation time; there's nothing per-pane to refresh.
    }

    /// Keep the VT/PTY and frame data; rebuild only window-local interaction
    /// subscriptions and layout on the destination's next render.
    pub(crate) fn move_to_window(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        // The PTY and renderer move with us. Neither destination textures
        // nor rejection signals from a retained old scene may follow.
        if self.gpu_frame.take().is_some() {
            self.cached_image_size = None;
            self.gpu_retry.require_baseline();
        }
        self.gpu_bridge = surface::Bridge::default();
        self.gpu_paint = Arc::default();
        self.terminal_find = None;
        self.cursor_subscriptions.clear();
        self.cursor_blink_task = None;
        self.render_hold_task = None;
        self.pane_bounds = None;
        self.ime_marked_text = None;
        self.ime_selected_range = None;
        self.mouse_down_link = None;
        self.hovered_link = None;
        self.last_mouse_position = None;
        self.scrollbar_drag = None;
        self.stop_selection_autoscroll();
        cx.notify();
    }

    pub fn drain_surface_state(
        &mut self,
        _sync_native_scroll: bool,
        cx: &mut Context<Self>,
    ) -> bool {
        self.poll_terminal_state(cx)
    }

    pub fn pump_deferred_work(&mut self, _cx: &mut Context<Self>) -> bool {
        false
    }

    fn poll_terminal_state(&mut self, cx: &mut Context<Self>) -> bool {
        if !self.initialized {
            return false;
        }

        let Some(terminal) = self.terminal.as_ref() else {
            return false;
        };

        let mut changed = false;

        if terminal.take_bell() {
            changed = true;
            cx.emit(GhosttyBell);
        }

        if let Some(text) = terminal.take_clipboard_write() {
            cx.write_to_clipboard(ClipboardItem::new_string(text));
        }

        if let Some(notification) = terminal.take_desktop_notification() {
            changed = true;
            cx.emit(GhosttyDesktopNotification(notification));
        }

        let title = terminal.title();
        if let Some(content_changed) = self.terminal_title.update(title) {
            changed = true;
            cx.emit(GhosttyTitleChanged { content_changed });
        }

        let cwd = terminal.current_dir();
        if cwd != self.last_cwd {
            self.last_cwd = cwd.clone();
            changed = true;
            cx.emit(GhosttyCwdChanged(cwd));
        }

        let progress = terminal.progress();
        if progress != self.last_progress {
            self.last_progress = progress;
            changed = true;
            cx.emit(GhosttyProgressChanged);
        }

        // Portable effects reuse the existing output wake and are drained
        // above. Process exit has no corresponding VT effect, so poll it to
        // ensure workspace's `on_terminal_process_exited` still runs.
        if !self.process_exit_emitted && !terminal.is_alive() {
            self.process_exit_emitted = true;
            changed = true;
            cx.emit(GhosttyProcessExited);
        }

        changed
    }

    fn ensure_session(&mut self, width_px: u32, height_px: u32, dpi: u32) {
        if self.initialized || self.init_failed {
            return;
        }
        if width_px == 0 || height_px == 0 {
            return;
        }

        let mut config = self.app.renderer_config();
        if self.initial_font_size > 0.0 {
            config.font_size_px = self.initial_font_size;
        }
        config.initial_width = width_px;
        config.initial_height = height_px;

        let output_wake = self.output_wake.clone();
        let wake = move || output_wake.signal();

        let cwd = self.initial_cwd.as_deref().map(std::path::PathBuf::from);
        let initial_output = restored_terminal_output(self.restored_screen_text.as_deref());
        let shell = self
            .profile_command
            .clone()
            .unwrap_or_else(|| self.app.shell_command());
        match RenderSession::new(
            width_px,
            height_px,
            dpi,
            config,
            shell,
            cwd,
            initial_output,
            true,
            self.app.scrollback_limits(),
            self.app.clipboard_write_enabled(),
            self.app.desktop_notification_policy(),
            wake,
        ) {
            Ok(session) => {
                if let Some(terminal) = &self.terminal {
                    terminal.attach(session);
                    terminal.set_focus(self.terminal_focused);
                }
                self.restored_screen_text = None;
                self.initialized = true;
                self.terminal_title
                    .update(self.terminal.as_ref().and_then(|t| t.title()));
                self.last_cwd = self.terminal.as_ref().and_then(|t| t.current_dir());
                self.last_physical_size = Some((width_px, height_px));
                self.last_dpi = dpi;
                self.geometry_sync_failure = None;
                self.scrollbar_cache = None;
            }
            Err(err) => {
                log::error!("RenderSession::new failed: {:#}", err);
                self.init_failed = true;
            }
        }
    }

    fn update_pane_bounds(&mut self, bounds: Bounds<Pixels>, scale_factor: f32) -> bool {
        let bounds_changed = self.pane_bounds != Some(bounds);
        let scale_changed = (self.scale_factor - scale_factor).abs() > f32::EPSILON;
        self.pane_bounds = Some(bounds);
        self.scale_factor = scale_factor;
        bounds_changed || scale_changed
    }

    fn report_geometry_sync_failure(
        &mut self,
        failure: GeometrySyncFailure,
        error: &anyhow::Error,
    ) {
        if self.geometry_sync_failure == Some(failure) {
            return;
        }
        self.geometry_sync_failure = Some(failure);
        let operation = match failure {
            GeometrySyncFailure::SetDpi => "set_dpi",
            GeometrySyncFailure::Resize => "resize",
        };
        log::warn!("RenderSession::{operation} failed: {error:#}");
    }

    fn arm_render_hold(&mut self, cx: &mut Context<Self>) {
        let deadline = self
            .terminal
            .as_ref()
            .and_then(|terminal| terminal.render_hold_deadline());
        if self
            .render_hold_task
            .as_ref()
            .map(|(deadline, _)| *deadline)
            == deadline
        {
            return;
        }
        self.render_hold_task = deadline.map(|deadline| {
            let terminal = self.terminal.as_ref().unwrap().clone();
            let task = cx.spawn(async move |this, cx| {
                cx.background_executor()
                    .timer(deadline.saturating_duration_since(Instant::now()))
                    .await;
                if terminal.expire_render_hold(deadline) {
                    let _ = this.update(cx, |view, cx| {
                        if view.presentation_visible.get() {
                            cx.notify();
                        }
                    });
                }
            });
            (deadline, task)
        });
    }

    /// Drives session lifecycle (init/resize/DPI) and pumps one render
    /// using the most recently observed pane bounds. Returns whether
    /// the call produced a new image, needs another frame, or made no
    /// visible progress.
    fn sync_render(&mut self, window: &mut Window) -> SyncRenderResult {
        let sync_started = perf_trace_enabled().then(Instant::now);
        if let Some(dispatched) = self.first_wake_dispatch.take() {
            log::info!(target: "con::perf", "win_render_start dispatch_ms={:.3}",
                dispatched.elapsed().as_secs_f64() * 1000.0);
        }
        let Some(bounds) = self.pane_bounds else {
            return SyncRenderResult::Unchanged;
        };
        let scale_factor = self.scale_factor.max(f32::EPSILON);

        // Drop the tile that the PRIOR frame painted. Paint has already
        // flushed for that frame (we're in prepaint for the next one),
        // so its sprite-atlas entry is no longer referenced and we can
        // evict it without corrupting what we're about to paint.
        for old in self.images_to_drop.drain(..) {
            let _ = window.drop_image(old);
        }

        // `.ceil()` matches `Window::paint_image`, which does
        // `map_size(|size| size.ceil())` on the scaled physical quad. If
        // we render at `.round()` our texture ends up 1px smaller than
        // the quad on half-pixel bounds and LINEAR sampling blurs every
        // pixel by a tiny fraction.
        let width_px = ((f32::from(bounds.size.width) * scale_factor).ceil() as u32).max(1);
        let height_px = ((f32::from(bounds.size.height) * scale_factor).ceil() as u32).max(1);
        let dpi = (scale_factor * 96.0).round().max(1.0) as u32;

        self.ensure_session(width_px, height_px, dpi);
        if !self.initialized {
            return SyncRenderResult::Unchanged;
        }

        let Some(session_arc) = self.terminal.as_ref().map(|t| t.inner()) else {
            return SyncRenderResult::Unchanged;
        };
        let guard = session_arc.lock();
        let Some(session) = guard.as_ref() else {
            return SyncRenderResult::Unchanged;
        };

        // Recompute the grid and mouse cell geometry after a DPI change even
        // when physical dimensions happen to be unchanged.
        let dpi_changed = dpi != self.last_dpi;
        let resize_needed = dpi_changed
            || session.geometry_sync_pending()
            || self.last_physical_size != Some((width_px, height_px));
        if resize_needed {
            let dpi_ready = if dpi_changed {
                match session.set_dpi(dpi) {
                    Ok(()) => {
                        self.last_dpi = dpi;
                        true
                    }
                    Err(err) => {
                        self.report_geometry_sync_failure(GeometrySyncFailure::SetDpi, &err);
                        false
                    }
                }
            } else {
                true
            };

            if dpi_ready {
                match session.resize(width_px, height_px) {
                    Ok(()) => {
                        self.last_physical_size = Some((width_px, height_px));
                        self.geometry_sync_failure = None;
                    }
                    Err(err) => {
                        // A resize may have updated an earlier subsystem before
                        // a later one failed. Force the full idempotent sequence
                        // to run again on the next prepaint.
                        self.last_physical_size = None;
                        self.report_geometry_sync_failure(GeometrySyncFailure::Resize, &err);
                    }
                }
            }
        } else {
            // Returning to the last applied geometry also ends a failed DPI
            // transition, even though no synchronization call was required.
            self.geometry_sync_failure = None;
        }

        let render_started = perf_trace_enabled().then(Instant::now);
        let focused = self.focus_handle.is_focused(window) && window.is_window_active();
        match self.gpu_paint.take() {
            Some(false) => self.gpu_retry.reject(Instant::now(), "paint"),
            Some(true) => self.gpu_retry.painted(),
            _ => {}
        }
        let device = self
            .gpu_mode
            .enabled()
            .then(|| window.d3d11_device())
            .flatten();
        if self.gpu_frame.as_ref().is_some_and(|frame| {
            device
                .as_ref()
                .is_none_or(|device| frame.view_on(device).is_none())
        }) {
            self.gpu_retry.require_baseline();
        }
        // The exporter can return Unchanged across a device transition.
        // Drain one complete CPU frame before accepting another snapshot.
        let device = device.filter(|_| self.gpu_retry.can_import(Instant::now()));
        let mut imported = None;
        // A transparent shell can become an opaque alternate-screen TUI.
        // A CPU frame (or a missed lease) is not a permanent device failure.
        let result = if let Some(device) = device {
            session.render_frame_with_surface(
                &mut self.cursor_blink,
                focused,
                Some(&mut |handle| {
                    imported = self.gpu_bridge.import(&device, handle);
                    if imported.is_none() {
                        self.gpu_retry.reject(
                            Instant::now(),
                            if handle.is_some() { "import" } else { "export" },
                        );
                    }
                    imported.is_some()
                }),
            )
        } else {
            session.render_frame(&mut self.cursor_blink, focused)
        };
        let outcome = match result {
            Ok(RenderOutcome::Surface) => {
                let frame = imported.expect("surface result requires an accepted snapshot");
                let size = frame.size();
                self.cached_image_size = Some((size.width.0 as u32, size.height.0 as u32));
                self.gpu_frame = Some(frame);
                self.images_to_drop.extend(self.cached_base.take());
                self.images_to_drop
                    .extend(self.cached_images.drain(..).flatten());
                SyncRenderResult::Rendered {
                    needs_followup_prepaint: false,
                }
            }
            Ok(RenderOutcome::Unchanged) => SyncRenderResult::Unchanged,
            Ok(RenderOutcome::Rendered {
                frame,
                needs_followup_prepaint,
            }) => {
                let render_frame_ms = render_started
                    .map(|started| started.elapsed().as_secs_f64() * 1000.0)
                    .unwrap_or(0.0);
                let patch_count = frame.patches.len();
                let image_started = perf_trace_enabled().then(Instant::now);
                let full_baseline =
                    frame.patches.len() == 1 && frame.patches[0].height == frame.height;
                if self.cache_rendered_frame(frame) {
                    if full_baseline {
                        self.gpu_retry.baseline_ready();
                    }
                    self.gpu_frame = None;
                    self.gpu_bridge = surface::Bridge::default();
                    if let Some(started) = sync_started {
                        let image_ms = image_started
                            .map(|image_started| image_started.elapsed().as_secs_f64() * 1000.0)
                            .unwrap_or(0.0);
                        log::info!(
                            target: "con::perf",
                            "win_sync_render outcome=rendered width_px={} height_px={} patches={} session_ms={:.3} image_ms={:.3} total_ms={:.3}",
                            width_px,
                            height_px,
                            patch_count,
                            render_frame_ms,
                            image_ms,
                            started.elapsed().as_secs_f64() * 1000.0,
                        );
                    }
                    SyncRenderResult::Rendered {
                        needs_followup_prepaint,
                    }
                } else if needs_followup_prepaint {
                    SyncRenderResult::Pending
                } else {
                    SyncRenderResult::Unchanged
                }
            }
            Ok(RenderOutcome::Pending) => {
                if let Some(started) = sync_started {
                    let render_frame_ms = render_started
                        .map(|render_started| render_started.elapsed().as_secs_f64() * 1000.0)
                        .unwrap_or(0.0);
                    log::info!(
                        target: "con::perf",
                        "win_sync_render outcome=pending width_px={} height_px={} session_ms={:.3} total_ms={:.3}",
                        width_px,
                        height_px,
                        render_frame_ms,
                        started.elapsed().as_secs_f64() * 1000.0,
                    );
                }
                SyncRenderResult::Pending
            }
            Err(err) => {
                log::warn!("RenderSession::render_frame failed: {err:#}");
                SyncRenderResult::Unchanged
            }
        };

        self.refresh_scrollbar_cache_from_session(session);
        outcome
    }

    fn refresh_scrollbar_cache_from_session(&mut self, session: &RenderSession) {
        let Some((generation, scrollbar)) = session.snapshot_scrollbar() else {
            return;
        };
        if self
            .scrollbar_cache
            .is_some_and(|cache| cache.generation == generation)
        {
            return;
        }
        let state = scrollbar.filter(Self::scrollbar_visible);
        self.scrollbar_cache = Some(ScrollbarCache { generation, state });
    }

    fn cache_rendered_frame(&mut self, frame: FrameBgra) -> bool {
        let size = (frame.width, frame.height);
        if frame.patches.len() == 1 && frame.patches[0].height == frame.height {
            let Some(image) = frame
                .into_pixels(None)
                .and_then(|pixels| bgra_frame_to_image(pixels, size.0, size.1))
            else {
                return false;
            };
            self.images_to_drop.extend(self.cached_base.replace(image));
            self.images_to_drop
                .extend(self.cached_images.drain(..).flatten());
            self.cached_images
                .resize(size.1.div_ceil(bands::HEIGHT) as usize, None);
            self.cached_image_size = Some(size);
            return true;
        }
        if self.cached_image_size != Some(size) {
            return false;
        }
        let Some(changes) = bands::replacements(
            frame.width,
            frame.height,
            frame
                .patches
                .iter()
                .map(|p| (p.y, p.height, p.bytes.as_slice())),
            |i| match self.cached_images.get(i)? {
                Some(image) => image.as_bytes(0),
                None => self
                    .cached_base
                    .as_ref()?
                    .as_bytes(0)?
                    .chunks(frame.width as usize * 4 * bands::HEIGHT as usize)
                    .nth(i),
            },
        ) else {
            return false;
        };
        let Some(images) = changes
            .into_iter()
            .map(|(index, bytes)| {
                let height = (frame.height - index as u32 * bands::HEIGHT).min(bands::HEIGHT);
                bgra_frame_to_image(bytes, frame.width, height).map(|image| (index, image))
            })
            .collect::<Option<Vec<_>>>()
        else {
            return false;
        };
        for (index, image) in images {
            self.images_to_drop
                .extend(self.cached_images[index].replace(image));
        }
        if self.cached_images.iter().all(Option::is_some) {
            self.images_to_drop.extend(self.cached_base.take());
        }
        true
    }

    fn clear_restored_screen_text(&mut self) {
        self.restored_screen_text = None;
    }

    fn image_children(&self, gap_background: Option<Hsla>) -> Vec<AnyElement> {
        let Some((width, height)) = self.cached_image_size else {
            return Vec::new();
        };
        let scale = self.scale_factor.max(f32::EPSILON);
        let logical = size(px(width as f32 / scale), px(height as f32 / scale));
        let gpu = self.gpu_frame.clone();
        let paint = self.gpu_paint.clone();
        let images = self.cached_images.clone();
        let base = self.cached_base.clone();
        // Derive both edges from the same physical coordinates. Never
        // accumulate fractional DIP heights or stretch stale resize frames.
        let grid = canvas(
            |_, _, _| {},
            move |bounds, _, window, _| {
                let edge = |y: u32| bounds.origin.y + px(y as f32 / scale);
                let full = Bounds::new(bounds.origin, logical);
                if let Some(frame) = &gpu {
                    let accepted = window.paint_d3d11_surface(full, Default::default(), frame);
                    paint.report(accepted);
                    if !accepted {
                        window.request_animation_frame();
                    }
                    return;
                }
                for (first, end) in bands::ranges(&images) {
                    let dest = Bounds::from_corners(
                        point(bounds.origin.x, edge(first as u32 * bands::HEIGHT)),
                        point(
                            bounds.origin.x + logical.width,
                            edge((end as u32).saturating_mul(bands::HEIGHT).min(height)),
                        ),
                    );
                    let (image, source) = match &images[first] {
                        Some(image) => (image, dest),
                        None => (
                            base.as_ref().expect("untouched strips retain their base"),
                            full,
                        ),
                    };
                    if let Err(error) = window.paint_image(
                        dest,
                        source,
                        Default::default(),
                        image.clone(),
                        0,
                        false,
                    ) {
                        log::warn!("terminal strip paint failed: {error}");
                    }
                }
            },
        )
        .absolute()
        .size_full();
        vec![
            crate::terminal_geometry::retained_frame_gaps(logical, gap_background)
                .absolute()
                .size_full()
                .into_any_element(),
            grid.into_any_element(),
        ]
    }

    /// Convert a window-coordinate mouse position into a 0-based
    /// (col, row) cell address. Returns `None` when we don't yet have a
    /// session / bounds to project into.
    fn cell_from_event_position(&self, pos: Point<Pixels>) -> Option<(u16, u16)> {
        self.selection_input_from_event_position(pos, false)
            .map(|(point, _)| (point.col, point.row))
    }

    fn selection_input_from_event_position(
        &self,
        pos: Point<Pixels>,
        clamp_to_grid: bool,
    ) -> Option<(SelectionPoint, SelectionGeometry)> {
        let terminal = self.terminal.as_ref()?;
        let inner = terminal.inner();
        let guard = inner.lock();
        let session = guard.as_ref()?;
        self.selection_input_for_session(session, pos, clamp_to_grid)
    }

    fn selection_input_for_session(
        &self,
        session: &RenderSession,
        pos: Point<Pixels>,
        clamp_to_grid: bool,
    ) -> Option<(SelectionPoint, SelectionGeometry)> {
        let bounds = self.pane_bounds?;
        let metrics = session.metrics();
        if metrics.cell_width_px == 0 || metrics.cell_height_px == 0 {
            return None;
        }
        let scale = self.scale_factor.max(f32::EPSILON);
        let width_px = ((f32::from(bounds.size.width) * scale).ceil() as u32).max(1);
        let height_px = ((f32::from(bounds.size.height) * scale).ceil() as u32).max(1);
        let (cols, rows) = session.vt().size();
        let cols = u32::from(cols.max(1));
        let rows = u32::from(rows.max(1));
        let grid_width_px = (cols * metrics.cell_width_px.max(1)) as f32;
        let grid_height_px = (rows * metrics.cell_height_px.max(1)) as f32;
        let local_x = f32::from(pos.x) - f32::from(bounds.origin.x);
        let local_y = f32::from(pos.y) - f32::from(bounds.origin.y);
        let surface_x = local_x * scale;
        let surface_y = local_y * scale;
        if !clamp_to_grid
            && (surface_x < 0.0
                || surface_y < 0.0
                || surface_x >= width_px as f32
                || surface_y >= height_px as f32
                || surface_x >= grid_width_px
                || surface_y >= grid_height_px)
        {
            return None;
        }
        let grid_x = surface_x.clamp(0.0, (grid_width_px - f32::EPSILON).max(0.0));
        let grid_y = surface_y.clamp(0.0, (grid_height_px - f32::EPSILON).max(0.0));
        let col = ((grid_x as u32) / metrics.cell_width_px.max(1)).min(cols - 1) as u16;
        let row = ((grid_y as u32) / metrics.cell_height_px.max(1)).min(rows - 1) as u16;
        Some((
            SelectionPoint {
                col,
                row,
                surface_x_px: f64::from(surface_x),
                surface_y_px: f64::from(surface_y),
            },
            SelectionGeometry {
                columns: cols,
                cell_width_px: metrics.cell_width_px,
                padding_left_px: 0,
                screen_height_px: height_px,
            },
        ))
    }

    fn link_at_position(&self, pos: Point<Pixels>) -> Option<TerminalLink> {
        let (col, row) = self.cell_from_event_position(pos)?;
        let terminal = self.terminal.as_ref()?;
        let inner = terminal.inner();
        let guard = inner.lock();
        let session = guard.as_ref()?;
        // Query the hit cell before the plain-text snapshot fallback. Errors
        // suppress activation rather than opening a potentially deceptive label.
        if let Some(uri) = session.vt().hyperlink_at(col, row).ok()? {
            return Some(TerminalLink::osc8(&uri, col, row));
        }
        let snapshot = session.vt().snapshot();
        terminal_links::link_at_snapshot(&snapshot, col, row)
    }

    fn update_hovered_link(&mut self, modifiers: &Modifiers) -> bool {
        let next = if terminal_links::should_open_link(modifiers) {
            self.last_mouse_position
                .and_then(|position| self.link_at_position(position))
        } else {
            None
        };
        if self.hovered_link == next {
            return false;
        }
        self.hovered_link = next;
        true
    }

    fn clear_hovered_link(&mut self) -> bool {
        let changed = self.hovered_link.take().is_some();
        if !self.terminal_left_mouse_sequence.is_active()
            && !self.terminal_middle_mouse_sequence.is_active()
            && !self.terminal_right_mouse_sequence.is_active()
        {
            self.last_mouse_position = None;
        }
        changed
    }

    fn render_link_cursor_overlay(&self) -> Option<AnyElement> {
        let link = self.hovered_link.as_ref()?;
        let terminal = self.terminal.as_ref()?;
        let inner = terminal.inner();
        let guard = inner.lock();
        let session = guard.as_ref()?;
        let metrics = session.metrics();
        let scale = self.scale_factor.max(0.5);
        let cell_w = metrics.cell_width_px.max(1) as f32 / scale;
        let cell_h = metrics.cell_height_px.max(1) as f32 / scale;
        let width_cols = link.end_col.saturating_sub(link.start_col).max(1);

        Some(
            div()
                .absolute()
                .left(px(link.start_col as f32 * cell_w))
                .top(px(link.row as f32 * cell_h))
                .w(px(width_cols as f32 * cell_w))
                .h(px(cell_h))
                .bg(gpui::transparent_black())
                .cursor_pointer()
                .into_any_element(),
        )
    }

    fn forward_mouse_down(
        &self,
        button: VtMouseButton,
        pos: Point<Pixels>,
        mods: MouseEventMods,
        click_count: usize,
    ) -> MouseDownRoute {
        if let Some((point, geometry)) = self.selection_input_from_event_position(pos, false) {
            if let Some(terminal) = &self.terminal {
                let inner = terminal.inner();
                if let Some(session) = inner.lock().as_ref() {
                    return session.mouse_down(
                        button,
                        point,
                        geometry,
                        mods,
                        u8::try_from(click_count).unwrap_or(u8::MAX),
                    );
                }
            }
        }
        MouseDownRoute::Ignored
    }

    fn forward_mouse_drag(
        &self,
        button: VtMouseButton,
        pos: Point<Pixels>,
        mods: MouseEventMods,
        clamp: bool,
        local_selection: bool,
    ) -> SelectionAutoscroll {
        if let Some((point, geometry)) = self.selection_input_from_event_position(pos, clamp) {
            if let Some(terminal) = &self.terminal {
                let inner = terminal.inner();
                if let Some(session) = inner.lock().as_ref() {
                    return session.mouse_drag(button, point, geometry, mods, local_selection);
                }
            }
        }
        SelectionAutoscroll::None
    }

    fn forward_mouse_up(
        &self,
        button: VtMouseButton,
        pos: Point<Pixels>,
        mods: MouseEventMods,
        clamp: bool,
        local_selection: bool,
    ) {
        let point = self
            .selection_input_from_event_position(pos, clamp)
            .map(|(point, _)| point);
        if let Some(terminal) = &self.terminal {
            let inner = terminal.inner();
            if let Some(session) = inner.lock().as_ref() {
                session.mouse_up(button, point, mods, local_selection);
            }
        }
    }

    fn forward_mouse_hover(&self, pos: Point<Pixels>, mods: MouseEventMods) -> bool {
        let Some(terminal) = &self.terminal else {
            return false;
        };
        let inner = terminal.inner();
        let guard = inner.lock();
        let Some(session) = guard.as_ref() else {
            return false;
        };
        // Avoid renderer metrics and coordinate conversion on the common shell
        // path where no application has enabled terminal mouse tracking.
        if !session.mouse_tracking_active() {
            return false;
        }
        let Some((point, _)) = self.selection_input_for_session(session, pos, false) else {
            return false;
        };
        session.mouse_hover(point, mods)
    }

    fn finish_terminal_mouse_sequence(
        &mut self,
        button: VtMouseButton,
        pos: Point<Pixels>,
        mut mods: MouseEventMods,
    ) -> bool {
        if button == VtMouseButton::Left {
            self.stop_selection_autoscroll();
        }
        let route = match button {
            VtMouseButton::Left => self.terminal_left_mouse_sequence.finish(),
            VtMouseButton::Middle => self.terminal_middle_mouse_sequence.finish(),
            VtMouseButton::Right => self.terminal_right_mouse_sequence.finish(),
            _ => None,
        };
        let Some(route) = route else {
            return false;
        };

        mods.shift = route.shift;
        self.forward_mouse_up(button, pos, mods, true, route.local_selection);
        true
    }

    fn update_selection_autoscroll(
        &mut self,
        autoscroll: SelectionAutoscroll,
        cx: &mut Context<Self>,
    ) {
        if autoscroll == SelectionAutoscroll::None {
            self.stop_selection_autoscroll();
            return;
        }
        if self.selection_autoscroll_active {
            return;
        }

        self.selection_autoscroll_epoch = self.selection_autoscroll_epoch.wrapping_add(1);
        let epoch = self.selection_autoscroll_epoch;
        self.selection_autoscroll_active = true;
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(SELECTION_AUTOSCROLL_INTERVAL)
                    .await;
                let keep_scrolling = this
                    .update(cx, |this, cx| {
                        if !this.selection_autoscroll_active
                            || this.selection_autoscroll_epoch != epoch
                            || !this
                                .terminal_left_mouse_sequence
                                .payload()
                                .is_some_and(|route| route.local_selection)
                        {
                            return false;
                        }
                        let update = this.selection_autoscroll_tick();
                        if update.direction == SelectionAutoscroll::None {
                            this.stop_selection_autoscroll();
                            return false;
                        }
                        if update.changed {
                            cx.notify();
                        }
                        true
                    })
                    .unwrap_or(false);
                if !keep_scrolling {
                    break;
                }
            }
        })
        .detach();
    }

    fn selection_autoscroll_tick(&self) -> SelectionAutoscrollUpdate {
        let Some(position) = self.last_mouse_position else {
            return SelectionAutoscrollUpdate::default();
        };
        let Some((point, geometry)) = self.selection_input_from_event_position(position, true)
        else {
            return SelectionAutoscrollUpdate::default();
        };
        let Some(terminal) = &self.terminal else {
            return SelectionAutoscrollUpdate::default();
        };
        let inner = terminal.inner();
        let guard = inner.lock();
        guard
            .as_ref()
            .map_or(SelectionAutoscrollUpdate::default(), |session| {
                session.selection_autoscroll_tick(point, geometry)
            })
    }

    fn stop_selection_autoscroll(&mut self) {
        if !self.selection_autoscroll_active {
            return;
        }
        self.selection_autoscroll_active = false;
        self.selection_autoscroll_epoch = self.selection_autoscroll_epoch.wrapping_add(1);
    }

    fn cancel_left_pointer_interactions(&mut self, position: Point<Pixels>) {
        self.stop_selection_autoscroll();
        self.scrollbar_drag = None;
        self.mouse_down_link = None;
        self.suppress_link_mouse_up = false;
        self.finish_terminal_mouse_sequence(
            VtMouseButton::Left,
            position,
            MouseEventMods::default(),
        );
    }

    fn cancel_pointer_interactions(&mut self) {
        self.stop_selection_autoscroll();
        if let Some(position) = self.last_mouse_position {
            self.cancel_left_pointer_interactions(position);
            self.finish_terminal_mouse_sequence(
                VtMouseButton::Middle,
                position,
                MouseEventMods::default(),
            );
            self.finish_terminal_mouse_sequence(
                VtMouseButton::Right,
                position,
                MouseEventMods::default(),
            );
        } else {
            self.scrollbar_drag = None;
            self.mouse_down_link = None;
            self.suppress_link_mouse_up = false;
            if self
                .terminal_left_mouse_sequence
                .finish()
                .is_some_and(|route| route.local_selection)
                && let Some(terminal) = &self.terminal
                && let Some(session) = terminal.inner().lock().as_ref()
            {
                session.cancel_drag();
            }
            self.terminal_middle_mouse_sequence.finish();
            self.terminal_right_mouse_sequence.finish();
        }
    }

    fn forward_scroll(&self, pos: Point<Pixels>, delta: ScrollDelta, mods: MouseEventMods) -> bool {
        let Some(terminal) = &self.terminal else {
            return false;
        };
        let inner = terminal.inner();
        let guard = inner.lock();
        let Some(session) = guard.as_ref() else {
            return false;
        };
        let delta_y_px = match delta {
            ScrollDelta::Pixels(p) => f32::from(p.y),
            ScrollDelta::Lines(p) => {
                let metrics = session.metrics();
                p.y * metrics.cell_height_px.max(1) as f32
            }
        };
        if delta_y_px.abs() < f32::EPSILON {
            return false;
        }

        // Only report wheel to the shell when it has explicitly enabled
        // mouse tracking. Otherwise scroll Con's own viewport via
        // libghostty-vt. Shift bypasses reporting per xterm convention
        // so the user can scroll Con's scrollback even when a TUI has
        // `set mouse=a`.
        if !session.mouse_tracking_active() || mods.shift {
            session.scroll_viewport_or_alt_screen(delta_y_px, !mods.shift);
            return true;
        }

        let Some((point, _)) = self.selection_input_from_event_position(pos, false) else {
            return false;
        };
        session.forward_wheel(point, delta_y_px, mods);
        false
    }

    fn scrollbar_visible(scrollbar: &GhosttyScrollbar) -> bool {
        scrollbar.total > scrollbar.len && scrollbar.len > 0 && scrollbar.total > 0
    }

    fn cached_scrollbar_state(&self) -> Option<GhosttyScrollbar> {
        self.scrollbar_cache.and_then(|cache| cache.state)
    }

    fn scrollbar_thumb(&self) -> Option<(GhosttyScrollbar, ThumbLayout)> {
        let scrollbar = self.cached_scrollbar_state()?;
        Some((
            scrollbar,
            thumb_layout(f32::from(self.pane_bounds?.size.height), scrollbar)?,
        ))
    }

    fn start_scrollbar_drag(&mut self, pos: Point<Pixels>) {
        self.refresh_scrollbar_cache();
        if let Some((scrollbar, layout)) = self.scrollbar_thumb() {
            self.scrollbar_drag = Some(ThumbDrag::start(f32::from(pos.y), scrollbar, layout));
        }
    }

    fn drag_scrollbar(&mut self, pos: Point<Pixels>) {
        if let Some(target) = self
            .scrollbar_drag
            .and_then(|drag| drag.target_offset(f32::from(pos.y)))
        {
            self.scroll_viewport_to_offset(target);
        }
    }

    fn page_scrollbar_toward(&mut self, pos: Point<Pixels>) {
        self.refresh_scrollbar_cache();
        let (Some((scrollbar, layout)), Some(bounds)) = (self.scrollbar_thumb(), self.pane_bounds)
        else {
            return;
        };
        let rows = track_click_rows(f32::from(pos.y - bounds.origin.y), layout, scrollbar);
        if rows != 0 {
            self.scroll_viewport_rows(rows);
        }
    }

    fn scroll_viewport_rows(&mut self, rows: isize) {
        let Some(terminal) = self.terminal.clone() else {
            return;
        };
        let inner = terminal.inner();
        if let Some(session) = inner.lock().as_ref() {
            session.scroll_viewport_rows(rows);
            self.refresh_scrollbar_cache_from_session(session);
        }
    }

    fn scroll_viewport_to_offset(&mut self, offset: u64) {
        let Some(terminal) = self.terminal.clone() else {
            return;
        };
        let inner = terminal.inner();
        if let Some(session) = inner.lock().as_ref() {
            session.scroll_viewport_to_offset(offset);
            self.refresh_scrollbar_cache_from_session(session);
        }
    }

    fn refresh_scrollbar_cache(&mut self) {
        let Some(terminal) = self.terminal.clone() else {
            self.scrollbar_cache = None;
            return;
        };
        let inner = terminal.inner();
        let guard = inner.lock();
        let Some(session) = guard.as_ref() else {
            self.scrollbar_cache = None;
            return;
        };
        self.refresh_scrollbar_cache_from_session(session);
    }

    fn render_terminal_scrollbar(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let (_, layout) = self.scrollbar_thumb()?;
        // Element mouse moves stop at the pane edge. Capture only an active
        // thumb gesture so a fast drag cannot start selecting in a sibling.
        let listener = self.scrollbar_drag.is_some().then(|| {
            let view = cx.entity().downgrade();
            canvas(
                |_, _, _| {},
                move |_, _, window, _| {
                    window.on_mouse_event(move |event: &MouseMoveEvent, phase, _, cx| {
                        if phase != DispatchPhase::Capture {
                            return;
                        }
                        let _ = view.update(cx, |this, cx| {
                            if this.scrollbar_drag.is_none() {
                                return;
                            }
                            if event.pressed_button == Some(MouseButton::Left) {
                                this.drag_scrollbar(event.position);
                                cx.stop_propagation();
                            } else {
                                this.scrollbar_drag = None;
                            }
                            cx.notify();
                        });
                    });
                },
            )
            .absolute()
            .size_0()
        });
        let theme = cx.theme();
        let thumb_color = theme.foreground.opacity(0.28);
        let thumb_hover_color = theme.foreground.opacity(0.42);

        Some(
            div()
                .absolute()
                .top(px(SCROLLBAR_INSET_PX))
                .right(px(2.0))
                .bottom(px(SCROLLBAR_INSET_PX))
                .w(px(SCROLLBAR_WIDTH_PX + 4.0))
                .cursor_pointer()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, event: &MouseDownEvent, window, cx| {
                        window.prevent_default();
                        this.page_scrollbar_toward(event.position);
                        cx.stop_propagation();
                        cx.notify();
                    }),
                )
                .child(
                    div()
                        .absolute()
                        .top(px(layout.thumb_top_px - SCROLLBAR_INSET_PX))
                        .right(px(2.0))
                        .w(px(SCROLLBAR_WIDTH_PX))
                        .h(px(layout.thumb_height_px))
                        .rounded(px(SCROLLBAR_WIDTH_PX / 2.0))
                        .bg(thumb_color)
                        .hover(|style| style.bg(thumb_hover_color))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, event: &MouseDownEvent, window, cx| {
                                window.prevent_default();
                                this.start_scrollbar_drag(event.position);
                                cx.stop_propagation();
                                cx.notify();
                            }),
                        ),
                )
                .children(listener)
                .into_any_element(),
        )
    }

    fn send_vt_key(
        &mut self,
        tracking_key: &str,
        event: &VtKeyEvent<'_>,
    ) -> Result<con_ghostty::vt::VtKeyOutcome, String> {
        let Some(terminal) = self.terminal.as_ref().cloned() else {
            return Ok(con_ghostty::vt::VtKeyOutcome::default());
        };
        let outcome = terminal.send_key(event)?;
        if outcome.output_accepted {
            self.cursor_blink.reset();
            self.clear_restored_screen_text();
            if outcome.report_releases
                && event.action != VtKeyAction::Release
                && !self.keys_awaiting_release.contains_key(tracking_key)
            {
                self.keys_awaiting_release.insert(
                    tracking_key.to_owned(),
                    crate::terminal_keys::TrackedVtKey::from_non_release_event(event),
                );
            }
        }
        Ok(outcome)
    }

    fn handle_key_up(&mut self, event: &KeyUpEvent) -> bool {
        let Some(tracked) = self.keys_awaiting_release.remove(&event.keystroke.key) else {
            return false;
        };
        let release =
            tracked.release_with_modifiers(&event.keystroke.key, &event.keystroke.modifiers);
        match self.send_vt_key(&event.keystroke.key, &release) {
            Ok(outcome) => outcome.output_accepted,
            Err(err) => {
                // Preserve the press so focus loss can retry the release if
                // this was a transient PTY write failure.
                self.keys_awaiting_release
                    .insert(event.keystroke.key.clone(), tracked);
                log::debug!("windows terminal key release failed: {err}");
                false
            }
        }
    }

    fn release_tracked_keys(&mut self) {
        let tracked_keys = std::mem::take(&mut self.keys_awaiting_release);
        let Some(terminal) = self.terminal.as_ref().cloned() else {
            return;
        };
        for (key, tracked) in tracked_keys {
            let release = tracked.release(&key);
            if let Err(err) = terminal.send_key(&release) {
                self.keys_awaiting_release.insert(key, tracked);
                log::debug!("windows terminal key release failed: {err}");
            }
        }
    }

    fn send_tab_key(&mut self, shift: bool) -> bool {
        let event = VtKeyEvent {
            key: "tab",
            text: "",
            unshifted_codepoint: None,
            action: if self.keys_awaiting_release.contains_key("tab") {
                VtKeyAction::Repeat
            } else {
                VtKeyAction::Press
            },
            modifiers: VtKeyModifiers {
                shift,
                ..VtKeyModifiers::default()
            },
            consumed_modifiers: VtKeyModifiers::default(),
        };
        match self.send_vt_key("tab", &event) {
            Ok(outcome) => outcome.output_accepted,
            Err(err) => {
                log::debug!("windows terminal key encoding failed: {err}");
                false
            }
        }
    }

    /// Translate a GPUI key event with libghostty-vt and forward the
    /// encoded bytes to ConPTY. App shortcuts remain ahead of this path.
    fn handle_key_down(
        &mut self,
        event: &KeyDownEvent,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.terminal.is_none() {
            return false;
        }
        let keystroke = &event.keystroke;

        if crate::terminal_shortcuts::workspace_binding_starts(event, window) {
            return false;
        }

        // App-level tab selection. Let GPUI dispatch SelectTab1..9
        // instead of forwarding Ctrl+digit to the shell.
        if keystroke.modifiers.control
            && !keystroke.modifiers.shift
            && !keystroke.modifiers.alt
            && !keystroke.modifiers.platform
            && matches!(
                keystroke.key.as_str(),
                "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9"
            )
        {
            return false;
        }

        // Plain Ctrl+C should copy terminal selection on Windows/Linux when
        // text is selected; otherwise it must keep its shell meaning (^C).
        if keystroke.modifiers.control
            && !keystroke.modifiers.shift
            && !keystroke.modifiers.alt
            && !keystroke.modifiers.platform
            && keystroke.key == "c"
            && self
                .terminal
                .as_ref()
                .is_some_and(|terminal| copy_selection_to_clipboard(terminal, cx))
        {
            cx.notify();
            return true;
        }

        // Ctrl+Shift+C / Ctrl+Shift+V → clipboard. These must run ahead
        // of the generic Ctrl-letter path below, which would otherwise
        // emit ^C / ^V to the shell.
        if keystroke.modifiers.control
            && keystroke.modifiers.shift
            && !keystroke.modifiers.alt
            && !keystroke.modifiers.platform
        {
            match keystroke.key.as_str() {
                "c" => {
                    if self
                        .terminal
                        .as_ref()
                        .is_some_and(|terminal| copy_selection_to_clipboard(terminal, cx))
                    {
                        cx.notify();
                    }
                    return true;
                }
                "v" => {
                    if self.paste_from_clipboard(cx) {
                        cx.notify();
                    }
                    return true;
                }
                _ => {}
            }
        }

        let Some(vt_event) =
            crate::terminal_keys::vt_key_down_event(event, self.ime_marked_text.is_some())
        else {
            return false;
        };
        match self.send_vt_key(&keystroke.key, &vt_event) {
            Ok(outcome) => outcome.output_accepted,
            Err(err) => {
                log::debug!("windows terminal key encoding failed: {err}");
                false
            }
        }
    }

    fn handle_terminal_paste_payload(
        &mut self,
        payload: TerminalPastePayload,
        source: VtPasteSource,
    ) -> bool {
        // A new paste intent invalidates any confirmation for older text,
        // even when this attempt later turns out to be empty or fails.
        let replaced_confirmation = self.pending_unsafe_paste.take().is_some();
        let Some(terminal) = self.terminal.as_ref().cloned() else {
            return replaced_confirmation;
        };

        match payload {
            TerminalPastePayload::Text(text) if !text.is_empty() => {
                match terminal.paste_text(&text, source, false) {
                    Ok(VtPasteResult::Accepted) => {
                        self.clear_restored_screen_text();
                        true
                    }
                    Ok(VtPasteResult::RequiresConfirmation) => {
                        self.pending_unsafe_paste = Some((text, source));
                        true
                    }
                    Ok(VtPasteResult::Empty) => replaced_confirmation,
                    Err(err) => {
                        log::debug!("windows terminal paste failed: {err}");
                        replaced_confirmation
                    }
                }
            }
            TerminalPastePayload::ForwardCtrlV => {
                self.clear_restored_screen_text();
                terminal.send_text("\x16");
                true
            }
            TerminalPastePayload::Text(_) => replaced_confirmation,
        }
    }

    fn paste_from_clipboard(&mut self, cx: &mut App) -> bool {
        let replaced_confirmation = self.pending_unsafe_paste.take().is_some();
        let Some(payload) = cx
            .read_from_clipboard()
            .and_then(|item| payload_from_clipboard(&item))
        else {
            return replaced_confirmation;
        };
        self.handle_terminal_paste_payload(payload, VtPasteSource::Clipboard)
            || replaced_confirmation
    }

    fn confirm_unsafe_paste(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((text, source)) = self.pending_unsafe_paste.take() else {
            return;
        };
        let Some(terminal) = self.terminal.as_ref().cloned() else {
            self.pending_unsafe_paste = Some((text, source));
            return;
        };

        match terminal.paste_text(&text, source, true) {
            Ok(VtPasteResult::Accepted) => self.clear_restored_screen_text(),
            Ok(VtPasteResult::Empty) => {}
            Ok(VtPasteResult::RequiresConfirmation) => {
                self.pending_unsafe_paste = Some((text, source));
            }
            Err(err) => {
                log::debug!("windows confirmed terminal paste failed: {err}");
                self.pending_unsafe_paste = Some((text, source));
            }
        }
        window.focus(&self.focus_handle, cx);
        cx.notify();
    }

    fn cancel_unsafe_paste(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.pending_unsafe_paste = None;
        window.focus(&self.focus_handle, cx);
        cx.notify();
    }

    fn render_unsafe_paste_confirmation(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let text = self.pending_unsafe_paste.as_ref()?.0.as_str();
        let preview = unsafe_paste_preview(text);
        let theme = cx.theme();

        Some(
            div()
                .absolute()
                .left(px(12.0))
                .right(px(12.0))
                .bottom(px(12.0))
                .flex()
                .justify_center()
                .child(
                    div()
                        .occlude()
                        .w_full()
                        .max_w(px(620.0))
                        .flex()
                        .flex_col()
                        .gap(px(8.0))
                        .p(px(10.0))
                        .rounded(px(8.0))
                        .bg(theme
                            .warning
                            .opacity(if theme.is_dark() { 0.18 } else { 0.12 }))
                        .child(
                            div()
                                .text_size(px(12.0))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(theme.foreground)
                                .child("This paste can run commands. Review it before continuing."),
                        )
                        .child(
                            div()
                                .max_h(px(88.0))
                                .overflow_hidden()
                                .px(px(8.0))
                                .py(px(6.0))
                                .rounded(px(6.0))
                                .bg(theme.foreground.opacity(0.06))
                                .font_family(theme.mono_font_family.clone())
                                .text_size(px(11.0))
                                .line_height(px(15.0))
                                .text_color(theme.foreground.opacity(0.82))
                                .child(preview),
                        )
                        .child(
                            div()
                                .flex()
                                .justify_end()
                                .items_center()
                                .gap(px(6.0))
                                .child(
                                    Button::new("windows-cancel-unsafe-paste")
                                        .label("Cancel")
                                        .small()
                                        .ghost()
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.cancel_unsafe_paste(window, cx);
                                        })),
                                )
                                .child(
                                    Button::new("windows-confirm-unsafe-paste")
                                        .label("Paste")
                                        .small()
                                        .primary()
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.confirm_unsafe_paste(window, cx);
                                        })),
                                ),
                        ),
                )
                .into_any_element(),
        )
    }

    fn ime_cursor_bounds(&self) -> Option<Bounds<Pixels>> {
        let bounds = self.pane_bounds?;
        let terminal = self.terminal.as_ref()?;
        let inner = terminal.inner();
        let guard = inner.try_lock()?;
        let session = guard.as_ref()?;
        let (col, row, metrics) = session.frame_cursor_cell()?;
        if metrics.cell_width_px == 0 || metrics.cell_height_px == 0 {
            return None;
        }

        let scale = self.scale_factor.max(f32::EPSILON);
        let cell_width = metrics.cell_width_px as f32 / scale;
        let cell_height = metrics.cell_height_px as f32 / scale;
        let col = f32::from(col);
        let row = f32::from(row);

        Some(Bounds::new(
            point(
                bounds.origin.x + px(col * cell_width),
                bounds.origin.y + px(row * cell_height),
            ),
            size(px(cell_width.max(1.0)), px(cell_height.max(1.0))),
        ))
    }

    fn placeholder_background(&self) -> Option<Hsla> {
        let config = self.app.renderer_config();
        let opacity = config.background_opacity.clamp(0.0, 1.0);
        if opacity <= f32::EPSILON {
            return None;
        }

        Some(
            Rgba {
                r: config.clear_color[0].clamp(0.0, 1.0),
                g: config.clear_color[1].clamp(0.0, 1.0),
                b: config.clear_color[2].clamp(0.0, 1.0),
                a: opacity,
            }
            .into(),
        )
    }
}

/// Wrap a BGRA readback buffer as a `RenderImage`. `RenderImage`
/// internally stores BGRA already (see `3pp/zed/crates/gpui/src/elements/img.rs`,
/// where the loader swaps RGBA→BGRA on decode), so we feed the D3D11
/// `DXGI_FORMAT_B8G8R8A8_UNORM` readback directly without a swap.
fn bgra_frame_to_image(bytes: Vec<u8>, width: u32, height: u32) -> Option<Arc<RenderImage>> {
    let expected = (width as usize) * (height as usize) * 4;
    if bytes.len() != expected {
        log::warn!(
            "bgra_frame_to_image: byte len {} != expected {} ({}x{})",
            bytes.len(),
            expected,
            width,
            height
        );
        return None;
    }
    let buffer = RgbaImage::from_raw(width, height, bytes)?;
    let frame = Frame::new(buffer);
    let data: SmallVec<[Frame; 1]> = SmallVec::from_buf([frame]);
    Some(Arc::new(RenderImage::new(data)))
}

impl Focusable for GhosttyView {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

type WindowsTerminalInputHandler = TerminalImeInputHandler<GhosttyView>;

impl TerminalImeView for GhosttyView {
    fn ime_marked_text(&self) -> Option<&str> {
        self.ime_marked_text.as_deref()
    }

    fn ime_selected_range(&self) -> Option<Range<usize>> {
        self.ime_selected_range.clone()
    }

    fn set_ime_state(&mut self, marked_text: Option<String>, selected_range: Option<Range<usize>>) {
        self.ime_marked_text = marked_text;
        self.ime_selected_range = selected_range;
    }

    fn clear_ime_state(&mut self) {
        self.ime_marked_text = None;
        self.ime_selected_range = None;
    }

    fn send_ime_text(&mut self, text: &str, _cx: &mut Context<Self>) {
        if !text.is_empty() {
            self.cursor_blink.reset();
            self.clear_restored_screen_text();
        }
        if let Some(terminal) = &self.terminal {
            terminal.send_text(text);
        }
    }

    fn ime_cursor_bounds(&self) -> Option<Bounds<Pixels>> {
        GhosttyView::ime_cursor_bounds(self)
    }
}

impl Render for GhosttyView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // A layout can reveal a transferred or background-created pane
        // without a focus change. The actual render is authoritative.
        self.set_visible(true);
        if self.cursor_subscriptions.is_empty() {
            self.cursor_subscriptions = vec![
                cx.on_focus(&self.focus_handle, window, |this, _, cx| {
                    this.cursor_blink.reset();
                    cx.notify();
                }),
                cx.on_blur(&self.focus_handle, window, |_, _, cx| cx.notify()),
                cx.observe_window_activation(window, |this, _, cx| {
                    this.cursor_blink.reset();
                    cx.notify();
                }),
            ];
        }
        match self.sync_render(window) {
            // Invalidating this view during its own render can be consumed by
            // the current frame. A final PTY write has no later wake to drain it.
            SyncRenderResult::Pending
            | SyncRenderResult::Rendered {
                needs_followup_prepaint: true,
            } => window.request_animation_frame(),
            SyncRenderResult::Rendered {
                needs_followup_prepaint: false,
            }
            | SyncRenderResult::Unchanged => {}
        }

        self.arm_render_hold(cx);

        if self
            .cursor_blink_task
            .as_ref()
            .map(|(deadline, _)| *deadline)
            != self.cursor_blink.deadline()
        {
            self.cursor_blink_task = self.cursor_blink.deadline().map(|deadline| {
                let task = cx.spawn(async move |this, cx| {
                    cx.background_executor()
                        .timer(deadline.saturating_duration_since(Instant::now()))
                        .await;
                    let _ = this.update(cx, |_, cx| cx.notify());
                });
                (deadline, task)
            });
        }

        let terminal_background = self.placeholder_background();
        let background = if self.cached_images.is_empty() && self.gpu_frame.is_none() {
            terminal_background
        } else {
            None
        }
        .unwrap_or_else(|| cx.theme().background.opacity(0.0));
        let padding_background =
            terminal_background.unwrap_or_else(|| cx.theme().background.opacity(0.0));
        let entity = cx.entity().downgrade();
        let input_entity = entity.clone();
        let menu_entity = entity.clone();
        let mut terminal_children = self.image_children(terminal_background);
        if let Some(overlay) = self.render_link_cursor_overlay() {
            terminal_children.push(overlay);
        }
        if let Some(preview) = self
            .hovered_link
            .as_ref()
            .zip(self.pane_bounds)
            .and_then(|(link, bounds)| link.preview(cx.theme(), bounds.size.width))
        {
            terminal_children.push(preview.into_any_element());
        }
        if let Some(scrollbar) = self.render_terminal_scrollbar(cx) {
            terminal_children.push(scrollbar);
        }
        let unsafe_paste_confirmation = self.render_unsafe_paste_confirmation(cx);

        let focus = self.focus_handle.clone();
        let input_focus = focus.clone();
        let context_focus = focus.clone();
        let middle_focus = focus.clone();
        let menu_focus = focus.clone();
        let ui_font = cx.theme().font_family.clone();

        div()
            .flex()
            .flex_col()
            .size_full()
            .font_family(ui_font)
            .min_w_0()
            .min_h_0()
            .key_context("GhosttyTerminal")
            .track_focus(&self.focus_handle)
            .id(&self.focus_handle)
            .bg(background)
            .on_action(cx.listener(|this, _: &ConsumeTab, window, _cx| {
                if !this.focus_handle.is_focused(window) {
                    return;
                }
                this.send_tab_key(false);
            }))
            .on_action(cx.listener(|this, _: &ConsumeTabPrev, window, _cx| {
                if !this.focus_handle.is_focused(window) {
                    return;
                }
                this.send_tab_key(true);
            }))
            .on_action(cx.listener(|this, _: &crate::Copy, _window, cx| {
                if let Some(terminal) = &this.terminal {
                    if copy_selection_to_clipboard(terminal, cx) {
                        cx.notify();
                    }
                }
            }))
            .on_action(cx.listener(|this, _: &crate::Paste, _window, cx| {
                if this.paste_from_clipboard(cx) {
                    cx.notify();
                }
            }))
            .drag_over::<ExternalPaths>(|style, _, _, _| style)
            .on_drop(cx.listener(|this, paths: &ExternalPaths, window, cx| {
                let Some(payload) = payload_from_external_paths(paths) else {
                    return;
                };
                window.focus(&this.focus_handle, cx);
                cx.emit(GhosttyFocusChanged);
                if this.handle_terminal_paste_payload(payload, VtPasteSource::Text) {
                    cx.notify();
                }
            }))
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                if !this.focus_handle.is_focused(window) {
                    return;
                }
                if this.handle_key_down(event, window, cx) {
                    window.prevent_default();
                    cx.stop_propagation();
                }
            }))
            .on_key_up(cx.listener(|this, event: &KeyUpEvent, window, cx| {
                if !this.focus_handle.is_focused(window) {
                    return;
                }
                if this.handle_key_up(event) {
                    window.prevent_default();
                    cx.stop_propagation();
                }
            }))
            .on_modifiers_changed(cx.listener(
                |this, event: &ModifiersChangedEvent, _window, cx| {
                    if this.update_hovered_link(&event.modifiers) {
                        cx.notify();
                    }
                },
            ))
            .on_hover(cx.listener(|this, hovered: &bool, _window, cx| {
                if !hovered && this.clear_hovered_link() {
                    cx.notify();
                }
            }))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                    window.focus(&context_focus, cx);
                    this.last_mouse_position = Some(event.position);
                    this.finish_terminal_mouse_sequence(
                        VtMouseButton::Right,
                        event.position,
                        MouseEventMods::default(),
                    );
                    let _ = this.update_hovered_link(&event.modifiers);
                    let consumed = this.forward_mouse_down(
                        VtMouseButton::Right,
                        event.position,
                        mouse_mods_from(&event.modifiers),
                        event.click_count,
                    ) == MouseDownRoute::TerminalCapture;
                    this.terminal_mouse_right_consumed = Some(consumed);
                    if consumed {
                        this.terminal_right_mouse_sequence.begin(MousePressRoute {
                            shift: event.modifiers.shift,
                            local_selection: false,
                        });
                    }
                    cx.emit(GhosttyFocusChanged);
                    cx.notify();
                }),
            )
            .on_mouse_down(
                MouseButton::Middle,
                cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                    window.focus(&middle_focus, cx);
                    this.last_mouse_position = Some(event.position);
                    this.finish_terminal_mouse_sequence(
                        VtMouseButton::Middle,
                        event.position,
                        MouseEventMods::default(),
                    );
                    let _ = this.update_hovered_link(&event.modifiers);
                    let mods = mouse_mods_from(&event.modifiers);
                    if this.forward_mouse_down(
                        VtMouseButton::Middle,
                        event.position,
                        mods,
                        event.click_count,
                    ) == MouseDownRoute::TerminalCapture
                    {
                        this.terminal_middle_mouse_sequence.begin(MousePressRoute {
                            shift: mods.shift,
                            local_selection: false,
                        });
                    }
                    cx.emit(GhosttyFocusChanged);
                    cx.notify();
                }),
            )
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                    window.focus(&focus, cx);
                    this.last_mouse_position = Some(event.position);
                    this.cancel_left_pointer_interactions(event.position);
                    let preview = this.hovered_link.take();
                    let _ = this.update_hovered_link(&event.modifiers);
                    if let Some(link) = this.hovered_link.clone() {
                        this.mouse_down_link = link.for_press(preview.as_ref());
                        this.suppress_link_mouse_up = true;
                        window.prevent_default();
                        cx.stop_propagation();
                        cx.emit(GhosttyFocusChanged);
                        cx.notify();
                        return;
                    }
                    // Left button has two valid continuation modes: local
                    // selection when mouse tracking is off/Shift-bypassed, or
                    // terminal reporting when tracking captures the press.
                    // Zero-byte protocol outcomes remain captured; only an
                    // actual PTY write failure abandons the sequence.
                    let mods = mouse_mods_from(&event.modifiers);
                    let route = match this.forward_mouse_down(
                        VtMouseButton::Left,
                        event.position,
                        mods,
                        event.click_count,
                    ) {
                        MouseDownRoute::TerminalCapture => Some(MousePressRoute {
                            shift: mods.shift,
                            local_selection: false,
                        }),
                        MouseDownRoute::LocalSelection => Some(MousePressRoute {
                            shift: mods.shift,
                            local_selection: true,
                        }),
                        MouseDownRoute::Ignored => None,
                    };
                    if let Some(route) = route {
                        this.terminal_left_mouse_sequence.begin(route);
                    }
                    cx.emit(GhosttyFocusChanged);
                    cx.notify();
                }),
            )
            .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, _window, cx| {
                this.last_mouse_position = Some(event.position);
                if this.scrollbar_drag.is_some() {
                    if event.pressed_button == Some(MouseButton::Left) {
                        this.drag_scrollbar(event.position);
                        cx.notify();
                        return;
                    }
                    if event.pressed_button.is_none() {
                        this.scrollbar_drag = None;
                        this.update_hovered_link(&event.modifiers);
                        cx.notify();
                    }
                }
                if this.suppress_link_mouse_up {
                    if event.pressed_button == Some(MouseButton::Left) {
                        let mut changed = this.update_hovered_link(&event.modifiers);
                        if let Some(down_link) = this.mouse_down_link.as_ref() {
                            let still_on_same_link = this
                                .link_at_position(event.position)
                                .is_some_and(|link| link.same_link(down_link));
                            if !still_on_same_link {
                                this.mouse_down_link = None;
                                changed = true;
                            }
                        }
                        cx.stop_propagation();
                        if changed {
                            cx.notify();
                        }
                        return;
                    }
                    if event.pressed_button.is_none() {
                        let mut changed = this.update_hovered_link(&event.modifiers);
                        changed |= this.mouse_down_link.take().is_some();
                        this.suppress_link_mouse_up = false;
                        cx.stop_propagation();
                        if changed {
                            cx.notify();
                        }
                    }
                }
                let hover_changed = this.update_hovered_link(&event.modifiers);
                if event.pressed_button == Some(MouseButton::Left) {
                    if let Some(route) = this.terminal_left_mouse_sequence.payload().copied() {
                        let autoscroll = this.forward_mouse_drag(
                            VtMouseButton::Left,
                            event.position,
                            MouseEventMods {
                                shift: route.shift,
                                ..mouse_mods_from(&event.modifiers)
                            },
                            true,
                            route.local_selection,
                        );
                        if route.local_selection {
                            this.update_selection_autoscroll(autoscroll, cx);
                        }
                        cx.notify();
                    } else if hover_changed {
                        cx.notify();
                    }
                } else if event.pressed_button == Some(MouseButton::Middle)
                    && let Some(route) = this.terminal_middle_mouse_sequence.payload().copied()
                {
                    let _ = this.forward_mouse_drag(
                        VtMouseButton::Middle,
                        event.position,
                        MouseEventMods {
                            shift: route.shift,
                            ..mouse_mods_from(&event.modifiers)
                        },
                        true,
                        false,
                    );
                    cx.notify();
                } else if event.pressed_button == Some(MouseButton::Right)
                    && let Some(route) = this.terminal_right_mouse_sequence.payload().copied()
                {
                    let _ = this.forward_mouse_drag(
                        VtMouseButton::Right,
                        event.position,
                        MouseEventMods {
                            shift: route.shift,
                            ..mouse_mods_from(&event.modifiers)
                        },
                        true,
                        false,
                    );
                    cx.notify();
                } else if event.pressed_button.is_none()
                    && (this.terminal_left_mouse_sequence.is_active()
                        || this.terminal_middle_mouse_sequence.is_active()
                        || this.terminal_right_mouse_sequence.is_active())
                {
                    let release_mods = mouse_mods_from(&event.modifiers);
                    this.finish_terminal_mouse_sequence(
                        VtMouseButton::Left,
                        event.position,
                        release_mods,
                    );
                    this.finish_terminal_mouse_sequence(
                        VtMouseButton::Middle,
                        event.position,
                        release_mods,
                    );
                    this.finish_terminal_mouse_sequence(
                        VtMouseButton::Right,
                        event.position,
                        release_mods,
                    );
                    cx.notify();
                } else {
                    let mouse_reported = event.pressed_button.is_none()
                        && this
                            .forward_mouse_hover(event.position, mouse_mods_from(&event.modifiers));
                    if hover_changed || mouse_reported {
                        cx.notify();
                    }
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, event: &MouseUpEvent, window, cx| {
                    this.last_mouse_position = Some(event.position);
                    if this.scrollbar_drag.is_some() {
                        this.drag_scrollbar(event.position);
                        this.scrollbar_drag = None;
                        this.update_hovered_link(&event.modifiers);
                        cx.notify();
                        return;
                    }
                    if this.suppress_link_mouse_up {
                        let down_link = this.mouse_down_link.take();
                        this.suppress_link_mouse_up = false;
                        if let Some(down_link) = down_link
                            && this
                                .link_at_position(event.position)
                                .is_some_and(|link| link.same_link(&down_link))
                        {
                            down_link.open(window, cx);
                        }
                        window.prevent_default();
                        cx.stop_propagation();
                        this.update_hovered_link(&event.modifiers);
                        cx.notify();
                        return;
                    }
                    this.finish_terminal_mouse_sequence(
                        VtMouseButton::Left,
                        event.position,
                        mouse_mods_from(&event.modifiers),
                    );
                    let _ = this.update_hovered_link(&event.modifiers);
                    cx.notify();
                }),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|this, event: &MouseUpEvent, _window, cx| {
                    if this.scrollbar_drag.is_some() {
                        this.drag_scrollbar(event.position);
                        this.scrollbar_drag = None;
                        cx.notify();
                        return;
                    }
                    let owns_sequence = this.suppress_link_mouse_up
                        || this.terminal_left_mouse_sequence.is_active();
                    if !owns_sequence {
                        return;
                    }
                    this.last_mouse_position = Some(event.position);
                    this.mouse_down_link = None;
                    this.suppress_link_mouse_up = false;
                    this.finish_terminal_mouse_sequence(
                        VtMouseButton::Left,
                        event.position,
                        mouse_mods_from(&event.modifiers),
                    );
                    let _ = this.update_hovered_link(&event.modifiers);
                    cx.notify();
                }),
            )
            .on_mouse_up(
                MouseButton::Middle,
                cx.listener(|this, event: &MouseUpEvent, _window, cx| {
                    this.last_mouse_position = Some(event.position);
                    this.finish_terminal_mouse_sequence(
                        VtMouseButton::Middle,
                        event.position,
                        mouse_mods_from(&event.modifiers),
                    );
                    let _ = this.update_hovered_link(&event.modifiers);
                    cx.notify();
                }),
            )
            .on_mouse_up_out(
                MouseButton::Middle,
                cx.listener(|this, event: &MouseUpEvent, _window, cx| {
                    if !this.terminal_middle_mouse_sequence.is_active() {
                        return;
                    }
                    this.last_mouse_position = Some(event.position);
                    this.finish_terminal_mouse_sequence(
                        VtMouseButton::Middle,
                        event.position,
                        mouse_mods_from(&event.modifiers),
                    );
                    let _ = this.update_hovered_link(&event.modifiers);
                    cx.notify();
                }),
            )
            .on_mouse_up(
                MouseButton::Right,
                cx.listener(|this, event: &MouseUpEvent, _window, cx| {
                    this.last_mouse_position = Some(event.position);
                    this.finish_terminal_mouse_sequence(
                        VtMouseButton::Right,
                        event.position,
                        mouse_mods_from(&event.modifiers),
                    );
                    let _ = this.update_hovered_link(&event.modifiers);
                    cx.notify();
                }),
            )
            .on_mouse_up_out(
                MouseButton::Right,
                cx.listener(|this, event: &MouseUpEvent, _window, cx| {
                    if !this.terminal_right_mouse_sequence.is_active() {
                        return;
                    }
                    this.last_mouse_position = Some(event.position);
                    this.finish_terminal_mouse_sequence(
                        VtMouseButton::Right,
                        event.position,
                        mouse_mods_from(&event.modifiers),
                    );
                    let _ = this.update_hovered_link(&event.modifiers);
                    cx.notify();
                }),
            )
            .on_scroll_wheel(cx.listener(|this, event: &ScrollWheelEvent, _window, cx| {
                this.last_mouse_position = Some(event.position);
                let _ = this.update_hovered_link(&event.modifiers);
                let scrolled_viewport = this.forward_scroll(
                    event.position,
                    event.delta,
                    mouse_mods_from(&event.modifiers),
                );
                if scrolled_viewport
                    && let Some(route) = this.terminal_left_mouse_sequence.payload().copied()
                {
                    let autoscroll = this.forward_mouse_drag(
                        VtMouseButton::Left,
                        event.position,
                        MouseEventMods {
                            shift: route.shift,
                            ..mouse_mods_from(&event.modifiers)
                        },
                        true,
                        route.local_selection,
                    );
                    if route.local_selection {
                        this.update_selection_autoscroll(autoscroll, cx);
                    }
                }
                cx.notify();
            }))
            .child(
                div()
                    .relative()
                    .size_full()
                    .min_w_0()
                    .min_h_0()
                    .overflow_hidden()
                    .on_children_prepainted(move |bounds_list: Vec<Bounds<Pixels>>, window, cx| {
                        let Some(bounds) = bounds_list.first().copied() else {
                            return;
                        };
                        let scale = window.scale_factor();
                        if let Some(view) = entity.upgrade() {
                            view.update(cx, |view, cx| {
                                if view.update_pane_bounds(bounds, scale) {
                                    cx.notify();
                                }
                            });
                        }
                    })
                    // Keep the terminal content as the first measured child:
                    // prepaint uses bounds_list.first() to size the D3D grid,
                    // while the gutter fills below only cover the inset edges.
                    .child(
                        div()
                            .absolute()
                            .left(px(TERMINAL_PADDING_X_PX))
                            .right(px(TERMINAL_PADDING_X_PX))
                            .top(px(TERMINAL_PADDING_Y_PX))
                            .bottom(px(TERMINAL_PADDING_Y_PX))
                            .overflow_hidden()
                            .children(terminal_children)
                            .child(
                                canvas(
                                    |_, _, _| {},
                                    move |_, _, window, cx| {
                                        window.handle_input(
                                            &input_focus,
                                            WindowsTerminalInputHandler::new(input_entity.clone()),
                                            cx,
                                        );
                                    },
                                )
                                .absolute()
                                .size_full(),
                            ),
                    )
                    .child(
                        div()
                            .absolute()
                            .left_0()
                            .right_0()
                            .top_0()
                            .h(px(TERMINAL_PADDING_Y_PX))
                            .bg(padding_background),
                    )
                    .child(
                        div()
                            .absolute()
                            .left_0()
                            .right_0()
                            .bottom_0()
                            .h(px(TERMINAL_PADDING_Y_PX))
                            .bg(padding_background),
                    )
                    .child(
                        div()
                            .absolute()
                            .left_0()
                            .top(px(TERMINAL_PADDING_Y_PX))
                            .bottom(px(TERMINAL_PADDING_Y_PX))
                            .w(px(TERMINAL_PADDING_X_PX))
                            .bg(padding_background),
                    )
                    .child(
                        div()
                            .absolute()
                            .right_0()
                            .top(px(TERMINAL_PADDING_Y_PX))
                            .bottom(px(TERMINAL_PADDING_Y_PX))
                            .w(px(TERMINAL_PADDING_X_PX))
                            .bg(padding_background),
                    )
                    .children(self.terminal_find.clone())
                    .children(unsafe_paste_confirmation),
            )
            .context_menu(move |menu, window, cx| {
                // Empty PopupMenu renders nothing; suppress con's menu only
                // when the terminal app consumed the right-button press.
                let right_consumed = menu_entity.upgrade().is_some_and(|view| {
                    view.read(cx).terminal_mouse_right_consumed.unwrap_or(false)
                });
                if right_consumed {
                    return menu;
                }
                crate::terminal_context_menu::terminal_context_menu(
                    menu.action_context(menu_focus.clone()),
                    // Agent Handoff is macOS-only.
                    false,
                    window,
                    cx,
                )
            })
    }
}

impl Drop for GhosttyView {
    fn drop(&mut self) {
        self.release_tracked_keys();
        self.cancel_pointer_interactions();
        if let Some(terminal) = &self.terminal {
            terminal.request_close();
        }
    }
}

fn perf_trace_enabled() -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| {
        std::env::var_os("CON_GHOSTTY_PROFILE").is_some_and(|v| !v.is_empty() && v != "0")
    })
}
