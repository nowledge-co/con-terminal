//! macOS surface input dispatched only on its owning GPUI thread.

use std::sync::{Arc, Weak, atomic::Ordering};

use super::GhosttyTerminal;

#[cfg(con_ghostty_remote_input)]
use crate::ffi::ghostty_surface_t;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NativeRemoteInputError {
    LeaseLost,
    Rejected,
    Unavailable,
}

pub struct NativeRemoteInput {
    terminal: Weak<GhosttyTerminal>,
    claimed_generation: Option<u64>,
}

impl GhosttyTerminal {
    pub fn open_remote_input(self: &Arc<Self>) -> Option<NativeRemoteInput> {
        if !cfg!(con_ghostty_remote_input) {
            return None;
        }
        Some(NativeRemoteInput {
            terminal: Arc::downgrade(self),
            claimed_generation: None,
        })
    }
}

impl NativeRemoteInput {
    /// The caller must run both claim and dispatch on the surface owner.
    pub fn claim(&mut self) -> Result<(), NativeRemoteInputError> {
        let terminal = self.live_surface()?;
        self.claimed_generation = Some(terminal.remote_input_generation.load(Ordering::Relaxed));
        Ok(())
    }

    fn live_surface(&self) -> Result<Arc<GhosttyTerminal>, NativeRemoteInputError> {
        let terminal = self
            .terminal
            .upgrade()
            .ok_or(NativeRemoteInputError::LeaseLost)?;
        if std::thread::current().id() != terminal.surface_owner_thread {
            return Err(NativeRemoteInputError::Unavailable);
        }
        if !terminal.is_alive() {
            return Err(NativeRemoteInputError::LeaseLost);
        }
        Ok(terminal)
    }

    pub fn text(&self, text: &str) -> Result<(), NativeRemoteInputError> {
        self.write(RemoteAction::Text(text))
    }

    pub fn key(&self, name: &str, modifiers: i32) -> Result<(), NativeRemoteInputError> {
        self.write(RemoteAction::Key(name, modifiers))
    }

    pub fn paste(&self, text: &str) -> Result<(), NativeRemoteInputError> {
        self.write(RemoteAction::Paste(text))
    }

    pub fn tap(
        &self,
        column: u16,
        row: u16,
        columns: u16,
        rows: u16,
    ) -> Result<(), NativeRemoteInputError> {
        self.write(RemoteAction::Tap(column, row, columns, rows))
    }

    pub fn scroll(
        &self,
        column: u16,
        row: u16,
        columns: u16,
        rows: u16,
        lines: i8,
    ) -> Result<(), NativeRemoteInputError> {
        self.write(RemoteAction::Scroll(column, row, columns, rows, lines))
    }

    fn write(&self, action: RemoteAction<'_>) -> Result<(), NativeRemoteInputError> {
        let terminal = self.live_surface()?;
        if self.claimed_generation != Some(terminal.remote_input_generation.load(Ordering::Relaxed))
        {
            return Err(NativeRemoteInputError::LeaseLost);
        }
        action.apply(&terminal)?;
        if !matches!(action, RemoteAction::Tap(..) | RemoteAction::Scroll(..)) {
            let mut state = terminal.state.lock();
            state.input_generation = state.input_generation.saturating_add(1);
            drop(state);
            terminal.note_program_key();
        }
        Ok(())
    }
}

#[derive(Clone, Copy)]
#[cfg_attr(not(con_ghostty_remote_input), allow(dead_code))]
enum RemoteAction<'a> {
    Text(&'a str),
    Key(&'a str, i32),
    Paste(&'a str),
    Tap(u16, u16, u16, u16),
    Scroll(u16, u16, u16, u16, i8),
}

impl RemoteAction<'_> {
    #[cfg(con_ghostty_remote_input)]
    fn apply(self, terminal: &GhosttyTerminal) -> Result<(), NativeRemoteInputError> {
        let surface = terminal.raw_surface();
        // SAFETY: the owner dispatches synchronously with a strong terminal
        // reference. The ABI borrows the UTF-8 buffers for this call only.
        let status = unsafe {
            match self {
                Self::Text(text) => ghostty_surface_remote_text(surface, text.as_ptr(), text.len()),
                Self::Key(name, mods) => {
                    ghostty_surface_remote_key(surface, name.as_ptr(), name.len(), mods)
                }
                Self::Paste(text) => {
                    ghostty_surface_remote_paste(surface, text.as_ptr(), text.len())
                }
                Self::Scroll(column, row, columns, rows, lines) => {
                    let size = terminal.size();
                    if (size.columns, size.rows) == (columns, rows)
                        && column < columns
                        && row < rows
                        && terminal.mouse_captured()
                    {
                        let scale =
                            f64::from_bits(terminal.remote_content_scale.load(Ordering::Relaxed));
                        let cell_center = |index, cell, extent: u32, count| {
                            let inset = extent.saturating_sub(u32::from(count) * cell);
                            (f64::from(inset) / 2.0 + (f64::from(index) + 0.5) * f64::from(cell))
                                / scale
                        };
                        let x = cell_center(column, size.cell_width_px, size.width_px, columns);
                        let y = cell_center(row, size.cell_height_px, size.height_px, rows);
                        terminal.send_mouse_pos(x, y, 0);
                        // Ghostty uses positive Y for wheel-up, unlike DOM scrolling.
                        crate::ffi::ghostty_surface_mouse_scroll(
                            surface,
                            0.0,
                            -f64::from(lines.clamp(-8, 8)) * f64::from(size.cell_height_px),
                            crate::ffi::GHOSTTY_SCROLL_MODS_PRECISION,
                        );
                    }
                    0
                }
                Self::Tap(column, row, columns, rows) => {
                    ghostty_surface_remote_tap(surface, column, row, columns, rows)
                }
            }
        };
        match status {
            0 => Ok(()),
            1 => Err(NativeRemoteInputError::Rejected),
            _ => Err(NativeRemoteInputError::Unavailable),
        }
    }

    #[cfg(not(con_ghostty_remote_input))]
    fn apply(self, _: &GhosttyTerminal) -> Result<(), NativeRemoteInputError> {
        Err(NativeRemoteInputError::Unavailable)
    }
}

#[cfg(con_ghostty_remote_input)]
unsafe extern "C" {
    fn ghostty_surface_remote_text(surface: ghostty_surface_t, text: *const u8, len: usize) -> i32;
    fn ghostty_surface_remote_key(
        surface: ghostty_surface_t,
        name: *const u8,
        len: usize,
        mods: i32,
    ) -> i32;
    fn ghostty_surface_remote_paste(surface: ghostty_surface_t, text: *const u8, len: usize)
    -> i32;
    fn ghostty_surface_remote_tap(
        surface: ghostty_surface_t,
        column: u16,
        row: u16,
        columns: u16,
        rows: u16,
    ) -> i32;
}
