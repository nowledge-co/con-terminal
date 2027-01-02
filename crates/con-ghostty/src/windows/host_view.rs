//! Terminal pane session: Renderer + VT parser + ConPTY.
//!
//! No child HWND is created. The renderer draws into an offscreen D3D11
//! texture; the caller reads back BGRA bytes each dirty frame and hands
//! them to GPUI as an `ImageSource::Render(Arc<RenderImage>)`. That puts
//! terminal content inside GPUI's own DirectComposition tree, which
//! eliminates the z-order problems the old WS_CHILD HWND had with
//! modals (settings / command palette painted under the HWND) and with
//! brand-new panes (the HWND would render one transparent frame before
//! its first Present).
//!
//! Thread model:
//! - All `Renderer` calls happen on GPUI's main thread via
//!   [`RenderSession::render_frame`] et al.
//! - The VT parser is fed from the ConPTY reader thread
//!   (`conpty.rs`) and snapshotted read-only on the main thread under
//!   its own Mutex.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::time::{Duration, Instant};

use anyhow::{Context, Result};
use parking_lot::Mutex;

use crate::cursor::CursorBlink;
use crate::scroll::{ScrollRemainder, cursor_key_for_scroll_rows, viewport_delta_for_scroll_rows};
use crate::stub::GhosttyScrollbar;
use crate::transcript::{TranscriptBuffer, snapshot_to_lines};
use crate::{DesktopNotificationPolicy, clipboard_write_policy};

use super::conpty::{ConPty, PtySize};
use super::profile::{perf_trace_enabled, perf_trace_verbose};
use super::render::{RenderOutcome, Renderer, RendererConfig, ThemeColors};
use super::vt::{
    SelectionAutoscroll, SelectionAutoscrollUpdate, SelectionGeometry, SelectionPoint, VtKeyEvent,
    VtKeyOutcome, VtMouseAction, VtMouseButton, VtMouseEvent, VtMouseModifiers, VtPasteResult,
    VtPasteSource, VtScreen,
};
use con_terminal::program_resume::{PtyResumeEnvironment, ResumeOwner, ResumeReport};

use super::render::CellMetrics;

/// Owns the D3D11 renderer, the VT parser, and the ConPTY child shell
/// for a single terminal pane. Exposes methods the GPUI view calls to
/// feed input, query state, and pull the latest rendered frame.
pub struct RenderSession {
    conpty_key_records: bool,
    renderer: Mutex<Renderer>,
    frame: Mutex<crate::vt::RenderFrame>,
    vt: Arc<VtScreen>,
    transcript: Arc<Mutex<TranscriptBuffer>>,
    conpty: Arc<ConPty>,
    shell_cwd: Option<PathBuf>,
    config: Mutex<RendererConfig>,
    /// Logical (96-DPI) font size. Settings can update it while the pane is
    /// alive; DPI changes use the latest value rather than the construction
    /// time value.
    base_font_size_px: Mutex<f32>,
    dpi: AtomicU32,
    /// A live metrics change must be reconciled with VT and ConPTY geometry.
    /// Kept explicit so a partial resize failure is retried by the next
    /// prepaint instead of leaving the renderer and child process desynced.
    geometry_sync_pending: AtomicBool,
    /// When a local user action mutates terminal state (typing, paste,
    /// mouse selection), the next render should prefer the freshest
    /// frame over the lowest-latency non-blocking staging drain. This
    /// avoids showing the stale pre-input frame for one more prepaint.
    low_latency_requested: AtomicBool,
    /// PTY-driven visible updates often arrive one frame after the user
    /// input that triggered them. Keep low-latency mode armed until the
    /// VT generation reaches this target so shell echo/prompt redraws
    /// can still take the freshest-frame path.
    low_latency_generation_target: AtomicU64,
    /// Typing and paste arrive as short bursts, not isolated edges.
    /// Keep the freshest-frame path enabled briefly across that burst so
    /// follow-on echoed generations don't fall back to the stale-frame
    /// path in the middle of one interactive run.
    low_latency_burst_until: Mutex<Option<Instant>>,
    /// Pixel remainder from high-resolution wheels / trackpads. We only
    /// ask libghostty-vt or alternate-screen apps to scroll whole rows,
    /// so fractional deltas accumulate here instead of turning every
    /// tiny touchpad event into a full-row jump.
    scroll_remainder: Mutex<ScrollRemainder>,
}

unsafe impl Send for RenderSession {}
unsafe impl Sync for RenderSession {}

/// Keyboard modifiers held at the time of a mouse event.
///
/// We don't import GPUI's `Modifiers` here because `con-ghostty` must
/// stay independent of the UI crate on Windows. The view layer copies
/// the three bits we care about (shift/alt/control) into this struct.
/// `platform` (the Win key / cmd key) is not part of terminal mouse
/// protocols or meaningful for xterm shift-bypass semantics, so it's
/// deliberately omitted.
#[derive(Debug, Default, Clone, Copy)]
pub struct MouseEventMods {
    pub shift: bool,
    pub alt: bool,
    pub control: bool,
}

impl From<MouseEventMods> for VtMouseModifiers {
    fn from(modifiers: MouseEventMods) -> Self {
        Self {
            shift: modifiers.shift,
            control: modifiers.control,
            alt: modifiers.alt,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum MouseDownRoute {
    Ignored,
    LocalSelection,
    TerminalCapture,
}

impl RenderSession {
    const LOW_LATENCY_BURST_WINDOW: Duration = Duration::from_millis(750);
    const UNCHANGED_FRAME_LOG_THRESHOLD_MS: f64 = 2.0;

    /// Build a renderer + VT parser + ConPTY child shell.
    ///
    /// `wake` is invoked from the ConPTY reader thread after every
    /// chunk of bytes is fed into the VT parser. The view passes a
    /// closure that pokes a GPUI prepaint via `cx.notify()`, so freshly
    /// arrived shell output paints on the next frame instead of waiting
    /// for the next user input event. Without this hook, the prompt
    /// pwsh prints after `Enter` would sit in the grid until something
    /// else woke the view (mouse move, key press, focus change).
    pub fn new<W>(
        width_px: u32,
        height_px: u32,
        dpi: u32,
        config: RendererConfig,
        shell: String,
        cwd: Option<PathBuf>,
        initial_output: Option<Vec<u8>>,
        enable_program_resume: bool,
        scrollback: crate::vt::ScrollbackLimits,
        clipboard_write_enabled: bool,
        desktop_notification_policy: Arc<DesktopNotificationPolicy>,
        wake: W,
    ) -> Result<Self>
    where
        W: Fn() + Send + Sync + 'static,
    {
        let base_font_size_px = config.font_size_px;
        let current_dpi = if dpi == 0 { 96 } else { dpi };

        let mut renderer_config = config.clone();
        renderer_config.initial_width = width_px.max(1);
        renderer_config.initial_height = height_px.max(1);
        renderer_config.font_size_px = scale_font_size(base_font_size_px, current_dpi);

        log::info!(
            "RenderSession::new size={}x{} dpi={} font_px={:.2}",
            renderer_config.initial_width,
            renderer_config.initial_height,
            current_dpi,
            renderer_config.font_size_px,
        );

        let renderer = Renderer::new(&renderer_config).context("Renderer::new failed")?;
        let (cols, rows) = renderer.grid_for_dimensions(&renderer_config);
        log::info!("RenderSession: grid {cols}x{rows}");

        let prepared_conpty = ConPty::prepare().context("prepare ConPTY pipes failed")?;
        let vt_writer = prepared_conpty.writer();
        let accept_vt_replies = Arc::new(AtomicBool::new(false));
        let accept_vt_replies_in_callback = accept_vt_replies.clone();
        let vt = Arc::new(
            VtScreen::new_with_limits(
                cols,
                rows,
                renderer_config.theme.as_ref(),
                scrollback,
                Some(Arc::new(move |bytes, class| {
                    if !accept_vt_replies_in_callback.load(Ordering::Acquire) {
                        return Ok(());
                    }
                    vt_writer.write_all(bytes, class)
                })),
            )
            .context("VtScreen::new failed")?,
        );
        vt.set_clipboard_write_policy(clipboard_write_policy(clipboard_write_enabled));
        vt.set_desktop_notification_policy(desktop_notification_policy);
        vt.set_clipboard_write_enabled(clipboard_write_enabled)
            .map_err(anyhow::Error::msg)?;
        let metrics = renderer.metrics();
        let cell_width_px = metrics.cell_width_px.max(1);
        let cell_height_px = metrics.cell_height_px.max(1);
        // The renderer already owns an initial render target of the requested
        // size, so initialize only libghostty's pixel geometry here. Waiting
        // for the next size change leaves cell-based Kitty placements at 0px
        // indefinitely when the pane opens at its final dimensions.
        vt.resize(cols, rows, cell_width_px, cell_height_px)
            .context("initial VtScreen::resize failed")?;
        vt.set_mouse_geometry(
            renderer_config.initial_width,
            renderer_config.initial_height,
            cell_width_px,
            cell_height_px,
        )
        .context("initial mouse geometry failed")?;
        let transcript = Arc::new(Mutex::new(TranscriptBuffer::default()));
        if let Some(output) = initial_output
            .as_deref()
            .filter(|output| !output.is_empty())
        {
            vt.feed(output);
            transcript.lock().push(output);
        }
        // Replaying a restored transcript must not inject stale query
        // responses into the new shell. Enable replies only after replay,
        // while the child process still cannot have emitted output.
        accept_vt_replies.store(true, Ordering::Release);
        let resume_environment = (enable_program_resume
            && con_process::current_process_is_unelevated())
        .then(PtyResumeEnvironment::new)
        .transpose()
        .context("generate OSC 7577 environment")?;
        if let Some(environment) = &resume_environment {
            vt.enable_program_resume_capture(environment.token().to_owned())?;
        }

        let vt_for_pty = vt.clone();
        let vt_for_exit = vt.clone();
        let transcript_for_pty = transcript.clone();
        let wake_for_pty: Arc<dyn Fn() + Send + Sync> = Arc::new(wake);
        let wake_for_exit = wake_for_pty.clone();
        let shell_cwd = resolve_shell_cwd(cwd);
        log::info!(
            "RenderSession: spawning ConPTY shell={shell} cwd={shell_cwd:?} \
             cell={cell_width_px}x{cell_height_px}"
        );
        let conpty = prepared_conpty
            .spawn_with_program_resume(
                &shell,
                shell_cwd.as_deref(),
                PtySize { cols, rows },
                resume_environment.as_ref(),
                move |bytes| {
                    let start = perf_trace_enabled().then(Instant::now);
                    transcript_for_pty.lock().push(bytes);
                    vt_for_pty.feed(bytes);
                    let feed_elapsed = start.map(|t| t.elapsed());
                    wake_for_pty();
                    if let Some(elapsed) = feed_elapsed {
                        log::info!(target: "con::perf", "conpty_output ingest_ms={:.3}",
                            elapsed.as_secs_f64() * 1000.0);
                    }
                },
                move || {
                    vt_for_exit.push_program_event(crate::ProgramStatusEvent::ProcessExit);
                    wake_for_exit();
                },
            )
            .context("ConPty::spawn failed")?;
        let conpty = Arc::new(conpty);

        Ok(Self {
            conpty_key_records: std::env::var_os("CON_WIN32_INPUT")
                .is_some_and(|value| value == "1"),
            renderer: Mutex::new(renderer),
            frame: Mutex::default(),
            vt,
            transcript,
            conpty,
            shell_cwd,
            config: Mutex::new(renderer_config),
            base_font_size_px: Mutex::new(base_font_size_px),
            dpi: AtomicU32::new(current_dpi),
            geometry_sync_pending: AtomicBool::new(false),
            low_latency_requested: AtomicBool::new(false),
            low_latency_generation_target: AtomicU64::new(0),
            low_latency_burst_until: Mutex::new(None),
            scroll_remainder: Mutex::new(ScrollRemainder::default()),
        })
    }

    /// Render one frame. `Rendered` returns freshly-read BGRA bytes;
    /// `Unchanged` means "nothing moved, reuse the last image".
    pub fn render_frame(&self, blink: &mut CursorBlink, focused: bool) -> Result<RenderOutcome> {
        self.render_frame_with_surface(blink, focused, None)
    }

    /// Try a synchronous GPU handoff before staging a CPU image.
    pub fn render_frame_with_surface(
        &self,
        blink: &mut CursorBlink,
        focused: bool,
        sink: Option<&mut dyn FnMut(Option<usize>) -> bool>,
    ) -> Result<RenderOutcome> {
        let prof_started = perf_trace_enabled().then(Instant::now);
        let renderer = self.renderer.lock();
        let config = self.config.lock().clone();
        let snapshot_started = perf_trace_enabled().then(Instant::now);
        let mut frame = self.frame.lock();
        let Some(snapshot) = self.vt.refresh_frame(&mut frame) else {
            return Ok(RenderOutcome::Pending);
        };
        // Blink changes do not mutate VT generation. Include the cursor row
        // in partial readbacks on both edges, including when it disappears.
        if snapshot.cursor.visible && !snapshot.dirty_rows.contains(&snapshot.cursor.row) {
            snapshot.dirty_rows.push(snapshot.cursor.row);
            snapshot.dirty_rows.sort_unstable();
        }
        snapshot.cursor = blink.update(snapshot.cursor, focused, Instant::now());
        let snapshot_ms = snapshot_started
            .map(|started| started.elapsed().as_secs_f64() * 1000.0)
            .unwrap_or(0.0);
        let immediate = self.low_latency_requested.swap(false, Ordering::AcqRel);
        let target_generation = self.low_latency_generation_target.load(Ordering::Acquire);
        let generation_ready = target_generation != 0 && snapshot.generation >= target_generation;
        let burst_active = self.burst_low_latency_active();
        let prefer_latest = immediate || generation_ready || burst_active;
        let render_started = perf_trace_enabled().then(Instant::now);
        let outcome = renderer.render_with_surface(snapshot, &config, prefer_latest, sink)?;
        self.vt.acknowledge_snapshot(snapshot.generation);
        let render_ms = render_started
            .map(|started| started.elapsed().as_secs_f64() * 1000.0)
            .unwrap_or(0.0);
        if generation_ready && !matches!(outcome, RenderOutcome::Pending) {
            self.low_latency_generation_target
                .store(0, Ordering::Release);
        }
        if let Some(started) = prof_started {
            let total_ms = started.elapsed().as_secs_f64() * 1000.0;
            let outcome_name = match &outcome {
                RenderOutcome::Surface => "surface",
                RenderOutcome::Rendered { .. } => "rendered",
                RenderOutcome::Pending => "pending",
                RenderOutcome::Unchanged => "unchanged",
            };
            let should_log = perf_trace_verbose()
                || !matches!(outcome, RenderOutcome::Unchanged)
                || prefer_latest
                || total_ms >= Self::UNCHANGED_FRAME_LOG_THRESHOLD_MS;
            if should_log {
                log::info!(
                    target: "con::perf",
                    "win_render_frame generation={} rows={} cols={} prefer_latest={} outcome={} snapshot_ms={:.3} render_ms={:.3} total_ms={:.3}",
                    snapshot.generation,
                    snapshot.rows,
                    snapshot.cols,
                    prefer_latest,
                    outcome_name,
                    snapshot_ms,
                    render_ms,
                    total_ms,
                );
            }
        }
        Ok(outcome)
    }

    /// Apply a new physical-pixel size. Idempotent for same dimensions.
    pub fn resize(&self, width_px: u32, height_px: u32) -> Result<()> {
        if width_px == 0 || height_px == 0 {
            return Ok(());
        }
        let mut renderer = self.renderer.lock();
        renderer
            .resize(width_px, height_px)
            .context("Renderer::resize failed")?;
        let metrics = renderer.metrics();
        let config = self.config.lock();
        let (cols, rows) = renderer.grid_for_dimensions(&config);
        drop(config);
        let cell_width_px = metrics.cell_width_px.max(1);
        let cell_height_px = metrics.cell_height_px.max(1);
        drop(renderer);

        self.vt
            .resize(cols, rows, cell_width_px, cell_height_px)
            .context("VtScreen::resize failed")?;
        self.vt
            .set_mouse_geometry(width_px, height_px, cell_width_px, cell_height_px)
            .context("mouse geometry resize failed")?;
        self.conpty
            .resize(PtySize { cols, rows })
            .context("ConPty::resize failed")?;
        self.geometry_sync_pending.store(false, Ordering::Release);
        log::debug!(
            "RenderSession::resize -> {width_px}x{height_px} grid={cols}x{rows} \
             cell={cell_width_px}x{cell_height_px}"
        );
        Ok(())
    }

    /// Live update of the user-visible theme + window opacity.
    ///
    /// `theme` (when present) replaces libghostty's default fg/bg/palette
    /// so SGR colors resolve to the user's palette without restarting
    /// the pane. `background_opacity` is stored on the renderer config
    /// and read on every frame — the renderer rewrites the sentinel
    /// alpha=0 default-bg cells to `opacity*255` and pre-multiplies the
    /// clear color, so the cell grid composites over Mica / DComp at the
    /// requested level. Bumping the VT generation forces the next
    /// prepaint to repaint with the new colors / opacity.
    pub fn set_appearance(&self, theme: Option<&ThemeColors>, background_opacity: f32) {
        let clamped_opacity = background_opacity.clamp(0.0, 1.0);
        let mut config = self.config.lock();
        let opacity_changed = (config.background_opacity - clamped_opacity).abs() > f32::EPSILON;
        config.background_opacity = clamped_opacity;
        if let Some(theme) = theme {
            // Margins (pixels outside the cell grid) paint from
            // `clear_color`, so a theme switch that only rewrites the
            // palette would leave the border showing the previous
            // theme's background. Mirror what `WindowsGhosttyApp::
            // update_appearance` does at session construction.
            config.apply_theme(theme);
            // `set_theme` bumps the VT generation itself, so the next
            // prepaint re-runs draw_cells with the new palette + new
            // clear_color + any new opacity.
            self.vt.set_theme(theme);
        } else {
            config.theme = None;
            // An opacity-only change doesn't touch the VT screen, so
            // the renderer's `needs_draw` gate (keyed on
            // snapshot.generation ⨁ selection) would otherwise serve
            // a stale cached frame until the next VT byte arrives.
            // Force a generation bump so the change is visible now.
            if opacity_changed {
                self.vt.bump_generation();
            }
        }
    }

    /// Apply a live font change, rebuild cell metrics, and resize both the VT
    /// and ConPTY grid. The settings panel updates existing sessions, so only
    /// changing the app-level template is not sufficient.
    pub fn set_font(
        &self,
        font_family: &str,
        font_fallback: &[String],
        font_size_px: f32,
    ) -> Result<()> {
        let logical_size = font_size_px.max(1.0);
        let dpi = self.dpi.load(Ordering::Acquire).max(1);
        let physical_size = scale_font_size(logical_size, dpi);
        {
            let config = self.config.lock();
            if config.font_family == font_family
                && config.font_fallback == font_fallback
                && (config.font_size_px - physical_size).abs() <= f32::EPSILON
            {
                return Ok(());
            }
        }

        let (width, height) = {
            let renderer = self.renderer.lock();
            renderer
                .rebuild_atlas(font_family, font_fallback, physical_size)
                .context("rebuild_atlas on font change failed")?;
            renderer.dimensions_px()
        };
        *self.base_font_size_px.lock() = logical_size;
        {
            let mut config = self.config.lock();
            config.font_family = font_family.to_string();
            config.font_fallback = font_fallback.to_vec();
            config.font_size_px = physical_size;
        }
        self.geometry_sync_pending.store(true, Ordering::Release);
        // Renderer::resize is idempotent for unchanged pixel dimensions, but
        // this method still re-derives the grid from the new atlas metrics.
        self.resize(width, height)?;
        self.vt.bump_generation();
        log::info!(
            "RenderSession::set_font family={font_family:?} logical_px={logical_size:.2} physical_px={physical_size:.2}"
        );
        Ok(())
    }

    /// Whether a metrics change still needs to reach VT and ConPTY.
    pub fn geometry_sync_pending(&self) -> bool {
        self.geometry_sync_pending.load(Ordering::Acquire)
    }

    /// Notify of a DPI change. Rebuilds the glyph atlas at the new
    /// physical font size and re-derives the cell grid. Follow with a
    /// `resize` to match the new physical dimensions.
    pub fn set_dpi(&self, dpi: u32) -> Result<()> {
        let new_dpi = dpi.max(1);
        let renderer = self.renderer.lock();
        let prev = self.dpi.load(Ordering::Acquire);
        if prev == new_dpi {
            return Ok(());
        }
        let new_font = scale_font_size(*self.base_font_size_px.lock(), new_dpi);
        let (family, fallback) = {
            let config = self.config.lock();
            (config.font_family.clone(), config.font_fallback.clone())
        };
        renderer
            .rebuild_atlas(&family, &fallback, new_font)
            .context("rebuild_atlas on DPI change failed")?;
        let mut config = self.config.lock();
        config.font_size_px = new_font;
        self.dpi.store(new_dpi, Ordering::Release);
        log::info!("RenderSession::set_dpi {prev} -> {new_dpi} font_px={new_font:.2}");
        Ok(())
    }

    /// Current cell metrics (in physical pixels). Used by the GPUI view
    /// to translate mouse coordinates to cell addresses.
    pub fn metrics(&self) -> CellMetrics {
        self.renderer.lock().metrics()
    }

    pub fn vt(&self) -> &Arc<VtScreen> {
        &self.vt
    }

    pub fn is_alive(&self) -> bool {
        self.conpty.is_alive() && !self.vt.is_write_desynchronized()
    }

    pub(crate) fn take_program_resume_reader(&self) -> Option<crate::ProgramResumeRead> {
        let root = self.root_identity()?;
        let reports = match self.vt.take_program_resume_reports() {
            Ok(reports) if reports.is_empty() => return None,
            Ok(reports) => reports,
            Err(error) => return Some(Box::new(move || Err(error))),
        };
        let cwd = self.shell_cwd.clone();
        Some(Box::new(move || verify_resume_reports(root, cwd, reports)))
    }

    pub fn program_resume_context(&self) -> Option<uuid::Uuid> {
        self.conpty.program_resume_context()
    }

    pub fn root_identity(&self) -> Option<crate::process::ProcessIdentity> {
        self.conpty.root_identity()
    }

    pub fn is_decckm(&self) -> bool {
        self.vt.is_decckm()
    }

    pub fn mouse_tracking_active(&self) -> bool {
        self.vt.mouse_tracking_active()
    }

    /// Send UTF-8 text to the child shell. Handles the ConPTY Enter
    /// quirk (shell expects CR, not LF).
    pub fn write_input(&self, text: &str) -> Result<()> {
        self.write_text_input(text, false)
    }

    pub fn send_text(&self, text: &str) -> Result<()> {
        self.write_text_input(text, true)
    }

    fn write_text_input(&self, text: &str, user_input: bool) -> Result<()> {
        self.scroll_viewport_to_bottom();
        self.request_low_latency_after_next_generation();
        let bytes: std::borrow::Cow<[u8]> = if text.as_bytes().contains(&b'\n') {
            std::borrow::Cow::Owned(text.replace('\n', "\r").into_bytes())
        } else {
            std::borrow::Cow::Borrowed(text.as_bytes())
        };
        if user_input {
            self.vt.write_user_input(&bytes)
        } else {
            self.vt.write_input(&bytes)
        }
        .context("failed to queue ConPTY input")
    }

    pub fn send_key(&self, event: &VtKeyEvent<'_>) -> Result<VtKeyOutcome> {
        let outcome = if self.conpty_key_records {
            self.vt.send_conpty_key(event)?
        } else {
            self.vt.send_key(event)?
        };
        if outcome.output_accepted {
            self.scroll_viewport_to_bottom();
            self.request_low_latency_after_next_generation();
        }
        Ok(outcome)
    }

    pub fn paste_text(
        &self,
        text: &str,
        source: VtPasteSource,
        confirm_unsafe_paste: bool,
    ) -> Result<VtPasteResult> {
        let result = self.vt.paste_text(text, source, confirm_unsafe_paste)?;
        if result == VtPasteResult::Accepted {
            self.scroll_viewport_to_bottom();
            self.request_low_latency_after_next_generation();
        }
        Ok(result)
    }

    pub fn clear_screen_and_scrollback(&self) {
        self.vt.clear_screen_and_scrollback();
        self.request_low_latency_present();
    }

    /// Mouse-down at the given surface position.
    ///
    /// Xterm convention: Shift bypasses mouse tracking so the user can
    /// always select text, even when a TUI has `set mouse=a` on. When
    /// tracking is off or Shift is held, we drive local selection (left
    /// button only — non-left buttons never drive selection); otherwise
    /// Ghostty encodes the press using the terminal's active mouse protocol.
    /// Shift+single-click with an existing selection extends from the original
    /// anchor; repeated clicks retain the platform's word/line behavior.
    /// The return value records the chosen route so the view can preserve it
    /// through drag/release. A captured event stays on the terminal route even
    /// when the active protocol legitimately emits zero bytes.
    pub fn mouse_down(
        &self,
        button: VtMouseButton,
        point: SelectionPoint,
        geometry: SelectionGeometry,
        mods: MouseEventMods,
        click_count: u8,
    ) -> MouseDownRoute {
        if self.vt.mouse_tracking_active() && !mods.shift {
            self.vt.selection_cancel_gesture();
            return match self.send_terminal_mouse_event(
                VtMouseAction::Press,
                Some(button),
                point,
                mods,
            ) {
                Ok(output_written) => {
                    if output_written {
                        self.request_low_latency_after_next_generation();
                    }
                    MouseDownRoute::TerminalCapture
                }
                Err(err) => {
                    log::debug!("windows terminal mouse press failed: {err:#}");
                    MouseDownRoute::Ignored
                }
            };
        }
        if button != VtMouseButton::Left {
            // Non-left buttons never drive local selection; when tracking
            // is off the click is simply not consumed by the terminal.
            return MouseDownRoute::Ignored;
        }
        self.request_low_latency_present();
        let result = self
            .vt
            .selection_press(point, geometry, click_count, mods.shift);
        match result {
            Ok(()) => MouseDownRoute::LocalSelection,
            Err(err) => {
                log::debug!("windows terminal selection press failed: {err:#}");
                self.vt.selection_cancel_gesture();
                MouseDownRoute::Ignored
            }
        }
    }

    /// Mouse-moved at the given surface position while a button is held.
    ///
    /// Ghostty applies the active mode's motion gate and same-cell deduplication.
    /// `local_selection` preserves the route chosen for the matching press,
    /// even if the child changes mouse modes while the button remains held.
    pub fn mouse_drag(
        &self,
        button: VtMouseButton,
        point: SelectionPoint,
        geometry: SelectionGeometry,
        mods: MouseEventMods,
        local_selection: bool,
    ) -> SelectionAutoscroll {
        if !local_selection {
            match self.send_terminal_mouse_event(VtMouseAction::Motion, Some(button), point, mods) {
                Ok(true) => self.request_low_latency_after_next_generation(),
                Ok(false) => {}
                Err(err) => log::debug!("windows terminal mouse drag failed: {err:#}"),
            }
            return SelectionAutoscroll::None;
        }
        if button != VtMouseButton::Left {
            return SelectionAutoscroll::None;
        }
        self.request_low_latency_present();
        match self.vt.selection_drag(point, geometry) {
            Ok(autoscroll) => autoscroll,
            Err(err) => {
                log::debug!("windows terminal selection drag failed: {err:#}");
                self.vt.selection_cancel_gesture();
                SelectionAutoscroll::None
            }
        }
    }

    /// Finish the route chosen for a pointer press.
    pub fn mouse_up(
        &self,
        button: VtMouseButton,
        point: Option<SelectionPoint>,
        mods: MouseEventMods,
        local_selection: bool,
    ) -> bool {
        if local_selection {
            if button != VtMouseButton::Left {
                return false;
            }
            self.request_low_latency_present();
            let point = point.map(|point| (point.col, point.row));
            if let Err(err) = self.vt.selection_release(point) {
                log::debug!("windows terminal selection release failed: {err:#}");
                self.vt.selection_cancel_gesture();
            }
            return false;
        }

        let Some(point) = point else {
            return false;
        };
        match self.send_terminal_mouse_event(VtMouseAction::Release, Some(button), point, mods) {
            Ok(output_written) => {
                if output_written {
                    self.request_low_latency_after_next_generation();
                }
                output_written
            }
            Err(err) => {
                log::debug!("windows terminal mouse release failed: {err:#}");
                false
            }
        }
    }

    pub fn selection_autoscroll_tick(
        &self,
        point: SelectionPoint,
        geometry: SelectionGeometry,
    ) -> SelectionAutoscrollUpdate {
        match self.vt.selection_autoscroll_tick(point, geometry) {
            Ok(update) => {
                if update.changed {
                    self.request_low_latency_present();
                }
                update
            }
            Err(err) => {
                log::debug!("windows terminal selection autoscroll failed: {err:#}");
                self.vt.selection_cancel_gesture();
                SelectionAutoscrollUpdate::default()
            }
        }
    }

    /// Report pointer motion with no button held. Ghostty emits this only for
    /// DECSET 1003 and deduplicates cell formats internally.
    pub fn mouse_hover(&self, point: SelectionPoint, mods: MouseEventMods) -> bool {
        if !self.vt.mouse_tracking_active() {
            return false;
        }
        match self.send_terminal_mouse_event(VtMouseAction::Motion, None, point, mods) {
            Ok(output_written) => {
                if output_written {
                    self.request_low_latency_after_next_generation();
                }
                output_written
            }
            Err(err) => {
                log::debug!("windows terminal mouse hover failed: {err:#}");
                false
            }
        }
    }

    fn send_terminal_mouse_event(
        &self,
        action: VtMouseAction,
        button: Option<VtMouseButton>,
        point: SelectionPoint,
        mods: MouseEventMods,
    ) -> Result<bool> {
        self.vt
            .send_mouse_event(VtMouseEvent {
                action,
                button,
                modifiers: mods.into(),
                surface_x_px: point.surface_x_px as f32,
                surface_y_px: point.surface_y_px as f32,
            })
            .map(|outcome| outcome.output_written)
    }

    /// Cancel any in-flight drag (used on focus loss).
    pub fn cancel_drag(&self) {
        self.vt.selection_cancel_gesture();
    }

    /// Mouse-wheel report using the terminal's active protocol. Shift bypass is
    /// handled by the view so users can still scroll Con's own scrollback.
    pub fn forward_wheel(&self, point: SelectionPoint, delta_y: f32, mods: MouseEventMods) {
        if delta_y.abs() < f32::EPSILON {
            return;
        }
        let button = if delta_y > 0.0 {
            VtMouseButton::Button4
        } else {
            VtMouseButton::Button5
        };
        match self.send_terminal_mouse_event(VtMouseAction::Press, Some(button), point, mods) {
            Ok(true) => self.request_low_latency_after_next_generation(),
            Ok(false) => {}
            Err(err) => log::debug!("windows terminal mouse wheel failed: {err:#}"),
        }
    }

    /// Scroll the terminal viewport when the shell did not request
    /// mouse-wheel events. Mirrors Ghostty's native behavior:
    ///
    /// - alternate screen + alternate-scroll mode sends cursor keys to
    ///   apps such as less/vim that did not enable explicit mouse
    ///   tracking
    /// - otherwise the primary-screen viewport scrolls through
    ///   libghostty-vt's scrollback
    ///
    /// GPUI follows the terminal/editor convention used by Zed: a
    /// positive vertical scroll delta means "scroll up". libghostty-vt's
    /// viewport API uses the opposite sign: negative rows are up.
    pub fn scroll_viewport_or_alt_screen(&self, delta_y_px: f32, allow_alt_screen_keys: bool) {
        if delta_y_px.abs() < f32::EPSILON {
            return;
        }

        let alternate_screen = self.vt.is_alternate_screen();
        let rows = self.scroll_rows_for_delta(delta_y_px, alternate_screen);
        if rows == 0 {
            return;
        }

        if allow_alt_screen_keys && alternate_screen && self.vt.is_alt_scroll() {
            self.send_scroll_as_cursor_keys(rows);
            return;
        }

        if self
            .vt
            .scroll_viewport_delta(viewport_delta_for_scroll_rows(rows))
        {
            self.request_low_latency_present();
        }
    }

    pub fn scrollbar(&self) -> Option<GhosttyScrollbar> {
        self.vt.scrollbar()
    }

    /// IME queries must follow the displayed grid without extracting VT cells
    /// or waiting behind the renderer. Before first paint there is no anchor.
    pub fn frame_cursor_cell(&self) -> Option<(u16, u16, CellMetrics)> {
        let renderer = self.renderer.try_lock()?;
        let frame = self.frame.try_lock()?;
        let snapshot = frame.as_ref()?;
        Some((
            snapshot.cursor.col.min(snapshot.cols.checked_sub(1)?),
            snapshot.cursor.row.min(snapshot.rows.checked_sub(1)?),
            renderer.metrics(),
        ))
    }

    pub fn snapshot_scrollbar(&self) -> Option<(u64, Option<GhosttyScrollbar>)> {
        self.vt.snapshot_scrollbar()
    }

    pub fn generation(&self) -> u64 {
        self.vt.generation()
    }

    /// Scroll by `rows` in libghostty-vt's viewport convention.
    ///
    /// `vt.scroll_viewport_delta` treats negative rows as up / older history
    /// and positive rows as down / newer history. GPUI wheel rows use the
    /// opposite sign, so GPUI callers must convert with
    /// `viewport_delta_for_scroll_rows` before calling this method.
    pub fn scroll_viewport_rows(&self, rows: isize) {
        self.scroll_remainder.lock().reset();
        if self.vt.scroll_viewport_delta(rows) {
            self.request_low_latency_present();
        }
    }

    /// Return the viewport to the prompt before writing user input.
    pub fn scroll_viewport_to_bottom(&self) {
        self.scroll_remainder.lock().reset();
        if self.vt.scroll_viewport_bottom() {
            self.request_low_latency_present();
        }
    }

    /// Snap to a scrollbar offset and forward the resulting libghostty-vt
    /// signed delta through `scroll_viewport_rows`.
    ///
    /// Offsets use scrollbar coordinates: `0` is oldest scrollback and
    /// `total - len` is the live tail.
    pub fn scroll_viewport_to_offset(&self, target_offset: u64) {
        let Some(scrollbar) = self.vt.scrollbar() else {
            return;
        };
        let max_offset = scrollbar.total.saturating_sub(scrollbar.len);
        let target = target_offset.min(max_offset);
        let delta = target as i128 - scrollbar.offset.min(max_offset) as i128;
        if delta == 0 {
            return;
        }
        let rows = delta.clamp(isize::MIN as i128, isize::MAX as i128) as isize;
        self.scroll_viewport_rows(rows);
    }

    fn scroll_rows_for_delta(&self, delta_y_px: f32, alternate_screen: bool) -> isize {
        let cell_height_px = self.metrics().cell_height_px.max(1) as f32;
        self.scroll_remainder
            .lock()
            .rows_for_delta(delta_y_px, cell_height_px, alternate_screen)
    }

    fn send_scroll_as_cursor_keys(&self, rows: isize) {
        let Some(seq) = cursor_key_for_scroll_rows(rows, self.vt.is_decckm()) else {
            return;
        };
        self.request_low_latency_after_next_generation();
        for _ in 0..rows.unsigned_abs() {
            if let Err(err) = self.vt.write_input(seq.as_bytes()) {
                log::debug!("windows terminal alternate-scroll write failed: {err}");
                break;
            }
        }
    }

    pub fn has_selection(&self) -> bool {
        self.vt.has_selection()
    }

    /// Extract the current selection as text. Returns `None` when
    /// nothing is selected.
    pub fn selection_text(&self) -> Option<String> {
        self.vt.selection_text()
    }

    pub fn take_selection_text(&self) -> Option<String> {
        self.vt.take_selection_text()
    }

    pub fn read_screen_text(&self, max_lines: usize) -> Vec<String> {
        snapshot_to_lines(&self.vt.snapshot(), max_lines)
    }

    pub fn title(&self) -> Option<String> {
        self.vt.title()
    }

    pub fn take_bell(&self) -> bool {
        self.vt.take_bell()
    }

    pub fn progress(&self) -> Option<crate::TerminalProgress> {
        self.vt.progress()
    }

    pub fn take_program_events(&self) -> Vec<crate::ProgramStatusEvent> {
        self.vt.take_program_events()
    }

    pub fn set_clipboard_write_enabled(&self, enabled: bool) -> Result<(), String> {
        self.vt.set_clipboard_write_enabled(enabled)
    }

    pub fn take_clipboard_write(&self) -> Option<String> {
        self.vt.take_clipboard_write()
    }

    pub fn take_desktop_notification(&self) -> Option<crate::DesktopNotification> {
        self.vt.take_desktop_notification()
    }

    pub fn current_dir(&self) -> Option<String> {
        self.vt.current_dir().or_else(|| {
            self.shell_cwd
                .as_ref()
                .map(|cwd| cwd.to_string_lossy().to_string())
        })
    }

    pub fn read_recent_lines(&self, max_lines: usize) -> Vec<String> {
        let snapshot = self.transcript.lock().snapshot();
        snapshot.recent_lines(max_lines)
    }

    pub fn search_text(&self, pattern: &str, limit: usize) -> Vec<(usize, String)> {
        let snapshot = self.transcript.lock().snapshot();
        snapshot.search(pattern, limit)
    }

    pub fn clear_selection(&self) {
        self.vt.clear_selection();
    }

    pub fn dimensions_px(&self) -> (u32, u32) {
        self.renderer.lock().dimensions_px()
    }

    fn request_low_latency_present(&self) {
        self.arm_low_latency_burst();
        self.low_latency_requested.store(true, Ordering::Release);
    }

    fn request_low_latency_after_next_generation(&self) {
        self.arm_low_latency_burst();
        let target = self.vt.generation().wrapping_add(1).max(1);
        self.low_latency_generation_target
            .store(target, Ordering::Release);
    }

    fn arm_low_latency_burst(&self) {
        *self.low_latency_burst_until.lock() =
            Some(Instant::now() + Self::LOW_LATENCY_BURST_WINDOW);
    }

    fn burst_low_latency_active(&self) -> bool {
        let now = Instant::now();
        let mut guard = self.low_latency_burst_until.lock();
        match *guard {
            Some(deadline) if now <= deadline => true,
            Some(_) => {
                *guard = None;
                false
            }
            None => false,
        }
    }
}

fn resolve_shell_cwd(cwd: Option<PathBuf>) -> Option<PathBuf> {
    if let Some(cwd) = cwd {
        if is_valid_shell_cwd(&cwd) {
            return Some(cwd);
        }
        log::warn!("Ignoring invalid ConPTY cwd: {cwd:?}");
    }
    default_shell_cwd()
}

fn default_shell_cwd() -> Option<PathBuf> {
    let home = std::env::var_os("USERPROFILE")
        .map(PathBuf::from)
        .or_else(|| {
            let drive = std::env::var_os("HOMEDRIVE")?;
            let path = std::env::var_os("HOMEPATH")?;
            let mut full = PathBuf::from(drive);
            full.push(Path::new(&path));
            Some(full)
        })
        .or_else(|| std::env::var_os("HOME").map(PathBuf::from));
    home.filter(|path| is_valid_shell_cwd(path)).or_else(|| {
        let tmp = std::env::temp_dir();
        is_valid_shell_cwd(&tmp).then_some(tmp)
    })
}

fn is_valid_shell_cwd(path: &Path) -> bool {
    path.is_absolute() && path.is_dir()
}

fn scale_font_size(logical_px: f32, dpi: u32) -> f32 {
    logical_px * (dpi as f32) / 96.0
}

fn verify_resume_reports(
    root: con_process::ProcessIdentity,
    cwd: Option<PathBuf>,
    reports: Vec<ResumeReport>,
) -> Result<Vec<crate::VerifiedResumeReport>> {
    let candidates = con_process::descendants_batch(std::slice::from_ref(&root))
        .pop()
        .unwrap_or_default();
    Ok(reports
        .into_iter()
        .filter_map(|report| {
            let pid = report.pid.get();
            let process = if pid == root.pid {
                &root
            } else {
                &candidates
                    .iter()
                    .find(|process| process.identity.pid == pid)?
                    .identity
            };
            if !con_process::is_current_user_process(process) {
                return None;
            }
            Some((
                ResumeOwner {
                    pid: report.pid,
                    started_at: process.started_at,
                },
                report,
                cwd.clone(),
            ))
        })
        .collect())
}
