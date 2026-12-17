//! Rust wrapper around libghostty's embedded C API.
//!
//! Backend selection per target:
//!
//! | target | backend | source |
//! |---|---|---|
//! | macOS | full libghostty (Metal + AppKit NSView) | `terminal.rs` + `ffi.rs` |
//! | Windows | libghostty-vt + ConPTY + D3D11 + DirectWrite, hosted via GPUI image composition | `windows/` |
//! | Linux | local backend scaffold (Unix PTY + future GPUI-owned renderer) | `linux/` |
//! | other | no-op stub (UI compiles, terminal pane shows placeholder) | `stub.rs` |
//!
//! All backends expose the same public type names — `GhosttyApp`,
//! `GhosttyTerminal`, `TerminalColors`, etc. — so cross-platform UI
//! code in `con-app` consumes them without per-callsite cfg gates.

// Suppress warnings from objc 0.2's `sel_impl!` and `class!` macros.
#![allow(unexpected_cfgs)]

pub mod openmono;
mod viewport_images;

/// Whether the build can publish a terminal and accept input from a phone.
pub const fn mobile_host_supported() -> bool {
    cfg!(con_ghostty_mobile_engine)
        && cfg!(any(
            target_os = "windows",
            target_os = "linux",
            all(
                target_os = "macos",
                con_ghostty_surface_capture,
                con_ghostty_remote_input
            )
        ))
}

/// The browser parser built alongside the portable native parser.
pub fn mobile_engine() -> Option<&'static [u8]> {
    #[cfg(con_ghostty_mobile_engine)]
    {
        Some(include_bytes!(concat!(
            env!("OUT_DIR"),
            "/mobile-engine/bin/ghostty-vt.wasm"
        )))
    }
    #[cfg(not(con_ghostty_mobile_engine))]
    {
        None
    }
}

#[cfg(any(
    target_os = "windows",
    target_os = "linux",
    all(test, feature = "vt-tests")
))]
use std::collections::hash_map::DefaultHasher;
#[cfg(any(
    target_os = "windows",
    target_os = "linux",
    all(test, feature = "vt-tests")
))]
use std::hash::{Hash, Hasher};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::Duration;
#[cfg(any(
    target_os = "windows",
    target_os = "linux",
    all(test, feature = "vt-tests")
))]
use std::time::Instant;

#[cfg(any(
    target_os = "windows",
    target_os = "linux",
    all(test, feature = "vt-tests")
))]
use parking_lot::Mutex;

pub(crate) const CLIPBOARD_WRITE_LIMIT_BYTES: usize = 1024 * 1024;
#[cfg(any(
    target_os = "windows",
    target_os = "linux",
    all(test, feature = "vt-tests")
))]
const DESKTOP_NOTIFICATION_TITLE_LIMIT_BYTES: usize = 63;
#[cfg(any(
    target_os = "windows",
    target_os = "linux",
    all(test, feature = "vt-tests")
))]
const DESKTOP_NOTIFICATION_BODY_LIMIT_BYTES: usize = 255;

pub(crate) struct ClipboardWritePolicy {
    enabled: AtomicBool,
}

impl ClipboardWritePolicy {
    pub(crate) fn new(enabled: bool) -> Self {
        Self {
            enabled: AtomicBool::new(enabled),
        }
    }

    pub(crate) fn is_enabled(&self) -> bool {
        self.enabled.load(Ordering::Acquire)
    }

    pub(crate) fn set_enabled(&self, enabled: bool) {
        self.enabled.store(enabled, Ordering::Release);
    }
}

pub(crate) fn clipboard_write_policy(initially_enabled: bool) -> Arc<ClipboardWritePolicy> {
    static POLICY: OnceLock<Arc<ClipboardWritePolicy>> = OnceLock::new();
    POLICY
        .get_or_init(|| Arc::new(ClipboardWritePolicy::new(initially_enabled)))
        .clone()
}

#[cfg(any(
    target_os = "windows",
    target_os = "linux",
    all(test, feature = "vt-tests")
))]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DesktopNotification {
    pub title: String,
    pub body: String,
}

#[cfg(any(
    target_os = "windows",
    target_os = "linux",
    all(test, feature = "vt-tests")
))]
impl DesktopNotification {
    pub(crate) fn from_bytes(title: &[u8], body: &[u8]) -> Self {
        Self {
            title: bounded_lossy_utf8(title, DESKTOP_NOTIFICATION_TITLE_LIMIT_BYTES),
            body: bounded_lossy_utf8(body, DESKTOP_NOTIFICATION_BODY_LIMIT_BYTES),
        }
    }
}

#[cfg(any(
    target_os = "windows",
    target_os = "linux",
    all(test, feature = "vt-tests")
))]
#[derive(Default)]
struct DesktopNotificationLimiter {
    last_accepted_at: Option<Instant>,
    last_digest: u64,
}

#[cfg(any(
    target_os = "windows",
    target_os = "linux",
    all(test, feature = "vt-tests")
))]
impl DesktopNotificationLimiter {
    fn accept(&mut self, title: &[u8], body: &[u8]) -> bool {
        let now = Instant::now();
        let elapsed = self
            .last_accepted_at
            .map(|last| now.saturating_duration_since(last));
        if elapsed.is_some_and(|elapsed| elapsed < Duration::from_secs(1)) {
            return false;
        }

        let mut hasher = DefaultHasher::new();
        title.hash(&mut hasher);
        body.hash(&mut hasher);
        let digest = hasher.finish();
        if digest == self.last_digest
            && elapsed.is_some_and(|elapsed| elapsed < Duration::from_secs(5))
        {
            return false;
        }

        self.last_accepted_at = Some(now);
        self.last_digest = digest;
        true
    }
}

#[cfg(any(
    target_os = "windows",
    target_os = "linux",
    all(test, feature = "vt-tests")
))]
pub struct DesktopNotificationPolicy {
    limiter: Arc<Mutex<DesktopNotificationLimiter>>,
    pending: Mutex<Option<DesktopNotification>>,
}

#[cfg(any(
    target_os = "windows",
    target_os = "linux",
    all(test, feature = "vt-tests")
))]
impl Default for DesktopNotificationPolicy {
    fn default() -> Self {
        Self {
            limiter: Arc::new(Mutex::new(DesktopNotificationLimiter::default())),
            pending: Mutex::new(None),
        }
    }
}

#[cfg(any(
    target_os = "windows",
    target_os = "linux",
    all(test, feature = "vt-tests")
))]
impl DesktopNotificationPolicy {
    fn with_limiter(limiter: Arc<Mutex<DesktopNotificationLimiter>>) -> Self {
        Self {
            limiter,
            pending: Mutex::new(None),
        }
    }

    pub(crate) fn push(&self, title: &[u8], body: &[u8]) -> bool {
        let title = &title[..title.len().min(DESKTOP_NOTIFICATION_TITLE_LIMIT_BYTES)];
        let body = &body[..body.len().min(DESKTOP_NOTIFICATION_BODY_LIMIT_BYTES)];
        if !self.limiter.lock().accept(title, body) {
            return false;
        }
        *self.pending.lock() = Some(DesktopNotification::from_bytes(title, body));
        true
    }

    fn take(&self) -> Option<DesktopNotification> {
        self.pending.lock().take()
    }
}

#[cfg(any(target_os = "windows", target_os = "linux"))]
pub(crate) fn desktop_notification_policy() -> Arc<DesktopNotificationPolicy> {
    static LIMITER: OnceLock<Arc<Mutex<DesktopNotificationLimiter>>> = OnceLock::new();
    let limiter = LIMITER
        .get_or_init(|| Arc::new(Mutex::new(DesktopNotificationLimiter::default())))
        .clone();
    Arc::new(DesktopNotificationPolicy::with_limiter(limiter))
}

#[cfg(any(
    target_os = "windows",
    target_os = "linux",
    all(test, feature = "vt-tests")
))]
fn bounded_lossy_utf8(bytes: &[u8], limit: usize) -> String {
    let text = String::from_utf8_lossy(&bytes[..bytes.len().min(limit)]);
    let mut end = text.len().min(limit);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    text[..end].to_owned()
}

#[cfg(any(target_os = "macos", target_os = "linux", target_os = "windows"))]
mod resume_capture;

/// One authenticated report plus its independently verified process and
/// fallback directory. Platform backends construct these after ownership checks.
pub type VerifiedResumeReport = (
    con_terminal::program_resume::ResumeOwner,
    con_terminal::program_resume::ResumeReport,
    Option<std::path::PathBuf>,
);

/// Raw capture is drained under the PTY lock; process verification runs after
/// releasing it so a slow OS query cannot hold up terminal rendering.
pub type ProgramResumeRead = Box<dyn FnOnce() -> anyhow::Result<Vec<VerifiedResumeReport>> + Send>;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct TerminalPromptState {
    pub cursor_at_prompt: bool,
    pub output_generation: u64,
}

pub fn restored_terminal_output_text(lines: &[String]) -> Option<String> {
    if lines.is_empty() {
        return None;
    }

    let mut output = String::new();
    for line in lines {
        for ch in line.chars() {
            if ch == '\t' || !ch.is_control() {
                output.push(ch);
            }
        }
        output.push_str("\r\n");
    }

    (!output.trim().is_empty()).then_some(output)
}

pub(crate) fn clipboard_mime_is_text(mime: &[u8]) -> bool {
    let media_type = mime
        .iter()
        .position(|byte| *byte == b';')
        .map_or(mime, |separator| &mime[..separator]);
    mime.eq_ignore_ascii_case(b"UTF8_STRING")
        || mime.eq_ignore_ascii_case(b"TEXT")
        || mime.eq_ignore_ascii_case(b"STRING")
        || media_type.eq_ignore_ascii_case(b"text/plain")
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TerminalProgress {
    Running(Option<u8>),
    Error(Option<u8>),
    Indeterminate,
    Paused(Option<u8>),
}

pub(crate) const TERMINAL_PROGRESS_TIMEOUT: Duration = Duration::from_secs(15);

impl TerminalProgress {
    pub(crate) fn from_ghostty_report(state: i32, progress: i8) -> Option<Option<Self>> {
        let percent = u8::try_from(progress)
            .ok()
            .filter(|percent| *percent <= 100);
        match state {
            0 => Some(None),
            1 => Some(Some(Self::Running(percent))),
            2 => Some(Some(Self::Error(percent))),
            3 => Some(Some(Self::Indeterminate)),
            4 => Some(Some(Self::Paused(percent))),
            _ => None,
        }
    }
}

mod program_events;

pub use program_events::ProgramStatusEvent;

#[cfg(any(
    target_os = "windows",
    target_os = "linux",
    all(test, feature = "vt-tests")
))]
mod transcript;

#[cfg(any(target_os = "windows", target_os = "linux", test))]
mod pty_write;

#[cfg(any(
    target_os = "windows",
    target_os = "linux",
    all(test, feature = "vt-tests")
))]
mod scroll;

pub mod process;

#[cfg(target_os = "macos")]
pub mod ffi;
#[cfg(target_os = "macos")]
mod raw_input;
#[cfg(target_os = "macos")]
pub mod terminal;

// `stub` defines the shared shape (TerminalColors, GhosttySplitDirection,
// MouseButton, etc.) — also used by the Windows backend's facade as the
// concrete type of cross-cutting values. On macOS the stub module isn't
// compiled because all types come from `terminal.rs`.
#[cfg(any(not(target_os = "macos"), all(test, feature = "vt-tests")))]
pub mod stub;

#[cfg(target_os = "linux")]
pub mod linux;

#[cfg(any(
    target_os = "windows",
    target_os = "linux",
    all(test, feature = "vt-tests")
))]
pub mod cursor;

#[cfg(any(
    target_os = "windows",
    target_os = "linux",
    all(test, feature = "vt-tests")
))]
pub mod vt;

#[cfg(target_os = "windows")]
pub mod windows;

// ── Re-exports per platform ────────────────────────────────────────────

#[cfg(target_os = "macos")]
pub use terminal::{
    CommandFinishedSignal, CommandRecord, GhosttyApp, GhosttyConfigPatch, GhosttyScrollbar,
    GhosttySplitDirection, GhosttySurfaceEvent, GhosttyTerminal, MouseButton, SurfaceSize,
    TerminalColors, TerminalState,
};

#[cfg(target_os = "windows")]
pub use stub::{
    CommandFinishedSignal, CommandRecord, GhosttyConfigPatch, GhosttyScrollbar,
    GhosttySplitDirection, GhosttySurfaceEvent, MouseButton, SurfaceSize, TerminalColors,
};
#[cfg(target_os = "windows")]
pub use windows::{WindowsGhosttyApp as GhosttyApp, WindowsGhosttyTerminal as GhosttyTerminal};

#[cfg(target_os = "linux")]
pub use linux::{LinuxGhosttyApp as GhosttyApp, LinuxGhosttyTerminal as GhosttyTerminal};
#[cfg(target_os = "linux")]
pub use stub::{
    CommandFinishedSignal, CommandRecord, GhosttyConfigPatch, GhosttyScrollbar,
    GhosttySplitDirection, GhosttySurfaceEvent, MouseButton, SurfaceSize, TerminalColors,
};
/// Re-exports for the Linux GPUI-owned terminal renderer in
/// `con-app/src/linux_view.rs`. These types are part of the cross-
/// platform `vt` parser surface and are stable enough for the view
/// to consume directly while we iterate on the Linux paint path.
#[cfg(target_os = "linux")]
pub use vt::{
    ATTR_BOLD, ATTR_INVERSE, ATTR_ITALIC, ATTR_STRIKE, ATTR_UNDERLINE, Cell as VtCell,
    Cursor as VtCursor, KittyImage, KittyPlacement, ScreenSnapshot,
};

#[cfg(all(
    not(target_os = "macos"),
    not(target_os = "windows"),
    not(target_os = "linux")
))]
pub use stub::{
    CommandFinishedSignal, CommandRecord, GhosttyApp, GhosttyConfigPatch, GhosttyScrollbar,
    GhosttySplitDirection, GhosttySurfaceEvent, GhosttyTerminal, MouseButton, SurfaceSize,
    TerminalColors,
};

#[cfg(test)]
mod tests {
    use super::clipboard_mime_is_text;
    #[cfg(any(
        target_os = "windows",
        target_os = "linux",
        all(test, feature = "vt-tests")
    ))]
    use super::{DesktopNotificationPolicy, bounded_lossy_utf8};
    #[cfg(any(
        target_os = "windows",
        target_os = "linux",
        all(test, feature = "vt-tests")
    ))]
    use std::time::{Duration, Instant};

    #[test]
    fn clipboard_text_mime_matching_is_exact_and_case_insensitive() {
        assert!(clipboard_mime_is_text(b"text/plain"));
        assert!(clipboard_mime_is_text(b"TEXT/PLAIN"));
        assert!(clipboard_mime_is_text(b"text/plain;charset=utf-8"));
        assert!(clipboard_mime_is_text(b"UTF8_STRING"));
        assert!(clipboard_mime_is_text(b"text"));
        assert!(clipboard_mime_is_text(b"STRING"));
        assert!(!clipboard_mime_is_text(b"text/plainEVIL"));
        assert!(!clipboard_mime_is_text(b"image/png"));
    }

    #[cfg(any(
        target_os = "windows",
        target_os = "linux",
        all(test, feature = "vt-tests")
    ))]
    #[test]
    fn desktop_notification_limiter_is_shared_without_crossing_pending_mailboxes() {
        let first = DesktopNotificationPolicy::default();
        let second = DesktopNotificationPolicy::with_limiter(first.limiter.clone());

        assert!(first.push(b"Build", b"Complete"));
        assert!(!second.push(b"Deploy", b"Complete"));
        assert_eq!(first.take().expect("pending notification").title, "Build");
        assert_eq!(second.take(), None);

        first.limiter.lock().last_accepted_at = Some(Instant::now() - Duration::from_secs(2));
        assert!(!second.push(b"Build", b"Complete"));
        assert!(second.push(b"Deploy", b"Complete"));
        assert_eq!(second.take().expect("pending notification").title, "Deploy");
        assert_eq!(first.take(), None);
    }

    #[cfg(any(
        target_os = "windows",
        target_os = "linux",
        all(test, feature = "vt-tests")
    ))]
    #[test]
    fn bounded_lossy_utf8_does_not_decode_past_the_output_limit() {
        let bytes = [vec![b'a'; 62], "é".as_bytes().to_vec(), vec![0xff; 1024]].concat();

        assert_eq!(bounded_lossy_utf8(&bytes, 63), "a".repeat(62));
    }
}
