//! GhosttyView — GPUI element wrapping ghostty's GPU-accelerated Metal terminal.
//!
//! Architecture:
//! - Creates an NSView child within GPUI's window view
//! - Passes the NSView to ghostty (macOS embedded platform)
//! - Ghostty renders via Metal into that view (zero-copy, GPU-accelerated)
//! - GPUI input events forwarded via `ghostty_surface_key` / `ghostty_surface_text`
//! - Terminal state (title, pwd) arrives via ghostty's per-surface action callbacks
//!
//! Key input goes through ghostty's key processing pipeline (not raw escape
//! sequences), so application cursor mode, kitty keyboard protocol, and
//! ghostty key bindings all work correctly.

use std::cell::Cell;
use std::ops::Range;
#[cfg(target_os = "macos")]
use std::os::raw::c_void;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::OnceLock;
#[cfg(target_os = "macos")]
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

#[cfg(target_os = "macos")]
use con_ghostty::GhosttyScrollbar;
use con_ghostty::ffi;
use con_ghostty::{
    GhosttyApp, GhosttySplitDirection, GhosttySurfaceEvent, GhosttyTerminal, MouseButton,
    TerminalProgress,
};
use gpui::{prelude::FluentBuilder as _, *};
use gpui_component::button::{Button, ButtonVariants as _};
use gpui_component::clipboard::Clipboard;
use gpui_component::menu::ContextMenuExt;
use gpui_component::{ActiveTheme, Icon, Sizable as _};

use crate::mouse_sequence::MouseButtonSequence;
use crate::terminal_find::{TerminalFind, TerminalFindDismissed};
use crate::terminal_paste::{
    TerminalPastePayload, payload_from_clipboard, payload_from_external_paths,
};
use crate::terminal_restore::key_down_may_write_terminal;
use crate::terminal_url::{Osc8UrlDecision, Osc8UrlDenial, evaluate_osc8_url};
use crate::ui_scale::mono_icon_px;

// Actions owned by the embedded terminal view.
actions!(ghostty, [ConsumeTab, ConsumeTabPrev]);

/// The native surface can become visible during prepaint. Decide fallback
/// coverage after layout, never from the earlier Render snapshot.
fn terminal_surface_canvas(
    fallback_color: Hsla,
    layout: impl 'static + FnOnce(Bounds<Pixels>, &mut Window, &mut App) -> bool,
    paint_input: impl 'static + FnOnce(Bounds<Pixels>, &mut Window, &mut App),
) -> Canvas<bool> {
    canvas(layout, move |bounds, show_fallback, window, cx| {
        if show_fallback {
            window.paint_quad(fill(bounds, fallback_color));
        }
        paint_input(bounds, window, cx);
    })
}

#[cfg(target_os = "macos")]
use cocoa::appkit::NSWindowOrderingMode;
#[cfg(target_os = "macos")]
use cocoa::base::{NO, YES, id, nil};
#[cfg(target_os = "macos")]
use cocoa::foundation::NSRect;
#[cfg(target_os = "macos")]
use objc::{class, msg_send, sel, sel_impl};
#[cfg(target_os = "macos")]
use raw_window_handle::HasWindowHandle;

/// GPUI owns the animation clock. Native geometry and synchronous IOSurface
/// replacement must be one non-animated AppKit/Core Animation transaction.
#[cfg(target_os = "macos")]
pub(crate) struct NativeGeometryTransaction;

#[cfg(target_os = "macos")]
impl NativeGeometryTransaction {
    pub(crate) fn hold_for_frame(pending: &Rc<Cell<bool>>, cx: &mut App) {
        if pending.replace(true) {
            return;
        }
        let transaction = Self::begin();
        let pending = pending.clone();
        // In the pinned GPUI frame callback, draw() and present() run inside
        // one App update. Deferred effects run after that callback returns,
        // so the native edits and Metal presentation commit together.
        cx.defer(move |_| {
            drop(transaction);
            pending.set(false);
        });
    }

    fn begin() -> Self {
        unsafe {
            let _: () = msg_send![class!(CATransaction), begin];
            let _: () = msg_send![class!(CATransaction), setDisableActions: YES];
            let _: () = msg_send![class!(NSAnimationContext), beginGrouping];
            let context: id = msg_send![class!(NSAnimationContext), currentContext];
            let _: () = msg_send![context, setDuration: 0.0f64];
            let _: () = msg_send![context, setAllowsImplicitAnimation: NO];
        }
        Self
    }
}

#[cfg(target_os = "macos")]
impl Drop for NativeGeometryTransaction {
    fn drop(&mut self) {
        unsafe {
            let _: () = msg_send![class!(NSAnimationContext), endGrouping];
            let _: () = msg_send![class!(CATransaction), commit];
        }
    }
}

#[cfg(target_os = "macos")]
const NS_VIEW_WIDTH_SIZABLE: usize = 1 << 1;
#[cfg(target_os = "macos")]
const NS_VIEW_HEIGHT_SIZABLE: usize = 1 << 4;
#[cfg(target_os = "macos")]
const NS_VIEW_LAYER_CONTENTS_REDRAW_DURING_VIEW_RESIZE: isize = 2;
#[cfg(target_os = "macos")]
const NATIVE_SEAM_OVERDRAW_PT: f64 = 2.0;
#[repr(C)]
struct NativeCornerTile {
    x: f64,
    y: f64,
    width: f64,
    height: f64,
    side: usize,
    bytes: *const u8,
}
#[cfg(target_os = "macos")]
const SCROLLBAR_INSET_PX: f32 = 6.0;
#[cfg(target_os = "macos")]
const SCROLLBAR_HIT_WIDTH_PX: f32 = 14.0;
#[cfg(target_os = "macos")]
const SCROLLBAR_THUMB_WIDTH_PX: f32 = 4.0;
#[cfg(target_os = "macos")]
const SCROLLBAR_MIN_THUMB_PX: f32 = 28.0;
#[cfg(target_os = "macos")]
static NATIVE_TRANSITION_UNDERLAY_ASSOCIATION_KEY: u8 = 0;
#[cfg(target_os = "macos")]
static NATIVE_TRANSITION_UNDERLAY_OWNERS_ASSOCIATION_KEY: u8 = 0;
#[cfg(target_os = "macos")]
static NEXT_NATIVE_TRANSITION_OWNER_ID: AtomicU64 = AtomicU64::new(1);

#[cfg(target_os = "macos")]
thread_local! {
    // AppKit visibility is app-wide; an old pane must not undo a newer pane's
    // hide. Accessed only by the GPUI main thread, never by Ghostty callbacks.
    static HIDDEN_MOUSE_OWNER: Cell<Option<u64>> = const { Cell::new(None) };
}

#[cfg(target_os = "macos")]
#[derive(Debug, Clone, Copy)]
struct NativeBackingSync {
    width_px: u32,
    height_px: u32,
}

#[cfg(target_os = "macos")]
unsafe extern "C" {
    fn con_terminal_canvas_generation(view: *mut c_void) -> u64;
    fn con_terminal_canvas_apply_clip(view: *mut c_void);
    fn con_terminal_canvas_clip_is_attached(view: *mut c_void) -> bool;
    fn con_terminal_pane_set_header(
        host: *mut c_void,
        x: f64,
        y: f64,
        width: f64,
        height: f64,
        top_left: f64,
        top_right: f64,
        red: f64,
        green: f64,
        blue: f64,
        alpha: f64,
    ) -> bool;
    fn con_terminal_pane_header_set_visible(host: *mut c_void, visible: bool);
    fn con_terminal_pane_remove_header(host: *mut c_void);
    fn con_terminal_pane_set_coverage(
        view: *mut c_void,
        tiles: *const NativeCornerTile,
        count: usize,
    ) -> bool;
    fn con_terminal_pane_set_clip_corners(
        view: *mut c_void,
        x: f64,
        y: f64,
        width: f64,
        height: f64,
        top_left: f64,
        top_right: f64,
        bottom_right: f64,
        bottom_left: f64,
    ) -> bool;
    fn objc_getAssociatedObject(object: id, key: *const c_void) -> id;
    fn objc_setAssociatedObject(object: id, key: *const c_void, value: id, policy: usize);
    fn con_ghostty_surface_install_backing_observer(view: *mut c_void, surface: *mut c_void);
    fn con_ghostty_surface_remove_backing_observer(view: *mut c_void);
    fn con_ghostty_surface_sync_occlusion(view: *mut c_void);
    fn con_ghostty_surface_current_key_text(
        view: *mut c_void,
        text_length: *mut usize,
    ) -> *const std::ffi::c_char;
    fn con_ghostty_surface_sync_backing(
        view: *mut c_void,
        surface: *mut c_void,
        logical_width: f64,
        logical_height: f64,
        fallback_scale: f64,
        out_scale_x: *mut f64,
        out_scale_y: *mut f64,
        out_width: *mut u32,
        out_height: *mut u32,
    ) -> bool;
}

#[cfg(target_os = "macos")]
const OBJC_ASSOCIATION_RETAIN_NONATOMIC: usize = 1;

fn perf_trace_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        std::env::var_os("CON_GHOSTTY_PROFILE").is_some_and(|v| !v.is_empty() && v != "0")
    })
}

/// Emitted when the terminal title changes.
pub struct GhosttyTitleChanged {
    pub content_changed: bool,
}

pub struct GhosttyBell;

/// Emitted when the terminal process exits.
pub struct GhosttyProcessExited;

/// Emitted when the terminal gains focus.
pub struct GhosttyFocusChanged;
/// Emitted when Ghostty requests a new split from this surface.
pub struct GhosttySplitRequested(pub GhosttySplitDirection);

pub struct GhosttyNativeSessionRequested(pub bool);
impl EventEmitter<GhosttyNativeSessionRequested> for GhosttyView {}
pub struct GhosttyCwdChanged(pub Option<String>);
pub struct GhosttyProgressChanged;

impl EventEmitter<crate::terminal_file_link::TerminalFileLink> for GhosttyView {}

impl EventEmitter<GhosttyTitleChanged> for GhosttyView {}
impl EventEmitter<GhosttyBell> for GhosttyView {}
impl EventEmitter<GhosttyProcessExited> for GhosttyView {}
impl EventEmitter<GhosttyFocusChanged> for GhosttyView {}
impl EventEmitter<GhosttySplitRequested> for GhosttyView {}
impl EventEmitter<GhosttyCwdChanged> for GhosttyView {}
impl EventEmitter<GhosttyProgressChanged> for GhosttyView {}

#[derive(Default)]
struct PendingTerminalFind {
    needle: String,
    total: Option<Option<usize>>,
    selected: Option<Option<usize>>,
}

#[cfg(target_os = "macos")]
#[derive(Debug, Clone, Copy)]
struct ScrollbarDrag {
    grab_offset: f32,
}

/// A mouse-reporting TUI can own a drag selection while Ghostty has none.
/// Remember that gesture so Cmd+C can invoke the TUI's copy key once.
#[derive(Default)]
struct TuiCopyGesture {
    press_origin: Option<(f32, f32)>,
    dragged: bool,
    pending: bool,
}

impl TuiCopyGesture {
    fn begin(&mut self, x: f32, y: f32, mouse_reported: bool) {
        self.press_origin = mouse_reported.then_some((x, y));
        self.dragged = false;
        self.pending = false;
    }

    fn observe_move(&mut self, x: f32, y: f32) {
        const DRAG_THRESHOLD_PX: f32 = 4.0;
        if let Some((start_x, start_y)) = self.press_origin {
            self.dragged |= (x - start_x).abs() >= DRAG_THRESHOLD_PX
                || (y - start_y).abs() >= DRAG_THRESHOLD_PX;
        }
    }

    fn finish(&mut self, terminal_has_selection: bool) {
        self.pending = self.press_origin.is_some() && self.dragged && !terminal_has_selection;
        self.press_origin = None;
        self.dragged = false;
    }

    fn take_pending(&mut self, mouse_captured: bool) -> bool {
        std::mem::take(&mut self.pending) && mouse_captured
    }

    fn cancel(&mut self) {
        *self = Self::default();
    }
}

/// Distance between the OSC 8 hover / blocked cards and the pane edges.
const OSC8_CARD_INSET_PX: f32 = 10.0;

/// Surface color for the OSC 8 hover and blocked cards.
///
/// The cards float over live terminal output (the Ghostty view sits below the
/// GPUI layer), so a bare tint such as `warning.opacity(0.12)` lets the
/// terminal text bleed straight through the card. Start from the same
/// near-opaque popover base the find overlay uses and blend the warning tint
/// onto it, so the card reads as an elevated surface rather than a color wash.
fn osc8_card_surface(theme: &gpui_component::Theme, warning: bool) -> Hsla {
    let base = theme.popover.opacity(0.96);
    if warning {
        base.blend(
            theme
                .warning
                .opacity(if theme.is_dark() { 0.18 } else { 0.12 }),
        )
    } else {
        base
    }
}

/// Hover card for an OSC 8 link: icon, the canonical target, and a status word.
///
/// The card is sized by flex layout from its children and never from a
/// hand-measured text width. GPUI rounds every text element's measured width
/// up to a whole pixel (`TextLayout::layout` → `.ceil()`), so any fixed width
/// derived from unrounded shaping is short by up to 1px per text child, and
/// `truncate()` turns even a 0.2px deficit into a dropped character plus an
/// ellipsis. Letting the target keep its own content width as its flex basis
/// guarantees it receives at least the width it measured; it only shrinks
/// (and truncates) once the whole card reaches `max_width`, because the icon
/// and status are `flex_none`.
fn osc8_link_preview_card(
    decision: &Osc8UrlDecision,
    theme: &gpui_component::Theme,
    max_width: Pixels,
) -> Div {
    let (display, will_open) = match decision {
        Osc8UrlDecision::Allow(url) => (url, true),
        Osc8UrlDecision::Deny(denial) => (&denial.display, false),
    };
    let accent = if will_open {
        theme.foreground.opacity(0.72)
    } else {
        theme.warning
    };
    let status = if will_open { "⌘C Copy" } else { "Blocked" };

    div()
        .debug_selector(|| "osc8-link-preview-card".into())
        .max_w(max_width)
        .min_w_0()
        .flex()
        .flex_none()
        .items_center()
        .gap(px(6.0))
        .px(px(8.0))
        .py(px(5.0))
        .rounded(px(6.0))
        .bg(osc8_card_surface(theme, !will_open))
        .child(
            Icon::default()
                .path(if will_open {
                    "phosphor/link.svg"
                } else {
                    "phosphor/shield-warning-fill.svg"
                })
                .size(mono_icon_px(theme, 12.0))
                .text_color(accent),
        )
        .child(
            // No `flex_1` here: a zero flex basis would make this child absorb
            // every sub-pixel rounding difference in the row. With the default
            // `flex: 0 1 auto` its basis is its own (ceil-rounded) text width.
            div()
                .debug_selector(|| "osc8-link-preview-target".into())
                .min_w_0()
                .truncate()
                .font_family(theme.mono_font_family.clone())
                .text_size(px(11.0))
                .text_color(theme.foreground.opacity(0.86))
                .child(display.clone()),
        )
        .child(
            div()
                .debug_selector(|| "osc8-link-preview-status".into())
                .flex_none()
                .text_size(px(10.0))
                .font_weight(FontWeight::MEDIUM)
                .text_color(accent)
                .child(status),
        )
}

fn copyable_terminal_text(
    has_selection: bool,
    selection: Option<String>,
    hovered_link: Option<&Osc8UrlDecision>,
) -> Option<String> {
    if has_selection {
        return selection;
    }
    match hovered_link? {
        Osc8UrlDecision::Allow(url) => Some(url.clone()),
        Osc8UrlDecision::Deny(_) => None,
    }
}

/// Keep sub-point motion until it can change the native font visibly. Each
/// terminal owns its gesture, independently of keyboard focus and other panes.
#[derive(Default)]
struct PinchZoom {
    remainder: Option<f32>,
}

impl PinchZoom {
    fn update(&mut self, phase: TouchPhase, delta: f32, font_size: f32) -> f32 {
        if phase == TouchPhase::Started {
            self.remainder = Some(0.);
        }
        if phase == TouchPhase::Cancelled {
            self.remainder = None;
            return 0.;
        }
        let Some(remainder) = self.remainder.as_mut() else {
            return 0.;
        };
        if delta.is_finite() {
            *remainder += delta.clamp(-1., 1.) * font_size;
        }
        let points = (*remainder * 2.).trunc() * 0.5;
        *remainder -= points;
        if phase == TouchPhase::Ended {
            self.remainder = None;
        }
        points
    }
}

/// Only changed text crosses the callback lock. For title and cwd the outer
/// option means changed and the inner option allows clearing the value.
struct SurfaceUpdate {
    bell: bool,
    events: std::collections::VecDeque<GhosttySurfaceEvent>,
    shape: Option<i32>,
    visible: Option<bool>,
    scrollbar: Option<GhosttyScrollbar>,
    title: Option<Option<String>>,
    cwd: Option<Option<String>>,
    progress: Option<TerminalProgress>,
}

impl SurfaceUpdate {
    fn take(
        state: &mut con_ghostty::TerminalState,
        last_title: Option<&str>,
        last_cwd: Option<&str>,
        initial_cwd: Option<&str>,
    ) -> Self {
        let cwd = state.pwd.as_deref().or(initial_cwd);
        // A queued OSC 7 event can change last_cwd during dispatch.
        let cwd = (cwd != last_cwd
            || state
                .pending_events
                .iter()
                .any(|event| matches!(event, GhosttySurfaceEvent::PwdChanged(_))))
        .then(|| cwd.map(str::to_owned));
        state.needs_render = false;
        Self {
            bell: std::mem::take(&mut state.bell_pending),
            events: std::mem::take(&mut state.pending_events),
            shape: state.mouse_shape.take(),
            visible: state.mouse_visible.take(),
            scrollbar: state.scrollbar,
            title: (state.title.as_deref() != last_title).then(|| state.title.clone()),
            cwd,
            progress: state.live_progress(),
        }
    }
}

/// GPUI view wrapping a ghostty terminal surface.
pub struct GhosttyView {
    app: Arc<GhosttyApp>,
    terminal: Option<Arc<GhosttyTerminal>>,
    focus_handle: FocusHandle,
    initial_cwd: Option<String>,
    initial_font_size: f32,
    pinch_zoom: PinchZoom,
    #[cfg(target_os = "macos")]
    host_view: Option<id>,
    #[cfg(target_os = "macos")]
    document_view: Option<id>,
    #[cfg(target_os = "macos")]
    nsview: Option<id>,
    /// The GPUI Metal view (GPUIView) — cached so detach_host_view can restore
    /// first responder to it without walking the view hierarchy.
    #[cfg(target_os = "macos")]
    gpui_nsview: Option<id>,
    #[cfg(target_os = "macos")]
    native_underlay_view: Option<id>,
    #[cfg(target_os = "macos")]
    native_backing_color: Option<(u8, u8, u8, u8)>,
    #[cfg(target_os = "macos")]
    native_underlay_color: Option<(u8, u8, u8, u8)>,
    #[cfg(target_os = "macos")]
    pending_native_layout: bool,
    #[cfg(target_os = "macos")]
    native_canvas_generation: u64,
    #[cfg(target_os = "macos")]
    last_native_scroll_generation: u64,
    #[cfg(target_os = "macos")]
    native_pane_clip: Option<(Bounds<Pixels>, f32)>,
    #[cfg(target_os = "macos")]
    native_pane_header_color: Option<Hsla>,
    native_pane_chrome_alpha: Option<f32>,
    #[cfg(target_os = "macos")]
    mouse_cursor: CursorStyle,
    #[cfg(target_os = "macos")]
    pending_mouse_visible: Cell<Option<bool>>,
    initialized: bool,
    last_bounds: Option<Bounds<Pixels>>,
    scale_factor: f32,
    pub(crate) terminal_title: con_core::terminal_title::TerminalTitle,
    last_cwd: Option<String>,
    last_progress: Option<TerminalProgress>,
    /// Data queued for the PTY before the surface was created.
    /// Flushed once in `ensure_initialized()` after the terminal exists.
    pending_write: Option<Vec<u8>>,
    pub(crate) native_agent_state: Option<crate::native_agent::SharedNativeAgent>,
    /// Private screen text restored from the previous app session. This is a
    /// visual continuity layer only; it is cleared on the first user input so
    /// we never replay commands or write synthetic bytes into the shell.
    restored_screen_text: Option<Vec<String>>,
    /// Desired native view visibility, including before the NSView exists.
    native_view_visible: Cell<bool>,
    /// Desired Ghostty focus state. This is independent from GPUI keyboard
    /// focus so broadcast/custom pane scopes can light multiple cursors.
    surface_focused: Cell<bool>,
    /// When a surface was created before a real layout pass, keep it hidden until
    /// update_frame commits an actual pane geometry.
    awaiting_first_layout_visibility: bool,
    /// Guard: emit GhosttyProcessExited exactly once, not every 8ms tick.
    process_exit_emitted: bool,
    /// Retry surface creation after transient libghostty initialization failures.
    next_surface_init_retry_at: Option<Instant>,
    /// Last mouse position seen by GPUI, used for link previews and mouse input.
    #[cfg(target_os = "macos")]
    last_mouse_position: Option<Point<Pixels>>,
    #[cfg(target_os = "macos")]
    last_forwarded_modifiers: Cell<Modifiers>,
    /// Decision for the OSC 8 target under the pointer; shown while hovering.
    hovered_osc8_url: Option<Osc8UrlDecision>,
    /// The last OSC 8 target denied on click; shown until dismissed.
    blocked_osc8_url: Option<Osc8UrlDenial>,
    #[cfg(target_os = "macos")]
    scrollbar_drag: Option<ScrollbarDrag>,
    #[cfg(target_os = "macos")]
    last_scrollbar: Option<GhosttyScrollbar>,
    #[cfg(target_os = "macos")]
    native_transition_underlay_visible: Cell<bool>,
    #[cfg(target_os = "macos")]
    native_transition_underlay_owner_id: u64,
    left_mouse_sequence: MouseButtonSequence<i32>,
    tui_copy_gesture: TuiCopyGesture,
    plain_link_generation: u64,
    right_mouse_sequence: MouseButtonSequence<i32>,
    /// Whether the most recent right-button press was consumed by libghostty.
    right_click_consumed: Rc<Cell<bool>>,
    /// In-memory `experimental.handoff` gate pushed in by the workspace, so
    /// the right-click menu matches the toolbar without re-reading config.
    handoff_menu_entry_enabled: Cell<bool>,
    ime_marked_text: Option<String>,
    terminal_find: Option<Entity<TerminalFind>>,
    pending_terminal_find: Option<PendingTerminalFind>,
    restore_terminal_focus: bool,
}

/// Register ghostty view key bindings. Call once at startup.
pub fn init(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("tab", ConsumeTab, Some("GhosttyTerminal")),
        KeyBinding::new("shift-tab", ConsumeTabPrev, Some("GhosttyTerminal")),
    ]);
}

impl GhosttyView {
    pub fn new(
        app: Arc<GhosttyApp>,
        cwd: Option<String>,
        restored_screen_text: Option<Vec<String>>,
        font_size: f32,
        cx: &mut Context<Self>,
    ) -> Self {
        Self {
            app,
            terminal: None,
            focus_handle: cx.focus_handle(),
            initial_cwd: cwd.clone(),
            initial_font_size: font_size,
            pinch_zoom: PinchZoom::default(),
            #[cfg(target_os = "macos")]
            host_view: None,
            #[cfg(target_os = "macos")]
            document_view: None,
            #[cfg(target_os = "macos")]
            nsview: None,
            #[cfg(target_os = "macos")]
            gpui_nsview: None,
            #[cfg(target_os = "macos")]
            native_underlay_view: None,
            #[cfg(target_os = "macos")]
            native_backing_color: None,
            #[cfg(target_os = "macos")]
            native_underlay_color: None,
            #[cfg(target_os = "macos")]
            pending_native_layout: false,
            #[cfg(target_os = "macos")]
            native_canvas_generation: 0,
            #[cfg(target_os = "macos")]
            last_native_scroll_generation: 0,
            #[cfg(target_os = "macos")]
            native_pane_clip: None,
            #[cfg(target_os = "macos")]
            native_pane_header_color: None,
            native_pane_chrome_alpha: None,
            #[cfg(target_os = "macos")]
            mouse_cursor: CursorStyle::IBeam,
            #[cfg(target_os = "macos")]
            pending_mouse_visible: Cell::new(None),
            initialized: false,
            last_bounds: None,
            scale_factor: 1.0,
            terminal_title: Default::default(),
            last_cwd: cwd,
            last_progress: None,
            pending_write: None,
            native_agent_state: None,
            restored_screen_text,
            native_view_visible: Cell::new(true),
            surface_focused: Cell::new(true),
            awaiting_first_layout_visibility: false,
            process_exit_emitted: false,
            next_surface_init_retry_at: None,
            #[cfg(target_os = "macos")]
            last_mouse_position: None,
            #[cfg(target_os = "macos")]
            last_forwarded_modifiers: Cell::new(Modifiers::default()),
            hovered_osc8_url: None,
            blocked_osc8_url: None,
            #[cfg(target_os = "macos")]
            scrollbar_drag: None,
            #[cfg(target_os = "macos")]
            last_scrollbar: None,
            #[cfg(target_os = "macos")]
            native_transition_underlay_visible: Cell::new(false),
            #[cfg(target_os = "macos")]
            native_transition_underlay_owner_id: NEXT_NATIVE_TRANSITION_OWNER_ID
                .fetch_add(1, Ordering::Relaxed),
            left_mouse_sequence: MouseButtonSequence::default(),
            tui_copy_gesture: TuiCopyGesture::default(),
            plain_link_generation: 0,
            right_mouse_sequence: MouseButtonSequence::default(),
            right_click_consumed: Rc::new(Cell::new(false)),
            handoff_menu_entry_enabled: Cell::new(false),
            ime_marked_text: None,
            terminal_find: None,
            pending_terminal_find: None,
            restore_terminal_focus: false,
        }
    }

    #[cfg(target_os = "macos")]
    fn scrollbar_metrics(&self) -> Option<(GhosttyScrollbar, f32, f32, f32)> {
        let terminal = self.terminal.as_ref()?;
        let scrollbar = terminal.scrollbar()?;
        if scrollbar.total <= scrollbar.len || scrollbar.len == 0 {
            return None;
        }

        let bounds = self.last_bounds?;
        let track_height = (bounds.size.height.as_f32() - SCROLLBAR_INSET_PX * 2.0).max(0.0);
        if track_height <= 0.0 {
            return None;
        }

        let thumb_height = ((scrollbar.len as f32 / scrollbar.total as f32) * track_height)
            .clamp(SCROLLBAR_MIN_THUMB_PX.min(track_height), track_height);
        let max_offset = scrollbar.total.saturating_sub(scrollbar.len).max(1);
        let travel = (track_height - thumb_height).max(0.0);
        let thumb_top = if travel == 0.0 {
            0.0
        } else {
            (scrollbar.offset.min(max_offset) as f32 / max_offset as f32) * travel
        };
        Some((scrollbar, track_height, thumb_height, thumb_top))
    }

    #[cfg(target_os = "macos")]
    fn scroll_to_row(&self, row: u64) {
        let Some(terminal) = self.terminal.as_ref() else {
            return;
        };
        let _ = terminal.perform_binding_action(&format!("scroll_to_row:{row}"));
        terminal.refresh();
    }

    #[cfg(target_os = "macos")]
    fn scroll_page(&self, upward: bool) {
        let Some(terminal) = self.terminal.as_ref() else {
            return;
        };
        let action = if upward {
            "scroll_page_up"
        } else {
            "scroll_page_down"
        };
        let _ = terminal.perform_binding_action(action);
        terminal.refresh();
    }

    #[cfg(target_os = "macos")]
    fn start_scrollbar_interaction(
        &mut self,
        position: Point<Pixels>,
        window: &mut Window,
    ) -> bool {
        let Some((_scrollbar, _, thumb_height, thumb_top)) = self.scrollbar_metrics() else {
            return false;
        };
        self.tui_copy_gesture.cancel();
        let (_, local_y) = self.view_local_pos(position);
        let track_y = (local_y as f32 - SCROLLBAR_INSET_PX).clamp(0.0, f32::MAX);
        if (thumb_top..=thumb_top + thumb_height).contains(&track_y) {
            self.scrollbar_drag = Some(ScrollbarDrag {
                grab_offset: track_y - thumb_top,
            });
        } else {
            self.scroll_page(track_y < thumb_top);
        }
        window.prevent_default();
        true
    }

    #[cfg(target_os = "macos")]
    fn drag_scrollbar(&mut self, position: Point<Pixels>) {
        let Some(drag) = self.scrollbar_drag else {
            return;
        };
        let Some((scrollbar, track_height, thumb_height, _)) = self.scrollbar_metrics() else {
            self.scrollbar_drag = None;
            return;
        };
        let (_, local_y) = self.view_local_pos(position);
        let travel = (track_height - thumb_height).max(0.0);
        if travel == 0.0 {
            return;
        }
        let thumb_top = (local_y as f32 - SCROLLBAR_INSET_PX - drag.grab_offset).clamp(0.0, travel);
        let max_offset = scrollbar.total.saturating_sub(scrollbar.len);
        let row = ((thumb_top / travel) * max_offset as f32).round() as u64;
        self.scroll_to_row(row.min(max_offset));
    }

    #[cfg(target_os = "macos")]
    fn render_terminal_scrollbar(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let (_scrollbar, _track_height, thumb_height, thumb_top) = self.scrollbar_metrics()?;
        let foreground = cx.theme().foreground;

        Some(
            div()
                .absolute()
                .top(px(SCROLLBAR_INSET_PX))
                .right(px(0.0))
                .bottom(px(SCROLLBAR_INSET_PX))
                .w(px(SCROLLBAR_HIT_WIDTH_PX))
                .on_mouse_down(
                    gpui::MouseButton::Left,
                    cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                        if this.start_scrollbar_interaction(event.position, window) {
                            window.focus(&this.focus_handle, cx);
                            cx.emit(GhosttyFocusChanged);
                            cx.stop_propagation();
                            cx.notify();
                        }
                    }),
                )
                .on_mouse_up_out(
                    gpui::MouseButton::Left,
                    cx.listener(|this, _event: &MouseUpEvent, _window, cx| {
                        if this.scrollbar_drag.take().is_some() {
                            cx.stop_propagation();
                            cx.notify();
                        }
                    }),
                )
                .child(
                    div()
                        .id("terminal-scrollbar-thumb")
                        .absolute()
                        .top(px(thumb_top))
                        .right(px((SCROLLBAR_HIT_WIDTH_PX - SCROLLBAR_THUMB_WIDTH_PX) / 2.0))
                        .w(px(SCROLLBAR_THUMB_WIDTH_PX))
                        .h(px(thumb_height))
                        .rounded(px(SCROLLBAR_THUMB_WIDTH_PX / 2.0))
                        .bg(foreground.opacity(0.2))
                        .hover(|style| style.bg(foreground.opacity(0.38))),
                )
                .into_any_element(),
        )
    }

    fn dismiss_blocked_osc8_url(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.blocked_osc8_url.take().is_none() {
            return false;
        }
        self.hovered_osc8_url = None;
        window.focus(&self.focus_handle, cx);
        cx.notify();
        true
    }

    fn render_osc8_link_preview(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if self.blocked_osc8_url.is_some() {
            return None;
        }
        let decision = self.hovered_osc8_url.as_ref()?;
        let theme = cx.theme();
        let bounds = self.last_bounds?;
        let align_right = self
            .last_mouse_position
            .is_some_and(|mouse| mouse.x < bounds.origin.x + bounds.size.width / 2.0);

        // The card may use the whole overlay width (pane minus the side
        // insets): the target is security-relevant text, so prefer showing it
        // in full over truncating it to a fraction of the pane.
        let inset = px(OSC8_CARD_INSET_PX);
        let max_width = (bounds.size.width - inset * 2.0).max(px(0.0));

        let mut overlay = div()
            .absolute()
            .left(inset)
            .right(inset)
            .bottom(inset)
            .flex();
        if align_right {
            overlay = overlay.justify_end();
        }

        Some(
            overlay
                .child(osc8_link_preview_card(decision, theme, max_width))
                .into_any_element(),
        )
    }

    fn render_blocked_osc8_url(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let denial = self.blocked_osc8_url.as_ref()?;
        let theme = cx.theme();
        let warning = theme.warning;
        let display: SharedString = denial.display.clone().into();
        let inset = px(OSC8_CARD_INSET_PX);

        Some(
            div()
                .absolute()
                .left(inset)
                .right(inset)
                .bottom(inset)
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
                        .bg(osc8_card_surface(theme, true))
                        .on_mouse_down(
                            gpui::MouseButton::Left,
                            cx.listener(|_this, _event, _window, cx| {
                                cx.stop_propagation();
                            }),
                        )
                        .on_mouse_down(
                            gpui::MouseButton::Right,
                            cx.listener(|_this, _event, _window, cx| {
                                cx.stop_propagation();
                            }),
                        )
                        .on_mouse_move(cx.listener(|_this, _event, _window, cx| {
                            cx.stop_propagation();
                        }))
                        .on_scroll_wheel(cx.listener(|_this, _event, _window, cx| {
                            cx.stop_propagation();
                        }))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(8.0))
                                .child(
                                    Icon::default()
                                        .path("phosphor/shield-warning-fill.svg")
                                        .small()
                                        .text_color(warning),
                                )
                                .child(
                                    div()
                                        .min_w_0()
                                        .flex_1()
                                        .text_size(px(11.0))
                                        .line_height(px(15.0))
                                        .text_color(theme.foreground.opacity(0.78))
                                        .child(denial.reason.message()),
                                )
                                .child(
                                    Button::new("dismiss-blocked-osc8-url")
                                        .icon(
                                            Icon::default()
                                                .path("phosphor/x.svg")
                                                .text_color(theme.muted_foreground),
                                        )
                                        .ghost()
                                        .xsmall()
                                        .tooltip("Dismiss")
                                        .on_click(cx.listener(|this, _event, window, cx| {
                                            cx.stop_propagation();
                                            this.dismiss_blocked_osc8_url(window, cx);
                                        })),
                                ),
                        )
                        .child(
                            div()
                                .min_w_0()
                                .flex()
                                .items_center()
                                .gap(px(6.0))
                                .px(px(8.0))
                                .py(px(6.0))
                                .rounded(px(6.0))
                                .bg(theme.foreground.opacity(0.06))
                                .child(
                                    div()
                                        .min_w_0()
                                        .flex_1()
                                        .truncate()
                                        .font_family(theme.mono_font_family.clone())
                                        .text_size(px(11.0))
                                        .text_color(theme.foreground.opacity(0.84))
                                        .child(display.clone()),
                                )
                                .child(
                                    // Keyed by the displayed text so the
                                    // "copied" state cannot carry over to a
                                    // different blocked target.
                                    Clipboard::new(display.clone())
                                        .value(display)
                                        .tooltip("Copy displayed target"),
                                ),
                        ),
                )
                .into_any_element(),
        )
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
        let terminal_focus = self.focus_handle.clone();
        let find = cx.new(|cx| TerminalFind::new(terminal, terminal_focus, needle, window, cx));
        let find_id = find.entity_id();
        cx.subscribe_in(
            &find,
            window,
            move |this, _, _: &TerminalFindDismissed, _window, cx| {
                if this
                    .terminal_find
                    .as_ref()
                    .is_some_and(|active| active.entity_id() == find_id)
                {
                    this.terminal_find = None;
                    cx.notify();
                }
            },
        )
        .detach();
        find.update(cx, |find, cx| find.focus(window, cx));
        self.terminal_find = Some(find);
        cx.notify();
    }

    fn flush_pending_terminal_find(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(pending) = self.pending_terminal_find.take() else {
            return;
        };

        self.show_terminal_find(pending.needle, window, cx);
        if let Some(find) = self.terminal_find.as_ref() {
            find.update(cx, |find, cx| {
                if let Some(total) = pending.total {
                    find.set_total(total, cx);
                }
                if let Some(selected) = pending.selected {
                    find.set_selected(selected, cx);
                }
            });
        }
    }

    pub fn drain_surface_state(
        &mut self,
        sync_native_scroll: bool,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(ref terminal) = self.terminal else {
            return false;
        };

        let started = perf_trace_enabled().then(Instant::now);
        let mut changed = false;

        // Snapshot callbacks together, then release the lock before GPUI events,
        // AppKit, or Ghostty calls. Idle tabs need no owned title/path copies.
        let update = SurfaceUpdate::take(
            &mut terminal.state().lock(),
            self.terminal_title.raw(),
            self.last_cwd.as_deref(),
            self.initial_cwd.as_deref(),
        );
        if update.bell {
            changed = true;
            cx.emit(GhosttyBell);
        }

        for event in update.events {
            changed = true;
            match event {
                GhosttySurfaceEvent::SplitRequest(direction) => {
                    cx.emit(GhosttySplitRequested(direction));
                }
                GhosttySurfaceEvent::OpenUrl(url) => {
                    use crate::terminal_file_link::{PlainLink, resolve_plain_link};
                    self.plain_link_generation = self.plain_link_generation.wrapping_add(1);
                    let generation = self.plain_link_generation;
                    let cwd = self.current_dir().map(std::path::PathBuf::from);
                    // File type checks may touch a slow filesystem. Keep them
                    // off the UI thread, capturing this terminal's CWD now.
                    cx.spawn(async move |this, cx| {
                        let target = cx
                            .background_executor()
                            .spawn(async move { resolve_plain_link(&url, cwd.as_deref()) })
                            .await;
                        let _ = this.update(cx, |this, cx| {
                            if this.plain_link_generation != generation {
                                return;
                            }
                            match target {
                                PlainLink::File(link) => cx.emit(link),
                                PlainLink::Url(url) => cx.open_url(&url),
                                PlainLink::Ignore => {}
                            }
                        });
                    })
                    .detach();
                }
                GhosttySurfaceEvent::OpenOsc8Url(url) => match evaluate_osc8_url(&url) {
                    Osc8UrlDecision::Allow(url) => cx.open_url(&url),
                    Osc8UrlDecision::Deny(denial) => self.blocked_osc8_url = Some(denial),
                },
                GhosttySurfaceEvent::Osc8LinkHoverChanged(url) => {
                    self.hovered_osc8_url = url.map(|url| evaluate_osc8_url(&url));
                }
                GhosttySurfaceEvent::PwdChanged(cwd) => {
                    self.last_cwd = Some(cwd.clone());
                    cx.emit(GhosttyCwdChanged(Some(cwd)));
                }
                GhosttySurfaceEvent::StartSearch(needle) => {
                    self.pending_terminal_find = Some(PendingTerminalFind {
                        needle,
                        ..PendingTerminalFind::default()
                    });
                }
                GhosttySurfaceEvent::EndSearch => {
                    let mut had_find = self.pending_terminal_find.take().is_some();
                    if let Some(find) = self.terminal_find.take() {
                        had_find = true;
                        find.update(cx, |find, _cx| find.mark_ended());
                    }
                    self.restore_terminal_focus |= had_find;
                }
                GhosttySurfaceEvent::SearchTotal(total) => {
                    if let Some(find) = self.terminal_find.as_ref() {
                        find.update(cx, |find, cx| find.set_total(total, cx));
                    } else if let Some(pending) = self.pending_terminal_find.as_mut() {
                        pending.total = Some(total);
                    }
                }
                GhosttySurfaceEvent::SearchSelected(selected) => {
                    if let Some(find) = self.terminal_find.as_ref() {
                        find.update(cx, |find, cx| find.set_selected(selected, cx));
                    } else if let Some(pending) = self.pending_terminal_find.as_mut() {
                        pending.selected = Some(selected);
                    }
                }
            }
        }

        {
            if let Some(shape) = update.shape {
                let cursor = ghostty_mouse_cursor(shape);
                changed |= self.mouse_cursor != cursor;
                self.mouse_cursor = cursor;
            }
            if let Some(visible) = update.visible {
                self.pending_mouse_visible.set(Some(visible));
                changed = true;
            }
            if update.scrollbar != self.last_scrollbar {
                self.last_scrollbar = update.scrollbar;
                changed = true;
            }
        }

        if !terminal.is_alive() && !self.process_exit_emitted {
            self.process_exit_emitted = true;
            changed = true;
            cx.emit(GhosttyProcessExited);
        }

        if let Some(title) = update.title
            && let Some(content_changed) = self.terminal_title.update(title)
        {
            changed = true;
            cx.emit(GhosttyTitleChanged { content_changed });
        }

        if let Some(cwd) = update.cwd
            && cwd != self.last_cwd
        {
            self.last_cwd = cwd.clone();
            changed = true;
            cx.emit(GhosttyCwdChanged(cwd));
        }

        if update.progress != self.last_progress {
            self.last_progress = update.progress;
            changed = true;
            cx.emit(GhosttyProgressChanged);
        }

        #[cfg(target_os = "macos")]
        {
            // A moved surface still belongs to its original Ghostty app.
            // The destination workspace's app generation cannot track it.
            let generation = self.app.wake_generation();
            if sync_native_scroll
                || (self.native_view_visible.get()
                    && generation != self.last_native_scroll_generation)
            {
                self.sync_native_scroll_view();
                self.last_native_scroll_generation = generation;
            }
        }

        if let Some(started) = started
            && changed
        {
            log::info!(
                target: "con::perf",
                "drain_surface_state changed=1 elapsed_ms={:.3}",
                started.elapsed().as_secs_f64() * 1000.0
            );
        }

        changed
    }

    fn handle_terminal_paste_payload(&self, payload: TerminalPastePayload) -> bool {
        let Some(terminal) = &self.terminal else {
            return false;
        };

        match payload {
            TerminalPastePayload::Text(text) if !text.is_empty() => {
                terminal.paste_text(&text);
                true
            }
            TerminalPastePayload::ForwardCtrlV => {
                terminal.send_key(ffi::ghostty_input_key_s {
                    action: ffi::ghostty_input_action_e::GHOSTTY_ACTION_PRESS,
                    mods: ffi::GHOSTTY_MODS_CTRL,
                    consumed_mods: 0,
                    keycode: 0x09, // kVK_ANSI_V
                    text: std::ptr::null(),
                    unshifted_codepoint: 'v' as u32,
                    composing: false,
                });
                true
            }
            TerminalPastePayload::Text(_) => false,
        }
    }

    fn send_tui_copy_key(terminal: &GhosttyTerminal) {
        terminal.send_key(ffi::ghostty_input_key_s {
            action: ffi::ghostty_input_action_e::GHOSTTY_ACTION_PRESS,
            mods: ffi::GHOSTTY_MODS_CTRL,
            consumed_mods: 0,
            keycode: 0x08, // kVK_ANSI_C
            text: std::ptr::null(),
            unshifted_codepoint: 'c' as u32,
            composing: false,
        });
    }

    fn paste_from_clipboard(&self, cx: &mut Context<Self>) -> bool {
        let Some(payload) = cx
            .read_from_clipboard()
            .and_then(|item| payload_from_clipboard(&item))
        else {
            return false;
        };

        self.handle_terminal_paste_payload(payload)
    }

    pub fn pump_deferred_work(&mut self, cx: &mut Context<Self>) -> bool {
        let now = Instant::now();
        let mut changed = false;

        if !self.initialized
            && self
                .next_surface_init_retry_at
                .is_some_and(|deadline| now >= deadline)
        {
            self.next_surface_init_retry_at = None;
            changed = true;
            cx.notify();
        }

        changed
    }

    pub fn terminal(&self) -> Option<&Arc<GhosttyTerminal>> {
        self.terminal.as_ref()
    }

    /// Queue data to write to the PTY. If the terminal is already initialized,
    /// writes immediately. Otherwise, buffers until `ensure_initialized()` runs.
    pub fn write_or_queue(&mut self, data: &[u8]) {
        if !data.is_empty() {
            self.restored_screen_text = None;
        }
        if let Some(ref terminal) = self.terminal {
            terminal.write_to_pty(data);
        } else {
            self.pending_write
                .get_or_insert_with(Vec::new)
                .extend_from_slice(data);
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
        self.terminal.is_some()
    }

    fn show_layout_fallback(&self) -> bool {
        self.terminal.is_none() || self.awaiting_first_layout_visibility
    }

    #[allow(dead_code)]
    pub fn selection_text(&self) -> Option<String> {
        self.terminal.as_ref().and_then(|t| t.selection_text())
    }

    pub fn release_mouse_selection(&mut self, cx: &mut Context<Self>) {
        let Some(position) = self.last_mouse_position else {
            return;
        };
        if self.release_left_mouse_sequence(position, None, cx) {
            self.drain_surface_state(true, cx);
            cx.notify();
        }
    }

    #[cfg(target_os = "macos")]
    fn detach_host_view(&mut self) {
        self.set_mouse_hidden_by_typing(false);
        self.pending_mouse_visible.set(None);
        self.mouse_cursor = CursorStyle::IBeam;
        if let Some(underlay_view) = self.native_underlay_view {
            Self::set_transition_underlay_owner_visible(
                underlay_view,
                self.native_transition_underlay_owner_id,
                false,
            );
        }
        self.native_underlay_view = None;
        if let Some(nsview) = self.nsview {
            unsafe {
                con_ghostty_surface_remove_backing_observer(nsview as *mut c_void);
            }
        }
        if let Some(host_view) = self.host_view.take() {
            unsafe {
                con_terminal_pane_remove_header(host_view.cast());
                let superview: id = msg_send![host_view, superview];
                if !superview.is_null() {
                    let _: () = msg_send![host_view, removeFromSuperview];
                    // Restore first responder to the GPUI Metal view (GPUIView) so
                    // keyboard events reach GPUI after the Ghostty NSView is gone.
                    if let Some(gpui_view) = self.gpui_nsview {
                        let window: id = msg_send![superview, window];
                        if !window.is_null() {
                            let _: () = msg_send![window, makeFirstResponder: gpui_view];
                        }
                    }
                }
            }
        }
        self.document_view = None;
        self.nsview = None;
        self.native_backing_color = None;
        self.native_underlay_color = None;
        self.pending_native_layout = false;
    }

    #[cfg(not(target_os = "macos"))]
    fn detach_host_view(&mut self) {}

    #[cfg(target_os = "macos")]
    fn transition_underlay_for_parent(parent_nsview: id) -> id {
        unsafe {
            let key = &NATIVE_TRANSITION_UNDERLAY_ASSOCIATION_KEY as *const u8 as *const c_void;
            let existing = objc_getAssociatedObject(parent_nsview, key);
            if !existing.is_null() {
                return existing;
            }

            let frame: NSRect = msg_send![parent_nsview, bounds];
            let underlay: id = msg_send![class!(NSView), alloc];
            let underlay: id = msg_send![underlay, initWithFrame:frame];
            let _: () = msg_send![underlay, setWantsLayer:YES];
            let _: () = msg_send![
                underlay,
                setAutoresizingMask:NS_VIEW_WIDTH_SIZABLE | NS_VIEW_HEIGHT_SIZABLE
            ];
            let _: () = msg_send![underlay, setHidden:YES];
            let _: () = msg_send![
                parent_nsview,
                addSubview: underlay
                positioned: NSWindowOrderingMode::NSWindowBelow
                relativeTo: nil
            ];
            objc_setAssociatedObject(
                parent_nsview,
                key,
                underlay,
                OBJC_ASSOCIATION_RETAIN_NONATOMIC,
            );
            underlay
        }
    }

    #[cfg(target_os = "macos")]
    fn transition_underlay_owners_for_parent(parent_nsview: id) -> id {
        unsafe {
            let key =
                &NATIVE_TRANSITION_UNDERLAY_OWNERS_ASSOCIATION_KEY as *const u8 as *const c_void;
            let existing = objc_getAssociatedObject(parent_nsview, key);
            if !existing.is_null() {
                return existing;
            }

            let owners: id = msg_send![class!(NSMutableSet), set];
            objc_setAssociatedObject(
                parent_nsview,
                key,
                owners,
                OBJC_ASSOCIATION_RETAIN_NONATOMIC,
            );
            owners
        }
    }

    #[cfg(target_os = "macos")]
    fn set_transition_underlay_owner_visible(underlay_view: id, owner_id: u64, visible: bool) {
        if underlay_view.is_null() {
            return;
        }

        unsafe {
            let parent_nsview: id = msg_send![underlay_view, superview];
            if parent_nsview.is_null() {
                return;
            }

            let owners = Self::transition_underlay_owners_for_parent(parent_nsview);
            let owner: id = msg_send![class!(NSNumber), numberWithUnsignedLongLong:owner_id];
            if visible {
                let _: () = msg_send![owners, addObject:owner];
            } else {
                let _: () = msg_send![owners, removeObject:owner];
            }

            let owner_count: usize = msg_send![owners, count];
            let hidden = if owner_count == 0 { YES } else { NO };
            let _: () = msg_send![underlay_view, setHidden:hidden];
            if hidden == NO {
                let _: () = msg_send![underlay_view, setNeedsDisplay:YES];
            }
        }
    }

    pub fn shutdown_surface(&mut self, _window: Option<&mut Window>, cx: &mut App) {
        self.finish_active_mouse_sequences();
        self.tui_copy_gesture.cancel();
        self.native_view_visible.set(false);

        if let Some(find) = self.terminal_find.take() {
            find.update(cx, |find, _cx| find.end());
        }
        self.pending_terminal_find = None;
        self.restore_terminal_focus = false;

        if let Some(ref terminal) = self.terminal {
            terminal.set_focus(false);
            terminal.set_visible(false);
        }

        self.detach_host_view();
        self.terminal = None;
        self.initialized = false;
        self.awaiting_first_layout_visibility = false;
        self.last_bounds = None;
        self.terminal_title = Default::default();
        self.last_progress = None;
        self.pending_write = None;
        self.restored_screen_text = None;
        self.next_surface_init_retry_at = None;
        #[cfg(target_os = "macos")]
        {
            self.last_mouse_position = None;
            self.pending_native_layout = false;
            self.native_transition_underlay_visible.set(false);
        }
        self.ime_marked_text = None;
    }

    pub fn set_surface_focus_state(&mut self, focused: bool) {
        if !focused {
            self.finish_active_mouse_sequences();
            self.tui_copy_gesture.cancel();
            #[cfg(target_os = "macos")]
            {
                self.set_mouse_hidden_by_typing(false);
                self.pending_mouse_visible.set(None);
            }
        }
        let changed = self.surface_focused.replace(focused) != focused;
        if !changed {
            return;
        }

        if let Some(ref terminal) = self.terminal {
            terminal.set_focus(focused);
            terminal.refresh();
        }
    }

    #[cfg(target_os = "macos")]
    fn ensure_initialized(
        &mut self,
        bounds: Bounds<Pixels>,
        window: &mut Window,
        _cx: &mut Context<Self>,
    ) {
        if self.initialized {
            return;
        }
        if self
            .next_surface_init_retry_at
            .is_some_and(|deadline| Instant::now() < deadline)
        {
            return;
        }

        self.scale_factor = window.scale_factor().max(f32::EPSILON);

        let raw_handle: raw_window_handle::WindowHandle<'_> =
            match HasWindowHandle::window_handle(window) {
                Ok(handle) => handle,
                Err(_) => return,
            };

        let gpui_nsview = match raw_handle.as_raw() {
            raw_window_handle::RawWindowHandle::AppKit(handle) => handle.ns_view.as_ptr() as id,
            _ => return,
        };

        // Cache the GPUI Metal view so detach_host_view can restore first responder to it.
        self.gpui_nsview = Some(gpui_nsview);

        let parent_nsview: id = unsafe {
            let superview: id = msg_send![gpui_nsview, superview];
            if superview.is_null() {
                gpui_nsview
            } else {
                superview
            }
        };

        // Create with a zero-origin frame — update_frame() will set the
        // correct flipped position immediately after initialization.
        let (host_view, document_view, nsview, underlay_view): (id, id, id, id) = unsafe {
            let frame = NSRect::new(
                cocoa::foundation::NSPoint::new(0.0, 0.0),
                cocoa::foundation::NSSize::new(
                    f64::from(bounds.size.width),
                    f64::from(bounds.size.height),
                ),
            );
            let host: id = msg_send![class!(NSScrollView), alloc];
            let host: id = msg_send![host, initWithFrame:frame];
            let _: () = msg_send![host, setDrawsBackground:NO];
            let _: () = msg_send![host, setHasVerticalScroller:NO];
            let _: () = msg_send![host, setHasHorizontalScroller:NO];
            let _: () = msg_send![host, setAutohidesScrollers:NO];
            let _: () = msg_send![host, setUsesPredominantAxisScrolling:YES];
            // GPUI owns pane geometry. The host must not follow the entire
            // window's autoresizing before or after Con commits a pane layout.
            let _: () = msg_send![host, setAutoresizingMask:0usize];
            let _: () = msg_send![host, setAutoresizesSubviews:YES];
            let _: () = msg_send![
                host,
                setLayerContentsRedrawPolicy:NS_VIEW_LAYER_CONTENTS_REDRAW_DURING_VIEW_RESIZE
            ];
            let content_view: id = msg_send![host, contentView];
            let _: () = msg_send![content_view, setClipsToBounds:YES];
            let _: () = msg_send![host, setHidden:YES];
            let _: () = msg_send![
                parent_nsview,
                addSubview: host
                positioned: NSWindowOrderingMode::NSWindowBelow
                relativeTo: gpui_nsview
            ];

            let underlay = Self::transition_underlay_for_parent(parent_nsview);

            let document: id = msg_send![class!(NSView), alloc];
            let document: id = msg_send![document, initWithFrame:frame];
            let _: () = msg_send![host, setDocumentView:document];

            let surface: id = msg_send![class!(NSView), alloc];
            let surface: id = msg_send![surface, initWithFrame:frame];
            let _: () = msg_send![surface, setWantsLayer:YES];
            let _: () = msg_send![
                surface,
                setAutoresizingMask:0usize
            ];
            let _: () = msg_send![
                surface,
                setLayerContentsRedrawPolicy:NS_VIEW_LAYER_CONTENTS_REDRAW_DURING_VIEW_RESIZE
            ];
            let _: () = msg_send![document, addSubview:surface];
            (host, document, surface, underlay)
        };

        let scale =
            Self::view_backing_scale(nsview, f64::from(window.scale_factor().max(f32::EPSILON)));
        self.scale_factor = scale as f32;
        let environment = crate::native_agent::launch_environment(self.native_agent_state.as_ref());
        match self.app.new_surface_with_env(
            nsview as *mut c_void,
            scale,
            self.initial_cwd.as_deref(),
            self.restored_screen_text.as_deref(),
            Some(self.initial_font_size),
            &environment,
        ) {
            Ok(terminal) => {
                terminal.set_focus(self.surface_focused.get());
                let terminal = Arc::new(terminal);
                self.terminal = Some(terminal.clone());
                self.last_forwarded_modifiers.set(Modifiers::default());
                self.restored_screen_text = None;
                self.host_view = Some(host_view);
                self.document_view = Some(document_view);
                self.nsview = Some(nsview);
                self.native_underlay_view = Some(underlay_view);
                self.initialized = true;
                self.next_surface_init_retry_at = None;
                unsafe {
                    con_ghostty_surface_install_backing_observer(
                        nsview as *mut c_void,
                        terminal.raw_surface() as *mut c_void,
                    );
                }
                self.sync_native_backing_background();
                self.apply_transition_underlay_visibility();
                self.sync_window_background_blur();
                let backing = self.sync_native_backing_properties(bounds, window);
                // Force update_frame() to position the newly-created host.
                // If a previous layout recorded the same bounds while the
                // surface was still pending, an early-return here leaves the
                // NSView at its bootstrap origin until a manual divider resize.
                self.last_bounds = None;
                let size = terminal.size();
                log::info!(
                    "Ghostty surface created: {}x{} px, scale {}",
                    backing.map_or(size.width_px, |backing| backing.width_px),
                    backing.map_or(size.height_px, |backing| backing.height_px),
                    self.scale_factor
                );
                self.sync_native_scroll_view();

                // Flush any data queued before the surface existed.
                if let Some(data) = self.pending_write.take() {
                    self.terminal.as_ref().unwrap().write_to_pty(&data);
                }
            }
            Err(e) => {
                log::error!("Failed to create ghostty surface: {}", e);
                // Discard queued writes — no PTY exists.
                self.pending_write = None;
                self.initialized = false;
                self.next_surface_init_retry_at = Some(Instant::now() + Duration::from_millis(250));
                self.host_view = Some(host_view);
                self.document_view = Some(document_view);
                self.nsview = Some(nsview);
                self.native_underlay_view = Some(underlay_view);
                self.detach_host_view();
            }
        }
    }

    #[cfg(target_os = "macos")]
    fn native_backing_rgba(&self) -> Option<(u8, u8, u8, u8)> {
        let rgb = self.app.background_rgb()?;
        let alpha = if Self::needs_legacy_native_layer_geometry_sync() {
            // macOS 12 and older intentionally disable terminal glass. Keep
            // the AppKit backing opaque there so a temporarily desynced
            // layer never exposes the desktop behind the pane.
            255
        } else {
            // Modern macOS gets opacity/blur from Ghostty's own renderer and
            // NSWindow background blur. Painting the same translucent terminal
            // background behind the Metal surface double-composites it and
            // makes the configured glass effectively opaque.
            0
        };
        Some((rgb[0], rgb[1], rgb[2], alpha))
    }

    #[cfg(target_os = "macos")]
    fn native_underlay_rgba(&self) -> Option<(u8, u8, u8, u8)> {
        let rgb = self.app.background_rgb()?;
        Some((rgb[0], rgb[1], rgb[2], 255))
    }

    #[cfg(target_os = "macos")]
    fn apply_native_backing_color(view: id, rgba: (u8, u8, u8, u8)) {
        if view.is_null() {
            return;
        }

        unsafe {
            let _: () = msg_send![view, setWantsLayer:YES];
            let layer: id = msg_send![view, layer];
            if layer.is_null() {
                return;
            }

            let color: id = msg_send![
                class!(NSColor),
                colorWithSRGBRed:f64::from(rgba.0) / 255.0
                green:f64::from(rgba.1) / 255.0
                blue:f64::from(rgba.2) / 255.0
                alpha:f64::from(rgba.3) / 255.0
            ];
            let cg_color: id = msg_send![color, CGColor];
            let _: () = msg_send![layer, setBackgroundColor:cg_color];
        }
    }

    #[cfg(target_os = "macos")]
    fn sync_native_layer_geometry(view: id, contents_scale: f32) {
        if view.is_null() {
            return;
        }
        if !Self::needs_legacy_native_layer_geometry_sync() {
            return;
        }

        unsafe {
            let layer: id = msg_send![view, layer];
            if layer.is_null() {
                return;
            }

            // Ghostty turns the surface NSView into a layer-hosting view by
            // assigning its IOSurface CALayer directly. On older AppKit
            // compositors (Monterey), layer-hosting views can fail to keep
            // their hosted layer bounds in lockstep with command-driven
            // frame mutations, leaving only our opaque backing color visible.
            let bounds: NSRect = msg_send![view, bounds];
            let _: () = msg_send![layer, setFrame:bounds];
            let _: () = msg_send![layer, setBounds:bounds];
            let _: () = msg_send![layer, setContentsScale:f64::from(contents_scale)];
            let _: () = msg_send![layer, setNeedsDisplay];
        }
    }

    #[cfg(target_os = "macos")]
    fn needs_legacy_native_layer_geometry_sync() -> bool {
        static NEEDS_SYNC: OnceLock<bool> = OnceLock::new();
        *NEEDS_SYNC.get_or_init(|| unsafe {
            #[repr(C)]
            struct NSOperatingSystemVersion {
                major_version: isize,
                minor_version: isize,
                patch_version: isize,
            }

            let process_info: id = msg_send![class!(NSProcessInfo), processInfo];
            if process_info.is_null() {
                return false;
            }

            let version: NSOperatingSystemVersion = msg_send![process_info, operatingSystemVersion];
            version.major_version <= 12
        })
    }

    #[cfg(target_os = "macos")]
    fn sync_native_backing_background(&mut self) {
        let Some(rgba) = self.native_backing_rgba() else {
            return;
        };
        let has_native_views =
            self.host_view.is_some() || self.document_view.is_some() || self.nsview.is_some();
        if has_native_views && self.native_backing_color == Some(rgba) {
            return;
        }

        if let Some(host_view) = self.host_view {
            Self::apply_native_backing_color(host_view, rgba);
            unsafe {
                let content_view: id = msg_send![host_view, contentView];
                Self::apply_native_backing_color(content_view, rgba);
            }
        }
        if let Some(document_view) = self.document_view {
            Self::apply_native_backing_color(document_view, rgba);
        }
        if let Some(nsview) = self.nsview {
            Self::apply_native_backing_color(nsview, rgba);
            Self::sync_native_layer_geometry(nsview, self.scale_factor);
        }
        if let Some(underlay_view) = self.native_underlay_view
            && let Some(underlay_rgba) = self.native_underlay_rgba()
            && self.native_underlay_color != Some(underlay_rgba)
        {
            Self::apply_native_backing_color(underlay_view, underlay_rgba);
            self.native_underlay_color = Some(underlay_rgba);
        }
        if has_native_views {
            self.native_backing_color = Some(rgba);
        }
    }

    #[cfg(target_os = "macos")]
    pub fn set_transition_underlay_visible(&self, visible: bool) {
        self.native_transition_underlay_visible.set(visible);
        self.apply_transition_underlay_visibility();
    }

    #[cfg(target_os = "macos")]
    fn apply_transition_underlay_visibility(&self) {
        if let Some(underlay_view) = self.native_underlay_view {
            Self::set_transition_underlay_owner_visible(
                underlay_view,
                self.native_transition_underlay_owner_id,
                self.native_transition_underlay_visible.get(),
            );
        }
    }

    #[cfg(target_os = "macos")]
    pub fn mark_native_layout_pending(&mut self, cx: &mut Context<Self>) {
        self.pending_native_layout = true;
        cx.notify();
    }

    /// Hidden native resume may bootstrap from a previously confirmed terminal
    /// size. It remains hidden until the real canvas commits current geometry.
    /// Ordinary terminal creation keeps requiring authoritative layout bounds.
    #[cfg(target_os = "macos")]
    pub(crate) fn ensure_native_resume_terminal(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.last_bounds.is_some() || self.initialized {
            self.ensure_initialized_for_control(window, cx);
            return;
        }
        let saved_size = self.native_agent_state.as_ref().and_then(|state| {
            state
                .borrow()
                .reference
                .as_ref()
                .and_then(|r| r.viewport_pixels)
        });
        let Some([width, height]) = saved_size else {
            return;
        };
        let scale = window.scale_factor().max(f32::EPSILON);
        self.native_view_visible.set(false);
        self.awaiting_first_layout_visibility = true;
        self.restored_screen_text = None;
        let bounds = Bounds::new(
            point(px(0.0), px(0.0)),
            size(px(width as f32 / scale), px(height as f32 / scale)),
        );
        self.prepare_unpresented_surface(bounds, window, cx);
    }

    /// Start the PTY from a known viewport size while desktop painting is
    /// suspended. Only the canvas can commit its on-screen position.
    #[cfg(target_os = "macos")]
    pub(crate) fn prepare_unpresented_surface(
        &mut self,
        bounds: Bounds<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.initialized {
            return;
        }
        self.awaiting_first_layout_visibility = true;
        self.ensure_initialized(bounds, window, cx);
        self.last_bounds = None;
        self.awaiting_first_layout_visibility = true;
        self.apply_native_visibility();
    }

    #[cfg(target_os = "macos")]
    pub fn ensure_initialized_for_control(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let showed_layout_fallback = self.show_layout_fallback();
        let Some(bounds) = self.last_bounds else {
            // Never create a native NSView from estimated bounds. Nested split
            // and zoom transitions move panes between flex subtrees; a bootstrap
            // frame can survive long enough to paint in the wrong pane until a
            // manual divider resize corrects it. The GPUI fallback matte covers
            // this pane until the canvas supplies authoritative layout bounds.
            self.awaiting_first_layout_visibility = true;
            cx.notify();
            return;
        };

        self.ensure_initialized(bounds, window, cx);
        self.update_frame(bounds, window);
        if showed_layout_fallback != self.show_layout_fallback() {
            cx.notify();
        }
    }

    #[cfg(target_os = "macos")]
    pub fn sync_surface_layout_for_host(
        &mut self,
        bounds: Bounds<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let bounds = crate::terminal_geometry::snap_terminal_bounds(bounds, window.scale_factor());
        let showed_layout_fallback = self.show_layout_fallback();
        self.ensure_initialized(bounds, window, cx);
        self.update_frame(bounds, window);
        if showed_layout_fallback != self.show_layout_fallback() {
            cx.notify();
        }
    }

    #[cfg(target_os = "macos")]
    fn view_backing_scale(view: id, fallback_scale: f64) -> f64 {
        if view.is_null() {
            return fallback_scale.max(f64::EPSILON);
        }

        unsafe {
            let unit = cocoa::foundation::NSSize::new(1.0, 1.0);
            let backing: cocoa::foundation::NSSize = msg_send![view, convertSizeToBacking:unit];
            if backing.height.is_finite() && backing.height > 0.0 {
                backing.height
            } else if backing.width.is_finite() && backing.width > 0.0 {
                backing.width
            } else {
                fallback_scale.max(f64::EPSILON)
            }
        }
    }

    #[cfg(target_os = "macos")]
    fn cached_scale_matches_native(&self, window: &Window) -> bool {
        let Some(nsview) = self.nsview else {
            return true;
        };
        let fallback_scale = f64::from(window.scale_factor().max(f32::EPSILON));
        let native_scale = Self::view_backing_scale(nsview, fallback_scale);
        (f64::from(self.scale_factor) - native_scale).abs() <= 0.001
    }

    #[cfg(target_os = "macos")]
    fn sync_native_backing_properties(
        &mut self,
        bounds: Bounds<Pixels>,
        window: &Window,
    ) -> Option<NativeBackingSync> {
        let Some(nsview) = self.nsview else {
            self.scale_factor = window.scale_factor().max(f32::EPSILON);
            return None;
        };
        let Some(terminal) = self.terminal.clone() else {
            self.scale_factor = Self::view_backing_scale(
                nsview,
                f64::from(window.scale_factor().max(f32::EPSILON)),
            ) as f32;
            return None;
        };

        let before_size = terminal.size();
        let previous_scale = self.scale_factor;
        let mut scale_x = 0.0;
        let mut scale_y = 0.0;
        let mut width_px = 0;
        let mut height_px = 0;
        let fallback_scale =
            Self::view_backing_scale(nsview, f64::from(window.scale_factor().max(f32::EPSILON)));

        let ok = unsafe {
            con_ghostty_surface_install_backing_observer(
                nsview as *mut c_void,
                terminal.raw_surface() as *mut c_void,
            );
            con_ghostty_surface_sync_backing(
                nsview as *mut c_void,
                terminal.raw_surface() as *mut c_void,
                f64::from(bounds.size.width.as_f32().max(1.0)),
                f64::from(bounds.size.height.as_f32().max(1.0)),
                fallback_scale,
                &mut scale_x,
                &mut scale_y,
                &mut width_px,
                &mut height_px,
            )
        };
        if !ok {
            return None;
        }

        self.scale_factor = scale_y.max(f64::EPSILON) as f32;

        let scale_changed = (previous_scale - self.scale_factor).abs() > 0.001;
        let size_changed = before_size.width_px != width_px || before_size.height_px != height_px;
        let result = NativeBackingSync {
            width_px,
            height_px,
        };

        // Do not force a draw from this pre-frame sync path. Ghostty's Metal
        // renderer reads the hosted CALayer bounds at draw time; during live
        // resize those bounds are only final after `sync_native_scroll_view()`
        // commits the AppKit host/document/surface frames below.

        if perf_trace_enabled() && (scale_changed || size_changed) {
            let after_size = terminal.size();
            log::info!(
                target: "con::perf",
                "native backing sync scale={:.3}x{:.3}->{:.3}x{:.3} old_px={}x{} old_grid={}x{} new_px={}x{} new_grid={}x{} logical_pt={:.1}x{:.1}",
                f64::from(previous_scale),
                f64::from(previous_scale),
                scale_x,
                scale_y,
                before_size.width_px,
                before_size.height_px,
                before_size.columns,
                before_size.rows,
                after_size.width_px,
                after_size.height_px,
                after_size.columns,
                after_size.rows,
                bounds.size.width.as_f32(),
                bounds.size.height.as_f32()
            );
        }

        Some(result)
    }

    #[cfg(target_os = "macos")]
    pub(crate) fn set_pane_clip(&mut self, bounds: Bounds<Pixels>, radius: f32, window: &Window) {
        let bounds = crate::terminal_geometry::snap_terminal_bounds(bounds, window.scale_factor());
        self.native_pane_clip = Some((bounds, radius));
        self.apply_pane_clip(window);
    }

    #[cfg(target_os = "macos")]
    pub(crate) fn set_pane_header_color(&mut self, color: Hsla) {
        self.native_pane_header_color = Some(color);
    }

    pub(crate) fn set_pane_chrome_alpha(&mut self, alpha: f32) {
        self.native_pane_chrome_alpha = Some(alpha);
    }

    #[cfg(all(test, target_os = "macos"))]
    pub(crate) fn pane_clip_for_test(&self) -> Option<(Bounds<Pixels>, f32)> {
        self.native_pane_clip
    }

    #[cfg(target_os = "macos")]
    fn apply_pane_clip(&self, window: &Window) {
        let Some((bounds, radius)) = self.native_pane_clip else {
            return;
        };
        // The transition underlay is shared by the entire window. Only the
        // individual terminal host belongs to this pane.
        if let Some(view) = self.host_view {
            let radii = crate::workspace::frame::window_concentric_corners(bounds, radius, window);
            let mut changed = unsafe {
                con_terminal_pane_set_clip_corners(
                    view as *mut c_void,
                    f64::from(bounds.left()),
                    f64::from(bounds.top()),
                    f64::from(bounds.size.width),
                    f64::from(bounds.size.height),
                    // A translucent exterior fill cannot erase native pixels.
                    // Exclude terminal content outside the card before blending.
                    f64::from(radii.top_left),
                    f64::from(radii.top_right),
                    f64::from(radii.bottom_right),
                    f64::from(radii.bottom_left),
                )
            };
            if let Some(alpha) = self.native_pane_chrome_alpha {
                match crate::workspace::frame::native_corner_coverage(
                    bounds,
                    radii,
                    window.scale_factor(),
                    alpha,
                ) {
                    Ok(coverage) => {
                        let tiles = coverage
                            .iter()
                            .map(|tile| NativeCornerTile {
                                x: tile.bounds.left().into(),
                                y: tile.bounds.top().into(),
                                width: tile.bounds.size.width.into(),
                                height: tile.bounds.size.height.into(),
                                side: tile.side,
                                bytes: tile.rgba.as_ptr(),
                            })
                            .collect::<Vec<_>>();
                        changed |= unsafe {
                            con_terminal_pane_set_coverage(view.cast(), tiles.as_ptr(), tiles.len())
                        };
                    }
                    Err(error) => {
                        log::error!("failed to prepare shared pane coverage: {error}");
                        changed |= unsafe {
                            con_terminal_pane_set_coverage(view.cast(), std::ptr::null(), 0)
                        };
                    }
                }
            }
            if changed {
                window.request_native_surface_presentation_sync();
                unsafe {
                    con_terminal_canvas_apply_clip(view as *mut c_void);
                }
            }
            if let Some(color) = self.native_pane_header_color {
                // Use the final terminal viewport, not the host's seam overdraw.
                // update_frame calls this again after committing child geometry.
                let height = self.last_bounds.map_or(px(0.0), |terminal| {
                    (terminal.top() - bounds.top())
                        .max(px(0.0))
                        .min(bounds.size.height)
                });
                let color: gpui::Rgba = color.into();
                if unsafe {
                    con_terminal_pane_set_header(
                        view.cast(),
                        f64::from(bounds.left()),
                        f64::from(bounds.top()),
                        f64::from(bounds.size.width),
                        f64::from(height),
                        f64::from(radii.top_left),
                        f64::from(radii.top_right),
                        f64::from(color.r),
                        f64::from(color.g),
                        f64::from(color.b),
                        f64::from(color.a),
                    )
                } {
                    window.request_native_surface_presentation_sync();
                }
            }
        }
    }

    #[cfg(target_os = "macos")]
    fn update_frame(&mut self, bounds: Bounds<Pixels>, window: &Window) {
        let bounds = crate::terminal_geometry::snap_terminal_bounds(bounds, window.scale_factor());
        let canvas_generation = self.host_view.map_or(0, |host| unsafe {
            con_terminal_canvas_generation(host as *mut c_void)
        });
        // `last_bounds` is Con's layout cache, not Ghostty's protocol state.
        // Pane-local surfaces can be hidden, focused, and resized without
        // repainting every sibling; always verify the embedded surface still
        // reports the pixel size that maps to these bounds before skipping.
        if self.last_bounds.as_ref() == Some(&bounds)
            && !self.awaiting_first_layout_visibility
            && !self.pending_native_layout
            && self.native_canvas_generation == canvas_generation
            && Self::native_host_matches_bounds(self.host_view, bounds)
            && self.terminal_matches_bounds(bounds)
            && self.cached_scale_matches_native(window)
        {
            return;
        }
        let started = perf_trace_enabled().then(Instant::now);
        self.last_bounds = Some(bounds);
        self.native_canvas_generation = canvas_generation;
        window.request_native_surface_presentation_sync();
        self.sync_native_backing_background();

        // Keep libghostty's framebuffer/PTY metadata ahead of every AppKit
        // frame commit, but do not draw yet. Ghostty's Metal renderer uses the
        // current IOSurface CALayer bounds at draw time, so the synchronous
        // draw must happen after the host/document/surface frames are final.
        self.sync_native_backing_properties(bounds, window);

        if let Some(host_view) = self.host_view {
            unsafe {
                let superview: id = msg_send![host_view, superview];
                let super_frame: NSRect = msg_send![superview, bounds];
                if let Some(underlay_view) = self.native_underlay_view {
                    let super_bounds: NSRect = msg_send![superview, bounds];
                    let _: () = msg_send![underlay_view, setFrame:super_bounds];
                }
                let overdraw = NATIVE_SEAM_OVERDRAW_PT;
                let flipped_y = super_frame.size.height
                    - f64::from(bounds.origin.y)
                    - f64::from(bounds.size.height)
                    - overdraw;

                let frame = NSRect::new(
                    cocoa::foundation::NSPoint::new(
                        f64::from(bounds.origin.x) - overdraw,
                        flipped_y,
                    ),
                    cocoa::foundation::NSSize::new(
                        f64::from(bounds.size.width) + overdraw * 2.0,
                        f64::from(bounds.size.height) + overdraw * 2.0,
                    ),
                );
                let _: () = msg_send![host_view, setFrame:frame];
            }
        }

        self.sync_native_scroll_view();
        self.apply_pane_clip(window);
        if let Some(host) = self.host_view {
            unsafe { con_terminal_canvas_apply_clip(host as *mut c_void) };
        }
        if let Some(underlay) = self.native_underlay_view {
            unsafe { con_terminal_canvas_apply_clip(underlay as *mut c_void) };
        }

        if let Some(started) = started {
            let in_live_resize = if let Some(host_view) = self.host_view {
                unsafe {
                    let nswindow: id = msg_send![host_view, window];
                    if nswindow.is_null() {
                        false
                    } else {
                        let live: cocoa::base::BOOL = msg_send![nswindow, inLiveResize];
                        live == YES
                    }
                }
            } else {
                false
            };
            log::info!(
                target: "con::perf",
                "update_frame logical_pt={:.1}x{:.1} in_live_resize={} elapsed_ms={:.3}",
                bounds.size.width.as_f32(),
                bounds.size.height.as_f32(),
                in_live_resize,
                started.elapsed().as_secs_f64() * 1000.0
            );
        }

        if self.awaiting_first_layout_visibility {
            self.awaiting_first_layout_visibility = false;
        }
        self.pending_native_layout = false;
        self.apply_native_visibility();
    }

    #[cfg(target_os = "macos")]
    fn native_host_matches_bounds(host: Option<id>, bounds: Bounds<Pixels>) -> bool {
        let Some(host) = host else {
            return false;
        };
        unsafe {
            let parent: id = msg_send![host, superview];
            if parent.is_null() {
                return false;
            }
            let parent_bounds: NSRect = msg_send![parent, bounds];
            let actual: NSRect = msg_send![host, frame];
            let overdraw = NATIVE_SEAM_OVERDRAW_PT;
            let expected = (
                f64::from(bounds.left()) - overdraw,
                parent_bounds.size.height - f64::from(bounds.bottom()) - overdraw,
                f64::from(bounds.size.width) + 2.0 * overdraw,
                f64::from(bounds.size.height) + 2.0 * overdraw,
            );
            (actual.origin.x - expected.0).abs() < 0.01
                && (actual.origin.y - expected.1).abs() < 0.01
                && (actual.size.width - expected.2).abs() < 0.01
                && (actual.size.height - expected.3).abs() < 0.01
                && con_terminal_canvas_clip_is_attached(host as *mut c_void)
        }
    }

    #[cfg(target_os = "macos")]
    fn sync_native_scroll_view(&mut self) {
        let (Some(scroll_view), Some(document_view), Some(nsview), Some(bounds), Some(terminal)) = (
            self.host_view,
            self.document_view,
            self.nsview,
            self.last_bounds,
            self.terminal.as_ref(),
        ) else {
            return;
        };

        let visible_width = f64::from(bounds.size.width.as_f32().max(1.0));
        let visible_height = f64::from(bounds.size.height.as_f32().max(1.0));
        let overdraw = NATIVE_SEAM_OVERDRAW_PT;
        let size = terminal.size();
        let cell_height = if size.cell_height_px > 0 && self.scale_factor > 0.0 {
            f64::from(size.cell_height_px) / f64::from(self.scale_factor)
        } else {
            0.0
        };
        let scrollbar = terminal.scrollbar();
        let document_height = if let Some(scrollbar) = scrollbar {
            let total_rows = scrollbar.total.max(scrollbar.len).max(1);
            let visible_rows = scrollbar.len.max(1).min(total_rows);
            let padding = if cell_height > 0.0 {
                (visible_height - (visible_rows as f64 * cell_height)).max(0.0)
            } else {
                0.0
            };
            if cell_height > 0.0 {
                (total_rows as f64 * cell_height + padding).max(visible_height)
            } else {
                visible_height
            }
        } else {
            visible_height
        };

        unsafe {
            let document_frame = NSRect::new(
                cocoa::foundation::NSPoint::new(0.0, 0.0),
                cocoa::foundation::NSSize::new(
                    visible_width + overdraw * 2.0,
                    document_height + overdraw * 2.0,
                ),
            );
            let _: () = msg_send![document_view, setFrame:document_frame];

            let content_view: id = msg_send![scroll_view, contentView];
            let scroll_y = if let Some(scrollbar) = scrollbar {
                let total_rows = scrollbar.total.max(scrollbar.len).max(1);
                let visible_rows = scrollbar.len.max(1).min(total_rows);
                let offset_from_bottom = if cell_height > 0.0 {
                    (total_rows
                        .saturating_sub(scrollbar.offset.min(total_rows))
                        .saturating_sub(visible_rows)) as f64
                        * cell_height
                } else {
                    0.0
                };
                offset_from_bottom.clamp(0.0, (document_height - visible_height).max(0.0))
            } else {
                0.0
            };
            let _: () = msg_send![
                content_view,
                scrollToPoint:cocoa::foundation::NSPoint::new(0.0, scroll_y)
            ];
            let _: () = msg_send![scroll_view, reflectScrolledClipView:content_view];

            // Do not read `documentVisibleRect` here and do not skip this frame
            // mutation through a local tuple cache. Con drives this AppKit
            // hierarchy from GPUI layout callbacks, so split/zoom topology
            // changes can leave AppKit's computed geometry or an old host
            // placement stale until the next layout pass. The terminal surface
            // frame must be deterministically reapplied from Con-owned pane
            // bounds plus Ghostty's scrollbar state.
            let surface_frame = NSRect::new(
                cocoa::foundation::NSPoint::new(overdraw, scroll_y + overdraw),
                cocoa::foundation::NSSize::new(visible_width, visible_height),
            );
            let _: () = msg_send![nsview, setFrame:surface_frame];
            Self::sync_native_layer_geometry(nsview, self.scale_factor);
            if log::log_enabled!(target: "con::canvas", log::Level::Trace) {
                let host_frame: NSRect = msg_send![scroll_view, frame];
                let clip_frame: NSRect = msg_send![content_view, frame];
                let clip_bounds: NSRect = msg_send![content_view, bounds];
                let layer: id = msg_send![nsview, layer];
                let layer_frame: NSRect = msg_send![layer, frame];
                let layer_bounds: NSRect = msg_send![layer, bounds];
                let rect = |r: NSRect| (r.origin.x, r.origin.y, r.size.width, r.size.height);
                log::trace!(target: "con::canvas", "host={:p} host_frame={:?} clip_frame={:?} clip_bounds={:?} surface_frame={:?} layer_frame={:?} layer_bounds={:?}", scroll_view, rect(host_frame), rect(clip_frame), rect(clip_bounds), rect(surface_frame), rect(layer_frame), rect(layer_bounds));
            }
        }
    }

    /// Reparent the existing native host. Keep Ghostty's surface and PTY alive;
    /// bootstrap geometry is never exposed in the destination window.
    pub(crate) fn move_to_window(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.terminal_find = None;
        #[cfg(target_os = "macos")]
        if let Some(host) = self.host_view {
            if let Ok(handle) = HasWindowHandle::window_handle(window)
                && let raw_window_handle::RawWindowHandle::AppKit(handle) = handle.as_raw()
            {
                let gpui_view = handle.ns_view.as_ptr() as id;
                unsafe {
                    let _: () = msg_send![host, setHidden:YES];
                    con_terminal_pane_remove_header(host.cast());
                    if let Some(underlay) = self.native_underlay_view {
                        Self::set_transition_underlay_owner_visible(
                            underlay,
                            self.native_transition_underlay_owner_id,
                            false,
                        );
                    }
                    let superview: id = msg_send![gpui_view, superview];
                    let parent = if superview.is_null() {
                        gpui_view
                    } else {
                        superview
                    };
                    let _: () = msg_send![parent, addSubview:host
                        positioned:NSWindowOrderingMode::NSWindowBelow relativeTo:gpui_view];
                    self.native_underlay_view = Some(Self::transition_underlay_for_parent(parent));
                }
                if let (Some(surface_view), Some(terminal)) = (self.nsview, self.terminal.as_ref())
                {
                    unsafe {
                        con_ghostty_surface_install_backing_observer(
                            surface_view.cast(),
                            terminal.raw_surface().cast(),
                        );
                    }
                }
                self.gpui_nsview = Some(gpui_view);
                self.last_bounds = None;
                self.native_pane_clip = None;
                self.native_canvas_generation = 0;
                self.native_underlay_color = None;
                self.pending_native_layout = true;
                self.awaiting_first_layout_visibility = true;
                self.scale_factor = window.scale_factor();
            }
        }
        #[cfg(not(target_os = "macos"))]
        let _ = window;
        cx.notify();
    }

    fn on_layout(&mut self, bounds: Bounds<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        let bounds = crate::terminal_geometry::snap_terminal_bounds(bounds, window.scale_factor());
        let showed_layout_fallback = self.show_layout_fallback();
        #[cfg(target_os = "macos")]
        {
            self.ensure_initialized(bounds, window, cx);
            self.update_frame(bounds, window);
        }
        if showed_layout_fallback != self.show_layout_fallback() {
            cx.notify();
        }
    }

    #[cfg(target_os = "macos")]
    fn surface_size_in_backing_pixels(&self, bounds: Bounds<Pixels>) -> (u32, u32) {
        let logical_size = cocoa::foundation::NSSize::new(
            f64::from(bounds.size.width.as_f32().max(1.0)),
            f64::from(bounds.size.height.as_f32().max(1.0)),
        );

        if let Some(nsview) = self.nsview {
            unsafe {
                let backing: cocoa::foundation::NSSize =
                    msg_send![nsview, convertSizeToBacking: logical_size];
                return (
                    backing.width.max(1.0).round() as u32,
                    backing.height.max(1.0).round() as u32,
                );
            }
        }

        (
            (logical_size.width * f64::from(self.scale_factor))
                .max(1.0)
                .round() as u32,
            (logical_size.height * f64::from(self.scale_factor))
                .max(1.0)
                .round() as u32,
        )
    }

    #[cfg(target_os = "macos")]
    fn terminal_matches_bounds(&self, bounds: Bounds<Pixels>) -> bool {
        let Some(ref terminal) = self.terminal else {
            return false;
        };
        let (width_px, height_px) = self.surface_size_in_backing_pixels(bounds);
        let size = terminal.size();
        let matches = size.width_px == width_px && size.height_px == height_px;
        if !matches && perf_trace_enabled() {
            log::info!(
                target: "con::perf",
                "surface geometry mismatch terminal_px={}x{} terminal_grid={}x{} expected_px={}x{} logical_pt={:.1}x{:.1}",
                size.width_px,
                size.height_px,
                size.columns,
                size.rows,
                width_px,
                height_px,
                bounds.size.width.as_f32(),
                bounds.size.height.as_f32()
            );
        }
        matches
    }

    /// Show or hide the native NSView. Used to manage z-order when
    /// GPUI overlays (settings, command palette) need to appear on top.
    #[cfg(target_os = "macos")]
    /// The workspace pushes the in-memory experimental flag here so the
    /// right-click menu never reads persisted config on the UI thread.
    pub fn set_handoff_menu_entry_enabled(&self, enabled: bool) {
        self.handoff_menu_entry_enabled.set(enabled);
    }

    pub fn set_visible(&self, visible: bool) {
        self.native_view_visible.set(visible);
        if !visible {
            self.set_mouse_hidden_by_typing(false);
            self.pending_mouse_visible.set(None);
        }
        self.apply_native_visibility();
        if let Some(nsview) = self.nsview {
            unsafe {
                con_ghostty_surface_sync_occlusion(nsview as *mut c_void);
            }
        }
    }

    #[cfg(target_os = "macos")]
    fn set_mouse_hidden_by_typing(&self, hidden: bool) {
        if claim_mouse_visibility(self.native_transition_underlay_owner_id, hidden) {
            // Same transient mechanism as Ghostty's native macOS app. Never
            // use NSCursor hide/unhide: those mutate a process-global counter.
            // Reapply every hide request: AppKit may have auto-shown the cursor
            // between coalesced show/hide actions in the same tick.
            unsafe {
                let _: () = msg_send![class!(NSCursor), setHiddenUntilMouseMoves:if hidden { YES } else { NO }];
            }
        }
    }

    #[cfg(target_os = "macos")]
    fn apply_native_visibility(&self) {
        if let Some(host_view) = self.host_view {
            unsafe {
                let effective_visible =
                    self.native_view_visible.get() && !self.awaiting_first_layout_visibility;
                let hidden = if effective_visible { NO } else { YES };
                let _: () = msg_send![host_view, setHidden:hidden];
                con_terminal_pane_header_set_visible(host_view.cast(), effective_visible);
                if effective_visible {
                    let _: () = msg_send![host_view, setNeedsDisplay:YES];
                }
            }
        }
        if self.native_view_visible.get() && !self.awaiting_first_layout_visibility {
            self.draw_surface_now();
        }
    }

    #[cfg(target_os = "macos")]
    fn draw_surface_now(&self) {
        let Some(terminal) = self.terminal.as_ref() else {
            return;
        };
        terminal.draw();
    }

    #[cfg(target_os = "macos")]
    pub fn sync_window_background_blur(&mut self) {
        self.sync_native_backing_background();

        let Some(host_view) = self.host_view else {
            return;
        };
        let Some(appearance) = self.app.native_appearance() else {
            return;
        };
        let radius = if appearance.background_opacity < 1.0 {
            i32::from(appearance.background_blur.max(0))
        } else {
            0
        };

        // The same window-wide API used by Ghostty's embedded implementation.
        // Apply zero explicitly when disabling blur or becoming opaque; its
        // convenience function returns early in the latter case. Never pass
        // Liquid Glass's negative material sentinels as a numeric radius.
        unsafe extern "C" {
            fn CGSDefaultConnectionForThread() -> *mut c_void;
            fn CGSSetWindowBackgroundBlurRadius(
                connection: *mut c_void,
                window: usize,
                radius: i32,
            ) -> i32;
        }

        unsafe {
            let nswindow: id = msg_send![host_view, window];
            if nswindow.is_null() {
                return;
            }
            let number: usize = msg_send![nswindow, windowNumber];
            let result =
                CGSSetWindowBackgroundBlurRadius(CGSDefaultConnectionForThread(), number, radius);
            if result != 0 {
                log::warn!("Could not apply native window blur: {result}");
            }
        }
    }

    #[cfg(not(target_os = "macos"))]
    pub fn sync_window_background_blur(&self) {}

    /// Convert GPUI window-global position to view-local logical coordinates.
    /// Ghostty expects logical pixels (it scales internally via content_scale).
    fn view_local_pos(&self, pos: Point<Pixels>) -> (f64, f64) {
        if let Some(ref bounds) = self.last_bounds {
            (
                f64::from(pos.x - bounds.origin.x),
                f64::from(pos.y - bounds.origin.y),
            )
        } else {
            (f64::from(pos.x), f64::from(pos.y))
        }
    }

    fn begin_mouse_sequence(
        &mut self,
        button: MouseButton,
        position: Point<Pixels>,
        mods: i32,
    ) -> Option<bool> {
        self.last_mouse_position = Some(position);
        self.finish_mouse_sequence(button, position, None);
        let terminal = self.terminal.as_ref()?;
        let (x, y) = self.view_local_pos(position);
        terminal.send_mouse_pos(x, y, mods);
        let consumed = terminal.send_mouse_button(true, button, mods);
        match button {
            MouseButton::Left => self.left_mouse_sequence.begin(mods),
            MouseButton::Right => self.right_mouse_sequence.begin(mods),
            MouseButton::Middle => {}
        }
        Some(consumed)
    }

    fn finish_mouse_sequence(
        &mut self,
        button: MouseButton,
        position: Point<Pixels>,
        mods: Option<i32>,
    ) -> bool {
        let press_modifiers = match button {
            MouseButton::Left => self.left_mouse_sequence.finish(),
            MouseButton::Right => self.right_mouse_sequence.finish(),
            MouseButton::Middle => None,
        };
        let Some(press_modifiers) = press_modifiers else {
            return false;
        };
        let mods = mods.unwrap_or(press_modifiers);

        let Some(terminal) = self.terminal.as_ref() else {
            return false;
        };
        let (x, y) = self.view_local_pos(position);
        terminal.send_mouse_pos(x, y, mods);
        terminal.send_mouse_button(false, button, mods);
        true
    }

    /// Left-button release plus copy-on-select: Ghostty's own copy-on-select
    /// is disabled in con-ghostty's runtime config (see `to_config_string`),
    /// so the selection is copied here on the same path as Cmd+C. Like
    /// Ghostty, only a left release copies; a plain left press clears the
    /// selection, so clicking to focus never republishes stale text.
    fn release_left_mouse_sequence(
        &mut self,
        position: Point<Pixels>,
        mods: Option<i32>,
        cx: &mut Context<Self>,
    ) -> bool {
        if !self.finish_mouse_sequence(MouseButton::Left, position, mods) {
            return false;
        }
        self.tui_copy_gesture
            .observe_move(f32::from(position.x), f32::from(position.y));
        let selection = self.terminal.as_ref().and_then(|t| t.selection_text());
        self.tui_copy_gesture.finish(selection.is_some());
        if let Some(selection) = selection {
            cx.write_to_clipboard(ClipboardItem::new_string(selection));
        }
        true
    }

    fn finish_active_mouse_sequences(&mut self) {
        if let Some(position) = self.last_mouse_position {
            self.finish_mouse_sequence(MouseButton::Left, position, None);
            self.finish_mouse_sequence(MouseButton::Right, position, None);
        }
    }

    #[cfg(target_os = "macos")]
    fn sync_modifiers(&self, modifiers: &Modifiers, for_left_click: bool) -> Modifiers {
        let Some(terminal) = self.terminal.as_ref() else {
            return *modifiers;
        };
        let mouse_captured = modifiers.platform && terminal.mouse_captured();
        let effective = mouse_link_modifiers(*modifiers, mouse_captured);
        let previous = self.last_forwarded_modifiers.replace(effective);
        let changed = changed_modifier_key(previous, effective);
        // A regular key may have restored the physical modifier state since the
        // last mouse event. Refresh the link before the click even if our
        // last forwarded mouse modifiers are unchanged.
        let Some((keycode, pressed)) =
            changed.or_else(|| (for_left_click && mouse_captured).then_some((0x38, true)))
        else {
            return effective;
        };
        terminal.send_key(ffi::ghostty_input_key_s {
            action: if pressed {
                ffi::ghostty_input_action_e::GHOSTTY_ACTION_PRESS
            } else {
                ffi::ghostty_input_action_e::GHOSTTY_ACTION_RELEASE
            },
            mods: gpui_mods_to_ghostty(&effective),
            consumed_mods: 0,
            keycode,
            text: std::ptr::null(),
            unshifted_codepoint: 0,
            composing: false,
        });
        effective
    }

    /// Handle key input by forwarding to ghostty's key processing pipeline.
    ///
    /// Uses `ghostty_surface_key` with macOS virtual keycodes so ghostty handles
    /// mode-dependent sequences (application cursor mode, kitty protocol, etc.)
    /// correctly. Falls back to `ghostty_surface_text` for composed/IME text
    /// when no keycode mapping exists.
    fn handle_key_down(
        &mut self,
        event: &KeyDownEvent,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let terminal = match self.terminal.as_ref() {
            Some(t) => t,
            None => return false,
        };

        let keystroke = &event.keystroke;

        let command_copy = keystroke.modifiers.platform
            && !keystroke.modifiers.shift
            && !keystroke.modifiers.alt
            && !keystroke.modifiers.control
            && keystroke.key == "c";
        if !command_copy {
            self.tui_copy_gesture.cancel();
        }

        // GPUI 0.3.7 reconstructs key_char from the virtual keycode. Remote
        // clients can instead attach Unicode to a placeholder key (e.g. A).
        // Treat a conflicting native payload as committed text, with no fake
        // physical key identity, and consume it once to prevent insertText
        // from delivering the same text again.
        if self.ime_marked_text.is_none()
            && let Some(text) = self.native_key_text_override(event)
        {
            if should_send_ime_insert_as_key_event(&text) {
                send_ime_insert_as_key_events(terminal, &text);
            } else {
                terminal.send_text_as_key_event(&text);
            }
            return true;
        }

        if keystroke.modifiers.platform {
            match keystroke.key.as_str() {
                "c" => {
                    let has_selection = terminal.has_selection();
                    let selection = has_selection.then(|| terminal.selection_text()).flatten();
                    if has_selection {
                        if let Some(text) =
                            copyable_terminal_text(true, selection, self.hovered_osc8_url.as_ref())
                        {
                            cx.write_to_clipboard(ClipboardItem::new_string(text));
                        }
                        self.tui_copy_gesture.cancel();
                    } else if command_copy
                        && self
                            .tui_copy_gesture
                            .take_pending(terminal.mouse_captured())
                    {
                        Self::send_tui_copy_key(terminal);
                    } else if let Some(text) =
                        copyable_terminal_text(false, None, self.hovered_osc8_url.as_ref())
                    {
                        cx.write_to_clipboard(ClipboardItem::new_string(text));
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

        if crate::terminal_shortcuts::workspace_binding_starts(event, window) {
            return false;
        }

        // App-level shortcuts — skip forwarding so GPUI action dispatch handles them.
        // All other Cmd/Ctrl combos pass through to ghostty (e.g. cmd-k for clear screen).
        if keystroke.modifiers.platform {
            match keystroke.key.as_str() {
                // Tab management
                "q" | "w" | "t" | "," | "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" => {
                    return false;
                }
                // Window management (cmd-m, cmd-`, cmd-shift-`)
                "m" | "`" | "~" | ">" | "<" => return false,
                // Splits (cmd-d, cmd-shift-d)
                "d" => return false,
                // Agent & input
                "l" | "i" => return false,
                // Terminal find
                "f" if !keystroke.modifiers.shift
                    && !keystroke.modifiers.alt
                    && !keystroke.modifiers.control =>
                {
                    return false;
                }
                // Edit menu (handled by OS)
                "c" | "v" | "x" | "z" | "a" => return false,
                // Command palette (cmd-shift-p)
                "p" if keystroke.modifiers.shift => return false,
                // Everything else (including cmd-k) passes to terminal
                _ => {}
            }
        }

        // Ctrl+` is reserved for toggle-input-bar (app shortcut).
        if keystroke.modifiers.control && keystroke.key == "`" {
            return false;
        }

        let mods = gpui_mods_to_ghostty(&keystroke.modifiers);
        let key_name = keystroke.key.as_str();

        // Try to map GPUI key name to macOS virtual keycode.
        if let Some((keycode, unshifted_codepoint)) = gpui_key_to_keycode(key_name) {
            // Only key_char represents actual text translation. The key-name
            // fallback must not consume Shift.
            let translated_text = keystroke.key_char.as_deref();
            let text_string = translated_text.or({
                if key_name.len() == 1 {
                    Some(key_name)
                } else {
                    None
                }
            });
            let cstr = text_string.and_then(|text| std::ffi::CString::new(text).ok());
            let text_ptr = cstr
                .as_ref()
                .map(|c| c.as_ptr())
                .unwrap_or(std::ptr::null());

            let key_event = ffi::ghostty_input_key_s {
                action: ffi::ghostty_input_action_e::GHOSTTY_ACTION_PRESS,
                mods,
                consumed_mods: gpui_consumed_mods_to_ghostty(&keystroke.modifiers, translated_text),
                keycode,
                text: text_ptr,
                unshifted_codepoint,
                composing: false,
            };

            terminal.send_key(key_event);
            return true;
        }

        // No keycode mapping — fall back to text input.
        // This handles unusual keys and compose sequences.
        if let Some(ref key_char) = keystroke.key_char
            && !key_char.is_empty()
        {
            terminal.send_text(key_char);
            return true;
        }
        if key_name.len() == 1 {
            terminal.send_text(key_name);
            return true;
        }
        false
    }

    fn native_key_text_override(&self, event: &KeyDownEvent) -> Option<String> {
        if event.prefer_character_input || event.keystroke.modifiers != Modifiers::default() {
            return None;
        }
        let view = self.nsview?;
        // The native NSString is owned by the current AppKit event. Copy its
        // UTF-8 before returning; no pointer escapes this synchronous callback.
        let text = unsafe {
            let mut len = 0;
            let ptr = con_ghostty_surface_current_key_text(view as *mut c_void, &mut len);
            if ptr.is_null() {
                return None;
            }
            std::str::from_utf8(std::slice::from_raw_parts(ptr.cast(), len)).ok()?
        };
        native_text_overrides_key_event(event, text).then(|| text.to_owned())
    }
}

fn native_text_overrides_key_event(event: &KeyDownEvent, text: &str) -> bool {
    !event.prefer_character_input
        && event.keystroke.modifiers == Modifiers::default()
        && event
            .keystroke
            .key_char
            .as_deref()
            .is_some_and(|translated| {
                !translated.is_empty()
                    && translated.chars().all(|ch| !ch.is_control())
                    && translated != text
            })
        && !text.is_empty()
        && text
            .chars()
            .all(|ch| !ch.is_control() && !('\u{f700}'..='\u{f8ff}').contains(&ch))
}

struct GhosttyInputHandler {
    view: WeakEntity<GhosttyView>,
}

impl InputHandler for GhosttyInputHandler {
    fn selected_text_range(
        &mut self,
        _ignore_disabled_input: bool,
        _window: &mut Window,
        _cx: &mut App,
    ) -> Option<UTF16Selection> {
        Some(UTF16Selection {
            range: 0..0,
            reversed: false,
        })
    }

    fn marked_text_range(&mut self, _window: &mut Window, cx: &mut App) -> Option<Range<usize>> {
        self.view
            .read_with(cx, |view, _| {
                view.ime_marked_text
                    .as_ref()
                    .map(|text| 0..text.encode_utf16().count())
            })
            .ok()
            .flatten()
    }

    fn text_for_range(
        &mut self,
        _range_utf16: Range<usize>,
        adjusted_range: &mut Option<Range<usize>>,
        _window: &mut Window,
        _cx: &mut App,
    ) -> Option<String> {
        *adjusted_range = Some(0..0);
        Some(String::new())
    }

    fn replace_text_in_range(
        &mut self,
        _replacement_range: Option<Range<usize>>,
        text: &str,
        window: &mut Window,
        cx: &mut App,
    ) {
        let _ = self.view.update(cx, |view, cx| {
            let had_marked_text = view.ime_marked_text.take().is_some();
            if let Some(terminal) = &view.terminal {
                if had_marked_text {
                    terminal.set_preedit(None);
                }
                if !text.is_empty() {
                    if !had_marked_text && should_send_ime_insert_as_key_event(text) {
                        send_ime_insert_as_key_events(terminal, text);
                    } else {
                        // Use key event path (not ghostty_surface_text) to avoid
                        // bracketed-paste wrapping and post-paste selection highlight.
                        terminal.send_text_as_key_event(text);
                    }
                    terminal.refresh();
                }
            }
            cx.notify();
        });
        window.invalidate_character_coordinates();
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        _range_utf16: Option<Range<usize>>,
        new_text: &str,
        _new_selected_range: Option<Range<usize>>,
        window: &mut Window,
        cx: &mut App,
    ) {
        let _ = self.view.update(cx, |view, cx| {
            view.ime_marked_text = if new_text.is_empty() {
                None
            } else {
                Some(new_text.to_string())
            };
            if let Some(terminal) = &view.terminal {
                terminal.set_preedit(view.ime_marked_text.as_deref());
            }
            cx.notify();
        });
        window.invalidate_character_coordinates();
    }

    fn unmark_text(&mut self, window: &mut Window, cx: &mut App) {
        let _ = self.view.update(cx, |view, cx| {
            view.ime_marked_text = None;
            if let Some(terminal) = &view.terminal {
                terminal.set_preedit(None);
            }
            cx.notify();
        });
        window.invalidate_character_coordinates();
    }

    fn bounds_for_range(
        &mut self,
        _range_utf16: Range<usize>,
        _window: &mut Window,
        cx: &mut App,
    ) -> Option<Bounds<Pixels>> {
        self.view
            .read_with(cx, |view, _| {
                let terminal = view.terminal.as_ref()?;
                let bounds = view.last_bounds?;
                let ime_point = terminal.ime_point();
                Some(Bounds::new(
                    point(
                        bounds.origin.x + px(ime_point.x as f32),
                        bounds.origin.y + px(ime_point.y as f32),
                    ),
                    size(
                        px((ime_point.width as f32).max(1.0)),
                        px((ime_point.height as f32).max(1.0)),
                    ),
                ))
            })
            .ok()
            .flatten()
    }

    fn character_index_for_point(
        &mut self,
        _point: Point<Pixels>,
        _window: &mut Window,
        _cx: &mut App,
    ) -> Option<usize> {
        Some(0)
    }

    fn prefers_ime_for_printable_keys(&mut self, _window: &mut Window, _cx: &mut App) -> bool {
        true
    }
}

fn should_send_ime_insert_as_key_event(text: &str) -> bool {
    !text.is_empty() && text.chars().all(|ch| ch.is_ascii() && !ch.is_control())
}

fn send_ime_insert_as_key_events(terminal: &GhosttyTerminal, text: &str) {
    for ch in text.chars() {
        let mut buffer = [0; 4];
        terminal.send_text_as_key_event(ch.encode_utf8(&mut buffer));
    }
}

// ── GPUI → ghostty modifier mapping ─────────────────────────

fn gpui_mods_to_ghostty(mods: &Modifiers) -> i32 {
    let mut m: i32 = 0;
    if mods.shift {
        m |= ffi::GHOSTTY_MODS_SHIFT;
    }
    if mods.control {
        m |= ffi::GHOSTTY_MODS_CTRL;
    }
    if mods.alt {
        m |= ffi::GHOSTTY_MODS_ALT;
    }
    if mods.platform {
        m |= ffi::GHOSTTY_MODS_SUPER;
    }
    m
}

#[cfg(target_os = "macos")]
fn mouse_link_modifiers(mut physical: Modifiers, mouse_captured: bool) -> Modifiers {
    if mouse_captured && physical.platform {
        // Ghostty uses Shift to release a TUI's mouse capture and drops Shift
        // when matching Command-held links. Keep the ordinary click path intact.
        physical.shift = true;
    }
    physical
}

#[cfg(target_os = "macos")]
fn changed_modifier_key(previous: Modifiers, current: Modifiers) -> Option<(u32, bool)> {
    [
        (previous.platform, current.platform, 0x37),
        (previous.shift, current.shift, 0x38),
        (previous.control, current.control, 0x3B),
        (previous.alt, current.alt, 0x3A),
    ]
    .into_iter()
    .find_map(|(was_pressed, is_pressed, keycode)| {
        (was_pressed != is_pressed).then_some((keycode, is_pressed))
    })
}

/// Return the Shift modifier safely inferred as consumed by text translation.
///
/// GPUI keeps the produced text in `Keystroke::key_char`, but does not expose
/// AppKit's translation modifiers separately. A printable `key_char` plus an
/// active Shift is enough to recover the casing modifier used by text
/// translation. Option is intentionally left effective because Ghostty's
/// `macos-option-as-alt` setting controls whether it participates in text
/// translation, and GPUI does not expose that surface-adjusted modifier state.
/// Control characters stay on the key-event path, where modifiers such as
/// Shift must remain effective (for example, Shift+Enter in the Kitty keyboard
/// protocol).
fn gpui_consumed_mods_to_ghostty(mods: &Modifiers, text: Option<&str>) -> i32 {
    let Some(text) = text else {
        return 0;
    };
    if text.is_empty() || text.chars().any(char::is_control) {
        return 0;
    }

    if mods.shift {
        ffi::GHOSTTY_MODS_SHIFT
    } else {
        0
    }
}

fn gpui_scroll_mods_to_ghostty(delta: &ScrollDelta) -> i32 {
    match delta {
        ScrollDelta::Pixels(_) => ffi::GHOSTTY_SCROLL_MODS_PRECISION,
        ScrollDelta::Lines(_) => 0,
    }
}

// ── GPUI key name → macOS virtual keycode mapping ────────────
//
// These are the kVK_* constants from Carbon/HIToolbox/Events.h.
// GPUI gives us key names (strings); ghostty needs raw keycodes
// so it can process them through its key binding and terminal
// mode pipeline (DECCKM, kitty keyboard protocol, etc.)

fn gpui_key_to_keycode(key: &str) -> Option<(u32, u32)> {
    Some(match key {
        // Letters (macOS kVK_ANSI_* — NOT sequential, based on QWERTY position)
        "a" => (0x00, 'a' as u32),
        "s" => (0x01, 's' as u32),
        "d" => (0x02, 'd' as u32),
        "f" => (0x03, 'f' as u32),
        "h" => (0x04, 'h' as u32),
        "g" => (0x05, 'g' as u32),
        "z" => (0x06, 'z' as u32),
        "x" => (0x07, 'x' as u32),
        "c" => (0x08, 'c' as u32),
        "v" => (0x09, 'v' as u32),
        "b" => (0x0B, 'b' as u32),
        "q" => (0x0C, 'q' as u32),
        "w" => (0x0D, 'w' as u32),
        "e" => (0x0E, 'e' as u32),
        "r" => (0x0F, 'r' as u32),
        "y" => (0x10, 'y' as u32),
        "t" => (0x11, 't' as u32),
        "o" => (0x1F, 'o' as u32),
        "u" => (0x20, 'u' as u32),
        "i" => (0x22, 'i' as u32),
        "p" => (0x23, 'p' as u32),
        "l" => (0x25, 'l' as u32),
        "j" => (0x26, 'j' as u32),
        "k" => (0x28, 'k' as u32),
        "n" => (0x2D, 'n' as u32),
        "m" => (0x2E, 'm' as u32),
        // Numbers
        "1" | "!" => (0x12, '1' as u32),
        "2" | "@" => (0x13, '2' as u32),
        "3" | "#" => (0x14, '3' as u32),
        "4" | "$" => (0x15, '4' as u32),
        "5" | "%" => (0x17, '5' as u32),
        "6" | "^" => (0x16, '6' as u32),
        "7" | "&" => (0x1A, '7' as u32),
        "8" | "*" => (0x1C, '8' as u32),
        "9" | "(" => (0x19, '9' as u32),
        "0" | ")" => (0x1D, '0' as u32),
        // Punctuation
        "-" | "_" => (0x1B, '-' as u32),
        "=" | "+" => (0x18, '=' as u32),
        "[" | "{" => (0x21, '[' as u32),
        "]" | "}" => (0x1E, ']' as u32),
        "\\" | "|" => (0x2A, '\\' as u32),
        ";" | ":" => (0x29, ';' as u32),
        "'" | "\"" => (0x27, '\'' as u32),
        "`" | "~" => (0x32, '`' as u32),
        "," | "<" => (0x2B, ',' as u32),
        "." | ">" => (0x2F, '.' as u32),
        "/" | "?" => (0x2C, '/' as u32),
        // Special keys
        "enter" | "return" => (0x24, 0),
        "tab" => (0x30, '\t' as u32),
        "space" => (0x31, ' ' as u32),
        "backspace" => (0x33, 0),
        "escape" => (0x35, 0),
        "delete" => (0x75, 0),
        "home" => (0x73, 0),
        "end" => (0x77, 0),
        "pageup" => (0x74, 0),
        "pagedown" => (0x79, 0),
        "up" => (0x7E, 0),
        "down" => (0x7D, 0),
        "left" => (0x7B, 0),
        "right" => (0x7C, 0),
        // Function keys
        "f1" => (0x7A, 0),
        "f2" => (0x78, 0),
        "f3" => (0x63, 0),
        "f4" => (0x76, 0),
        "f5" => (0x60, 0),
        "f6" => (0x61, 0),
        "f7" => (0x62, 0),
        "f8" => (0x64, 0),
        "f9" => (0x65, 0),
        "f10" => (0x6D, 0),
        "f11" => (0x67, 0),
        "f12" => (0x6F, 0),
        _ => return None,
    })
}

impl Drop for GhosttyView {
    fn drop(&mut self) {
        self.finish_active_mouse_sequences();
        #[cfg(target_os = "macos")]
        {
            // The AppKit backing observer stores Ghostty's raw surface pointer.
            // Detach it before `terminal` is dropped so a late screen/backing
            // notification cannot call into freed libghostty state.
            self.detach_host_view();
        }
        self.host_view = None;
    }
}

impl Focusable for GhosttyView {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for GhosttyView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        #[cfg(target_os = "macos")]
        {
            // Broadcast focus is not keyboard focus. Only the actual focused,
            // visible terminal under the pointer may hide the system cursor.
            let eligible = self.native_view_visible.get()
                && !self.awaiting_first_layout_visibility
                && !self.process_exit_emitted
                && self.focus_handle.is_focused(window)
                && window.is_window_active()
                && window.is_window_hovered()
                && self
                    .last_bounds
                    .is_some_and(|bounds| bounds.contains(&window.mouse_position()));
            if let Some(visible) = self.pending_mouse_visible.take() {
                self.set_mouse_hidden_by_typing(eligible && !visible);
            } else if !eligible {
                self.set_mouse_hidden_by_typing(false);
            }
        }
        if self.pending_terminal_find.is_some() {
            let entity = cx.entity().downgrade();
            window.defer(cx, move |window, cx| {
                let _ = entity.update(cx, |this, cx| this.flush_pending_terminal_find(window, cx));
            });
        }
        if std::mem::take(&mut self.restore_terminal_focus) {
            let focus = self.focus_handle.clone();
            window.defer(cx, move |window, cx| window.focus(&focus, cx));
        }

        let focus = self.focus_handle.clone();
        let input_focus = focus.clone();
        let context_focus = focus.clone();
        let menu_focus = focus.clone();
        let right_click_consumed = self.right_click_consumed.clone();
        let native_agent_for_menu = self.native_agent_state.clone();
        let native_menu_entity = cx.entity().downgrade();
        let handoff_menu_entry_enabled = self.handoff_menu_entry_enabled.get();
        let ui_font = cx.theme().font_family.clone();
        let entity = cx.entity().downgrade();
        let terminal_find = self.terminal_find.clone();

        let layout_fallback_bg = self
            .app
            .background_rgb()
            .map(|rgb| {
                let alpha = self.app.background_opacity().unwrap_or(1.0).clamp(0.0, 1.0);
                Rgba {
                    r: f32::from(rgb[0]) / 255.0,
                    g: f32::from(rgb[1]) / 255.0,
                    b: f32::from(rgb[2]) / 255.0,
                    a: alpha,
                }
                .into()
            })
            .unwrap_or_else(|| cx.theme().background);

        div()
            .size_full()
            .font_family(ui_font)
            .map(|div| {
                #[cfg(target_os = "macos")]
                {
                    div.cursor(self.mouse_cursor)
                }
                #[cfg(not(target_os = "macos"))]
                {
                    div
                }
            })
            .key_context("GhosttyTerminal")
            .track_focus(&focus)
            .on_action(cx.listener(|this, _: &crate::FindInTerminal, window, cx| {
                if !this.focus_handle.contains_focused(window, cx) {
                    return;
                }
                this.ensure_initialized_for_control(window, cx);
                this.show_terminal_find(String::new(), window, cx);
                window.prevent_default();
                cx.stop_propagation();
            }))
            // Consume Tab/Shift-Tab so Root's focus cycling doesn't intercept them.
            // The actual Tab key is forwarded to ghostty via on_key_down below.
            .on_action(cx.listener(|this, _: &ConsumeTab, window, _cx| {
                if !this.focus_handle.is_focused(window) {
                    return;
                }
                // Send Tab to terminal
                if let Some(terminal) = &this.terminal {
                    let key_event = ffi::ghostty_input_key_s {
                        action: ffi::ghostty_input_action_e::GHOSTTY_ACTION_PRESS,
                        mods: 0,
                        consumed_mods: 0,
                        keycode: 0x30, // Tab
                        text: c"\t".as_ptr() as *const _,
                        unshifted_codepoint: '\t' as u32,
                        composing: false,
                    };
                    terminal.send_key(key_event);
                }
            }))
            .on_action(cx.listener(|this, _: &ConsumeTabPrev, window, _cx| {
                if !this.focus_handle.is_focused(window) {
                    return;
                }
                // Send Shift-Tab (backtab) to terminal
                if let Some(terminal) = &this.terminal {
                    let key_event = ffi::ghostty_input_key_s {
                        action: ffi::ghostty_input_action_e::GHOSTTY_ACTION_PRESS,
                        mods: ffi::GHOSTTY_MODS_SHIFT,
                        consumed_mods: 0,
                        keycode: 0x30, // Tab
                        text: std::ptr::null(),
                        unshifted_codepoint: '\t' as u32,
                        composing: false,
                    };
                    terminal.send_key(key_event);
                }
            }))
            .on_action(cx.listener(|this, _: &crate::Copy, _window, cx| {
                let Some(terminal) = &this.terminal else {
                    return;
                };
                let has_selection = terminal.has_selection();
                let selection = has_selection.then(|| terminal.selection_text()).flatten();
                if has_selection {
                    this.tui_copy_gesture.cancel();
                    if let Some(text) =
                        copyable_terminal_text(true, selection, this.hovered_osc8_url.as_ref())
                    {
                        cx.write_to_clipboard(ClipboardItem::new_string(text));
                    }
                } else if this
                    .tui_copy_gesture
                    .take_pending(terminal.mouse_captured())
                {
                    Self::send_tui_copy_key(terminal);
                } else if let Some(text) =
                    copyable_terminal_text(false, None, this.hovered_osc8_url.as_ref())
                {
                    cx.write_to_clipboard(ClipboardItem::new_string(text));
                }
            }))
            .on_action(cx.listener(|this, _: &crate::Paste, _window, cx| {
                this.restored_screen_text = None;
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
                this.restored_screen_text = None;
                if this.handle_terminal_paste_payload(payload) {
                    cx.emit(GhosttyFocusChanged);
                    cx.notify();
                }
            }))
            .on_mouse_down(
                gpui::MouseButton::Right,
                cx.listener({
                    let right_click_consumed = right_click_consumed.clone();
                    move |this, event: &MouseDownEvent, window, cx| {
                        window.focus(&context_focus, cx);
                        this.tui_copy_gesture.cancel();
                        // Reset first so a click without a terminal can't
                        // carry a stale consumed state into the menu gate.
                        right_click_consumed.set(false);
                        let mods = gpui_mods_to_ghostty(&event.modifiers);
                        if let Some(consumed) =
                            this.begin_mouse_sequence(MouseButton::Right, event.position, mods)
                        {
                            right_click_consumed.set(consumed);
                        }
                        cx.emit(GhosttyFocusChanged);
                        cx.notify();
                    }
                }),
            )
            .on_mouse_down(
                gpui::MouseButton::Left,
                cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                    window.focus(&focus, cx);
                    let effective = this.sync_modifiers(&event.modifiers, true);
                    let mods = gpui_mods_to_ghostty(&effective);
                    let mouse_reported = this
                        .begin_mouse_sequence(MouseButton::Left, event.position, mods)
                        .unwrap_or(false);
                    this.tui_copy_gesture.begin(
                        f32::from(event.position.x),
                        f32::from(event.position.y),
                        mouse_reported,
                    );
                    cx.emit(GhosttyFocusChanged);
                    cx.notify();
                }),
            )
            .on_mouse_up(
                gpui::MouseButton::Left,
                cx.listener(|this, event: &MouseUpEvent, _window, cx| {
                    this.scrollbar_drag = None;
                    this.last_mouse_position = Some(event.position);
                    let effective = this.sync_modifiers(&event.modifiers, false);
                    let mods = gpui_mods_to_ghostty(&effective);
                    if this.release_left_mouse_sequence(event.position, Some(mods), cx)
                        && this.drain_surface_state(true, cx)
                    {
                        cx.notify();
                    }
                }),
            )
            .on_mouse_up_out(
                gpui::MouseButton::Left,
                cx.listener(|this, event: &MouseUpEvent, _window, cx| {
                    this.scrollbar_drag = None;
                    if !this.left_mouse_sequence.is_active() {
                        return;
                    }
                    this.last_mouse_position = Some(event.position);
                    let effective = this.sync_modifiers(&event.modifiers, false);
                    let mods = gpui_mods_to_ghostty(&effective);
                    if this.release_left_mouse_sequence(event.position, Some(mods), cx)
                        && this.drain_surface_state(true, cx)
                    {
                        cx.notify();
                    }
                }),
            )
            .on_mouse_up(
                gpui::MouseButton::Right,
                cx.listener(|this, event: &MouseUpEvent, _window, _cx| {
                    if !this.right_mouse_sequence.is_active() {
                        return;
                    }
                    this.last_mouse_position = Some(event.position);
                    let mods = gpui_mods_to_ghostty(&event.modifiers);
                    this.finish_mouse_sequence(MouseButton::Right, event.position, Some(mods));
                }),
            )
            .on_mouse_up_out(
                gpui::MouseButton::Right,
                cx.listener(|this, event: &MouseUpEvent, _window, _cx| {
                    if !this.right_mouse_sequence.is_active() {
                        return;
                    }
                    this.last_mouse_position = Some(event.position);
                    let mods = gpui_mods_to_ghostty(&event.modifiers);
                    this.finish_mouse_sequence(MouseButton::Right, event.position, Some(mods));
                }),
            )
            .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, _window, cx| {
                if event.pressed_button == Some(gpui::MouseButton::Left)
                    && this.scrollbar_drag.is_some()
                {
                    this.drag_scrollbar(event.position);
                    cx.stop_propagation();
                    cx.notify();
                    return;
                }
                if event.pressed_button == Some(gpui::MouseButton::Left) {
                    this.tui_copy_gesture
                        .observe_move(f32::from(event.position.x), f32::from(event.position.y));
                }
                this.last_mouse_position = Some(event.position);
                let effective = this.sync_modifiers(&event.modifiers, false);
                let mods = gpui_mods_to_ghostty(&effective);
                if event.pressed_button.is_none() {
                    let released_left =
                        this.release_left_mouse_sequence(event.position, Some(mods), cx);
                    this.finish_mouse_sequence(MouseButton::Right, event.position, Some(mods));
                    if released_left && this.drain_surface_state(true, cx) {
                        cx.notify();
                    }
                }
                if let Some(ref terminal) = this.terminal {
                    let (x, y) = this.view_local_pos(event.position);
                    terminal.send_mouse_pos(x, y, mods);
                }
            }))
            .on_modifiers_changed(cx.listener(
                |this, event: &ModifiersChangedEvent, _window, cx| {
                    this.sync_modifiers(&event.modifiers, false);
                    if this.drain_surface_state(false, cx) {
                        cx.notify();
                    }
                },
            ))
            // Capture clears stale ownership even if a previous gesture ended
            // over another pane. Only the hit-tested terminal starts a gesture.
            .capture_pinch(cx.listener(|this, event: &PinchEvent, _, _| {
                if matches!(event.phase, TouchPhase::Started | TouchPhase::Cancelled) {
                    this.pinch_zoom.remainder = None;
                }
            }))
            .on_pinch(cx.listener(|this, event: &PinchEvent, _, cx| {
                let Some(terminal) = this.terminal.as_ref() else {
                    return;
                };
                let points =
                    this.pinch_zoom
                        .update(event.phase, event.delta, this.initial_font_size);
                if points != 0. {
                    let action = if points > 0. {
                        "increase_font_size"
                    } else {
                        "decrease_font_size"
                    };
                    if matches!(
                        terminal.perform_binding_action(&format!("{action}:{}", points.abs())),
                        Ok(true)
                    ) {
                        terminal.refresh();
                    }
                }
                cx.stop_propagation();
            }))
            .on_scroll_wheel(cx.listener(|this, event: &ScrollWheelEvent, _window, _cx| {
                this.tui_copy_gesture.cancel();
                this.last_mouse_position = Some(event.position);
                if let Some(ref terminal) = this.terminal {
                    let delta = match event.delta {
                        ScrollDelta::Lines(d) => (f64::from(d.x), f64::from(d.y)),
                        ScrollDelta::Pixels(d) => {
                            // Preserve precise trackpad deltas. Ghostty owns
                            // the precision/discrete multiplier and its
                            // sub-row remainder, so the host must not apply a
                            // second, device-independent scale factor here.
                            (f64::from(d.x), f64::from(d.y))
                        }
                    };
                    terminal.send_mouse_scroll(
                        delta.0,
                        delta.1,
                        gpui_scroll_mods_to_ghostty(&event.delta),
                    );
                }
            }))
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                if event.keystroke.key == "escape" && this.dismiss_blocked_osc8_url(window, cx) {
                    window.prevent_default();
                    cx.stop_propagation();
                    return;
                }
                if !this.focus_handle.is_focused(window) {
                    return;
                }
                let special_key_writes = gpui_key_to_keycode(event.keystroke.key.as_str())
                    .is_some()
                    || event
                        .keystroke
                        .key_char
                        .as_deref()
                        .is_some_and(|key_char| !key_char.is_empty());
                if key_down_may_write_terminal(event, special_key_writes) {
                    this.restored_screen_text = None;
                }
                if this.handle_key_down(event, window, cx) {
                    window.prevent_default();
                    cx.stop_propagation();
                }
                // Force repaint — some ghostty key bindings (e.g. cmd-k clear screen)
                // modify the terminal without emitting GHOSTTY_ACTION_RENDER.
                cx.notify();
            }))
            .child(
                terminal_surface_canvas(
                    layout_fallback_bg,
                    {
                        let entity = entity.clone();
                        move |bounds, window, cx| {
                            entity
                                .update(cx, |view: &mut GhosttyView, cx| {
                                    view.on_layout(bounds, window, cx);
                                    view.show_layout_fallback()
                                })
                                .unwrap_or(false)
                        }
                    },
                    {
                        let focus = input_focus.clone();
                        let entity = entity.clone();
                        move |_bounds, window, cx| {
                            window.handle_input(
                                &focus,
                                GhosttyInputHandler {
                                    view: entity.clone(),
                                },
                                cx,
                            );
                        }
                    },
                )
                .size_full(),
            )
            .children(self.render_terminal_scrollbar(cx))
            .children(self.render_osc8_link_preview(cx))
            .children(self.render_blocked_osc8_url(cx))
            .children(terminal_find)
            .context_menu(move |menu, window, cx| {
                // An empty PopupMenu renders nothing (ContextMenu checks
                // `is_empty`), so suppress con's menu when the terminal app
                // consumed the right-click via mouse reporting.
                if right_click_consumed.get() {
                    return menu;
                }
                let mut menu = menu;
                if let Some(state) = &native_agent_for_menu
                    && let Some(reference) = state.borrow().reference.as_ref()
                {
                    let entity = native_menu_entity.clone();
                    menu = menu.item(
                        gpui_component::menu::PopupMenuItem::new(format!(
                            "Resume {} Session",
                            reference.label()
                        ))
                        .on_click(move |_, _, cx| {
                            let _ = entity
                                .update(cx, |_, cx| cx.emit(GhosttyNativeSessionRequested(false)));
                        }),
                    );
                    let entity = native_menu_entity.clone();
                    menu = menu
                        .item(
                            gpui_component::menu::PopupMenuItem::new("Forget Session Link")
                                .on_click(move |_, _, cx| {
                                    let _ = entity.update(cx, |_, cx| {
                                        cx.emit(GhosttyNativeSessionRequested(true))
                                    });
                                }),
                        )
                        .separator();
                }
                crate::terminal_context_menu::terminal_context_menu(
                    menu.action_context(menu_focus.clone()),
                    handoff_menu_entry_enabled,
                    window,
                    cx,
                )
            })
    }
}

/// Ghostty's C mouse-shape values are checked in con-ghostty/src/ffi_abi.c.
/// Shapes without a native GPUI equivalent fall back to the arrow, rather
/// than leaving a stale link/resize cursor behind.
#[cfg(target_os = "macos")]
fn ghostty_mouse_cursor(shape: i32) -> CursorStyle {
    match shape {
        1 => CursorStyle::ContextualMenu,
        3 => CursorStyle::PointingHand,
        6 | 7 => CursorStyle::Crosshair, // cell / crosshair
        8 => CursorStyle::IBeam,
        9 => CursorStyle::IBeamCursorForVerticalLayout,
        10 => CursorStyle::DragLink,
        11 => CursorStyle::DragCopy,
        13 | 14 => CursorStyle::OperationNotAllowed,
        15 => CursorStyle::OpenHand,
        16 => CursorStyle::ClosedHand,
        18 => CursorStyle::ResizeColumn,
        19 => CursorStyle::ResizeRow,
        20 => CursorStyle::ResizeUp,
        21 => CursorStyle::ResizeRight,
        22 => CursorStyle::ResizeDown,
        23 => CursorStyle::ResizeLeft,
        24 | 27 | 30 => CursorStyle::ResizeUpRightDownLeft,
        25 | 26 | 31 => CursorStyle::ResizeUpLeftDownRight,
        28 => CursorStyle::ResizeLeftRight,
        29 => CursorStyle::ResizeUpDown,
        _ => CursorStyle::Arrow,
    }
}

/// Whether this surface should apply its visibility request to AppKit.
#[cfg(target_os = "macos")]
fn claim_mouse_visibility(surface_id: u64, hidden: bool) -> bool {
    HIDDEN_MOUSE_OWNER.with(|owner| {
        if hidden {
            owner.set(Some(surface_id));
            true
        } else if owner.get() == Some(surface_id) {
            owner.set(None);
            true
        } else {
            false
        }
    })
}

#[cfg(test)]
mod tests {
    #[test]
    fn idle_surface_skips_text_copies_without_losing_callbacks_or_clears() {
        let mut state = con_ghostty::TerminalState::default();
        state.title = Some("editor".into());
        state.bell_pending = true;
        state.mouse_visible = Some(false);
        let take = |state: &mut con_ghostty::TerminalState| {
            super::SurfaceUpdate::take(state, Some("editor"), Some("/start"), Some("/start"))
        };
        let first = take(&mut state);
        assert!(first.bell);
        assert_eq!(first.visible, Some(false));
        assert!(first.title.is_none() && first.cwd.is_none());
        state.title = None;
        state
            .pending_events
            .push_back(super::GhosttySurfaceEvent::PwdChanged(
                "/intermediate".into(),
            ));
        let next = take(&mut state);
        assert_eq!(next.title, Some(None));
        assert_eq!(next.cwd, Some(Some("/start".into())));
        assert_eq!(next.events.len(), 1);
        assert!(!next.bell && next.visible.is_none());
        state.pwd = Some("/next".into());
        let last = take(&mut state);
        assert_eq!(last.cwd, Some(Some("/next".into())));
        assert!(last.events.is_empty());
    }

    use super::{
        Osc8UrlDecision, TuiCopyGesture, gpui_consumed_mods_to_ghostty,
        native_text_overrides_key_event, osc8_link_preview_card,
        should_send_ime_insert_as_key_event,
    };
    use con_ghostty::ffi;
    use gpui::{
        KeyDownEvent, Keystroke, Modifiers, Pixels, Render, SharedString, TextRun, Window, div,
        font, prelude::*, px,
    };
    use gpui_component::Theme;

    #[gpui::test]
    fn native_geometry_transaction_does_not_inherit_or_escape_implicit_animation() {
        use cocoa::base::{NO, YES, id};
        use cocoa::foundation::{NSPoint, NSRect, NSSize};
        use objc::{class, msg_send, sel, sel_impl};
        unsafe {
            let _: () = msg_send![class!(NSAnimationContext), beginGrouping];
            let outer: id = msg_send![class!(NSAnimationContext), currentContext];
            let _: () = msg_send![outer, setDuration: 1.0f64];
            let _: () = msg_send![outer, setAllowsImplicitAnimation: YES];
            let _: () = msg_send![class!(CATransaction), begin];
            let _: () = msg_send![class!(CATransaction), setDisableActions: NO];
            let layer: id = msg_send![class!(CALayer), layer];
            for width in [400.0, 600.0, 300.0] {
                {
                    let _transaction = super::NativeGeometryTransaction::begin();
                    let current: id = msg_send![class!(NSAnimationContext), currentContext];
                    let duration: f64 = msg_send![current, duration];
                    let allowed: cocoa::base::BOOL = msg_send![current, allowsImplicitAnimation];
                    let disabled: cocoa::base::BOOL =
                        msg_send![class!(CATransaction), disableActions];
                    assert_eq!(duration, 0.0);
                    assert_eq!(allowed, NO);
                    assert_eq!(disabled, YES);
                    let _: () = msg_send![layer, setFrame: NSRect::new(NSPoint::new(width * 0.1, 4.0), NSSize::new(width, 300.0))];
                    let keys: id = msg_send![layer, animationKeys];
                    let count: usize = if keys.is_null() {
                        0
                    } else {
                        msg_send![keys, count]
                    };
                    assert_eq!(
                        count, 0,
                        "GPUI geometry must not acquire a second CA animation"
                    );
                }
                let current: id = msg_send![class!(NSAnimationContext), currentContext];
                let duration: f64 = msg_send![current, duration];
                let allowed: cocoa::base::BOOL = msg_send![current, allowsImplicitAnimation];
                let disabled: cocoa::base::BOOL = msg_send![class!(CATransaction), disableActions];
                assert_eq!(duration, 1.0, "native scope changed the caller's timing");
                assert_eq!(allowed, YES);
                assert_eq!(
                    disabled, NO,
                    "native scope escaped into unrelated GPUI work"
                );
            }
            let _: () = msg_send![class!(CATransaction), commit];
            let _: () = msg_send![class!(NSAnimationContext), endGrouping];
        }
    }

    #[gpui::test]
    fn native_frame_transaction_stays_open_through_paint_and_closes_after_update(
        cx: &mut gpui::TestAppContext,
    ) {
        struct Fixture(std::rc::Rc<std::cell::Cell<bool>>);
        impl Render for Fixture {
            fn render(
                &mut self,
                _: &mut Window,
                _: &mut gpui::Context<Self>,
            ) -> impl gpui::IntoElement {
                let pending = self.0.clone();
                let paint_pending = pending.clone();
                gpui::canvas(
                    move |_, _, cx| {
                        super::NativeGeometryTransaction::hold_for_frame(&pending, cx);
                        super::NativeGeometryTransaction::hold_for_frame(&pending, cx);
                    },
                    move |_, _, _, _| {
                        assert!(
                            paint_pending.get(),
                            "prepaint must not commit native changes before scene presentation"
                        );
                    },
                )
                .size_full()
            }
        }
        let pending = std::rc::Rc::new(std::cell::Cell::new(false));
        let (_, cx) = cx.add_window_view(|_, _| Fixture(pending.clone()));
        cx.update(|window, cx| {
            let _ = window.draw(cx);
            assert!(
                pending.get(),
                "transaction must span draw until platform presentation returns"
            );
        });
        assert!(
            !pending.get(),
            "deferred effects must close the transaction without waiting for another frame"
        );
    }

    #[gpui::test]
    fn decorated_pane_removes_native_pixels_from_the_exterior_corners(
        cx: &mut gpui::TestAppContext,
    ) {
        use cocoa::foundation::{NSPoint, NSRect, NSSize};
        use objc::{class, msg_send, sel, sel_impl};
        use std::ffi::c_void;

        unsafe extern "C" {
            fn con_terminal_canvas_set_clip(
                view: *mut c_void,
                x: f64,
                y: f64,
                width: f64,
                height: f64,
                radius: f64,
            ) -> bool;
            fn CGPathContainsPoint(
                path: *const c_void,
                transform: *const c_void,
                point: NSPoint,
                even_odd: bool,
            ) -> bool;
        }
        struct Fixture;
        impl Render for Fixture {
            fn render(
                &mut self,
                _: &mut Window,
                _: &mut gpui::Context<Self>,
            ) -> impl gpui::IntoElement {
                div()
            }
        }
        cx.add_window_view(|window, cx| unsafe {
            let rect = NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(200.0, 120.0));
            let parent: cocoa::base::id = msg_send![class!(NSView), alloc];
            let parent: cocoa::base::id = msg_send![parent, initWithFrame:rect];
            let gpui: cocoa::base::id = msg_send![class!(NSView), alloc];
            let gpui: cocoa::base::id = msg_send![gpui, initWithFrame:rect];
            let host: cocoa::base::id = msg_send![class!(NSScrollView), alloc];
            let host: cocoa::base::id = msg_send![host, initWithFrame:rect];
            let _: () = msg_send![parent, addSubview:gpui];
            let _: () = msg_send![parent, addSubview:host];
            con_terminal_canvas_set_clip(gpui.cast(), 0.0, 0.0, 200.0, 120.0, 0.0);
            let app = std::sync::Arc::new(
                con_ghostty::GhosttyApp::new(
                    None, None, None, None, None, None, None, None, None, None, None, None, None,
                    false,
                )
                .expect("native Ghostty app"),
            );
            let terminal = cx.new(|cx| super::GhosttyView::new(app, None, None, 14.0, cx));
            terminal.update(cx, |view, _| {
                view.host_view = Some(host);
                let bounds = gpui::Bounds::new(
                    gpui::point(px(0.0), px(0.0)),
                    gpui::size(px(200.0), px(120.0)),
                );
                view.set_pane_clip(bounds, 8.0, window);
                let layer: cocoa::base::id = msg_send![host, layer];
                let mask: cocoa::base::id = msg_send![layer, mask];
                assert!(
                    !mask.is_null(),
                    "glass corner retained the rectangular host"
                );
                let pane_mask: cocoa::base::id = msg_send![mask, mask];
                assert!(!pane_mask.is_null());
                let path: *const c_void = msg_send![pane_mask, path];
                for (x, y) in [(0.5, 0.5), (199.5, 0.5), (0.5, 119.5), (199.5, 119.5)] {
                    assert!(
                        !CGPathContainsPoint(path, std::ptr::null(), NSPoint::new(x, y), false),
                        "native pixels remain below the translucent corner at {x},{y}"
                    );
                }
                assert!(CGPathContainsPoint(
                    path,
                    std::ptr::null(),
                    NSPoint::new(100.0, 60.0),
                    false
                ));
                view.set_pane_clip(bounds, 8.0, window);
                let cached_path: *const c_void = msg_send![pane_mask, path];
                assert_eq!(path, cached_path, "idle clipping rebuilt its path");

                assert!(super::con_terminal_pane_set_clip_corners(
                    host.cast(),
                    0.0,
                    0.0,
                    200.0,
                    120.0,
                    18.0,
                    4.0,
                    14.0,
                    2.0,
                ));
                super::con_terminal_canvas_apply_clip(host.cast());
                let asymmetric: *const c_void = msg_send![pane_mask, path];
                for (x, y, inside) in [
                    (4.0, 116.0, false),
                    (196.0, 116.0, true),
                    (2.0, 2.0, true),
                    (198.0, 2.0, false),
                ] {
                    assert_eq!(
                        CGPathContainsPoint(
                            asymmetric,
                            std::ptr::null(),
                            NSPoint::new(x, y),
                            false
                        ),
                        inside,
                        "native clipping lost a per-corner radius at {x},{y}"
                    );
                }
                assert!(!super::con_terminal_pane_set_clip_corners(
                    host.cast(),
                    0.0,
                    0.0,
                    200.0,
                    120.0,
                    18.0,
                    4.0,
                    14.0,
                    2.0,
                ));
                super::con_terminal_canvas_apply_clip(host.cast());
                let reused: *const c_void = msg_send![pane_mask, path];
                assert_eq!(
                    asymmetric, reused,
                    "idle asymmetric clipping rebuilt its path"
                );

                view.set_pane_header_color(gpui::white());
                view.last_bounds = Some(gpui::Bounds::new(
                    gpui::point(px(0.0), px(24.0)),
                    gpui::size(px(200.0), px(96.0)),
                ));
                view.set_pane_clip(bounds, 8.0, window);
                let children: cocoa::base::id = msg_send![parent, subviews];
                let header: cocoa::base::id = msg_send![children, lastObject];
                assert_ne!(header, host);
                let frame: NSRect = msg_send![header, frame];
                assert_eq!(
                    (
                        frame.origin.x,
                        frame.origin.y,
                        frame.size.width,
                        frame.size.height
                    ),
                    (0.0, 96.0, 200.0, 24.0)
                );
                let header_layer: cocoa::base::id = msg_send![header, layer];
                let header_path: *const c_void = msg_send![header_layer, path];
                for (x, y, inside) in [(0.5, 23.5, false), (199.5, 23.5, false), (0.5, 0.5, true)] {
                    assert_eq!(
                        CGPathContainsPoint(
                            header_path,
                            std::ptr::null(),
                            NSPoint::new(x, y),
                            false
                        ),
                        inside,
                        "only the upper header corners round"
                    );
                }
                let hit: cocoa::base::id = msg_send![header, hitTest:NSPoint::new(10.0, 10.0)];
                assert!(hit.is_null(), "material intercepted a pane control");
                assert!(
                    !super::con_terminal_pane_set_header(
                        host.cast(),
                        0.0,
                        0.0,
                        200.0,
                        24.0,
                        8.0,
                        8.0,
                        1.0,
                        1.0,
                        1.0,
                        1.0,
                    ),
                    "idle prepaint mutated the material"
                );
                assert!(super::con_terminal_pane_set_header(
                    host.cast(),
                    0.0,
                    0.0,
                    200.0,
                    24.0,
                    20.0,
                    4.0,
                    1.0,
                    1.0,
                    1.0,
                    1.0,
                ));
                let header_path: *const c_void = msg_send![header_layer, path];
                for (x, y, inside) in [(4.0, 20.0, false), (196.0, 20.0, true), (0.5, 0.5, true)] {
                    assert_eq!(
                        CGPathContainsPoint(
                            header_path,
                            std::ptr::null(),
                            NSPoint::new(x, y),
                            false
                        ),
                        inside,
                        "header material lost a per-corner radius"
                    );
                }
                view.set_pane_chrome_alpha(0.82);
                view.set_pane_clip(bounds, 8.0, window);
                let shared_mask: cocoa::base::id = msg_send![mask, mask];
                let tiles: cocoa::base::id = msg_send![shared_mask, sublayers];
                let count: usize = msg_send![tiles, count];
                assert_eq!(
                    count, 4,
                    "native clip did not adopt the shared coverage tiles"
                );
                let first: cocoa::base::id = msg_send![tiles, objectAtIndex:0usize];
                let contents: cocoa::base::id = msg_send![first, contents];
                assert!(!contents.is_null());
                let header_mask: cocoa::base::id = msg_send![header_layer, mask];
                assert!(!header_mask.is_null(), "header did not adopt pane coverage");
                let header_shared: cocoa::base::id = msg_send![header_mask, mask];
                let header_tiles: cocoa::base::id = msg_send![header_shared, sublayers];
                let header_count: usize = msg_send![header_tiles, count];
                assert_eq!(header_count, 4);
                view.set_pane_clip(bounds, 8.0, window);
                let reused_tiles: cocoa::base::id = msg_send![shared_mask, sublayers];
                let reused: cocoa::base::id = msg_send![reused_tiles, objectAtIndex:0usize];
                assert_eq!(first, reused, "idle prepaint rebuilt native tile layers");
                view.set_pane_chrome_alpha(0.25);
                view.set_pane_clip(bounds, 8.0, window);
                let changed_tiles: cocoa::base::id = msg_send![shared_mask, sublayers];
                let changed: cocoa::base::id = msg_send![changed_tiles, objectAtIndex:0usize];
                let changed_contents: cocoa::base::id = msg_send![changed, contents];
                assert_ne!(
                    contents, changed_contents,
                    "opacity change reused stale coverage"
                );
                view.native_view_visible.set(false);
                view.apply_native_visibility();
                let hidden: bool = msg_send![header, isHidden];
                assert!(hidden, "inactive terminal retained visible chrome");
                view.native_view_visible.set(true);
                view.awaiting_first_layout_visibility = true;
                view.apply_native_visibility();
                let bootstrap_hidden: bool = msg_send![host, isHidden];
                assert!(
                    bootstrap_hidden,
                    "a background restore exposed native pixels before committed pane layout"
                );
                view.awaiting_first_layout_visibility = false;
                view.apply_native_visibility();
                let hidden: bool = msg_send![header, isHidden];
                assert!(!hidden);

                view.last_bounds = Some(bounds);
                view.set_pane_clip(bounds, 0.0, window);
                let clean_mask: cocoa::base::id = msg_send![layer, mask];
                assert!(clean_mask.is_null(), "clean mode retained corner clipping");
                view.apply_native_visibility();
                let hidden: bool = msg_send![header, isHidden];
                assert!(hidden, "clean mode revealed a cached pane header");
                super::con_terminal_pane_remove_header(host.cast());
                let children: cocoa::base::id = msg_send![parent, subviews];
                let count: usize = msg_send![children, count];
                assert_eq!(count, 2, "detached terminal leaked header material");
                view.host_view = None;
            });
            let _: () = msg_send![host, removeFromSuperview];
            let _: () = msg_send![host, release];
            let _: () = msg_send![gpui, release];
            let _: () = msg_send![parent, release];
            Fixture
        });
    }

    #[gpui::test]
    fn cached_layout_checks_actual_host_geometry_and_mask_attachment() {
        use cocoa::foundation::{NSPoint, NSRect, NSSize};
        use objc::{class, msg_send, sel, sel_impl};
        unsafe extern "C" {
            fn con_terminal_canvas_set_clip(
                view: *mut std::ffi::c_void,
                x: f64,
                y: f64,
                width: f64,
                height: f64,
                radius: f64,
            ) -> bool;
        }
        unsafe {
            let parent: cocoa::base::id = msg_send![class!(NSView), alloc];
            let parent: cocoa::base::id = msg_send![parent, initWithFrame:NSRect::new(NSPoint::new(0.0,0.0), NSSize::new(600.0,400.0))];
            let frame = |y| NSRect::new(NSPoint::new(8.0, y), NSSize::new(104.0, 84.0));
            let host: cocoa::base::id = msg_send![class!(NSScrollView), alloc];
            let host: cocoa::base::id = msg_send![host, initWithFrame:frame(298.0)];
            let _: () = msg_send![host, setAutoresizingMask:0usize];
            let _: () = msg_send![host, setWantsLayer:true];
            let _: () = msg_send![parent, addSubview:host];
            con_terminal_canvas_set_clip(parent.cast(), 0.0, 0.0, 600.0, 400.0, 0.0);
            let bounds = gpui::Bounds::new(
                gpui::point(px(10.0), px(20.0)),
                gpui::size(px(100.0), px(80.0)),
            );
            assert!(super::GhosttyView::native_host_matches_bounds(
                Some(host),
                bounds
            ));
            let _: () = msg_send![parent, setFrameSize:NSSize::new(800.0,600.0)];
            let unchanged: NSRect = msg_send![host, frame];
            assert_eq!(
                unchanged.origin.y, 298.0,
                "AppKit must not resize a GPUI-owned pane"
            );
            assert!(
                !super::GhosttyView::native_host_matches_bounds(Some(host), bounds),
                "parent-space changes cannot reuse the old native frame"
            );
            let _: () = msg_send![host, setFrame:frame(498.0)];
            con_terminal_canvas_set_clip(parent.cast(), 0.0, 0.0, 800.0, 600.0, 0.0);
            assert!(super::GhosttyView::native_host_matches_bounds(
                Some(host),
                bounds
            ));
            con_terminal_canvas_set_clip(parent.cast(), 0.0, 0.0, 800.0, 600.0, 8.0);
            super::con_terminal_canvas_apply_clip(host.cast());
            assert!(super::GhosttyView::native_host_matches_bounds(
                Some(host),
                bounds
            ));
            let layer: cocoa::base::id = msg_send![host, layer];
            let _: () = msg_send![layer,setMask:cocoa::base::nil];
            assert!(
                !super::GhosttyView::native_host_matches_bounds(Some(host), bounds),
                "a detached mask invalidates an otherwise unchanged layout"
            );
            super::con_terminal_canvas_apply_clip(host.cast());
            assert!(super::GhosttyView::native_host_matches_bounds(
                Some(host),
                bounds
            ));
            let _: () = msg_send![host, removeFromSuperview];
            let _: () = msg_send![host, release];
            let _: () = msg_send![parent, release];
        }
    }

    struct TerminalCanvasTestView {
        pending: std::rc::Rc<std::cell::Cell<bool>>,
        complete_in_layout: bool,
        fallback_color: gpui::Hsla,
        input_paints: std::rc::Rc<std::cell::Cell<usize>>,
    }

    struct TabHandoffTestView;

    impl Render for TabHandoffTestView {
        fn render(
            &mut self,
            _window: &mut Window,
            _cx: &mut gpui::Context<Self>,
        ) -> impl gpui::IntoElement {
            let outgoing = std::rc::Rc::new(std::cell::Cell::new(true));
            let incoming = std::rc::Rc::new(std::cell::Cell::new(false));
            let incoming_layout = incoming.clone();
            let outgoing_paint = outgoing.clone();
            div()
                .size_full()
                .child(
                    super::terminal_surface_canvas(
                        gpui::hsla(0.1, 0.2, 0.3, 0.85),
                        move |_, _, _| {
                            incoming_layout.set(true);
                            false
                        },
                        move |_, _, _| {
                            assert!(incoming.get(), "incoming layout must precede paint");
                            assert!(!outgoing_paint.get(), "outgoing must retire before paint");
                        },
                    )
                    .size_full(),
                )
                .on_children_prepainted(move |_, _, _| outgoing.set(false))
        }
    }

    #[gpui::test]
    fn tab_handoff_boundary_runs_after_incoming_layout_and_before_paint(
        cx: &mut gpui::TestAppContext,
    ) {
        let (_, cx) = cx.add_window_view(|_, _| TabHandoffTestView);
        cx.update(|window, cx| {
            let _ = window.draw(cx);
            assert!(window.painted_quads().is_empty());
        });
    }

    impl Render for TerminalCanvasTestView {
        fn render(
            &mut self,
            _window: &mut Window,
            _cx: &mut gpui::Context<Self>,
        ) -> impl gpui::IntoElement {
            let pending = self.pending.clone();
            let complete = self.complete_in_layout;
            let input_paints = self.input_paints.clone();
            super::terminal_surface_canvas(
                self.fallback_color,
                move |_, _, _| {
                    if complete {
                        pending.set(false);
                    }
                    pending.get()
                },
                move |_, _, _| input_paints.set(input_paints.get() + 1),
            )
            .size_full()
        }
    }

    #[gpui::test]
    fn terminal_canvas_does_not_cover_a_surface_revealed_in_the_same_frame(
        cx: &mut gpui::TestAppContext,
    ) {
        let pending = std::rc::Rc::new(std::cell::Cell::new(true));
        let input_paints = std::rc::Rc::new(std::cell::Cell::new(0));
        let fallback_color = gpui::hsla(0.1, 0.2, 0.3, 0.85);
        let (_view, cx) = cx.add_window_view({
            let pending = pending.clone();
            let input_paints = input_paints.clone();
            move |_, _| TerminalCanvasTestView {
                pending,
                complete_in_layout: true,
                fallback_color,
                input_paints,
            }
        });
        cx.update(|window, cx| {
            let _ = window.draw(cx);
            assert!(
                !window
                    .painted_quads()
                    .iter()
                    .any(|quad| { quad.background == gpui::Background::from(fallback_color) })
            );
        });
        assert!(!pending.get());
        assert!(input_paints.get() > 0);
    }

    #[gpui::test]
    fn terminal_canvas_retains_fallback_until_initialization_succeeds(
        cx: &mut gpui::TestAppContext,
    ) {
        let fallback_color = gpui::hsla(0.1, 0.2, 0.3, 0.65);
        let (view, cx) = cx.add_window_view(move |_, _| TerminalCanvasTestView {
            pending: std::rc::Rc::new(std::cell::Cell::new(true)),
            complete_in_layout: false,
            fallback_color,
            input_paints: std::rc::Rc::new(std::cell::Cell::new(0)),
        });
        for alpha in [0.65, 1.0] {
            view.update(cx, |view, cx| {
                view.fallback_color.a = alpha;
                cx.notify();
            });
            cx.update(|window, cx| {
                let _ = window.draw(cx);
                let fallback = window
                    .painted_quads()
                    .into_iter()
                    .filter(|quad| {
                        quad.background
                            == gpui::Background::from(gpui::Hsla {
                                a: alpha,
                                ..fallback_color
                            })
                    })
                    .collect::<Vec<_>>();
                assert_eq!(fallback.len(), 1);
                assert!(fallback[0].bounds.size.width.0 > 0.0);
                assert!(fallback[0].bounds.size.height.0 > 0.0);
            });
        }
        view.update(cx, |view, cx| {
            view.complete_in_layout = true;
            cx.notify();
        });
        cx.update(|window, cx| {
            let _ = window.draw(cx);
            assert!(window.painted_quads().is_empty());
        });
    }

    #[test]
    fn terminal_copy_prefers_selection_then_full_osc8_target() {
        let link = Osc8UrlDecision::Allow("https://example.com/".to_string() + &"x".repeat(512));
        assert_eq!(
            super::copyable_terminal_text(true, Some("selected".into()), Some(&link)),
            Some("selected".into())
        );
        assert_eq!(super::copyable_terminal_text(true, None, Some(&link)), None);
        assert_eq!(
            super::copyable_terminal_text(false, None, Some(&link)),
            Some("https://example.com/".to_string() + &"x".repeat(512))
        );
        assert_eq!(super::copyable_terminal_text(false, None, None), None);
        let blocked = crate::terminal_url::evaluate_osc8_url("file:///tmp/private");
        assert_eq!(
            super::copyable_terminal_text(false, None, Some(&blocked)),
            None
        );
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn modifier_changes_use_native_key_events_for_link_refresh() {
        let plain = Modifiers::default();
        let command = Modifiers {
            platform: true,
            ..plain
        };
        assert_eq!(
            super::changed_modifier_key(plain, command),
            Some((0x37, true))
        );
        assert_eq!(
            super::changed_modifier_key(command, plain),
            Some((0x37, false))
        );
        assert_eq!(super::changed_modifier_key(command, command), None);
        let shift = Modifiers {
            shift: true,
            ..plain
        };
        assert_eq!(
            super::changed_modifier_key(plain, shift),
            Some((0x38, true))
        );
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn command_link_gesture_releases_tui_mouse_capture_only() {
        let plain = Modifiers::default();
        let command = Modifiers {
            platform: true,
            ..plain
        };
        let shift = Modifiers {
            shift: true,
            ..plain
        };
        assert_eq!(super::mouse_link_modifiers(plain, true), plain);
        assert_eq!(super::mouse_link_modifiers(shift, true), shift);
        assert_eq!(super::mouse_link_modifiers(command, false), command);
        let captured_command = super::mouse_link_modifiers(command, true);
        assert!(captured_command.platform && captured_command.shift);
        assert_eq!(
            super::gpui_mods_to_ghostty(&captured_command),
            con_ghostty::ffi::GHOSTTY_MODS_SUPER | con_ghostty::ffi::GHOSTTY_MODS_SHIFT
        );
        assert_eq!(
            super::changed_modifier_key(command, captured_command),
            Some((0x38, true))
        );
        assert_eq!(
            super::changed_modifier_key(captured_command, command),
            Some((0x38, false))
        );
    }

    #[test]
    fn reported_tui_drag_allows_one_copy_without_affecting_shell_selection() {
        let mut gesture = TuiCopyGesture::default();

        gesture.begin(10.0, 10.0, false);
        gesture.observe_move(40.0, 10.0);
        gesture.finish(false);
        assert!(
            !gesture.take_pending(false),
            "ordinary shell drag stays in Con"
        );

        gesture.begin(10.0, 10.0, true);
        gesture.observe_move(40.0, 10.0);
        gesture.finish(true);
        assert!(
            !gesture.take_pending(true),
            "Ghostty-owned selection stays in Con"
        );

        gesture.begin(10.0, 10.0, true);
        gesture.observe_move(40.0, 10.0);
        gesture.finish(false);
        assert!(
            gesture.take_pending(true),
            "TUI-owned drag forwards its copy key"
        );
        assert!(
            !gesture.take_pending(true),
            "the copy key is forwarded only once"
        );
    }

    #[test]
    fn tui_copy_requires_a_drag_and_clears_after_other_input() {
        let mut gesture = TuiCopyGesture::default();
        gesture.begin(10.0, 10.0, true);
        gesture.observe_move(12.0, 11.0);
        gesture.finish(false);
        assert!(!gesture.take_pending(true), "a click must not arm Ctrl+C");

        gesture.begin(10.0, 10.0, true);
        gesture.observe_move(20.0, 10.0);
        gesture.finish(false);
        gesture.cancel();
        assert!(
            !gesture.take_pending(true),
            "later input must not copy a stale drag"
        );
    }

    #[test]
    fn tui_copy_does_not_forward_after_mouse_capture_ends() {
        let mut gesture = TuiCopyGesture::default();
        gesture.begin(10.0, 10.0, true);
        gesture.observe_move(20.0, 10.0);
        gesture.finish(false);
        assert!(
            !gesture.take_pending(false),
            "an exited TUI must not receive a synthetic Ctrl+C"
        );
        assert!(!gesture.take_pending(true), "the stale gesture is consumed");
    }

    #[test]
    fn tui_copy_is_cancelled_when_terminal_loses_focus() {
        let mut gesture = TuiCopyGesture::default();
        gesture.begin(10.0, 10.0, true);
        gesture.observe_move(20.0, 10.0);
        gesture.finish(false);
        gesture.cancel();
        assert!(
            !gesture.take_pending(true),
            "a completed drag must not survive a tab switch"
        );

        gesture.begin(10.0, 10.0, true);
        gesture.observe_move(20.0, 10.0);
        gesture.cancel();
        gesture.finish(false);
        assert!(
            !gesture.take_pending(true),
            "an active drag must not re-arm after focus loss"
        );
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn pointer_visibility_only_restores_its_owner_and_reapplies_typing() {
        use super::claim_mouse_visibility as claim;
        assert!(!claim(41, false));
        assert!(claim(41, true));
        // AppKit may have revealed the pointer on movement while show/hide
        // actions coalesce. Another typing request must still reach AppKit.
        assert!(claim(41, true));
        assert!(claim(73, true));
        assert!(!claim(41, false), "old pane must not unhide the new pane");
        assert!(claim(73, false));
        assert!(!claim(73, false), "repeated cleanup must be inert");
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn pointer_shapes_distinguish_links_text_and_resize_axes() {
        use gpui::CursorStyle::*;
        for (shape, expected) in [
            (0, Arrow),
            (3, PointingHand),
            (8, IBeam),
            (9, IBeamCursorForVerticalLayout),
            (15, OpenHand),
            (16, ClosedHand),
            (20, ResizeUp),
            (21, ResizeRight),
            (22, ResizeDown),
            (23, ResizeLeft),
            (24, ResizeUpRightDownLeft),
            (25, ResizeUpLeftDownRight),
            (26, ResizeUpLeftDownRight),
            (27, ResizeUpRightDownLeft),
            (28, ResizeLeftRight),
            (29, ResizeUpDown),
            (30, ResizeUpRightDownLeft),
            (31, ResizeUpLeftDownRight),
            (5, Arrow),
            (-1, Arrow),
            (34, Arrow),
        ] {
            assert_eq!(
                super::ghostty_mouse_cursor(shape),
                expected,
                "shape {shape}"
            );
        }
    }

    /// Renders the hover card inside a flex row, like the real overlay does.
    /// (A block parent would stretch the card to the parent width and hide
    /// content-sizing bugs.) Records the shaped width of the target text with
    /// the same font and size the card uses so tests can check the contract
    /// "the target element is at least as wide as its text".
    struct Osc8LinkPreviewLayoutTestView {
        display: SharedString,
        max_width: Pixels,
        shaped_target_width: Option<Pixels>,
    }

    impl Render for Osc8LinkPreviewLayoutTestView {
        fn render(
            &mut self,
            window: &mut Window,
            _cx: &mut gpui::Context<Self>,
        ) -> impl IntoElement {
            let theme = Theme::default();
            self.shaped_target_width = Some(
                window
                    .text_system()
                    .shape_line(
                        self.display.clone(),
                        px(11.0),
                        &[TextRun {
                            len: self.display.len(),
                            font: font(theme.mono_font_family.clone()),
                            color: theme.foreground,
                            ..TextRun::default()
                        }],
                        None,
                    )
                    .width(),
            );
            let decision = Osc8UrlDecision::Allow(self.display.to_string());
            div().w(px(1_000.0)).flex().child(osc8_link_preview_card(
                &decision,
                &theme,
                self.max_width,
            ))
        }
    }

    #[gpui::test]
    fn osc8_link_preview_keeps_target_visible_without_filling_the_pane(
        cx: &mut gpui::TestAppContext,
    ) {
        let (view, cx) = cx.add_window_view(|_window, _cx| Osc8LinkPreviewLayoutTestView {
            display: "https://example.com/osc8".into(),
            max_width: px(720.0),
            shaped_target_width: None,
        });
        let card = cx
            .debug_bounds("osc8-link-preview-card")
            .expect("preview card bounds");
        let target = cx
            .debug_bounds("osc8-link-preview-target")
            .expect("preview target bounds");
        let status = cx
            .debug_bounds("osc8-link-preview-status")
            .expect("preview status bounds");
        let shaped = view
            .read_with(cx, |view, _| view.shaped_target_width)
            .expect("target text was shaped during render");

        // `should_truncate_line` ellipsizes as soon as the element is narrower
        // than the text, so this is the "no ellipsis for a short link" contract.
        // Note: the test text system uses fixed integer glyph advances, so this
        // cannot reproduce the real-font sub-pixel case; the runtime check for
        // that lives in the commit message of the fix.
        assert!(
            target.size.width >= shaped,
            "preview target narrower than its text (would ellipsize): target={target:?} shaped={shaped:?}"
        );
        assert!(
            card.size.width < px(400.0),
            "short preview filled most of the pane: {card:?}"
        );
        let gap: f32 = (status.left() - target.right()).into();
        assert!(
            gap <= 8.0,
            "preview target and status are separated by an empty gap: target={target:?} status={status:?}"
        );
    }

    #[gpui::test]
    fn osc8_link_preview_caps_long_targets_without_clipping_status(cx: &mut gpui::TestAppContext) {
        let (_view, cx) = cx.add_window_view(|_window, _cx| Osc8LinkPreviewLayoutTestView {
            display: format!("https://example.com/{}", "a".repeat(300)).into(),
            max_width: px(320.0),
            shaped_target_width: None,
        });
        let card = cx
            .debug_bounds("osc8-link-preview-card")
            .expect("preview card bounds");
        let target = cx
            .debug_bounds("osc8-link-preview-target")
            .expect("preview target bounds");
        let status = cx
            .debug_bounds("osc8-link-preview-status")
            .expect("preview status bounds");

        assert!(
            card.size.width <= px(320.0),
            "long preview exceeded its width cap: {card:?}"
        );
        assert!(
            card.size.width > px(300.0),
            "long preview did not use the available width: {card:?}"
        );
        assert!(
            target.size.width > px(200.0),
            "long target did not retain useful preview space: {target:?}"
        );
        assert!(
            status.right() <= card.right(),
            "preview status was clipped by the width cap: card={card:?} status={status:?}"
        );
    }

    #[test]
    fn direct_ascii_ime_commits_use_key_event_path() {
        assert!(should_send_ime_insert_as_key_event("abc"));
        assert!(should_send_ime_insert_as_key_event("A quick test."));
        assert!(!should_send_ime_insert_as_key_event(""));
        assert!(!should_send_ime_insert_as_key_event("hello\n"));
        assert!(!should_send_ime_insert_as_key_event("你好"));
    }

    #[test]
    fn native_text_preserves_remote_unicode_without_replacing_real_key_events() {
        let mut event = KeyDownEvent {
            keystroke: Keystroke {
                key: "a".into(),
                key_char: Some("a".into()),
                modifiers: Modifiers::default(),
            },
            is_held: false,
            prefer_character_input: false,
        };
        for text in ["b", "u", "1", "B", "你好", "😀", "abc"] {
            assert!(native_text_overrides_key_event(&event, text), "{text:?}");
        }
        for text in ["a", "", "\n", "\t", "\u{f700}"] {
            assert!(!native_text_overrides_key_event(&event, text), "{text:?}");
        }
        for modifiers in [
            Modifiers::control(),
            Modifiers::command(),
            Modifiers::alt(),
            Modifiers::shift(),
            Modifiers::function(),
        ] {
            event.keystroke.modifiers = modifiers;
            assert!(!native_text_overrides_key_event(&event, "b"));
        }
        event.keystroke.modifiers = Modifiers::default();
        event.prefer_character_input = true;
        assert!(!native_text_overrides_key_event(&event, "b"));
        event.prefer_character_input = false;
        event.keystroke.key_char = None;
        assert!(!native_text_overrides_key_event(&event, "b"));
        event.keystroke.key_char = Some("\n".into());
        assert!(!native_text_overrides_key_event(&event, "b"));
    }

    #[test]
    fn printable_text_translation_consumes_shift_only() {
        let modifiers = Modifiers {
            control: true,
            alt: true,
            shift: true,
            platform: true,
            function: true,
        };

        assert_eq!(
            gpui_consumed_mods_to_ghostty(&Modifiers::shift(), Some("P")),
            ffi::GHOSTTY_MODS_SHIFT
        );
        assert_eq!(
            gpui_consumed_mods_to_ghostty(&modifiers, Some("P")),
            ffi::GHOSTTY_MODS_SHIFT
        );
        assert_eq!(
            gpui_consumed_mods_to_ghostty(&Modifiers::alt(), Some("å")),
            0
        );
        assert_eq!(gpui_consumed_mods_to_ghostty(&modifiers, Some("\n")), 0);
        assert_eq!(gpui_consumed_mods_to_ghostty(&modifiers, Some("\t")), 0);
        assert_eq!(gpui_consumed_mods_to_ghostty(&modifiers, Some("")), 0);
        assert_eq!(gpui_consumed_mods_to_ghostty(&modifiers, None), 0);
    }
}

#[cfg(test)]
mod pinch_tests {
    use super::{PinchZoom, TouchPhase};

    #[test]
    fn pinch_accumulates_fine_motion_and_ignores_sequences_started_elsewhere() {
        let mut zoom = PinchZoom::default();
        assert_eq!(zoom.update(TouchPhase::Moved, 0.5, 16.), 0.);
        assert_eq!(zoom.update(TouchPhase::Started, 0.015625, 16.), 0.);
        assert_eq!(zoom.update(TouchPhase::Moved, 0.015625, 16.), 0.5);
        assert_eq!(zoom.update(TouchPhase::Ended, -0.0625, 16.), -1.);
        assert_eq!(zoom.update(TouchPhase::Moved, -1., 16.), 0.);
        zoom.update(TouchPhase::Started, f32::NAN, 16.);
        assert_eq!(zoom.update(TouchPhase::Cancelled, 1., 16.), 0.);
        assert_eq!(zoom.update(TouchPhase::Moved, 1., 16.), 0.);
    }
}
