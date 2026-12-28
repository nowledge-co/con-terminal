//! Safe wrapper around ghostty's embedded C API.
//!
//! Uses the macOS platform: creates an NSView for ghostty to render into
//! via its GPU-accelerated Metal renderer. State (title, pwd) is received
//! through action callbacks, not polling.
//!
//! Design invariants:
//! - `ghostty_init` is called exactly once per process (via `std::sync::Once`)
//! - Each `GhosttyTerminal` has its own `TerminalState` via per-surface userdata
//! - Clipboard callbacks are always set (ghostty dereferences them without null checks)
//! - The GhosttyApp must be ticked from the main thread (Metal rendering)

use std::collections::VecDeque;
use std::ffi::{CStr, CString};
use std::os::raw::c_void;
use std::os::unix::fs::{FileTypeExt, MetadataExt};

use crate::resume_capture::{CAPTURE_BYTES, Capture};
use con_terminal::program_resume::{PtyResumeEnvironment, ReportAction, ResumeOwner};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicPtr, AtomicU64, Ordering};
use std::sync::{Arc, Once};
use std::time::Instant;

use dispatch::Queue;
use parking_lot::Mutex;

use crate::program_events::{self, ProgramStatusEvent};
use crate::{
    CLIPBOARD_WRITE_LIMIT_BYTES, ClipboardWritePolicy, TERMINAL_PROGRESS_TIMEOUT, TerminalProgress,
    clipboard_write_policy, ffi,
};

const DEFAULT_GHOSTTY_FONT_FAMILY: &str = "Ioskeley Mono";
// Con does not ship Ghostty's `+ssh-cache` CLI helper. Do not advertise
// `ssh-terminfo` until Con has an equivalent cache implementation.
const CON_SHELL_INTEGRATION_FEATURES: &str = "no-cursor,ssh-env";

fn sanitize_font_family_for_ghostty(font_family: &str) -> &str {
    let trimmed = font_family.trim();
    if trimmed.is_empty() || trimmed.starts_with('.') {
        DEFAULT_GHOSTTY_FONT_FAMILY
    } else {
        trimmed
    }
}

// ── Theme colors for ghostty config ──────────────────────────

/// Terminal colors in a format ghostty understands.
/// Decoupled from con-terminal's TerminalTheme to avoid cross-crate dependency.
#[derive(Debug, Clone)]
pub struct TerminalColors {
    pub foreground: [u8; 3],
    pub background: [u8; 3],
    pub palette: [[u8; 3]; 16],
}

/// Effective values read back from Ghostty after parsing, includes, host
/// policy overrides, and finalization have all run.
#[derive(Debug, Clone)]
pub struct NativeAppearance {
    pub foreground: [u8; 3],
    pub background: [u8; 3],
    pub palette: [[u8; 3]; 256],
    pub font_size: f32,
    pub background_opacity: f64,
    /// Ghostty's i16 C representation: a nonnegative radius, or a negative
    /// sentinel for a native-app Liquid Glass material.
    pub background_blur: i16,
}

impl TerminalColors {
    fn append_config(&self, s: &mut String) {
        s.push_str(&format!(
            "background = {:02x}{:02x}{:02x}\n",
            self.background[0], self.background[1], self.background[2]
        ));
        s.push_str(&format!(
            "foreground = {:02x}{:02x}{:02x}\n",
            self.foreground[0], self.foreground[1], self.foreground[2]
        ));
        for (i, c) in self.palette.iter().enumerate() {
            s.push_str(&format!(
                "palette = {}={:02x}{:02x}{:02x}\n",
                i, c[0], c[1], c[2]
            ));
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct GhosttyConfigPatch {
    pub colors: Option<TerminalColors>,
    pub shell: Option<String>,
    pub font_family: Option<String>,
    pub font_fallback: Option<Vec<String>>,
    pub font_size: Option<f32>,
    pub background_opacity: Option<f32>,
    pub background_opacity_cells: Option<bool>,
    pub background_blur: Option<bool>,
    pub cursor_style: Option<String>,
    pub background_image: Option<String>,
    pub background_image_opacity: Option<f32>,
    pub background_image_position: Option<String>,
    pub background_image_fit: Option<String>,
    pub background_image_repeat: Option<bool>,
    pub clipboard_write: Option<bool>,
}

impl GhosttyConfigPatch {
    fn merge(&mut self, patch: &GhosttyConfigPatch) {
        if let Some(colors) = &patch.colors {
            self.colors = Some(colors.clone());
        }
        if let Some(shell) = &patch.shell {
            self.shell = Some(shell.clone());
        }
        if let Some(font_family) = &patch.font_family {
            self.font_family = Some(font_family.clone());
        }
        if let Some(font_fallback) = &patch.font_fallback {
            self.font_fallback = Some(font_fallback.clone());
        }
        if let Some(font_size) = patch.font_size {
            self.font_size = Some(font_size);
        }
        if let Some(background_opacity) = patch.background_opacity {
            self.background_opacity = Some(background_opacity);
        }
        if let Some(background_opacity_cells) = patch.background_opacity_cells {
            self.background_opacity_cells = Some(background_opacity_cells);
        }
        if let Some(background_blur) = patch.background_blur {
            self.background_blur = Some(background_blur);
        }
        if let Some(cursor_style) = &patch.cursor_style {
            self.cursor_style = Some(cursor_style.clone());
        }
        if let Some(background_image) = &patch.background_image {
            self.background_image = Some(background_image.clone());
        }
        if let Some(background_image_opacity) = patch.background_image_opacity {
            self.background_image_opacity = Some(background_image_opacity);
        }
        if let Some(background_image_position) = &patch.background_image_position {
            self.background_image_position = Some(background_image_position.clone());
        }
        if let Some(background_image_fit) = &patch.background_image_fit {
            self.background_image_fit = Some(background_image_fit.clone());
        }
        if let Some(background_image_repeat) = patch.background_image_repeat {
            self.background_image_repeat = Some(background_image_repeat);
        }
        if let Some(clipboard_write) = patch.clipboard_write {
            self.clipboard_write = Some(clipboard_write);
        }
    }

    fn to_config_string(&self, include_host_policy: bool) -> Result<String, String> {
        fn quoted(value: &str, field: &str) -> Result<String, String> {
            if value.bytes().any(|byte| matches!(byte, b'\r' | b'\n' | 0)) {
                return Err(format!("{field} contains a forbidden control character"));
            }
            // Ghostty's config lexer treats quoted values literally; unlike Rust's
            // Debug formatter it does not interpret backslash escape sequences.
            Ok(format!("\"{value}\""))
        }
        let mut s = String::with_capacity(512);
        if let Some(colors) = &self.colors {
            colors.append_config(&mut s);
        }
        if let Some(shell) = &self.shell {
            s.push_str(&format!("command = {}\n", quoted(shell, "command")?));
        }
        if let Some(font_family) = &self.font_family {
            let font_family = sanitize_font_family_for_ghostty(font_family);
            s.push_str("font-family = \"\"\n");
            s.push_str(&format!(
                "font-family = {}\n",
                quoted(font_family, "font family")?
            ));
            let primary_is_bundled = font_family.eq_ignore_ascii_case(DEFAULT_GHOSTTY_FONT_FAMILY);
            if let Some(font_fallback) = &self.font_fallback {
                for family in font_fallback {
                    let family = sanitize_font_family_for_ghostty(family);
                    if family.eq_ignore_ascii_case(DEFAULT_GHOSTTY_FONT_FAMILY) {
                        continue;
                    }
                    if !family.eq_ignore_ascii_case(font_family) {
                        s.push_str(&format!(
                            "font-family = {}\n",
                            quoted(family, "font fallback")?
                        ));
                    }
                }
            }
            if !primary_is_bundled {
                s.push_str(&format!(
                    "font-family = {}\n",
                    quoted(DEFAULT_GHOSTTY_FONT_FAMILY, "bundled font")?
                ));
            }
        }
        if let Some(font_size) = self.font_size {
            s.push_str(&format!("font-size = {:.2}\n", font_size));
        }
        if let Some(background_opacity) = self.background_opacity {
            s.push_str(&format!(
                "background-opacity = {:.2}\n",
                background_opacity.clamp(0.0, 1.0)
            ));
        }
        if let Some(background_opacity_cells) = self.background_opacity_cells {
            s.push_str(&format!(
                "background-opacity-cells = {}\n",
                background_opacity_cells
            ));
        }
        if let Some(background_blur) = self.background_blur {
            s.push_str(&format!("background-blur = {}\n", background_blur));
        }
        if let Some(cursor_style) = &self.cursor_style {
            s.push_str(&format!("cursor-style = {}\n", cursor_style));
        }
        if !include_host_policy && let Some(enabled) = self.clipboard_write {
            s.push_str(if enabled {
                "clipboard-write = allow\n"
            } else {
                "clipboard-write = deny\n"
            });
        }
        if include_host_policy {
            // Disable ghostty shell-integration cursor override so con's
            // cursor-style setting is respected. Ghostty's integration
            // unconditionally forces a bar cursor at prompts otherwise.
            // Keep ssh-env compatibility. ssh-terminfo is intentionally omitted:
            // Ghostty's shell integration would invoke a missing
            // `ghostty +ssh-cache` helper from Con's app bundle.
            s.push_str("shell-integration-features = ");
            s.push_str(CON_SHELL_INTEGRATION_FEATURES);
            s.push('\n');
            // Plain links already display their target as terminal text. Restrict
            // host-side previews to OSC 8, whose visible label can differ from the
            // producer-controlled URI and therefore needs an explicit preview.
            s.push_str("link-previews = osc8\n");
            // Ghostty routes its own copy-on-select through the same
            // `write_clipboard` callback as OSC 52, and `write_clipboard_callback`
            // gates that callback by the clipboard-write setting. A user gesture
            // must not depend on that setting, so `ghostty_view.rs` copies the
            // selection on left release and Ghostty's variant stays off. Middle
            // clicks are never forwarded to Ghostty (the host view only wires
            // left/right), so pin `ignore` rather than inherit a default that
            // Ghostty 1.4 (ghostty-org/ghostty#12604) already flipped once.
            s.push_str("copy-on-select = none\n");
            s.push_str("middle-click-action = ignore\n");
            // No clipboard-read permission UI exists yet. Reject application reads
            // before accessing NSPasteboard; user-initiated paste is independent.
            s.push_str("clipboard-read = deny\n");
            // `true` is the host default, not permission to upgrade an authored deny.
            // Only an explicit host denial is policy and must be emitted last.
            if self.clipboard_write == Some(false) {
                s.push_str("clipboard-write = deny\n");
                s.push_str("clipboard-write-limit-bytes = 0\n");
            } else {
                s.push_str(&format!(
                    "clipboard-write-limit-bytes = {CLIPBOARD_WRITE_LIMIT_BYTES}\n"
                ));
            }
        }
        if let Some(background_image) = &self.background_image {
            s.push_str(&format!(
                "background-image = {}\n",
                quoted(background_image, "background image")?
            ));
            if let Some(background_image_opacity) = self.background_image_opacity {
                s.push_str(&format!(
                    "background-image-opacity = {:.2}\n",
                    background_image_opacity.max(0.0)
                ));
            }
            if let Some(background_image_position) = &self.background_image_position {
                s.push_str(&format!(
                    "background-image-position = {}\n",
                    background_image_position
                ));
            }
            if let Some(background_image_fit) = &self.background_image_fit {
                s.push_str(&format!(
                    "background-image-fit = {}\n",
                    background_image_fit
                ));
            }
            if let Some(background_image_repeat) = self.background_image_repeat {
                s.push_str(&format!(
                    "background-image-repeat = {}\n",
                    background_image_repeat
                ));
            }
        }
        Ok(s)
    }
}

#[derive(Debug, Clone)]
struct NativeConfigSource {
    text: String,
    base_dir: PathBuf,
}

struct OwnedGhosttyConfig(ffi::ghostty_config_t);

impl Drop for OwnedGhosttyConfig {
    fn drop(&mut self) {
        unsafe { ffi::ghostty_config_free(self.0) }
    }
}

struct PrivateConfigFile(PathBuf);

impl PrivateConfigFile {
    fn create(base_dir: &Path, text: &str) -> Result<Self, String> {
        if !base_dir.is_absolute() {
            return Err("native Ghostty config base directory must be absolute".into());
        }
        if !base_dir.is_dir() {
            return Err(format!(
                "native Ghostty config base directory does not exist: {}",
                base_dir.display()
            ));
        }
        for attempt in 0..32u32 {
            let nonce = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos();
            let path = base_dir.join(format!(
                ".con-ghostty-{}-{nonce}-{attempt}.conf",
                std::process::id()
            ));
            let mut options = std::fs::OpenOptions::new();
            options.write(true).create_new(true);
            #[cfg(unix)]
            {
                use std::os::unix::fs::OpenOptionsExt;
                options.mode(0o600);
            }
            match options.open(&path) {
                Ok(mut file) => {
                    use std::io::Write;
                    if let Err(error) = file.write_all(text.as_bytes()) {
                        let _ = std::fs::remove_file(&path);
                        return Err(format!(
                            "write native Ghostty config in {}: {error}",
                            base_dir.display()
                        ));
                    }
                    return Ok(Self(path));
                }
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(error) => {
                    return Err(format!(
                        "create private native Ghostty config in {}: {error}",
                        base_dir.display()
                    ));
                }
            }
        }
        Err(format!(
            "could not allocate private native Ghostty config in {}",
            base_dir.display()
        ))
    }
}

impl Drop for PrivateConfigFile {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

fn build_ghostty_config(
    defaults: &GhosttyConfigPatch,
    source: Option<&NativeConfigSource>,
    overrides: &GhosttyConfigPatch,
) -> Result<OwnedGhosttyConfig, String> {
    let config = unsafe { ffi::ghostty_config_new() };
    if config.is_null() {
        return Err("ghostty_config_new returned null".into());
    }
    let owned = OwnedGhosttyConfig(config);
    let mut generated_paths = Vec::new();
    let mut load =
        |text: &str, dir: &Path, recursive: bool, label: &'static str| -> Result<(), String> {
            if text.is_empty() {
                return Ok(());
            }
            let file = PrivateConfigFile::create(dir, text)?;
            let path = file
                .0
                .to_str()
                .ok_or("native Ghostty config path is not UTF-8")?;
            let cpath =
                CString::new(path).map_err(|e| format!("native Ghostty config path: {e}"))?;
            unsafe { ffi::ghostty_config_load_file(config, cpath.as_ptr()) };
            if recursive {
                unsafe { ffi::ghostty_config_load_recursive_files(config) };
            }
            generated_paths.push((path.to_owned(), label));
            Ok(())
        };
    let runtime_dir = source
        .map(|s| s.base_dir.as_path())
        .unwrap_or_else(|| Path::new("/tmp"));
    // Con's constructor values are fallbacks. Native source is then replayed,
    // explicit runtime overrides follow it, and immutable host policy is last.
    // Let alternate-screen programs carry their edge colors into fractional
    // grid padding. Load as a default, never override an explicit native choice.
    let defaults_text = format!(
        "window-padding-color = extend\n{}",
        defaults.to_config_string(false)?
    );
    load(&defaults_text, runtime_dir, false, "generated defaults")?;
    if let Some(source) = source {
        load(
            &source.text,
            &source.base_dir,
            true,
            "generated native configuration",
        )?;
    }
    load(
        &overrides.to_config_string(false)?,
        runtime_dir,
        false,
        "generated runtime overrides",
    )?;
    let mut policy = GhosttyConfigPatch::default().to_config_string(true)?;
    if source.is_some() && overrides.font_family.is_none() {
        // Native font choices do not pass through the portable patch builder,
        // which otherwise appends Con's bundled Nerd Font itself.
        policy.push_str(&format!("font-family = {DEFAULT_GHOSTTY_FONT_FAMILY}\n"));
    }
    load(&policy, runtime_dir, false, "generated host policy")?;
    unsafe { ffi::ghostty_config_finalize(config) };
    let count = unsafe { ffi::ghostty_config_diagnostics_count(config) };
    if count != 0 {
        let mut error = format!("Ghostty configuration rejected with {count} diagnostic(s)");
        for index in 0..count {
            let diagnostic = unsafe { ffi::ghostty_config_get_diagnostic(config, index) };
            // SAFETY: valid indices return NUL-terminated strings owned by
            // `config`. Copy before `owned` drops; never free them separately.
            let message = unsafe { CStr::from_ptr(diagnostic.message) }.to_string_lossy();
            error.push('\n');
            // Replace only the location prefix of our private files. Included
            // paths and message contents retain their upstream provenance.
            if let Some((label, location)) = generated_paths.iter().find_map(|(path, label)| {
                message
                    .strip_prefix(path)
                    .filter(|rest| rest.starts_with(':'))
                    .map(|rest| (*label, rest))
            }) {
                error.push_str(label);
                error.push_str(location);
            } else {
                error.push_str(&message);
            }
        }
        return Err(error);
    }
    Ok(owned)
}

/// Validate native Ghostty configuration without creating an app or shell.
/// Relative includes and theme paths are resolved from `base_dir`.
pub fn validate_native_config(
    text: impl Into<String>,
    base_dir: impl AsRef<Path>,
) -> Result<NativeAppearance, String> {
    ensure_ghostty_init()?;
    let source = NativeConfigSource {
        text: text.into(),
        base_dir: base_dir.as_ref().to_path_buf(),
    };
    let config = build_ghostty_config(
        &GhosttyConfigPatch::default(),
        Some(&source),
        &GhosttyConfigPatch::default(),
    )?;
    effective_appearance(config.0)
}

fn effective_appearance(config: ffi::ghostty_config_t) -> Result<NativeAppearance, String> {
    unsafe fn get<T: Default>(config: ffi::ghostty_config_t, key: &str) -> Result<T, String> {
        let mut value = T::default();
        if unsafe {
            ffi::ghostty_config_get(
                config,
                (&mut value as *mut T).cast(),
                key.as_ptr().cast(),
                key.len(),
            )
        } {
            Ok(value)
        } else {
            Err(format!("Ghostty config does not expose {key}"))
        }
    }
    let foreground: ffi::ghostty_config_color_s = unsafe { get(config, "foreground")? };
    let background: ffi::ghostty_config_color_s = unsafe { get(config, "background")? };
    let palette: ffi::ghostty_config_palette_s = unsafe { get(config, "palette")? };
    Ok(NativeAppearance {
        foreground: [foreground.r, foreground.g, foreground.b],
        background: [background.r, background.g, background.b],
        palette: palette.colors.map(|color| [color.r, color.g, color.b]),
        font_size: unsafe { get(config, "font-size")? },
        background_opacity: unsafe { get(config, "background-opacity")? },
        background_blur: unsafe { get(config, "background-blur")? },
    })
}

fn normalize_cursor_style(style: &str) -> &'static str {
    match style.trim().to_ascii_lowercase().as_str() {
        "block" => "block",
        "underline" => "underline",
        "block_hollow" | "block-hollow" | "hollow" => "block_hollow",
        _ => "bar",
    }
}

// ── Per-surface state updated by action callbacks ───────────

/// Signal emitted when ghostty fires COMMAND_FINISHED (OSC 133;D).
/// Consumed once by `take_command_finished()`.
pub struct CommandFinishedSignal {
    pub exit_code: Option<i32>,
    pub duration: std::time::Duration,
}

/// A completed command from COMMAND_FINISHED, stored in history ring buffer.
#[derive(Debug, Clone)]
pub struct CommandRecord {
    pub exit_code: Option<i32>,
    pub duration: std::time::Duration,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GhosttyScrollbar {
    pub total: u64,
    pub offset: u64,
    pub len: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GhosttySplitDirection {
    Right,
    Down,
    Left,
    Up,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GhosttySurfaceEvent {
    SplitRequest(GhosttySplitDirection),
    OpenUrl(String),
    /// An OSC 8 hyperlink was clicked. The URL is terminal-authored and must
    /// be validated before it is opened.
    OpenOsc8Url(String),
    /// The OSC 8 hyperlink under the pointer changed (`None` = no link).
    Osc8LinkHoverChanged(Option<String>),
    PwdChanged(String),
    StartSearch(String),
    EndSearch,
    SearchTotal(Option<usize>),
    SearchSelected(Option<usize>),
}

/// Terminal state received via ghostty action callbacks.
/// Each GhosttyTerminal has its own instance, stored as surface userdata.
pub struct TerminalState {
    notification_source: uuid::Uuid,
    pub title: Option<String>,
    pub pwd: Option<String>,
    pub needs_render: bool,
    pub bell_pending: bool,
    pub progress: Option<TerminalProgress>,
    pub progress_updated_at: Option<Instant>,
    pub child_exited: bool,
    /// Last exit code from COMMAND_FINISHED (persists across commands).
    pub last_exit_code: Option<i32>,
    /// Last command duration from COMMAND_FINISHED.
    pub last_command_duration: Option<std::time::Duration>,
    /// One-shot signal for the most recent COMMAND_FINISHED.
    /// Set by action callback, consumed by terminal_exec handler.
    pub command_finished_signal: Option<CommandFinishedSignal>,
    /// Circular buffer of recent command completions (last 20).
    pub command_history: Vec<CommandRecord>,
    /// Whether a command is currently running (between command_start and command_finished).
    /// Set true when we write a command to PTY, cleared by COMMAND_FINISHED.
    pub is_busy: bool,
    /// Monotonic counter incremented whenever input is sent into the PTY.
    pub input_generation: u64,
    /// The latest input generation that was followed by a shell command finish event.
    pub last_command_finished_input_generation: u64,
    /// Surface handle — stored so clipboard callbacks can complete requests.
    pub surface: ffi::ghostty_surface_t,
    clipboard_write_policy: Arc<ClipboardWritePolicy>,
    /// The pinned paste API invokes confirmation synchronously. A denied
    /// request must not acknowledge a completed program's notification.
    paste_denied: bool,
    /// Pending host-side events emitted by Ghostty actions for this surface.
    pub pending_events: VecDeque<GhosttySurfaceEvent>,
    /// OSC 8 URI under the pointer. Ghostty reports it on every mouse move
    /// while hovering; this lets us emit an event only when it changes.
    hovered_osc8_link_url: Option<String>,
    /// Latest viewport scrollbar state emitted by Ghostty.
    pub scrollbar: Option<GhosttyScrollbar>,
    /// Coalesced pointer updates, consumed on the UI thread. These are not
    /// queued events: only the final shape/visibility in a tick matters.
    pub mouse_shape: Option<i32>,
    pub mouse_visible: Option<bool>,
    program_events: program_events::ProgramStatusBuffer,
    resume_capture: Option<Capture>,
}

const MAX_COMMAND_HISTORY: usize = 20;

impl Default for TerminalState {
    fn default() -> Self {
        Self {
            notification_source: uuid::Uuid::new_v4(),
            title: None,
            pwd: None,
            needs_render: false,
            bell_pending: false,
            progress: None,
            progress_updated_at: None,
            child_exited: false,
            last_exit_code: None,
            last_command_duration: None,
            command_finished_signal: None,
            command_history: Vec::with_capacity(MAX_COMMAND_HISTORY),
            is_busy: false,
            input_generation: 0,
            last_command_finished_input_generation: 0,
            surface: std::ptr::null_mut(),
            clipboard_write_policy: Arc::new(ClipboardWritePolicy::new(false)),
            pending_events: VecDeque::new(),
            paste_denied: false,
            hovered_osc8_link_url: None,
            scrollbar: None,
            mouse_shape: None,
            program_events: program_events::ProgramStatusBuffer::default(),
            resume_capture: None,
            mouse_visible: None,
        }
    }
}

impl TerminalState {
    /// Progress expires even when the child has stopped emitting callbacks.
    pub fn live_progress(&mut self) -> Option<TerminalProgress> {
        let progress = self.progress?;
        if self
            .progress_updated_at
            .is_some_and(|updated_at| updated_at.elapsed() < TERMINAL_PROGRESS_TIMEOUT)
        {
            return Some(progress);
        }
        self.progress = None;
        self.progress_updated_at = None;
        None
    }

    /// Records the OSC 8 link under the pointer and queues a hover event if
    /// it differs from the previous one.
    fn set_hovered_osc8_link(&mut self, url: Option<&str>) {
        if self.hovered_osc8_link_url.as_deref() == url {
            return;
        }
        self.hovered_osc8_link_url = url.map(str::to_owned);
        self.pending_events
            .push_back(GhosttySurfaceEvent::Osc8LinkHoverChanged(
                self.hovered_osc8_link_url.clone(),
            ));
    }
}

pub type StateRef = Arc<Mutex<TerminalState>>;

// ── One-time global init ────────────────────────────────────

static GHOSTTY_INIT: Once = Once::new();
static mut GHOSTTY_INIT_RESULT: i32 = -1;

fn perf_trace_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        std::env::var_os("CON_GHOSTTY_PROFILE").is_some_and(|v| !v.is_empty() && v != "0")
    })
}

fn ensure_ghostty_init() -> Result<(), String> {
    ensure_resources_dir_env();

    GHOSTTY_INIT.call_once(|| {
        let ret = unsafe { ffi::ghostty_init(0, std::ptr::null_mut()) };
        unsafe { GHOSTTY_INIT_RESULT = ret };
    });
    let ret = unsafe { GHOSTTY_INIT_RESULT };
    if ret != 0 {
        Err(format!("ghostty_init failed with code {}", ret))
    } else {
        Ok(())
    }
}

fn ensure_resources_dir_env() {
    if std::env::var_os("GHOSTTY_RESOURCES_DIR").is_some() {
        return;
    }

    let resources_dir = installed_app_ghostty_resources_dir().or_else(|| {
        let resources_dir = option_env!("CON_GHOSTTY_RESOURCES_DIR")?;
        Path::new(resources_dir)
            .is_dir()
            .then(|| PathBuf::from(resources_dir))
    });

    let Some(resources_dir) = resources_dir else {
        return;
    };

    // SAFETY: this runs during Ghostty initialization before the app spins up
    // worker threads, so mutating process env here is acceptable.
    unsafe {
        std::env::set_var("GHOSTTY_RESOURCES_DIR", resources_dir);
    }
}

fn installed_app_ghostty_resources_dir() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    installed_app_ghostty_resources_dir_for_exe(&exe)
}

fn installed_app_ghostty_resources_dir_for_exe(exe: &Path) -> Option<PathBuf> {
    for ancestor in exe.ancestors() {
        if ancestor.extension().is_some_and(|ext| ext == "app") {
            let resources_root = ancestor.join("Contents/Resources");
            let ghostty_dir = resources_root.join("ghostty");
            let terminfo_dir = resources_root.join("terminfo");
            if ghostty_dir.is_dir() && has_xterm_ghostty_terminfo(&terminfo_dir) {
                return Some(ghostty_dir);
            }
        }
    }
    None
}

fn has_xterm_ghostty_terminfo(terminfo_dir: &Path) -> bool {
    // Compiled terminfo databases normally bucket `xterm-ghostty` by either
    // its first byte in hex (`78`) or first character (`x`). Check those
    // directly so startup does not walk the whole bundled database.
    for bucket in ["78", "x"] {
        if terminfo_dir.join(bucket).join("xterm-ghostty").is_file() {
            return true;
        }
    }

    // Keep a compatibility fallback for alternate tic layouts, but only after
    // the known O(1) bundle layouts fail.
    contains_file_named(terminfo_dir, std::ffi::OsStr::new("xterm-ghostty"))
}

fn contains_file_named(dir: &Path, file_name: &std::ffi::OsStr) -> bool {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return false;
    };

    for entry in entries.flatten() {
        let Ok(file_type) = entry.file_type() else {
            continue;
        };
        if file_type.is_file() && entry.file_name() == file_name {
            return true;
        }
        if file_type.is_dir() && contains_file_named(&entry.path(), file_name) {
            return true;
        }
    }

    false
}

// ── GhosttyApp — singleton managing all surfaces ────────────

/// Global ghostty application context. One per process.
///
/// Must be ticked from the main thread — ghostty's Metal renderer
/// requires main thread access on macOS.
pub struct GhosttyApp {
    app: ffi::ghostty_app_t,
    // Box prevents the runtime_config from being moved while ghostty holds a pointer.
    _runtime_config: Box<ffi::ghostty_runtime_config_s>,
    defaults: GhosttyConfigPatch,
    overrides: Mutex<GhosttyConfigPatch>,
    native_source: Mutex<Option<NativeConfigSource>>,
    effective_appearance: Arc<Mutex<Option<NativeAppearance>>>,
    wake_handle: Arc<GhosttyWakeHandle>,
}

struct GhosttyWakeHandle {
    app: AtomicPtr<c_void>,
    tick_scheduled: AtomicBool,
    generation: AtomicU64,
    clipboard_write_policy: Arc<ClipboardWritePolicy>,
    effective_appearance: Arc<Mutex<Option<NativeAppearance>>>,
}

impl Default for GhosttyWakeHandle {
    fn default() -> Self {
        Self {
            app: AtomicPtr::new(std::ptr::null_mut()),
            tick_scheduled: AtomicBool::new(false),
            generation: AtomicU64::new(0),
            clipboard_write_policy: Arc::new(ClipboardWritePolicy::new(false)),
            effective_appearance: Arc::new(Mutex::new(None)),
        }
    }
}

impl GhosttyApp {
    /// Validate native Ghostty configuration without creating an app or shell.
    pub fn validate_native_config(
        text: impl Into<String>,
        base_dir: impl AsRef<Path>,
    ) -> Result<NativeAppearance, String> {
        validate_native_config(text, base_dir)
    }

    /// Create a new ghostty app with the given terminal colors.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        colors: Option<&TerminalColors>,
        shell: Option<&str>,
        font_family: Option<&str>,
        font_fallback: Option<&[String]>,
        font_size: Option<f32>,
        background_opacity: Option<f32>,
        background_blur: Option<bool>,
        cursor_style: Option<&str>,
        background_image: Option<&str>,
        background_image_opacity: Option<f32>,
        background_image_position: Option<&str>,
        background_image_fit: Option<&str>,
        background_image_repeat: Option<bool>,
        clipboard_write_enabled: bool,
    ) -> Result<Self, String> {
        ensure_ghostty_init()?;

        let appearance = GhosttyConfigPatch {
            colors: colors.cloned(),
            shell: shell.map(ToOwned::to_owned),
            font_family: font_family.map(ToOwned::to_owned),
            font_fallback: font_fallback.map(ToOwned::to_owned),
            font_size,
            background_opacity,
            background_opacity_cells: background_opacity.map(|opacity| opacity < 0.999),
            background_blur,
            cursor_style: cursor_style
                .map(normalize_cursor_style)
                .map(ToOwned::to_owned),
            background_image: background_image.map(ToOwned::to_owned),
            background_image_opacity,
            background_image_position: background_image_position.map(ToOwned::to_owned),
            background_image_fit: background_image_fit.map(ToOwned::to_owned),
            background_image_repeat,
            clipboard_write: Some(clipboard_write_enabled),
        };
        let config = build_ghostty_config(&appearance, None, &GhosttyConfigPatch::default())?;
        let effective_appearance = Arc::new(Mutex::new(Some(effective_appearance(config.0)?)));

        let wake_handle = Arc::new(GhosttyWakeHandle {
            clipboard_write_policy: clipboard_write_policy(clipboard_write_enabled),
            effective_appearance: Arc::clone(&effective_appearance),
            ..GhosttyWakeHandle::default()
        });
        let runtime_config = Box::new(ffi::ghostty_runtime_config_s {
            userdata: Arc::as_ptr(&wake_handle) as *mut c_void,
            supports_selection_clipboard: false,
            wakeup_cb: Some(wakeup_callback),
            action_cb: Some(action_callback),
            // These MUST be Some — ghostty dereferences them without null checks.
            read_clipboard_cb: Some(read_clipboard_callback),
            confirm_read_clipboard_cb: Some(confirm_read_clipboard_callback),
            write_clipboard_cb: Some(write_clipboard_callback),
            close_surface_cb: Some(close_surface_callback),
            program_status: true,
            program_status_cb: Some(program_status_callback),
        });

        let app = unsafe { ffi::ghostty_app_new(&*runtime_config as *const _, config.0) };

        if app.is_null() {
            return Err("ghostty_app_new returned null".into());
        }
        // The callback runs on Ghostty's IO thread and only touches its
        // bounded surface queue. Surface destruction joins that thread.
        unsafe {
            ffi::ghostty_app_set_unknown_osc_callback(
                app,
                CAPTURE_BYTES,
                Some(unknown_osc_callback),
            );
        }
        wake_handle
            .app
            .store(app.cast::<c_void>(), Ordering::Release);

        Ok(Self {
            app,
            _runtime_config: runtime_config,
            defaults: appearance,
            overrides: Mutex::new(GhosttyConfigPatch::default()),
            native_source: Mutex::new(None),
            effective_appearance,
            wake_handle,
        })
    }

    /// Drive the ghostty event loop.
    ///
    /// **Must be called from the main thread** — ghostty's Metal renderer
    /// and AppKit operations require it.
    pub fn tick(&self) {
        unsafe { ffi::ghostty_app_tick(self.app) }
    }

    /// Monotonic counter bumped after every Ghostty wakeup-driven app tick.
    pub fn wake_generation(&self) -> u64 {
        self.wake_handle.generation.load(Ordering::Acquire)
    }

    /// Current configured terminal background, used by the embedding UI for
    /// short-lived native-view layout mattes before Ghostty has painted.
    pub fn background_rgb(&self) -> Option<[u8; 3]> {
        self.effective_appearance
            .lock()
            .as_ref()
            .map(|a| a.background)
    }

    /// Current configured terminal background opacity. This lets the macOS
    /// embedding layer keep short-lived AppKit backing mattes visually aligned
    /// with Ghostty's own transparent terminal background.
    pub fn background_opacity(&self) -> Option<f32> {
        self.effective_appearance
            .lock()
            .as_ref()
            .map(|a| a.background_opacity as f32)
    }

    pub fn native_appearance(&self) -> Option<NativeAppearance> {
        self.effective_appearance.lock().clone()
    }

    /// Update the app's terminal colors at runtime.
    pub fn update_colors(&self, colors: &TerminalColors) -> Result<(), String> {
        self.update_config(&GhosttyConfigPatch {
            colors: Some(colors.clone()),
            shell: None,
            font_family: None,
            font_fallback: None,
            font_size: None,
            background_opacity: None,
            background_opacity_cells: None,
            background_blur: None,
            cursor_style: None,
            background_image: None,
            background_image_opacity: None,
            background_image_position: None,
            background_image_fit: None,
            background_image_repeat: None,
            clipboard_write: None,
        })
    }

    #[allow(clippy::too_many_arguments)]
    pub fn update_appearance(
        &self,
        colors: &TerminalColors,
        font_family: &str,
        font_fallback: &[String],
        font_size: f32,
        background_opacity: f32,
        background_blur: bool,
        cursor_style: &str,
        background_image: Option<&str>,
        background_image_opacity: f32,
        background_image_position: Option<&str>,
        background_image_fit: Option<&str>,
        background_image_repeat: bool,
    ) -> Result<(), String> {
        self.update_config(&GhosttyConfigPatch {
            colors: Some(colors.clone()),
            shell: None,
            font_family: Some(font_family.to_string()),
            font_fallback: Some(font_fallback.to_vec()),
            font_size: Some(font_size),
            background_opacity: Some(background_opacity),
            background_opacity_cells: Some(background_opacity < 0.999),
            background_blur: Some(background_blur),
            cursor_style: Some(normalize_cursor_style(cursor_style).to_string()),
            background_image: background_image.map(ToOwned::to_owned),
            background_image_opacity: background_image.map(|_| background_image_opacity),
            background_image_position: background_image_position.map(ToOwned::to_owned),
            background_image_fit: background_image_fit.map(ToOwned::to_owned),
            background_image_repeat: background_image.map(|_| background_image_repeat),
            clipboard_write: None,
        })
    }

    pub fn update_config(&self, patch: &GhosttyConfigPatch) -> Result<(), String> {
        let mut overrides = self.overrides.lock();
        let mut merged = overrides.clone();
        merged.merge(patch);
        let source = self.native_source.lock();
        let config = build_ghostty_config(&self.defaults, source.as_ref(), &merged)?;
        let effective = effective_appearance(config.0)?;
        *self.effective_appearance.lock() = Some(effective);
        unsafe {
            ffi::ghostty_app_update_config(self.app, config.0);
        }
        *overrides = merged;
        Ok(())
    }

    /// Parse and apply native Ghostty configuration text. `base_dir` must be
    /// the original absolute source directory so relative `config-file`,
    /// theme, font, and image paths retain native Ghostty semantics.
    pub fn apply_native_config(
        &self,
        text: impl Into<String>,
        base_dir: impl AsRef<Path>,
    ) -> Result<NativeAppearance, String> {
        let source = NativeConfigSource {
            text: text.into(),
            base_dir: base_dir.as_ref().to_path_buf(),
        };
        // A full native reload starts a new authored snapshot. Runtime patches
        // belong to the prior snapshot and are deliberately reset.
        let config = build_ghostty_config(
            &self.defaults,
            Some(&source),
            &GhosttyConfigPatch::default(),
        )?;
        let effective = effective_appearance(config.0)?;
        if effective.background_blur < 0
            && self
                .effective_appearance
                .lock()
                .as_ref()
                .is_none_or(|previous| previous.background_blur != effective.background_blur)
        {
            log::warn!(
                "Liquid Glass background-blur is not supported by Con; using unblurred \
                 transparency. Use a numeric background-blur for window blur."
            );
        }
        *self.effective_appearance.lock() = Some(effective.clone());
        unsafe { ffi::ghostty_app_update_config(self.app, config.0) };
        // Ghostty checks the effective native clipboard-write policy before
        // invoking the callback. Do not retain a stale constructor denial.
        self.wake_handle.clipboard_write_policy.set_enabled(true);
        *self.overrides.lock() = GhosttyConfigPatch::default();
        *self.native_source.lock() = Some(source);
        Ok(self.native_appearance().unwrap_or(effective))
    }

    /// Set the global color scheme.
    pub fn set_color_scheme(&self, dark: bool) {
        let scheme = if dark {
            ffi::ghostty_color_scheme_e::GHOSTTY_COLOR_SCHEME_DARK
        } else {
            ffi::ghostty_color_scheme_e::GHOSTTY_COLOR_SCHEME_LIGHT
        };
        unsafe { ffi::ghostty_app_set_color_scheme(self.app, scheme) }
    }

    pub fn set_clipboard_write_enabled(&self, enabled: bool) -> Result<(), String> {
        if !enabled {
            self.wake_handle.clipboard_write_policy.set_enabled(false);
        }
        self.update_config(&GhosttyConfigPatch {
            clipboard_write: Some(enabled),
            ..Default::default()
        })?;
        if enabled {
            self.wake_handle.clipboard_write_policy.set_enabled(true);
        }
        Ok(())
    }

    /// Create a new terminal surface. The `nsview` must be a valid NSView pointer
    /// that ghostty will attach its Metal IOSurfaceLayer to.
    ///
    /// Each surface gets its own `TerminalState` for independent title/pwd tracking.
    #[cfg(target_os = "macos")]
    pub fn new_surface(
        &self,
        nsview: *mut c_void,
        scale_factor: f64,
        cwd: Option<&str>,
        restored_screen_text: Option<&[String]>,
        font_size: Option<f32>,
    ) -> Result<GhosttyTerminal, String> {
        self.new_surface_with_env(
            nsview,
            scale_factor,
            cwd,
            restored_screen_text,
            font_size,
            &[],
        )
    }

    /// Environment overrides belong to this child only. The embedding app's
    /// process environment is never mutated to select a terminal context.
    #[cfg(target_os = "macos")]
    #[allow(clippy::too_many_arguments)]
    pub fn new_surface_with_env(
        &self,
        nsview: *mut c_void,
        scale_factor: f64,
        cwd: Option<&str>,
        restored_screen_text: Option<&[String]>,
        font_size: Option<f32>,
        environment: &[(String, String)],
    ) -> Result<GhosttyTerminal, String> {
        let resume = (unsafe { libc::geteuid() } != 0)
            .then(PtyResumeEnvironment::new)
            .and_then(Result::ok);
        let mut environment = environment.to_vec();
        if let Some(resume) = &resume {
            for (key, value) in resume.variables() {
                environment.retain(|(name, _)| name != key);
                environment.push((key.to_owned(), value));
            }
        }
        let owned_environment = environment
            .iter()
            .map(|(key, value)| {
                Ok((
                    CString::new(key.as_str()).map_err(|_| "Invalid environment key")?,
                    CString::new(value.as_str()).map_err(|_| "Invalid environment value")?,
                ))
            })
            .collect::<Result<Vec<_>, String>>()?;
        let mut environment = owned_environment
            .iter()
            .map(|(key, value)| ffi::ghostty_env_var_s {
                key: key.as_ptr(),
                value: value.as_ptr(),
            })
            .collect::<Vec<_>>();
        // Per-surface state — stored as surface userdata so callbacks can
        // update the correct terminal's state. TerminalState carries a raw
        // `ghostty_surface_t`, so it is !Send/!Sync by construction; this Arc
        // only lives as Ghostty's surface userdata.
        #[allow(clippy::arc_with_non_send_sync)]
        let state: StateRef = Arc::new(Mutex::new(TerminalState {
            clipboard_write_policy: self.wake_handle.clipboard_write_policy.clone(),
            resume_capture: resume
                .as_ref()
                .map(|env| Capture::new(env.token().to_owned())),
            ..TerminalState::default()
        }));
        let surface_userdata = Box::into_raw(Box::new(state.clone())) as *mut c_void;

        let mut config = unsafe { ffi::ghostty_surface_config_new() };
        config.platform_tag =
            ffi::ghostty_platform_e::GHOSTTY_PLATFORM_MACOS as std::os::raw::c_int;
        config.platform = ffi::ghostty_platform_u {
            macos: ffi::ghostty_platform_macos_s { nsview },
        };
        config.userdata = surface_userdata;
        config.scale_factor = scale_factor;
        config.context = ffi::ghostty_surface_context_e::GHOSTTY_SURFACE_CONTEXT_TAB;
        config.font_size = font_size.unwrap_or(14.0);
        config.env_vars = environment.as_mut_ptr();
        config.env_var_count = environment.len();

        let cwd_cstr = cwd.and_then(|s| CString::new(s).ok());
        if let Some(ref s) = cwd_cstr {
            config.working_directory = s.as_ptr();
        }

        #[cfg(con_ghostty_embedded_initial_output)]
        let restored_output = restored_screen_text.and_then(restored_terminal_output);
        #[cfg(con_ghostty_embedded_initial_output)]
        if let Some(ref output) = restored_output {
            config.initial_output = output.as_ptr();
        }
        #[cfg(not(con_ghostty_embedded_initial_output))]
        let _ = restored_screen_text;

        let surface = unsafe { ffi::ghostty_surface_new(self.app, &config as *const _) };
        if surface.is_null() {
            // Clean up the userdata we allocated
            unsafe { drop(Box::from_raw(surface_userdata as *mut StateRef)) };
            return Err("ghostty_surface_new returned null".into());
        }

        // Store the surface handle so clipboard callbacks can complete requests.
        state.lock().surface = surface;

        Ok(GhosttyTerminal {
            surface,
            #[cfg(con_ghostty_surface_capture)]
            remote_capture: std::ptr::NonNull::new(surface.cast())
                .map(|handle| unsafe { remote_capture::CaptureOwner::embedded(handle) }),
            #[cfg(con_ghostty_surface_capture)]
            remote_source_id: OnceLock::new(),
            remote_input_generation: AtomicU64::new(0),
            remote_content_scale: AtomicU64::new(scale_factor.to_bits()),
            surface_owner_thread: std::thread::current().id(),
            state,
            userdata_ptr: surface_userdata,
            tty_name: Mutex::new(None),
            program_resume_context: resume.map(|env| env.context()),
        })
    }

    /// Raw app handle.
    pub fn raw(&self) -> ffi::ghostty_app_t {
        self.app
    }
}

#[cfg(con_ghostty_embedded_initial_output)]
fn restored_terminal_output(lines: &[String]) -> Option<CString> {
    CString::new(crate::restored_terminal_output_text(lines)?).ok()
}

impl Drop for GhosttyApp {
    fn drop(&mut self) {
        self.wake_handle
            .app
            .store(std::ptr::null_mut(), Ordering::Release);
        // Free the app first — this allows ghostty to run any final cleanup
        // and fire callbacks while userdata is still valid.
        unsafe { ffi::ghostty_app_free(self.app) }
    }
}

// SAFETY: GhosttyApp's C-side state is protected by ghostty's internal
// synchronization. The Rust-side runtime_config is heap-pinned and read-only.
unsafe impl Send for GhosttyApp {}
unsafe impl Sync for GhosttyApp {}

#[cfg(any(test, con_ghostty_surface_capture))]
mod remote_capture;
mod remote_input;
pub use remote_input::{NativeRemoteInput, NativeRemoteInputError};

// ── GhosttyTerminal — a single terminal surface ─────────────

/// A single ghostty terminal surface backed by GPU-accelerated Metal rendering.
///
/// Ghostty renders directly into the NSView provided at creation time.
/// Input is forwarded via the ghostty_surface_* APIs. State updates
/// (title, pwd) arrive via the per-surface action callback.
pub struct GhosttyTerminal {
    surface: ffi::ghostty_surface_t,
    #[cfg(con_ghostty_surface_capture)]
    remote_capture: Option<remote_capture::CaptureOwner>,
    #[cfg(con_ghostty_surface_capture)]
    remote_source_id: OnceLock<uuid::Uuid>,
    remote_input_generation: AtomicU64,
    remote_content_scale: AtomicU64,
    surface_owner_thread: std::thread::ThreadId,
    state: StateRef,
    /// Raw pointer to the Box<StateRef> we allocated for surface userdata.
    /// Must be recovered and freed when the terminal is dropped.
    userdata_ptr: *mut c_void,
    tty_name: Mutex<Option<String>>,
    program_resume_context: Option<uuid::Uuid>,
}

impl GhosttyTerminal {
    pub fn notification_source(&self) -> uuid::Uuid {
        self.state.lock().notification_source
    }

    pub const SUPPORTS_FOREGROUND_PROCESS_GROUP_ID: bool = true;
    pub const SUPPORTS_TTY_NAME: bool = true;

    pub fn remote_source_id(&self) -> Option<uuid::Uuid> {
        #[cfg(con_ghostty_surface_capture)]
        {
            self.remote_capture.as_ref()?;
            Some(*self.remote_source_id.get_or_init(uuid::Uuid::new_v4))
        }
        #[cfg(not(con_ghostty_surface_capture))]
        {
            None
        }
    }

    pub fn open_remote_output(
        &self,
    ) -> Option<Arc<dyn con_terminal::remote_stream::SurfaceOutput>> {
        #[cfg(con_ghostty_surface_capture)]
        {
            let output = self.remote_capture.as_ref()?.open()?;
            Some(Arc::new(output))
        }
        #[cfg(not(con_ghostty_surface_capture))]
        {
            None
        }
    }

    pub(crate) fn mark_remote_input_observed(&self) {
        if cfg!(con_ghostty_remote_input) {
            self.remote_input_generation.fetch_add(1, Ordering::Relaxed);
        }
    }

    fn mark_input_observed(&self) {
        self.mark_remote_input_observed();
        let mut state = self.state.lock();
        state.input_generation = state.input_generation.saturating_add(1);
    }

    fn note_program_key(&self) {
        let mut state = self.state.lock();
        program_events::reduce(&mut state.program_events, ProgramStatusEvent::Key);
    }

    pub fn take_program_events(&self) -> Vec<ProgramStatusEvent> {
        self.state.lock().program_events.take()
    }

    /// Trigger a draw (ghostty renders into its Metal layer).
    pub fn draw(&self) {
        unsafe { ffi::ghostty_surface_draw(self.surface) }
    }

    /// Request a refresh (marks the surface as needing redraw).
    pub fn refresh(&self) {
        unsafe { ffi::ghostty_surface_refresh(self.surface) }
    }

    /// Set the surface size in pixels.
    pub fn set_size(&self, width_px: u32, height_px: u32) {
        unsafe { ffi::ghostty_surface_set_size(self.surface, width_px, height_px) }
    }

    /// Get the current size (columns, rows, pixel dimensions, cell size).
    pub fn size(&self) -> SurfaceSize {
        let s = unsafe { ffi::ghostty_surface_size(self.surface) };
        SurfaceSize {
            columns: s.columns,
            rows: s.rows,
            width_px: s.width_px,
            height_px: s.height_px,
            cell_width_px: s.cell_width_px,
            cell_height_px: s.cell_height_px,
        }
    }

    pub fn scrollbar(&self) -> Option<GhosttyScrollbar> {
        self.state.lock().scrollbar
    }

    /// Set content scale (e.g., 2.0 for Retina).
    pub fn set_content_scale(&self, scale: f64) {
        self.remote_content_scale
            .store(scale.to_bits(), Ordering::Relaxed);
        unsafe { ffi::ghostty_surface_set_content_scale(self.surface, scale, scale) }
    }

    /// Set focus state.
    pub fn set_focus(&self, focused: bool) {
        unsafe { ffi::ghostty_surface_set_focus(self.surface, focused) }
    }

    /// Tell the renderer whether the native surface is currently visible.
    pub fn set_visible(&self, visible: bool) {
        unsafe { ffi::ghostty_surface_set_occlusion(self.surface, visible) }
    }

    /// Set color scheme (light/dark).
    pub fn set_color_scheme(&self, dark: bool) {
        let scheme = if dark {
            ffi::ghostty_color_scheme_e::GHOSTTY_COLOR_SCHEME_DARK
        } else {
            ffi::ghostty_color_scheme_e::GHOSTTY_COLOR_SCHEME_LIGHT
        };
        unsafe { ffi::ghostty_surface_set_color_scheme(self.surface, scheme) }
    }

    pub fn set_clipboard_write_enabled(&self, _enabled: bool) -> Result<(), String> {
        Ok(())
    }

    pub fn perform_binding_action(&self, action: &str) -> Result<bool, String> {
        let action = CString::new(action).map_err(|e| format!("CString: {}", e))?;
        Ok(unsafe {
            ffi::ghostty_surface_binding_action(
                self.surface,
                action.as_ptr(),
                action.as_bytes().len(),
            )
        })
    }

    pub fn search(&self, needle: &str) -> Result<bool, String> {
        self.perform_binding_action(&format!("search:{needle}"))
    }

    pub fn navigate_search_next(&self) -> Result<bool, String> {
        self.perform_binding_action("navigate_search:next")
    }

    pub fn navigate_search_previous(&self) -> Result<bool, String> {
        self.perform_binding_action("navigate_search:previous")
    }

    pub fn end_search(&self) -> Result<bool, String> {
        self.perform_binding_action("end_search")
    }

    pub fn clear_screen_and_scrollback(&self) -> Result<(), String> {
        let handled = self.perform_binding_action("clear_screen")?;
        if handled {
            Ok(())
        } else {
            Err("Ghostty rejected clear_screen binding action".to_string())
        }
    }

    pub fn request_split(&self, direction: GhosttySplitDirection) {
        let direction = match direction {
            GhosttySplitDirection::Right => {
                ffi::ghostty_action_split_direction_e::GHOSTTY_SPLIT_DIRECTION_RIGHT
            }
            GhosttySplitDirection::Down => {
                ffi::ghostty_action_split_direction_e::GHOSTTY_SPLIT_DIRECTION_DOWN
            }
            GhosttySplitDirection::Left => {
                ffi::ghostty_action_split_direction_e::GHOSTTY_SPLIT_DIRECTION_LEFT
            }
            GhosttySplitDirection::Up => {
                ffi::ghostty_action_split_direction_e::GHOSTTY_SPLIT_DIRECTION_UP
            }
        };
        unsafe { ffi::ghostty_surface_split(self.surface, direction) }
    }

    pub fn update_config(&self, patch: &GhosttyConfigPatch) -> Result<(), String> {
        let config = build_ghostty_config(&GhosttyConfigPatch::default(), None, patch)?;
        unsafe {
            ffi::ghostty_surface_update_config(self.surface, config.0);
        }
        self.refresh();
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    pub fn update_appearance(
        &self,
        colors: &TerminalColors,
        font_family: &str,
        font_fallback: &[String],
        font_size: f32,
        background_opacity: f32,
        background_blur: bool,
        cursor_style: &str,
        background_image: Option<&str>,
        background_image_opacity: f32,
        background_image_position: Option<&str>,
        background_image_fit: Option<&str>,
        background_image_repeat: bool,
    ) -> Result<(), String> {
        self.update_config(&GhosttyConfigPatch {
            colors: Some(colors.clone()),
            shell: None,
            font_family: Some(font_family.to_string()),
            font_fallback: Some(font_fallback.to_vec()),
            font_size: Some(font_size),
            background_opacity: Some(background_opacity),
            background_opacity_cells: Some(background_opacity < 0.999),
            background_blur: Some(background_blur),
            cursor_style: Some(normalize_cursor_style(cursor_style).to_string()),
            background_image: background_image.map(ToOwned::to_owned),
            background_image_opacity: background_image.map(|_| background_image_opacity),
            background_image_position: background_image_position.map(ToOwned::to_owned),
            background_image_fit: background_image_fit.map(ToOwned::to_owned),
            background_image_repeat: background_image.map(|_| background_image_repeat),
            clipboard_write: None,
        })?;
        self.refresh();
        Ok(())
    }

    /// Send a key event to the terminal. Returns true if ghostty consumed it.
    pub fn send_key(&self, key: ffi::ghostty_input_key_s) -> bool {
        self.send_key_with_origin(key, true)
    }

    fn send_key_with_origin(&self, key: ffi::ghostty_input_key_s, user_input: bool) -> bool {
        self.mark_input_observed();
        let action = key.action;
        let consumed = unsafe { ffi::ghostty_surface_key(self.surface, key) };
        if program_key_acknowledges(user_input, consumed, action) {
            self.note_program_key();
        }
        consumed
    }

    /// Send UTF-8 text input to the terminal (for composed/IME text).
    ///
    /// Note: this uses `ghostty_surface_text` which is the IME/compose pipeline.
    /// It handles printable characters but NOT control characters like `\n` or `\r`.
    /// For writing command strings with newlines, use `write_to_pty` instead.
    pub fn send_text(&self, text: &str) {
        self.mark_input_observed();
        if let Ok(cstr) = CString::new(text) {
            let len = cstr.as_bytes().len(); // excludes NUL, matches original text
            if len == 0 {
                return;
            }
            unsafe { ffi::ghostty_surface_text(self.surface, cstr.as_ptr(), len) }
            self.note_program_key();
        }
        // If text contains NUL bytes, we silently drop it — this matches
        // terminal semantics where NUL in text input is meaningless.
    }

    /// Paste user clipboard/drop text through Ghostty's paste protection.
    /// IME commits and explicit control-plane writes use their existing paths.
    pub fn paste_text(&self, text: &str) {
        let Ok(text) = CString::new(text) else {
            return;
        };
        if text.as_bytes().is_empty() {
            return;
        }
        self.mark_input_observed();
        self.state.lock().paste_denied = false;
        // Ghostty copies the NUL-terminated input before returning; its
        // confirmation callback is synchronous and fails closed below.
        unsafe {
            ffi::ghostty_surface_paste_text(self.surface, text.as_ptr(), text.as_bytes().len());
        }
        let denied = self.state.lock().paste_denied;
        if !denied {
            self.note_program_key();
        }
    }

    pub fn set_preedit(&self, text: Option<&str>) {
        let text = text.filter(|text| !text.is_empty());
        let (ptr, len) = text.map_or((std::ptr::null(), 0), |text| {
            (text.as_ptr().cast(), text.len())
        });
        unsafe { ffi::ghostty_surface_preedit(self.surface, ptr, len) }
    }

    pub fn ime_point(&self) -> ImePoint {
        let mut x = 0.0;
        let mut y = 0.0;
        let mut width = 0.0;
        let mut height = 0.0;
        unsafe {
            ffi::ghostty_surface_ime_point(self.surface, &mut x, &mut y, &mut width, &mut height);
        }
        ImePoint {
            x,
            y,
            width,
            height,
        }
    }

    /// Write raw bytes to the terminal via the key event path.
    ///
    /// All characters — both printable and control — are sent through
    /// `ghostty_surface_key`. Control characters (Enter, Tab, Escape, Backspace)
    /// use their macOS keycodes. Printable text is batched and sent via the
    /// key event's `text` field, which ghostty writes directly to the PTY as
    /// UTF-8 without bracketed-paste wrapping or control-character stripping.
    ///
    /// This is critical for TUI interaction: `ghostty_surface_text` (the IME/paste
    /// pipeline) wraps all input in bracketed paste markers (`\x1b[200~…\x1b[201~`)
    /// when the application has mode 2004 enabled (vim, neovim, etc.), and strips
    /// control characters. The key event path bypasses all of that.
    pub fn write_to_pty(&self, data: &[u8]) {
        let text = String::from_utf8_lossy(data);

        // If this looks like a command (ends with newline), mark as busy
        if text.contains('\n') {
            self.state.lock().is_busy = true;
        }

        let mut pending_text = String::new();

        for ch in text.chars() {
            if let Some(key_event) = char_to_key_event(ch) {
                // Flush any pending printable text before sending a control char
                if !pending_text.is_empty() {
                    self.send_text_as_key_event_with_origin(&pending_text, false);
                    pending_text.clear();
                }
                self.send_key_with_origin(key_event, false);
            } else {
                pending_text.push(ch);
            }
        }

        if !pending_text.is_empty() {
            self.send_text_as_key_event_with_origin(&pending_text, false);
        }
    }

    /// Send printable text through the key event path, bypassing the paste pipeline.
    ///
    /// Unlike `send_text()` which uses `ghostty_surface_text` (triggers bracketed
    /// paste wrapping in mode 2004), this sends via `ghostty_surface_key` with the
    /// `text` field set. Ghostty writes the UTF-8 directly to the PTY.
    pub fn send_text_as_key_event(&self, text: &str) {
        self.send_text_as_key_event_with_origin(text, true);
    }

    fn send_text_as_key_event_with_origin(&self, text: &str, user_input: bool) {
        if let Ok(cstr) = CString::new(text) {
            let key_event = ffi::ghostty_input_key_s {
                action: ffi::ghostty_input_action_e::GHOSTTY_ACTION_PRESS,
                mods: 0,
                consumed_mods: 0,
                keycode: 0xFFFF, // unmapped — text field carries the content
                text: cstr.as_ptr(),
                unshifted_codepoint: 0,
                composing: false,
            };
            self.send_key_with_origin(key_event, user_input);
        }
    }

    /// Whether the child application is currently receiving mouse reports.
    pub fn mouse_captured(&self) -> bool {
        unsafe { ffi::ghostty_surface_mouse_captured(self.surface) }
    }

    /// Send a mouse button event.
    pub fn send_mouse_button(&self, pressed: bool, button: MouseButton, mods: i32) -> bool {
        if pressed {
            self.mark_remote_input_observed();
        }
        let state = if pressed {
            ffi::ghostty_input_mouse_state_e::GHOSTTY_MOUSE_PRESS
        } else {
            ffi::ghostty_input_mouse_state_e::GHOSTTY_MOUSE_RELEASE
        };
        let btn = match button {
            MouseButton::Left => ffi::ghostty_input_mouse_button_e::GHOSTTY_MOUSE_LEFT,
            MouseButton::Right => ffi::ghostty_input_mouse_button_e::GHOSTTY_MOUSE_RIGHT,
            MouseButton::Middle => ffi::ghostty_input_mouse_button_e::GHOSTTY_MOUSE_MIDDLE,
        };
        unsafe { ffi::ghostty_surface_mouse_button(self.surface, state, btn, mods) }
    }

    /// Send mouse position event.
    pub fn send_mouse_pos(&self, x: f64, y: f64, mods: i32) {
        unsafe { ffi::ghostty_surface_mouse_pos(self.surface, x, y, mods) }
    }

    /// Send mouse scroll event.
    pub fn send_mouse_scroll(&self, x: f64, y: f64, mods: i32) {
        if x != 0.0 || y != 0.0 {
            self.mark_remote_input_observed();
        }
        unsafe { ffi::ghostty_surface_mouse_scroll(self.surface, x, y, mods) }
    }

    /// Request close (sends signal to child process).
    pub fn request_close(&self) {
        unsafe { ffi::ghostty_surface_request_close(self.surface) }
    }

    // ── State queries ───────────────────────────────────────

    /// Terminal title (from per-surface action callback, set by OSC 0/1/2).
    pub fn title(&self) -> Option<String> {
        self.state.lock().title.clone()
    }

    /// Working directory (from per-surface action callback, set by OSC 7).
    pub fn current_dir(&self) -> Option<String> {
        self.state.lock().pwd.clone()
    }

    /// Foreground process-group ID for the surface PTY.
    pub fn foreground_process_group_id(&self) -> Option<u64> {
        if !self.is_alive() {
            return None;
        }

        let process_group_id = unsafe { ffi::ghostty_surface_foreground_pid(self.surface) };
        (process_group_id != 0).then_some(process_group_id)
    }

    pub fn tty_name(&self) -> Option<String> {
        let mut tty_name = self.tty_name.lock();
        if let Some(name) = tty_name.as_ref() {
            return Some(name.clone());
        }

        let raw = unsafe { ffi::ghostty_surface_tty_name(self.surface) };
        let name = if raw.ptr.is_null() || raw.len == 0 {
            None
        } else {
            let bytes = unsafe { std::slice::from_raw_parts(raw.ptr.cast::<u8>(), raw.len) };
            std::str::from_utf8(bytes).ok().map(ToOwned::to_owned)
        };
        unsafe { ffi::ghostty_string_free(raw) };

        let name = name?;
        Some(tty_name.insert(name).clone())
    }

    pub fn program_resume_context(&self) -> Option<uuid::Uuid> {
        self.program_resume_context
    }

    pub fn take_program_resume_reader(&self) -> Option<crate::ProgramResumeRead> {
        let reports = match self.state.lock().resume_capture.as_mut()?.take() {
            Ok(reports) if reports.is_empty() => return None,
            Ok(reports) => reports,
            Err(error) => return Some(Box::new(move || Err(error))),
        };
        let tty = self.tty_name()?;
        let group = self
            .foreground_process_group_id()
            .and_then(|id| u32::try_from(id).ok());
        Some(Box::new(move || {
            let metadata = std::fs::symlink_metadata(tty)?;
            if !metadata.file_type().is_char_device() {
                return Ok(Vec::new());
            }
            let device = u32::try_from(metadata.rdev())?;
            Ok(reports
                .into_iter()
                .filter_map(|report| {
                    let foreground = match report.action {
                        ReportAction::Set(_) => Some(group?),
                        ReportAction::Clear | ReportAction::Reject => None,
                    };
                    let (started_at, cwd) =
                        con_process::observe_pty_process(report.pid.get(), device, foreground)?;
                    let owner = ResumeOwner {
                        pid: report.pid,
                        started_at,
                    };
                    Some((owner, report, cwd))
                })
                .collect())
        }))
    }

    pub fn progress(&self) -> Option<TerminalProgress> {
        self.state.lock().live_progress()
    }

    /// Whether the child process has exited.
    pub fn is_alive(&self) -> bool {
        !unsafe { ffi::ghostty_surface_process_exited(self.surface) }
    }

    pub fn prompt_state(&self) -> crate::TerminalPromptState {
        crate::TerminalPromptState::default()
    }

    /// Take the command-finished signal (if any). Consuming — returns None on second call.
    /// Used by terminal_exec to detect command completion with exit code.
    pub fn take_command_finished(&self) -> Option<CommandFinishedSignal> {
        self.state.lock().command_finished_signal.take()
    }

    /// Last exit code from the most recent COMMAND_FINISHED action.
    pub fn last_exit_code(&self) -> Option<i32> {
        self.state.lock().last_exit_code
    }

    /// Last command duration from the most recent COMMAND_FINISHED action.
    pub fn last_command_duration(&self) -> Option<std::time::Duration> {
        self.state.lock().last_command_duration
    }

    /// Whether a command is currently running (between write_to_pty and COMMAND_FINISHED).
    pub fn is_busy(&self) -> bool {
        self.state.lock().is_busy
    }

    /// Mark the terminal as busy (called when writing a command to PTY).
    pub fn set_busy(&self) {
        self.state.lock().is_busy = true;
    }

    /// Recent command history (exit codes + durations, last 20).
    pub fn command_history(&self) -> Vec<CommandRecord> {
        self.state.lock().command_history.clone()
    }

    /// Monotonic counter that advances whenever input is sent to the PTY.
    pub fn input_generation(&self) -> u64 {
        self.state.lock().input_generation
    }

    /// Latest input generation confirmed by Ghostty shell integration as finished.
    pub fn last_command_finished_input_generation(&self) -> u64 {
        self.state.lock().last_command_finished_input_generation
    }

    /// Recover shell-ready state when the prompt is visibly back but Ghostty did not
    /// emit a matching COMMAND_FINISHED signal for the latest input generation.
    pub fn recover_shell_prompt_state(&self) {
        let mut state = self.state.lock();
        state.is_busy = false;
        state.last_command_finished_input_generation = state.input_generation;
    }

    /// Whether the terminal has a text selection.
    pub fn has_selection(&self) -> bool {
        unsafe { ffi::ghostty_surface_has_selection(self.surface) }
    }

    /// Read the current selection text. Returns None if no selection.
    pub fn selection_text(&self) -> Option<String> {
        let mut text = ffi::ghostty_text_s {
            tl_px_x: 0.0,
            tl_px_y: 0.0,
            offset_start: 0,
            offset_len: 0,
            text: std::ptr::null(),
            text_len: 0,
        };
        let ok = unsafe { ffi::ghostty_surface_read_selection(self.surface, &mut text) };
        if !ok || text.text.is_null() || text.text_len == 0 {
            return None;
        }
        let result = unsafe {
            let bytes = std::slice::from_raw_parts(text.text as *const u8, text.text_len);
            String::from_utf8_lossy(bytes).into_owned()
        };
        unsafe { ffi::ghostty_surface_free_text(self.surface, &mut text) };
        Some(result)
    }

    /// Read text from a specific screen region.
    pub fn read_text(&self, selection: ffi::ghostty_selection_s) -> Option<String> {
        let mut text = ffi::ghostty_text_s {
            tl_px_x: 0.0,
            tl_px_y: 0.0,
            offset_start: 0,
            offset_len: 0,
            text: std::ptr::null(),
            text_len: 0,
        };
        let ok = unsafe { ffi::ghostty_surface_read_text(self.surface, selection, &mut text) };
        if !ok || text.text.is_null() || text.text_len == 0 {
            return None;
        }
        let result = unsafe {
            let bytes = std::slice::from_raw_parts(text.text as *const u8, text.text_len);
            String::from_utf8_lossy(bytes).into_owned()
        };
        unsafe { ffi::ghostty_surface_free_text(self.surface, &mut text) };
        Some(result)
    }

    /// Read visible screen text, returning the last `max_lines` lines.
    ///
    /// Uses ghostty's `read_text` API with a viewport-sized selection to
    /// extract the current terminal content. This enables agent tools to
    /// read ghostty terminal output.
    pub fn read_screen_text(&self, max_lines: usize) -> Vec<String> {
        let size = self.size();
        if size.columns == 0 || size.rows == 0 {
            return Vec::new();
        }

        // Select the entire viewport (visible area only)
        let selection = ffi::ghostty_selection_s {
            top_left: ffi::ghostty_point_s {
                tag: ffi::ghostty_point_tag_e::GHOSTTY_POINT_VIEWPORT,
                coord: ffi::ghostty_point_coord_e::GHOSTTY_POINT_COORD_TOP_LEFT,
                x: 0,
                y: 0,
            },
            bottom_right: ffi::ghostty_point_s {
                tag: ffi::ghostty_point_tag_e::GHOSTTY_POINT_VIEWPORT,
                coord: ffi::ghostty_point_coord_e::GHOSTTY_POINT_COORD_BOTTOM_RIGHT,
                x: (size.columns - 1) as u32,
                y: (size.rows - 1) as u32,
            },
            rectangle: false,
        };

        match self.read_text(selection) {
            Some(text) => {
                let lines: Vec<String> = text.lines().map(String::from).collect();
                if lines.len() > max_lines {
                    lines[lines.len() - max_lines..].to_vec()
                } else {
                    lines
                }
            }
            None => Vec::new(),
        }
    }

    /// Read recent lines including scrollback, returning the last `max_lines`.
    ///
    /// Uses SCREEN coordinates to access the full scrollback buffer,
    /// not just the visible viewport.
    pub fn read_recent_lines(&self, max_lines: usize) -> Vec<String> {
        let size = self.size();
        if size.columns == 0 || size.rows == 0 {
            return Vec::new();
        }

        // Select from far back in scrollback to current viewport bottom.
        // SCREEN coordinates cover the full scrollback buffer.
        let selection = ffi::ghostty_selection_s {
            top_left: ffi::ghostty_point_s {
                tag: ffi::ghostty_point_tag_e::GHOSTTY_POINT_SCREEN,
                coord: ffi::ghostty_point_coord_e::GHOSTTY_POINT_COORD_TOP_LEFT,
                x: 0,
                y: 0,
            },
            bottom_right: ffi::ghostty_point_s {
                tag: ffi::ghostty_point_tag_e::GHOSTTY_POINT_SCREEN,
                coord: ffi::ghostty_point_coord_e::GHOSTTY_POINT_COORD_BOTTOM_RIGHT,
                x: (size.columns - 1) as u32,
                // Use a large Y to capture all scrollback
                y: u32::MAX,
            },
            rectangle: false,
        };

        match self.read_text(selection) {
            Some(text) => {
                let lines: Vec<String> = text.lines().map(String::from).collect();
                if lines.len() > max_lines {
                    lines[lines.len() - max_lines..].to_vec()
                } else {
                    lines
                }
            }
            None => {
                // Fallback: try viewport if screen selection fails
                self.read_screen_text(max_lines)
            }
        }
    }

    /// Search terminal text (viewport + scrollback) for a pattern.
    /// Returns (line_number, matched_line) tuples, up to `limit` results.
    pub fn search_text(&self, pattern: &str, limit: usize) -> Vec<(usize, String)> {
        let lines = self.read_recent_lines(5000); // read up to 5000 lines of scrollback
        let mut results = Vec::new();
        for (i, line) in lines.iter().enumerate() {
            if line.contains(pattern) {
                results.push((i, line.clone()));
                if results.len() >= limit {
                    break;
                }
            }
        }
        results
    }

    /// Check and clear the needs_render flag.
    pub fn take_needs_render(&self) -> bool {
        let mut state = self.state.lock();
        let r = state.needs_render;
        state.needs_render = false;
        r
    }

    /// Consume one or more bells coalesced since the previous drain.
    pub fn take_bell(&self) -> bool {
        let mut state = self.state.lock();
        let pending = state.bell_pending;
        state.bell_pending = false;
        pending
    }

    /// Access the per-surface state.
    pub fn state(&self) -> &StateRef {
        &self.state
    }

    /// Raw FFI surface handle.
    pub fn raw_surface(&self) -> ffi::ghostty_surface_t {
        self.surface
    }

    pub fn take_pending_events(&self) -> Vec<GhosttySurfaceEvent> {
        self.state.lock().pending_events.drain(..).collect()
    }
}

impl Drop for GhosttyTerminal {
    fn drop(&mut self) {
        #[cfg(con_ghostty_surface_capture)]
        drop(self.remote_capture.take());
        // Free the surface first — ghostty may fire callbacks during cleanup
        // while userdata is still valid.
        unsafe { ffi::ghostty_surface_free(self.surface) };
        // Recover the Box<StateRef> we allocated in new_surface.
        // After surface_free, ghostty no longer references this pointer.
        if !self.userdata_ptr.is_null() {
            unsafe { drop(Box::from_raw(self.userdata_ptr as *mut StateRef)) };
        }
    }
}

// SAFETY: The ghostty surface is thread-safe — all state access is mutex-protected.
unsafe impl Send for GhosttyTerminal {}
unsafe impl Sync for GhosttyTerminal {}

// ── Public types ────────────────────────────────────────────

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SurfaceSize {
    pub columns: u16,
    pub rows: u16,
    pub width_px: u32,
    pub height_px: u32,
    pub cell_width_px: u32,
    pub cell_height_px: u32,
}

#[derive(Debug, Clone, Copy)]
pub struct ImePoint {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

#[derive(Debug, Clone, Copy)]
pub enum MouseButton {
    Left,
    Right,
    Middle,
}

// ── Control character → key event mapping ────────────────────
//
// ghostty_surface_text is the IME text input pipeline and only handles
// printable characters. Control characters (Enter, Tab, Escape, etc.)
// must go through ghostty_surface_key with the appropriate macOS keycode.

fn char_to_key_event(ch: char) -> Option<ffi::ghostty_input_key_s> {
    let keycode = match ch {
        '\n' | '\r' => 0x24, // kVK_Return
        '\t' => 0x30,        // kVK_Tab
        '\x1b' => 0x35,      // kVK_Escape
        '\x7f' => 0x33,      // kVK_Delete (backspace)
        _ => return None,
    };
    Some(ffi::ghostty_input_key_s {
        action: ffi::ghostty_input_action_e::GHOSTTY_ACTION_PRESS,
        mods: 0,
        consumed_mods: 0,
        keycode,
        text: std::ptr::null(),
        unshifted_codepoint: 0,
        composing: false,
    })
}

// ── C callback implementations ──────────────────────────────

/// Resolve per-surface state from a ghostty_target_s.
/// For SURFACE-targeted actions, reads the surface's userdata.
/// Returns None if the target is app-level or has no userdata.
unsafe fn resolve_surface_state(target: &ffi::ghostty_target_s) -> Option<StateRef> {
    unsafe {
        if target.tag != ffi::ghostty_target_tag_e::GHOSTTY_TARGET_SURFACE {
            return None;
        }
        let surface = target.target.surface;
        if surface.is_null() {
            return None;
        }
        let userdata = ffi::ghostty_surface_userdata(surface);
        if userdata.is_null() {
            return None;
        }
        let state_ref = &*(userdata as *const StateRef);
        Some(state_ref.clone())
    }
}

unsafe extern "C" fn wakeup_callback(userdata: *mut c_void) {
    if userdata.is_null() {
        return;
    }

    let wake_ptr = userdata.cast::<GhosttyWakeHandle>();
    unsafe {
        Arc::increment_strong_count(wake_ptr);
    }
    let wake_handle = unsafe { Arc::from_raw(wake_ptr) };
    if wake_handle.app.load(Ordering::Acquire).is_null() {
        return;
    }

    if wake_handle.tick_scheduled.swap(true, Ordering::AcqRel) {
        return;
    }

    let scheduled_at = Instant::now();
    Queue::main().exec_async(move || {
        wake_handle.tick_scheduled.store(false, Ordering::Release);
        let app = wake_handle.app.load(Ordering::Acquire) as ffi::ghostty_app_t;
        if app.is_null() {
            return;
        }
        let queue_delay = scheduled_at.elapsed();
        let tick_started = Instant::now();
        unsafe { ffi::ghostty_app_tick(app) };
        let tick_elapsed = tick_started.elapsed();
        if perf_trace_enabled() {
            log::info!(
                target: "con_ghostty::perf",
                "ghostty wake tick queue_delay_ms={:.3} tick_ms={:.3}",
                queue_delay.as_secs_f64() * 1000.0,
                tick_elapsed.as_secs_f64() * 1000.0
            );
        }
        wake_handle.generation.fetch_add(1, Ordering::AcqRel);
    });
}

unsafe extern "C" fn unknown_osc_callback(
    _app_userdata: *mut c_void,
    surface_userdata: *mut c_void,
    data: *const u8,
    len: usize,
    terminator: std::os::raw::c_int,
    truncated: bool,
) {
    if truncated
        || !matches!(terminator, 0 | 1)
        || len > CAPTURE_BYTES
        || surface_userdata.is_null()
        || data.is_null()
    {
        return;
    }
    // SAFETY: Ghostty guarantees the borrowed bytes and userdata stay live
    // through the callback. Filter the prefix before locking surface state.
    let bytes = unsafe { std::slice::from_raw_parts(data, len) };
    if bytes.starts_with(b"7577;") {
        let state = unsafe { &*surface_userdata.cast::<StateRef>() };
        if let Some(capture) = state.lock().resume_capture.as_mut() {
            capture.receive(bytes);
        }
    }
}

fn mark_child_exited_state(state: &Mutex<TerminalState>) {
    let mut s = state.lock();
    s.child_exited = true;
    s.needs_render = true;
    s.is_busy = false;
    s.last_command_finished_input_generation = s.input_generation;
    program_events::reduce(&mut s.program_events, ProgramStatusEvent::ProcessExit);
}

unsafe extern "C" fn action_callback(
    app: ffi::ghostty_app_t,
    target: ffi::ghostty_target_s,
    action: ffi::ghostty_action_s,
) -> bool {
    unsafe {
        if action.tag == ffi::ghostty_action_tag_e::GHOSTTY_ACTION_CONFIG_CHANGE
            && target.tag == ffi::ghostty_target_tag_e::GHOSTTY_TARGET_APP
        {
            let userdata = ffi::ghostty_app_userdata(app).cast::<GhosttyWakeHandle>();
            if userdata.is_null() {
                return false;
            }
            let config = action.action.config_change.config;
            let Ok(appearance) = effective_appearance(config) else {
                return false;
            };
            *(*userdata).effective_appearance.lock() = Some(appearance);
            return true;
        }
        let state = match resolve_surface_state(&target) {
            Some(s) => s,
            None => return false,
        };

        handle_surface_action(&state, action)
    }
}

unsafe fn copy_program_status_string(
    value: ffi::ghostty_action_program_status_string_s,
    limit: usize,
) -> Option<String> {
    if value.len > limit || (value.len != 0 && value.ptr.is_null()) {
        return None;
    }
    if value.len == 0 {
        return Some(String::new());
    }
    let bytes = unsafe { std::slice::from_raw_parts(value.ptr, value.len) };
    std::str::from_utf8(bytes).ok().map(str::to_owned)
}

fn program_key_acknowledges(
    user_input: bool,
    consumed: bool,
    action: ffi::ghostty_input_action_e,
) -> bool {
    user_input
        && consumed
        && matches!(
            action,
            ffi::ghostty_input_action_e::GHOSTTY_ACTION_PRESS
                | ffi::ghostty_input_action_e::GHOSTTY_ACTION_REPEAT
        )
}

/// Ghostty invokes this while surface IO is alive, with borrowed parser data.
/// Only retained Rust state is touched; in particular, do not resolve a Ghostty
/// surface, enter GPUI, or call back into Ghostty from its IO thread.
unsafe extern "C" fn program_status_callback(
    app_userdata: *mut c_void,
    surface_userdata: *mut c_void,
    event: i32,
    report: *const ffi::ghostty_action_program_status_s,
) {
    if surface_userdata.is_null() {
        return;
    }
    let tag = match event {
        0 => ffi::ghostty_action_tag_e::GHOSTTY_ACTION_PROGRAM_STATUS,
        1 => ffi::ghostty_action_tag_e::GHOSTTY_ACTION_SHELL_PROMPT,
        2 => ffi::ghostty_action_tag_e::GHOSTTY_ACTION_FULL_RESET,
        _ => return,
    };
    let state = unsafe { &*surface_userdata.cast::<StateRef>() };
    let pending = state.lock().program_events.is_pending();
    let accepted = unsafe {
        handle_surface_action(
            state,
            ffi::ghostty_action_s {
                tag,
                action: ffi::ghostty_action_u {
                    program_status: report,
                },
            },
        )
    };
    if accepted && !pending && state.lock().program_events.is_pending() {
        unsafe { wakeup_callback(app_userdata) };
    }
}

/// Decode surface actions separately from target resolution. Pointer actions
/// only update state; the host applies them on its UI thread.
unsafe fn handle_surface_action(
    state: &Mutex<TerminalState>,
    action: ffi::ghostty_action_s,
) -> bool {
    unsafe {
        match action.tag {
            ffi::ghostty_action_tag_e::GHOSTTY_ACTION_MOUSE_SHAPE => {
                state.lock().mouse_shape = Some(action.action.mouse_shape);
                true
            }
            ffi::ghostty_action_tag_e::GHOSTTY_ACTION_MOUSE_VISIBILITY => {
                let visible = match action.action.mouse_visibility {
                    0 => true,  // GHOSTTY_MOUSE_VISIBLE
                    1 => false, // GHOSTTY_MOUSE_HIDDEN
                    _ => return false,
                };
                state.lock().mouse_visible = Some(visible);
                true
            }
            ffi::ghostty_action_tag_e::GHOSTTY_ACTION_SET_TITLE => {
                let title_ptr = action.action.set_title.title;
                if !title_ptr.is_null() {
                    let title = CStr::from_ptr(title_ptr).to_string_lossy().into_owned();
                    state.lock().title = Some(title);
                }
                true
            }
            ffi::ghostty_action_tag_e::GHOSTTY_ACTION_PWD => {
                let pwd_ptr = action.action.pwd.pwd;
                if !pwd_ptr.is_null() {
                    let pwd = CStr::from_ptr(pwd_ptr).to_string_lossy().into_owned();
                    let mut state = state.lock();
                    if state.pwd.as_deref() != Some(pwd.as_str()) {
                        state
                            .pending_events
                            .push_back(GhosttySurfaceEvent::PwdChanged(pwd.clone()));
                    }
                    state.pwd = Some(pwd);
                }
                true
            }
            ffi::ghostty_action_tag_e::GHOSTTY_ACTION_RENDER => {
                state.lock().needs_render = true;
                true
            }
            ffi::ghostty_action_tag_e::GHOSTTY_ACTION_SCROLLBAR => {
                let scrollbar = action.action.scrollbar;
                state.lock().scrollbar = Some(GhosttyScrollbar {
                    total: scrollbar.total,
                    offset: scrollbar.offset,
                    len: scrollbar.len,
                });
                true
            }
            ffi::ghostty_action_tag_e::GHOSTTY_ACTION_DESKTOP_NOTIFICATION => {
                let notification = action.action.desktop_notification;
                let source = state.lock().notification_source;
                con_ghostty_show_desktop_notification(
                    notification.title,
                    notification.body,
                    source.as_bytes().as_ptr(),
                )
            }
            ffi::ghostty_action_tag_e::GHOSTTY_ACTION_NEW_SPLIT => {
                let direction = match action.action.new_split {
                    ffi::ghostty_action_split_direction_e::GHOSTTY_SPLIT_DIRECTION_RIGHT => {
                        GhosttySplitDirection::Right
                    }
                    ffi::ghostty_action_split_direction_e::GHOSTTY_SPLIT_DIRECTION_DOWN => {
                        GhosttySplitDirection::Down
                    }
                    ffi::ghostty_action_split_direction_e::GHOSTTY_SPLIT_DIRECTION_LEFT => {
                        GhosttySplitDirection::Left
                    }
                    ffi::ghostty_action_split_direction_e::GHOSTTY_SPLIT_DIRECTION_UP => {
                        GhosttySplitDirection::Up
                    }
                };
                state
                    .lock()
                    .pending_events
                    .push_back(GhosttySurfaceEvent::SplitRequest(direction));
                true
            }
            ffi::ghostty_action_tag_e::GHOSTTY_ACTION_OPEN_URL => {
                let open_url = action.action.open_url;
                if open_url.url.is_null() || open_url.len == 0 {
                    return false;
                }

                let bytes = std::slice::from_raw_parts(open_url.url as *const u8, open_url.len);
                let url = String::from_utf8_lossy(bytes).into_owned();
                let event = if open_url.kind == ffi::GHOSTTY_ACTION_OPEN_URL_KIND_OSC8 {
                    GhosttySurfaceEvent::OpenOsc8Url(url)
                } else {
                    GhosttySurfaceEvent::OpenUrl(url)
                };
                state.lock().pending_events.push_back(event);
                true
            }
            ffi::ghostty_action_tag_e::GHOSTTY_ACTION_MOUSE_OVER_LINK => {
                // Ghostty sends an empty URL when the pointer leaves a link.
                let mouse_over_link = action.action.mouse_over_link;
                if mouse_over_link.len == 0 {
                    state.lock().set_hovered_osc8_link(None);
                    return true;
                }
                if mouse_over_link.url.is_null() {
                    return false;
                }

                let bytes = std::slice::from_raw_parts(
                    mouse_over_link.url as *const u8,
                    mouse_over_link.len,
                );
                let url = String::from_utf8_lossy(bytes);
                state.lock().set_hovered_osc8_link(Some(&url));
                true
            }
            ffi::ghostty_action_tag_e::GHOSTTY_ACTION_COMMAND_FINISHED => {
                let cf = action.action.command_finished;
                let exit_code = if cf.exit_code < 0 {
                    None
                } else {
                    Some(cf.exit_code as i32)
                };
                let duration = std::time::Duration::from_nanos(cf.duration);
                let mut s = state.lock();
                s.last_exit_code = exit_code;
                s.last_command_duration = Some(duration);
                s.command_finished_signal = Some(CommandFinishedSignal {
                    exit_code,
                    duration,
                });
                s.is_busy = false;
                s.last_command_finished_input_generation = s.input_generation;
                // Append to command history ring buffer
                if s.command_history.len() >= MAX_COMMAND_HISTORY {
                    s.command_history.remove(0);
                }
                s.command_history.push(CommandRecord {
                    exit_code,
                    duration,
                });
                true
            }
            ffi::ghostty_action_tag_e::GHOSTTY_ACTION_START_SEARCH => {
                let needle_ptr = action.action.start_search.needle;
                let needle = if needle_ptr.is_null() {
                    String::new()
                } else {
                    CStr::from_ptr(needle_ptr).to_string_lossy().into_owned()
                };
                state
                    .lock()
                    .pending_events
                    .push_back(GhosttySurfaceEvent::StartSearch(needle));
                true
            }
            ffi::ghostty_action_tag_e::GHOSTTY_ACTION_END_SEARCH => {
                state
                    .lock()
                    .pending_events
                    .push_back(GhosttySurfaceEvent::EndSearch);
                true
            }
            ffi::ghostty_action_tag_e::GHOSTTY_ACTION_SEARCH_TOTAL => {
                let total = action.action.search_total.total;
                state
                    .lock()
                    .pending_events
                    .push_back(GhosttySurfaceEvent::SearchTotal(
                        (total >= 0).then_some(total as usize),
                    ));
                true
            }
            ffi::ghostty_action_tag_e::GHOSTTY_ACTION_SEARCH_SELECTED => {
                let selected = action.action.search_selected.selected;
                state
                    .lock()
                    .pending_events
                    .push_back(GhosttySurfaceEvent::SearchSelected(
                        (selected >= 0).then_some(selected as usize),
                    ));
                true
            }
            ffi::ghostty_action_tag_e::GHOSTTY_ACTION_SHOW_CHILD_EXITED => {
                mark_child_exited_state(state);
                true
            }
            ffi::ghostty_action_tag_e::GHOSTTY_ACTION_COLOR_CHANGE => {
                state.lock().needs_render = true;
                true
            }
            ffi::ghostty_action_tag_e::GHOSTTY_ACTION_RING_BELL => {
                state.lock().bell_pending = true;
                true
            }
            ffi::ghostty_action_tag_e::GHOSTTY_ACTION_PROGRAM_STATUS => {
                let report = action.action.program_status;
                if report.is_null() {
                    return false;
                }
                if report.cast::<usize>().read_unaligned()
                    < std::mem::size_of::<ffi::ghostty_action_program_status_s>()
                {
                    return false;
                }
                let report = &*report;
                let (Some(id), Some(app), Some(title), Some(message)) = (
                    copy_program_status_string(report.id, 128),
                    copy_program_status_string(report.app, 32),
                    copy_program_status_string(report.title, 192),
                    copy_program_status_string(report.message, 2048),
                ) else {
                    return false;
                };
                let mut state = state.lock();
                program_events::reduce(
                    &mut state.program_events,
                    ProgramStatusEvent::Report {
                        state: report.state,
                        kind: report.kind,
                        progress: report.progress,
                        id,
                        app,
                        title,
                        message,
                    },
                );
                true
            }
            ffi::ghostty_action_tag_e::GHOSTTY_ACTION_SHELL_PROMPT => {
                let mut state = state.lock();
                program_events::reduce(&mut state.program_events, ProgramStatusEvent::Prompt);
                true
            }
            ffi::ghostty_action_tag_e::GHOSTTY_ACTION_FULL_RESET => {
                let mut state = state.lock();
                program_events::reduce(&mut state.program_events, ProgramStatusEvent::FullReset);
                true
            }
            ffi::ghostty_action_tag_e::GHOSTTY_ACTION_PROGRESS_REPORT => {
                let report = action.action.progress_report;
                if let Some(progress) =
                    TerminalProgress::from_ghostty_report(report.state, report.progress)
                {
                    let mut state = state.lock();
                    state.progress = progress;
                    state.progress_updated_at = progress.map(|_| Instant::now());
                }
                true
            }
            _ => false,
        }
    }
}

static ACTIVATIONS: OnceLock<tokio::sync::mpsc::UnboundedSender<uuid::Uuid>> = OnceLock::new();

// UNUserNotificationCenter can respond off the main thread. Copy the UUID
// before returning and let GPUI resolve ownership on its own thread.
unsafe extern "C" fn notification_activated(bytes: *const [u8; 16]) {
    if let Some(sender) = ACTIVATIONS.get() {
        let _ = sender.send(uuid::Uuid::from_bytes(unsafe { *bytes }));
    }
}

/// Install once after GPUI initializes its system notification delegate.
pub fn notification_activations() -> tokio::sync::mpsc::UnboundedReceiver<uuid::Uuid> {
    let (sender, receiver) = tokio::sync::mpsc::unbounded_channel();
    if ACTIVATIONS.set(sender).is_ok() {
        unsafe { con_ghostty_install_notification_handler(notification_activated) };
    }
    receiver
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AlertStyle {
    #[default]
    Unknown,
    NotRequested,
    Denied,
    DesktopOff,
    Temporary,
    Persistent,
}

/// The system owns alert duration. Querying the current style never prompts.
pub async fn alert_style(request_permission: bool) -> AlertStyle {
    use tokio::sync::oneshot;
    unsafe extern "C" fn complete(context: *mut c_void, style: i32) {
        // The Objective-C bridge invokes this once even for unbundled builds.
        let sender = unsafe { Box::from_raw(context.cast::<oneshot::Sender<AlertStyle>>()) };
        let _ = sender.send(match style {
            1 => AlertStyle::NotRequested,
            2 => AlertStyle::Denied,
            3 => AlertStyle::DesktopOff,
            4 => AlertStyle::Temporary,
            5 => AlertStyle::Persistent,
            _ => AlertStyle::Unknown,
        });
    }
    let (tx, rx) = oneshot::channel::<AlertStyle>();
    unsafe {
        con_read_alert_style(
            request_permission,
            Box::into_raw(Box::new(tx)).cast(),
            complete,
        )
    };
    rx.await.unwrap_or_default()
}

pub fn notification_preferences_url() -> String {
    let mut buffer = [0; 512];
    if unsafe { con_notification_preferences_url(buffer.as_mut_ptr(), buffer.len()) } {
        return unsafe { std::ffi::CStr::from_ptr(buffer.as_ptr()) }
            .to_string_lossy()
            .into_owned();
    }
    "x-apple.systempreferences:com.apple.Notifications-Settings.extension".into()
}

unsafe extern "C" {
    fn con_read_alert_style(
        request: bool,
        context: *mut c_void,
        finish: unsafe extern "C" fn(*mut c_void, i32),
    );
    fn con_notification_preferences_url(buffer: *mut std::os::raw::c_char, length: usize) -> bool;
    fn con_ghostty_install_notification_handler(handler: unsafe extern "C" fn(*const [u8; 16]));
    fn con_ghostty_show_desktop_notification(
        title: *const std::os::raw::c_char,
        body: *const std::os::raw::c_char,
        source: *const u8,
    ) -> bool;
}

/// Clipboard read — ghostty wants to paste. Read from macOS pasteboard and complete the request.
unsafe extern "C" fn read_clipboard_callback(
    userdata: *mut c_void,
    clipboard: ffi::ghostty_clipboard_e,
    request: *mut c_void,
    mime_types: *const *const std::os::raw::c_char,
    mime_types_len: usize,
    needs_listing: bool,
) -> ffi::ghostty_clipboard_read_result_e {
    unsafe {
        // macOS has no X11-style primary clipboard. Keep the pre-migration
        // behavior that maps standard and selection requests to NSPasteboard.
        if userdata.is_null()
            || request.is_null()
            || clipboard == ffi::ghostty_clipboard_e::GHOSTTY_CLIPBOARD_PRIMARY
        {
            return ffi::ghostty_clipboard_read_result_e::GHOSTTY_CLIPBOARD_READ_UNSUPPORTED;
        }

        let state = &*(userdata as *const StateRef);
        let surface = state.lock().surface;
        if surface.is_null() {
            return ffi::ghostty_clipboard_read_result_e::GHOSTTY_CLIPBOARD_READ_UNSUPPORTED;
        }

        #[cfg(target_os = "macos")]
        {
            use objc::runtime::Object;
            use objc::{class, msg_send, sel, sel_impl};

            if mime_types_len > 0 && mime_types.is_null() {
                return ffi::ghostty_clipboard_read_result_e::GHOSTTY_CLIPBOARD_READ_UNAVAILABLE;
            }
            // MIME listings are used by Kitty OSC 5522 reads and paste events.
            // Keep that protocol unavailable until its permission flow lands;
            // otherwise an `ask` policy still exposes clipboard metadata for
            // listing-only requests that upstream intentionally exempts from a
            // content confirmation prompt.
            if needs_listing {
                return ffi::ghostty_clipboard_read_result_e::GHOSTTY_CLIPBOARD_READ_UNSUPPORTED;
            }
            let requested = if mime_types_len == 0 {
                &[][..]
            } else {
                std::slice::from_raw_parts(mime_types, mime_types_len)
            };
            let wants_text = requested
                .iter()
                .copied()
                .any(|mime| clipboard_c_mime_is_text(mime));
            if !wants_text {
                return ffi::ghostty_clipboard_read_result_e::GHOSTTY_CLIPBOARD_READ_UNAVAILABLE;
            }

            let pb: *mut Object = msg_send![class!(NSPasteboard), generalPasteboard];
            // NSPasteboardTypeString = @"public.utf8-plain-text"
            let ns_type: *mut Object = msg_send![class!(NSString), stringWithUTF8String: c"public.utf8-plain-text".as_ptr()];
            let text: *mut Object = msg_send![pb, stringForType: ns_type];
            let (data, len) = if text.is_null() {
                // A started OSC 52 read must complete even when the pasteboard
                // has no text representation. Upstream serializes an empty
                // completion as the protocol's empty clipboard response.
                (c"".as_ptr(), 0)
            } else {
                let data: *const std::os::raw::c_char = msg_send![text, UTF8String];
                if data.is_null() {
                    return ffi::ghostty_clipboard_read_result_e::GHOSTTY_CLIPBOARD_READ_UNAVAILABLE;
                }
                let len: usize = msg_send![text, lengthOfBytesUsingEncoding: 4usize];
                (data, len)
            };
            let mime = c"text/plain";
            let content = ffi::ghostty_clipboard_content_s {
                mime: mime.as_ptr(),
                data,
                len,
            };
            let complete = ffi::ghostty_clipboard_complete_s {
                contents: &content,
                contents_len: 1,
                available: std::ptr::null(),
                available_len: 0,
                confirmed: false,
                remember: false,
            };
            ffi::ghostty_surface_complete_clipboard_request(surface, &complete, request);
            ffi::ghostty_clipboard_read_result_e::GHOSTTY_CLIPBOARD_READ_STARTED
        }

        #[cfg(not(target_os = "macos"))]
        ffi::ghostty_clipboard_read_result_e::GHOSTTY_CLIPBOARD_READ_UNSUPPORTED
    }
}

/// Ghostty needs user approval; no permission UI exists, so fail closed.
unsafe extern "C" fn confirm_read_clipboard_callback(
    userdata: *mut c_void,
    _confirm: *const ffi::ghostty_clipboard_confirm_s,
    request: *mut c_void,
    _request_type: ffi::ghostty_clipboard_request_e,
) {
    unsafe {
        if userdata.is_null() || request.is_null() {
            return;
        }
        let state = &*(userdata as *const StateRef);
        let surface = {
            let mut state = state.lock();
            state.paste_denied = true;
            state.surface
        };
        if surface.is_null() {
            return;
        }

        // This also rejects unsafe native pastes. Safe pastes complete without
        // confirmation. Denial consumes the request without borrowing its data.
        ffi::ghostty_surface_deny_clipboard_request(surface, request);
    }
}

/// Clipboard write — ghostty wants to copy plain text to the macOS pasteboard.
///
/// Ghostty also sends user-gesture copies (copy-on-select, `copy_to_clipboard`)
/// through here as multi-item payloads; the gate below would drop them, which
/// is why `to_config_string` keeps `copy-on-select = none`.
unsafe extern "C" fn write_clipboard_callback(
    userdata: *mut c_void,
    clipboard: ffi::ghostty_clipboard_e,
    content: *const ffi::ghostty_clipboard_content_s,
    content_count: usize,
    _confirm: bool,
) {
    unsafe {
        if userdata.is_null()
            || !(*(userdata as *const StateRef))
                .lock()
                .clipboard_write_policy
                .is_enabled()
            || clipboard != ffi::ghostty_clipboard_e::GHOSTTY_CLIPBOARD_STANDARD
            || content_count > 1
            || (content.is_null() && content_count > 0)
        {
            return;
        }

        #[cfg(target_os = "macos")]
        {
            use objc::runtime::Object;
            use objc::{class, msg_send, sel, sel_impl};

            let (data, len) = if content_count == 0 {
                (c"".as_ptr(), 0)
            } else {
                let item = &*content;
                if !clipboard_c_mime_is_text(item.mime) {
                    return;
                }
                if item.len > CLIPBOARD_WRITE_LIMIT_BYTES || (item.data.is_null() && item.len > 0) {
                    return;
                }
                (
                    if item.len == 0 {
                        c"".as_ptr()
                    } else {
                        item.data
                    },
                    item.len,
                )
            };

            let ns_str: *mut Object = msg_send![
                class!(NSString),
                stringWithBytes: data
                length: len
                encoding: 4usize
            ];
            if ns_str.is_null() {
                return;
            }

            // NSPasteboardTypeString = @"public.utf8-plain-text"
            let ns_type: *mut Object = msg_send![class!(NSString), stringWithUTF8String: c"public.utf8-plain-text".as_ptr()];
            let pb: *mut Object = msg_send![class!(NSPasteboard), generalPasteboard];
            let _: () = msg_send![pb, clearContents];
            let _success: bool = msg_send![pb, setString: ns_str forType: ns_type];
        }
    }
}

unsafe fn clipboard_c_mime_is_text(mime: *const std::os::raw::c_char) -> bool {
    if mime.is_null() {
        return false;
    }
    crate::clipboard_mime_is_text(unsafe { CStr::from_ptr(mime) }.to_bytes())
}

unsafe extern "C" fn close_surface_callback(userdata: *mut c_void, _process_alive: bool) {
    // userdata here is the surface's userdata (per-surface StateRef)
    if userdata.is_null() {
        return;
    }
    let state = unsafe { &*(userdata as *const StateRef) };
    mark_child_exited_state(state);
}

#[cfg(test)]
mod tests {
    #[test]
    fn idle_surface_expires_progress_without_another_report() {
        let mut state = super::TerminalState::default();
        state.progress = Some(super::TerminalProgress::Running(Some(42)));
        state.progress_updated_at = Some(super::Instant::now());
        assert_eq!(
            state.live_progress(),
            Some(super::TerminalProgress::Running(Some(42)))
        );
        state.progress_updated_at = Some(super::Instant::now() - super::TERMINAL_PROGRESS_TIMEOUT);
        assert_eq!(state.live_progress(), None);
        assert!(state.progress_updated_at.is_none());
        assert!(state.progress.is_none());
    }

    #[test]
    fn program_status_callback_text_is_bounded_and_strict_utf8() {
        let bytes = "中文".as_bytes();
        let value = super::ffi::ghostty_action_program_status_string_s {
            ptr: bytes.as_ptr(),
            len: bytes.len(),
        };
        assert_eq!(
            unsafe { super::copy_program_status_string(value, 6) }.as_deref(),
            Some("中文")
        );
        assert!(unsafe { super::copy_program_status_string(value, 5) }.is_none());
        let invalid = [0xff];
        let value = super::ffi::ghostty_action_program_status_string_s {
            ptr: invalid.as_ptr(),
            len: 1,
        };
        assert!(unsafe { super::copy_program_status_string(value, 6) }.is_none());
        let value = super::ffi::ghostty_action_program_status_string_s {
            ptr: std::ptr::null(),
            len: 1,
        };
        assert!(unsafe { super::copy_program_status_string(value, 6) }.is_none());
    }
    use std::sync::Arc;

    use parking_lot::Mutex;

    use super::{
        GhosttyConfigPatch, GhosttySurfaceEvent, NativeConfigSource, TerminalColors, TerminalState,
        build_ghostty_config, effective_appearance, ensure_ghostty_init,
        installed_app_ghostty_resources_dir_for_exe, mark_child_exited_state,
    };

    #[test]
    fn only_accepted_user_key_presses_acknowledge_program_completion() {
        use super::ffi::ghostty_input_action_e::*;
        for action in [
            GHOSTTY_ACTION_PRESS,
            GHOSTTY_ACTION_REPEAT,
            GHOSTTY_ACTION_RELEASE,
        ] {
            assert!(!super::program_key_acknowledges(false, true, action));
            assert!(!super::program_key_acknowledges(true, false, action));
        }
        assert!(super::program_key_acknowledges(
            true,
            true,
            GHOSTTY_ACTION_PRESS
        ));
        assert!(super::program_key_acknowledges(
            true,
            true,
            GHOSTTY_ACTION_REPEAT
        ));
        assert!(!super::program_key_acknowledges(
            true,
            true,
            GHOSTTY_ACTION_RELEASE
        ));
    }

    #[test]
    #[allow(clippy::arc_with_non_send_sync)]
    fn program_status_io_ingress_is_bounded_and_keeps_clear_reset_barriers() {
        use super::ffi;
        use crate::ProgramStatusEvent;
        let state: super::StateRef = Arc::new(Mutex::new(TerminalState::default()));
        // The production surface owns this box until Ghostty joins its IO
        // thread. This fixture uses the same lifetime: join before freeing.
        let userdata = Box::into_raw(Box::new(state.clone())) as usize;
        std::thread::spawn(move || {
            let text = |s: &'static str| ffi::ghostty_action_program_status_string_s {
                ptr: s.as_ptr(),
                len: s.len(),
            };
            let mut report = ffi::ghostty_action_program_status_s {
                size: std::mem::size_of::<ffi::ghostty_action_program_status_s>(),
                state: 1,
                kind: 0,
                progress: 40,
                id: text("build"),
                app: text("cargo"),
                title: text("编译"),
                message: text("Waiting for tests"),
            };
            for _ in 0..4096 {
                unsafe {
                    super::program_status_callback(
                        std::ptr::null_mut(),
                        userdata as *mut _,
                        0,
                        &report,
                    );
                }
            }
            report.state = 5;
            unsafe {
                super::program_status_callback(
                    std::ptr::null_mut(),
                    userdata as *mut _,
                    0,
                    &report,
                );
            }
        })
        .join()
        .unwrap();
        let events = state.lock().program_events.take();
        assert!(
            matches!(&events[..], [ProgramStatusEvent::Snapshot(status)] if status.protocol_seen() && status.records().is_empty())
        );
        unsafe {
            super::program_status_callback(
                std::ptr::null_mut(),
                userdata as *mut _,
                2,
                std::ptr::null(),
            );
            drop(Box::from_raw(userdata as *mut super::StateRef));
        }
        let events = state.lock().program_events.take();
        assert!(
            matches!(&events[..], [ProgramStatusEvent::Snapshot(status)] if !status.protocol_seen() && status.records().is_empty())
        );
    }

    fn sample_colors(seed: u8) -> TerminalColors {
        TerminalColors {
            foreground: [seed, seed.saturating_add(1), seed.saturating_add(2)],
            background: [
                seed.saturating_add(3),
                seed.saturating_add(4),
                seed.saturating_add(5),
            ],
            palette: [[seed; 3]; 16],
        }
    }

    #[test]
    #[allow(clippy::arc_with_non_send_sync)] // Match the UI-thread-only production API.
    fn mark_child_exited_state_clears_busy_and_marks_input_finished() {
        use crate::ProgramStatusEvent;
        let state = Arc::new(Mutex::new(TerminalState {
            is_busy: true,
            input_generation: 7,
            last_command_finished_input_generation: 3,
            ..TerminalState::default()
        }));

        crate::program_events::reduce(
            &mut state.lock().program_events,
            ProgramStatusEvent::Report {
                state: 1,
                kind: 0,
                progress: -1,
                id: "running".into(),
                app: String::new(),
                title: String::new(),
                message: String::new(),
            },
        );
        mark_child_exited_state(&state);

        let mut state = state.lock();
        assert!(state.child_exited);
        assert!(state.needs_render);
        assert!(!state.is_busy);
        assert_eq!(state.last_command_finished_input_generation, 7);
        let events = state.program_events.take();
        assert!(
            matches!(&events[..], [ProgramStatusEvent::Snapshot(status)] if status.records().is_empty() && status.protocol_seen())
        );
    }

    #[test]
    fn osc8_hover_only_queues_an_event_when_the_link_changes() {
        let mut state = TerminalState::default();

        // Ghostty repeats MOUSE_OVER_LINK on every pointer move over a link.
        state.set_hovered_osc8_link(Some("https://one.example"));
        state.set_hovered_osc8_link(Some("https://one.example"));
        state.set_hovered_osc8_link(None);
        state.set_hovered_osc8_link(None);

        assert_eq!(
            state.pending_events.drain(..).collect::<Vec<_>>(),
            vec![
                GhosttySurfaceEvent::Osc8LinkHoverChanged(Some("https://one.example".into())),
                GhosttySurfaceEvent::Osc8LinkHoverChanged(None),
            ]
        );
    }

    #[test]
    fn pointer_actions_coalesce_without_crossing_surfaces_or_losing_shape() {
        use crate::ffi::{ghostty_action_s, ghostty_action_tag_e::*, ghostty_action_u};
        let state = Mutex::new(TerminalState::default());
        let other = Mutex::new(TerminalState::default());
        for (tag, value) in [
            (GHOSTTY_ACTION_MOUSE_SHAPE, 3),
            (GHOSTTY_ACTION_MOUSE_VISIBILITY, 1),
            (GHOSTTY_ACTION_MOUSE_SHAPE, 8),
            (GHOSTTY_ACTION_MOUSE_VISIBILITY, 0),
        ] {
            // Both payloads are C integers at offset zero in the action union.
            assert!(unsafe {
                super::handle_surface_action(
                    &state,
                    ghostty_action_s {
                        tag,
                        action: ghostty_action_u { mouse_shape: value },
                    },
                )
            });
            if tag == GHOSTTY_ACTION_MOUSE_VISIBILITY {
                assert_eq!(state.lock().mouse_visible, Some(value == 0));
            }
        }
        assert!(!unsafe {
            super::handle_surface_action(
                &state,
                ghostty_action_s {
                    tag: GHOSTTY_ACTION_MOUSE_VISIBILITY,
                    action: ghostty_action_u {
                        mouse_visibility: 2,
                    },
                },
            )
        });
        let state = state.lock();
        assert_eq!(state.mouse_shape, Some(8));
        assert_eq!(state.mouse_visible, Some(true));
        assert!(state.pending_events.is_empty());
        assert_eq!(other.lock().mouse_shape, None);
        assert_eq!(other.lock().mouse_visible, None);
    }

    #[test]
    fn config_patch_merge_preserves_existing_colors() {
        let original_colors = sample_colors(10);
        let mut patch = GhosttyConfigPatch {
            colors: Some(original_colors.clone()),
            font_size: Some(14.0),
            ..Default::default()
        };

        patch.merge(&GhosttyConfigPatch {
            colors: None,
            font_size: Some(16.0),
            ..Default::default()
        });

        assert_eq!(
            patch.colors.as_ref().map(|c| c.background),
            Some(original_colors.background)
        );
        assert_eq!(
            patch.colors.as_ref().map(|c| c.foreground),
            Some(original_colors.foreground)
        );
        assert_eq!(patch.font_size, Some(16.0));
    }

    #[test]
    fn config_patch_merge_replaces_colors_when_present() {
        let replacement_colors = sample_colors(40);
        let mut patch = GhosttyConfigPatch {
            colors: Some(sample_colors(10)),
            font_size: Some(14.0),
            ..Default::default()
        };

        patch.merge(&GhosttyConfigPatch {
            colors: Some(replacement_colors.clone()),
            font_size: None,
            ..Default::default()
        });

        assert_eq!(
            patch.colors.as_ref().map(|c| c.background),
            Some(replacement_colors.background)
        );
        assert_eq!(
            patch.colors.as_ref().map(|c| c.foreground),
            Some(replacement_colors.foreground)
        );
        assert_eq!(patch.font_size, Some(14.0));
    }

    #[test]
    fn ghostty_config_sanitizes_gpui_pseudo_font_family() {
        let patch = GhosttyConfigPatch {
            font_family: Some(".ZedMono".to_string()),
            ..Default::default()
        };

        let config = patch.to_config_string(true).unwrap();
        assert!(config.contains("font-family = \"Ioskeley Mono\""));
        assert!(!config.contains(".ZedMono"));
    }

    #[test]
    fn ghostty_config_includes_configured_shell_command() {
        let patch = GhosttyConfigPatch {
            shell: Some("/opt/homebrew/bin/fish -l".to_string()),
            ..Default::default()
        };

        assert!(
            patch
                .to_config_string(true)
                .unwrap()
                .contains("command = \"/opt/homebrew/bin/fish -l\"")
        );
    }

    #[test]
    fn ghostty_config_preserves_fallback_order_and_appends_bundled_font() {
        let patch = GhosttyConfigPatch {
            font_family: Some("JetBrains Mono".to_string()),
            font_fallback: Some(vec![
                "Sarasa Mono SC".to_string(),
                "Ioskeley Mono".to_string(),
                "Segoe UI Emoji".to_string(),
            ]),
            ..Default::default()
        };

        let font_lines = patch
            .to_config_string(true)
            .unwrap()
            .lines()
            .filter(|line| line.starts_with("font-family ="))
            .map(str::to_string)
            .collect::<Vec<_>>();
        assert_eq!(
            font_lines,
            vec![
                "font-family = \"\"",
                "font-family = \"JetBrains Mono\"",
                "font-family = \"Sarasa Mono SC\"",
                "font-family = \"Segoe UI Emoji\"",
                "font-family = \"Ioskeley Mono\"",
            ]
        );
    }

    #[test]
    fn config_patch_merge_can_clear_font_fallbacks() {
        let mut patch = GhosttyConfigPatch {
            font_fallback: Some(vec!["Sarasa Mono SC".to_string()]),
            ..Default::default()
        };
        patch.merge(&GhosttyConfigPatch {
            font_fallback: Some(Vec::new()),
            ..Default::default()
        });
        assert_eq!(patch.font_fallback, Some(Vec::new()));
    }

    #[test]
    fn ghostty_config_always_includes_con_shell_integration_features() {
        let config = GhosttyConfigPatch::default()
            .to_config_string(true)
            .unwrap();

        assert!(config.contains("shell-integration-features = no-cursor,ssh-env\n"));
        assert!(!config.contains("ssh-terminfo"));
    }

    #[test]
    fn ghostty_config_only_previews_osc8_links() {
        let config = GhosttyConfigPatch::default()
            .to_config_string(true)
            .unwrap();

        assert!(config.contains("link-previews = osc8\n"));
    }

    #[test]
    fn ghostty_config_pins_clipboard_routing() {
        let config = GhosttyConfigPatch::default()
            .to_config_string(true)
            .unwrap();

        assert!(config.contains("copy-on-select = none\n"));
        assert!(config.contains("middle-click-action = ignore\n"));
    }

    #[test]
    fn ghostty_config_denies_reads_independently_of_writes() {
        for clipboard_write in [None, Some(false), Some(true)] {
            let config = GhosttyConfigPatch {
                clipboard_write,
                ..Default::default()
            }
            .to_config_string(true)
            .unwrap();
            assert!(config.contains("clipboard-read = deny\n"));
        }
    }

    #[test]
    fn ghostty_config_gates_kitty_clipboard_writes() {
        let disabled = GhosttyConfigPatch {
            clipboard_write: Some(false),
            ..Default::default()
        }
        .to_config_string(true)
        .unwrap();

        assert!(disabled.contains("clipboard-write = deny\n"));
        assert!(disabled.contains("clipboard-write-limit-bytes = 0\n"));
        for clipboard_write in [None, Some(true)] {
            let enabled = GhosttyConfigPatch {
                clipboard_write,
                ..Default::default()
            }
            .to_config_string(true)
            .unwrap();
            assert!(!enabled.contains("clipboard-write = allow\n"));
            assert!(enabled.contains("clipboard-write-limit-bytes = 1048576\n"));
        }
    }

    #[test]
    fn native_config_loads_relative_include_and_reports_effective_appearance() {
        ensure_ghostty_init().unwrap();
        let (_cleanup, root) = temp_test_dir("con-ghostty-native-config-test");
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(
            root.join("colors.conf"),
            "foreground = 123456\nbackground = abcdef\npalette = 1=010203\n",
        )
        .unwrap();
        let source = NativeConfigSource {
            text: "config-file = colors.conf\nfont-size = 17\nbackground-opacity = 0.75\n".into(),
            base_dir: root,
        };

        let defaults = GhosttyConfigPatch {
            colors: Some(sample_colors(0x80)),
            font_size: Some(11.0),
            background_opacity: Some(0.25),
            cursor_style: Some("bar".into()),
            ..Default::default()
        };
        let config =
            build_ghostty_config(&defaults, Some(&source), &GhosttyConfigPatch::default()).unwrap();
        let effective = effective_appearance(config.0).unwrap();

        assert_eq!(effective.foreground, [0x12, 0x34, 0x56]);
        assert_eq!(effective.background, [0xab, 0xcd, 0xef]);
        assert_eq!(effective.palette[1], [1, 2, 3]);
        assert_eq!(effective.font_size, 17.0);
        assert_eq!(effective.background_opacity, 0.75);

        // Runtime patches win for the current snapshot, but a subsequent full
        // native reload receives an empty override patch and restores source.
        let explicit = GhosttyConfigPatch {
            font_size: Some(23.0),
            background_opacity: Some(0.5),
            ..Default::default()
        };
        let patched = build_ghostty_config(&defaults, Some(&source), &explicit).unwrap();
        let patched = effective_appearance(patched.0).unwrap();
        assert_eq!(patched.font_size, 23.0);
        assert_eq!(patched.background_opacity, 0.5);

        let reloaded =
            build_ghostty_config(&defaults, Some(&source), &GhosttyConfigPatch::default()).unwrap();
        let reloaded = effective_appearance(reloaded.0).unwrap();
        assert_eq!(reloaded.font_size, 17.0);
        assert_eq!(reloaded.background_opacity, 0.75);
        assert_eq!(reloaded.foreground, [0x12, 0x34, 0x56]);
    }

    #[test]
    fn native_blur_resolves_includes_aliases_and_glass_materials() {
        let (_cleanup, root) = temp_test_dir("con-native-blur-test");
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(root.join("blur.conf"), "background-blur = 37\n").unwrap();
        for (text, expected) in [
            ("background-blur = false\n", 0),
            ("config-file = blur.conf\n", 37),
            ("background-blur = macos-glass-regular\n", -1),
            ("background-blur = macos-glass-clear\n", -2),
            (
                "background-blur = macos-glass-regular\nbackground-blur-radius = 70\n",
                70,
            ),
        ] {
            let effective = super::validate_native_config(text, &root).unwrap();
            assert_eq!(effective.background_blur, expected, "{text}");
        }
    }

    #[test]
    fn native_config_diagnostics_report_all_errors() {
        let (_cleanup, root) = temp_test_dir("con-native-diagnostics-test");
        std::fs::create_dir_all(&root).unwrap();
        let error = super::validate_native_config(
            "# Keep source line numbers\nnot-a-real-option = true\ncursor-style = invalid-style\n",
            &root,
        )
        .unwrap_err();
        let lines: Vec<_> = error.lines().collect();
        assert_eq!(lines.len(), 3, "{error}");
        assert_eq!(
            lines[0],
            "Ghostty configuration rejected with 2 diagnostic(s)"
        );
        assert!(
            lines[1] == "generated native configuration:2:not-a-real-option: unknown field",
            "{error}"
        );
        assert!(
            lines[2].starts_with(
                "generated native configuration:3:cursor-style: invalid value \"invalid-style\""
            ),
            "{error}"
        );
        // Diagnostics own their text after the native config and its temporary
        // source file are dropped, without leaving private config files behind.
        assert_eq!(std::fs::read_dir(&root).unwrap().count(), 0);
    }

    #[test]
    fn native_config_diagnostics_preserve_include_locations_and_load_errors() {
        let (_cleanup, root) = temp_test_dir("con-native-include-diagnostics-test");
        std::fs::create_dir_all(&root).unwrap();
        let include = root.join("样式.conf");
        std::fs::write(&include, "# Included config\nnot-an-option = true\n").unwrap();
        let error = super::validate_native_config("config-file = 样式.conf\n", &root).unwrap_err();
        assert!(
            error.contains(&format!(
                "{}:2:not-an-option: unknown field",
                include.display()
            )),
            "{error}"
        );

        let error =
            super::validate_native_config("config-file = missing.conf\n", &root).unwrap_err();
        assert!(error.contains("error opening config-file"), "{error}");
        assert!(
            error.contains("missing.conf: error.FileNotFound"),
            "{error}"
        );
    }

    #[test]
    fn native_config_diagnostics_identify_generated_patch_layers() {
        ensure_ghostty_init().unwrap();
        let invalid = GhosttyConfigPatch {
            cursor_style: Some("invalid-style".into()),
            ..Default::default()
        };
        let empty = GhosttyConfigPatch::default();
        for (defaults, overrides, label) in [
            (&invalid, &empty, "generated defaults:"),
            (&empty, &invalid, "generated runtime overrides:"),
        ] {
            let error = build_ghostty_config(defaults, None, overrides)
                .err()
                .expect("invalid patch must be rejected");
            let detail = error.lines().nth(1).expect("diagnostic detail");
            assert!(detail.starts_with(label), "{error}");
            assert!(detail.contains(":cursor-style: invalid value"), "{error}");
        }
    }

    #[test]
    fn native_command_quotes_are_literal_and_newlines_are_rejected() {
        ensure_ghostty_init().unwrap();
        let (_cleanup, root) = temp_test_dir("con-native-quote-test");
        std::fs::create_dir_all(&root).unwrap();
        let patch = GhosttyConfigPatch {
            shell: Some(r#"/bin/sh -c "printf hello""#.into()),
            ..Default::default()
        };
        let text = patch.to_config_string(false).unwrap();
        assert!(text.contains(r#"command = "/bin/sh -c "printf hello"""#));
        super::validate_native_config(text, &root).unwrap();
        let patch = GhosttyConfigPatch {
            shell: Some("/bin/sh\ncommand = injected".into()),
            ..Default::default()
        };
        assert!(patch.to_config_string(false).is_err());
    }

    #[test]
    fn native_padding_color_extends_by_default_and_preserves_user_choices() {
        ensure_ghostty_init().unwrap();
        let (_cleanup, root) = temp_test_dir("con-padding-color-test");
        std::fs::create_dir_all(&root).unwrap();
        for (text, expected) in [
            ("", "extend"),
            ("window-padding-color = background\n", "background"),
            ("window-padding-color = extend-always\n", "extend-always"),
        ] {
            let source = NativeConfigSource {
                text: text.into(),
                base_dir: root.clone(),
            };
            let config = build_ghostty_config(
                &GhosttyConfigPatch::default(),
                Some(&source),
                &GhosttyConfigPatch::default(),
            )
            .unwrap();
            let mut value: *const std::os::raw::c_char = std::ptr::null();
            let key = "window-padding-color";
            assert!(unsafe {
                crate::ffi::ghostty_config_get(
                    config.0,
                    (&mut value as *mut *const std::os::raw::c_char).cast(),
                    key.as_ptr().cast(),
                    key.len(),
                )
            });
            assert!(!value.is_null());
            assert_eq!(
                unsafe { std::ffi::CStr::from_ptr(value) }.to_str().unwrap(),
                expected
            );
        }
    }

    #[test]
    fn native_clipboard_policy_overrides_defaults_and_runtime_patch_overrides_native() {
        ensure_ghostty_init().unwrap();
        let (_cleanup, root) = temp_test_dir("con-clipboard-policy-test");
        std::fs::create_dir_all(&root).unwrap();
        for (default, native, runtime, expected) in [
            (false, "allow", None, "allow"),
            (true, "deny", None, "deny"),
            (false, "deny", Some(true), "allow"),
        ] {
            let source = NativeConfigSource {
                text: format!("clipboard-write = {native}\n"),
                base_dir: root.clone(),
            };
            let config = build_ghostty_config(
                &GhosttyConfigPatch {
                    clipboard_write: Some(default),
                    ..Default::default()
                },
                Some(&source),
                &GhosttyConfigPatch {
                    clipboard_write: runtime,
                    ..Default::default()
                },
            )
            .unwrap();
            let mut value: *const std::os::raw::c_char = std::ptr::null();
            let key = "clipboard-write";
            assert!(unsafe {
                crate::ffi::ghostty_config_get(
                    config.0,
                    (&mut value as *mut *const std::os::raw::c_char).cast(),
                    key.as_ptr().cast(),
                    key.len(),
                )
            });
            assert!(!value.is_null());
            assert_eq!(
                unsafe { std::ffi::CStr::from_ptr(value) }.to_str().unwrap(),
                expected
            );
        }
    }

    #[test]
    fn finds_ghostty_resources_inside_installed_app_bundle() {
        let (_cleanup, root) = temp_test_dir("con-ghostty-resources-test");
        let app_root = root.join("con Beta.app");
        let macos_dir = app_root.join("Contents/MacOS");
        let resources_dir = app_root.join("Contents/Resources/ghostty");
        let terminfo_file = app_root.join("Contents/Resources/terminfo/78/xterm-ghostty");
        std::fs::create_dir_all(&macos_dir).unwrap();
        std::fs::create_dir_all(&resources_dir).unwrap();
        std::fs::create_dir_all(terminfo_file.parent().unwrap()).unwrap();
        std::fs::write(&terminfo_file, b"terminfo").unwrap();

        let found = installed_app_ghostty_resources_dir_for_exe(&macos_dir.join("con"));

        assert_eq!(found.as_deref(), Some(resources_dir.as_path()));
    }

    #[test]
    fn finds_ghostty_resources_when_terminfo_uses_letter_bucket() {
        let (_cleanup, root) = temp_test_dir("con-ghostty-letter-terminfo-test");
        let app_root = root.join("con Beta.app");
        let macos_dir = app_root.join("Contents/MacOS");
        let resources_dir = app_root.join("Contents/Resources/ghostty");
        let terminfo_file = app_root.join("Contents/Resources/terminfo/x/xterm-ghostty");
        std::fs::create_dir_all(&macos_dir).unwrap();
        std::fs::create_dir_all(&resources_dir).unwrap();
        std::fs::create_dir_all(terminfo_file.parent().unwrap()).unwrap();
        std::fs::write(&terminfo_file, b"terminfo").unwrap();

        let found = installed_app_ghostty_resources_dir_for_exe(&macos_dir.join("con"));

        assert_eq!(found.as_deref(), Some(resources_dir.as_path()));
    }

    #[test]
    fn ignores_installed_app_resources_when_bundled_terminfo_is_missing() {
        let (_cleanup, root) = temp_test_dir("con-ghostty-missing-terminfo-test");
        let app_root = root.join("con.app");
        let macos_dir = app_root.join("Contents/MacOS");
        let resources_dir = app_root.join("Contents/Resources/ghostty");
        std::fs::create_dir_all(&macos_dir).unwrap();
        std::fs::create_dir_all(&resources_dir).unwrap();

        let found = installed_app_ghostty_resources_dir_for_exe(&macos_dir.join("con"));

        assert_eq!(found, None);
    }

    struct Cleanup(std::path::PathBuf);

    impl Drop for Cleanup {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn temp_test_dir(prefix: &str) -> (Cleanup, std::path::PathBuf) {
        let unique = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = std::env::temp_dir().join(format!("{prefix}-{}-{unique}", std::process::id()));
        (Cleanup(root.clone()), root)
    }
}
