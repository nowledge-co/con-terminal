//! Windows frame transfer policy. No device queries or waits on startup.
use con_core::config::WindowsFrameTransfer;
use std::sync::{
    OnceLock,
    atomic::{AtomicBool, AtomicU8, Ordering},
};

// A GPUI replay before the next prepaint must not erase a rejection.
#[derive(Default)]
pub(super) struct Feedback(AtomicU8);

impl Feedback {
    pub(super) fn report(&self, accepted: bool) {
        if accepted {
            let _ = self
                .0
                .compare_exchange(0, 1, Ordering::Relaxed, Ordering::Relaxed);
        } else {
            self.0.store(2, Ordering::Relaxed);
        }
    }

    pub(super) fn take(&self) -> Option<bool> {
        match self.0.swap(0, Ordering::Relaxed) {
            1 => Some(true),
            2 => Some(false),
            _ => None,
        }
    }
}

static DISABLED: AtomicBool = AtomicBool::new(false);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Mode {
    Compatibility,
    Auto,
    Direct,
}

fn select(preference: WindowsFrameTransfer, channel: Option<&str>, setting: Option<&str>) -> Mode {
    match setting {
        Some("1" | "direct") => Mode::Direct,
        Some("auto") => Mode::Auto,
        None if preference == WindowsFrameTransfer::Compatibility => Mode::Compatibility,
        None if preference == WindowsFrameTransfer::Direct => Mode::Direct,
        None if channel == Some("beta") => Mode::Auto,
        _ => Mode::Compatibility,
    }
}

static MODE: OnceLock<Mode> = OnceLock::new();

pub(crate) fn configure(preference: WindowsFrameTransfer) {
    MODE.get_or_init(|| {
        let setting = std::env::var_os("CON_EXPERIMENTAL_D3D11");
        let mode = select(
            preference,
            option_env!("CON_RELEASE_CHANNEL"),
            setting.as_deref().map(|v| v.to_str().unwrap_or("")),
        );
        log::debug!("Windows frame transfer: {mode:?}");
        mode
    });
}

pub(super) fn mode() -> Mode {
    MODE.get().copied().unwrap_or(Mode::Compatibility)
}

impl Mode {
    pub(super) fn enabled(self) -> bool {
        self != Self::Compatibility && !DISABLED.load(Ordering::Relaxed)
    }
}

// A rejected paint must be followed by a complete strip baseline, even
// if no new PTY bytes arrive. Retry on demand only, never spin on a bad
// adapter or schedule a timer for an idle terminal.
#[derive(Default)]
pub(super) struct Retry {
    failures: u8,
    needs_baseline: bool,
    after: Option<std::time::Instant>,
}

impl Retry {
    pub(super) fn require_baseline(&mut self) {
        self.needs_baseline = true;
    }
    pub(super) fn painted(&mut self) {
        self.failures = 0;
    }

    pub(super) fn reject(&mut self, now: std::time::Instant, stage: &str) {
        if self.record_failure(now) && !DISABLED.swap(true, Ordering::Relaxed) {
            log::warn!(
                "Windows GPU transfer disabled until restart after three failures (last stage: {stage})"
            );
        }
    }

    fn record_failure(&mut self, now: std::time::Instant) -> bool {
        self.require_baseline();
        self.after = Some(now + std::time::Duration::from_secs(1));
        self.failures = self.failures.saturating_add(1);
        self.failures >= 3
    }
    pub(super) fn baseline_ready(&mut self) {
        self.needs_baseline = false;
    }
    pub(super) fn can_import(&self, now: std::time::Instant) -> bool {
        !self.needs_baseline && self.after.is_none_or(|after| now >= after)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejected_paint_survives_scene_replay_until_consumed() {
        let paint = Feedback::default();
        assert_eq!(paint.take(), None);
        paint.report(true);
        paint.report(false);
        paint.report(true);
        assert_eq!(paint.take(), Some(false));
        assert_eq!(paint.take(), None);
        paint.report(true);
        assert_eq!(paint.take(), Some(true));
    }

    #[test]
    fn channel_defaults_allow_explicit_choices_and_emergency_overrides() {
        use WindowsFrameTransfer::*;
        assert_eq!(select(Auto, Some("beta"), None), Mode::Auto);
        for channel in [None, Some("stable"), Some("dev")] {
            assert_eq!(select(Auto, channel, None), Mode::Compatibility);
            assert_eq!(select(Direct, channel, None), Mode::Direct);
            assert_eq!(select(Compatibility, channel, Some("1")), Mode::Direct);
            assert_eq!(select(Compatibility, channel, Some("auto")), Mode::Auto);
        }
        assert_eq!(
            select(Compatibility, Some("beta"), None),
            Mode::Compatibility
        );
        for value in ["0", "compatibility", "unknown", ""] {
            assert_eq!(
                select(Direct, Some("beta"), Some(value)),
                Mode::Compatibility
            );
        }
    }

    #[test]
    fn strips_do_not_clear_repeated_failures_but_a_successful_paint_does() {
        let mut retry = Retry::default();
        let now = std::time::Instant::now();
        for _ in 0..2 {
            assert!(!retry.record_failure(now));
            retry.baseline_ready();
        }
        retry.painted();
        assert!(!retry.record_failure(now));
        retry.baseline_ready();
        assert!(!retry.record_failure(now));
        retry.baseline_ready();
        assert!(retry.record_failure(now));
    }

    #[test]
    fn rejected_surface_needs_both_repaint_and_cooldown() {
        let mut retry = Retry::default();
        let now = std::time::Instant::now();
        let later = now + std::time::Duration::from_secs(2);
        retry.record_failure(now);
        assert!(!retry.can_import(later));
        retry.baseline_ready();
        assert!(!retry.can_import(now));
        assert!(retry.can_import(later));
        retry.require_baseline();
        assert!(!retry.can_import(later));
        retry.baseline_ready();
        assert!(retry.can_import(later));
    }
}
