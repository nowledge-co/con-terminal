//! TerminalPane — Ghostty-backed terminal pane wrapper.

use con_agent::context::{PaneObservationFrame, PaneObservationSupport, derive_screen_hints};
#[cfg(not(target_os = "macos"))]
use con_ghostty::TerminalColors;
use con_ghostty::{GhosttyTerminal, TerminalProgress, TerminalPromptState};
#[cfg(not(target_os = "macos"))]
use con_terminal::TerminalTheme;
use gpui::*;

use crate::ghostty_view::GhosttyView;
use crate::workspace::ConWorkspace;

#[derive(Default)]
pub(crate) struct ProgramResumeTracking {
    pub context: Option<uuid::Uuid>,
    pub live: con_terminal::program_resume::LiveResume,
    pub scan_pending: bool,
}

#[derive(Clone)]
pub struct TerminalPane {
    pub(crate) native_agent: crate::native_agent::SharedNativeAgent,
    /// Reference only. Arguments belong to the private per-account store.
    program_resume_record: std::rc::Rc<std::cell::Cell<Option<uuid::Uuid>>>,
    pub(crate) program_resume_tracking: std::rc::Rc<std::cell::RefCell<ProgramResumeTracking>>,
    entity: Entity<GhosttyView>,
    pub(crate) mobile_id: std::rc::Rc<std::cell::Cell<uuid::Uuid>>,
    subscriptions: std::rc::Rc<std::cell::RefCell<Vec<Subscription>>>,
    presentation_icon: std::rc::Rc<std::cell::Cell<&'static str>>,
    #[cfg(target_os = "macos")]
    pane_surround: crate::workspace::frame::PaneSurround,
}

impl TerminalPane {
    pub fn new(entity: Entity<GhosttyView>) -> Self {
        Self {
            native_agent: Default::default(),
            program_resume_record: Default::default(),
            program_resume_tracking: Default::default(),
            entity,
            mobile_id: std::rc::Rc::new(std::cell::Cell::new(uuid::Uuid::new_v4())),
            subscriptions: Default::default(),
            presentation_icon: std::rc::Rc::new(std::cell::Cell::new(
                crate::terminal_identity::TERMINAL,
            )),
            #[cfg(target_os = "macos")]
            pane_surround: Default::default(),
        }
    }

    pub(crate) fn saved_program_resume(&self) -> Option<uuid::Uuid> {
        self.program_resume_record.get()
    }

    pub(crate) fn recoverable_program_resume(&self) -> Option<uuid::Uuid> {
        if self
            .program_resume_tracking
            .borrow()
            .live
            .candidate()
            .is_some()
        {
            return None;
        }
        self.saved_program_resume()
    }

    pub(crate) fn take_program_resume_reader(
        &self,
        cx: &App,
    ) -> Option<con_ghostty::ProgramResumeRead> {
        #[cfg(any(target_os = "macos", target_os = "linux", target_os = "windows"))]
        return self
            .entity
            .read(cx)
            .terminal()?
            .take_program_resume_reader();

        #[cfg(not(any(target_os = "macos", target_os = "linux", target_os = "windows")))]
        {
            let _ = cx;
            None
        }
    }

    pub(crate) fn set_saved_program_resume(&self, record: Option<uuid::Uuid>) {
        self.program_resume_record.set(record);
    }

    pub(crate) fn take_saved_program_resume(&self) -> Option<uuid::Uuid> {
        self.program_resume_record.take()
    }

    pub(crate) fn presentation_icon(&self) -> &'static str {
        self.presentation_icon.get()
    }

    pub(crate) fn set_presentation_icon(&self, icon: &'static str) -> bool {
        self.presentation_icon.replace(icon) != icon
    }

    #[cfg(target_os = "macos")]
    pub fn pane_surround(&self, color: Hsla, depth: f32) -> impl IntoElement + use<> {
        self.pane_surround.render(color, depth)
    }

    pub fn title(&self, cx: &App) -> Option<String> {
        self.entity.read(cx).title()
    }

    /// Naming context excludes application-owned animation frames.
    pub fn title_name(&self, cx: &App) -> Option<String> {
        self.entity
            .read(cx)
            .terminal_title
            .name()
            .map(str::to_owned)
    }

    pub fn cached_title(&self, cx: &App) -> Option<String> {
        self.entity.read(cx).terminal_title.raw().map(str::to_owned)
    }

    pub fn current_dir(&self, cx: &App) -> Option<String> {
        self.entity.read(cx).current_dir()
    }

    pub fn foreground_process_group_id(&self, cx: &App) -> Option<u64> {
        self.entity
            .read(cx)
            .terminal()
            .and_then(|terminal| terminal.foreground_process_group_id())
    }

    pub fn surface_instance(&self, cx: &App) -> Option<std::sync::Weak<GhosttyTerminal>> {
        self.entity
            .read(cx)
            .terminal()
            .map(std::sync::Arc::downgrade)
    }

    #[cfg(target_os = "windows")]
    pub fn root_identity(&self, cx: &App) -> Option<con_ghostty::process::ProcessIdentity> {
        self.entity
            .read(cx)
            .terminal()
            .and_then(|terminal| terminal.root_identity())
    }

    pub(crate) fn program_resume_context(&self, cx: &App) -> Option<uuid::Uuid> {
        let terminal = self.entity.read(cx).terminal()?;
        if !terminal.is_alive() {
            return None;
        }
        #[cfg(any(target_os = "macos", target_os = "linux", target_os = "windows"))]
        return terminal.program_resume_context();
        #[cfg(not(any(target_os = "macos", target_os = "linux", target_os = "windows")))]
        None
    }

    pub fn tty_name(&self, cx: &App) -> Option<String> {
        self.entity
            .read(cx)
            .terminal()
            .and_then(|terminal| terminal.tty_name())
    }

    pub fn observation_support(&self, _cx: &App) -> PaneObservationSupport {
        #[cfg(target_os = "linux")]
        if self
            .entity
            .read(_cx)
            .terminal()
            .is_some_and(|terminal| terminal.uses_host_process_namespace())
        {
            // Host metadata is presentation-only; host PIDs and TTY names are
            // not available to the sandbox's local control-plane observations.
            return PaneObservationSupport::default();
        }
        PaneObservationSupport {
            foreground_process_group_id: GhosttyTerminal::SUPPORTS_FOREGROUND_PROCESS_GROUP_ID,
            tty_name: GhosttyTerminal::SUPPORTS_TTY_NAME,
            ..PaneObservationSupport::default()
        }
    }

    pub fn progress(&self, cx: &App) -> Option<TerminalProgress> {
        self.entity.read(cx).progress()
    }

    pub fn is_alive(&self, cx: &App) -> bool {
        self.entity.read(cx).is_alive()
    }

    pub fn prompt_state(&self, cx: &App) -> TerminalPromptState {
        self.entity
            .read(cx)
            .terminal()
            .map(|terminal| terminal.prompt_state())
            .unwrap_or_default()
    }

    pub fn surface_ready(&self, cx: &App) -> bool {
        self.entity.read(cx).surface_ready()
    }

    pub fn is_busy(&self, cx: &App) -> bool {
        self.entity
            .read(cx)
            .terminal()
            .map(|terminal| terminal.is_busy())
            .unwrap_or(false)
    }

    pub fn has_shell_integration(&self, cx: &App) -> bool {
        self.entity
            .read(cx)
            .terminal()
            .map(|terminal| {
                terminal.current_dir().is_some() || !terminal.command_history().is_empty()
            })
            .unwrap_or(false)
    }

    pub fn is_alt_screen(&self, _cx: &App) -> bool {
        false
    }

    pub fn write(&self, data: &[u8], cx: &mut App) {
        self.entity.update(cx, |view, _| view.write_or_queue(data));
    }

    /// Write only when the terminal is live and initialized, so the bytes go
    /// straight to the PTY instead of being queued for a surface that may
    /// never come up. Reports whether such a write was observed; `false`
    /// means the delivery result is unknown and must be reconciled by the user.
    pub fn write_observed(&self, data: &[u8], cx: &mut App) -> bool {
        self.entity.update(cx, |view, _| {
            if view.terminal().is_none() || !view.is_alive() {
                return false;
            }
            view.write_or_queue(data);
            true
        })
    }

    /// Automation bytes bypass keyboard encoding and paste transformations.
    #[cfg(target_os = "macos")]
    pub fn write_raw_observed(&self, data: &[u8], cx: &mut App) -> bool {
        let view = self.entity.read(cx);
        if !view.is_alive() {
            return false;
        }
        view.terminal()
            .is_some_and(|terminal| terminal.write_raw_to_pty(data).unwrap_or(false))
    }

    #[cfg(not(target_os = "macos"))]
    pub fn write_raw_observed(&self, _data: &[u8], _cx: &mut App) -> bool {
        false
    }

    pub fn ensure_surface(&self, window: &mut Window, cx: &mut App) {
        self.entity.update(cx, |view, cx| {
            view.ensure_initialized_for_control(window, cx)
        });
    }

    #[cfg(any(target_os = "macos", target_os = "linux", target_os = "windows"))]
    pub fn show_terminal_find(&self, window: &mut Window, cx: &mut App) {
        self.entity.update(cx, |view, cx| {
            view.ensure_initialized_for_control(window, cx);
            view.show_terminal_find(String::new(), window, cx);
        });
    }

    #[cfg(any(target_os = "macos", target_os = "windows", target_os = "linux"))]
    pub(crate) fn prepare_mobile_output(
        &self,
        bounds: Bounds<Pixels>,
        window: &mut Window,
        cx: &mut App,
    ) {
        #[cfg(target_os = "macos")]
        self.entity.update(cx, |view, cx| {
            view.prepare_unpresented_surface(bounds, window, cx)
        });
        #[cfg(not(target_os = "macos"))]
        self.sync_surface_layout(bounds, window, cx);
    }

    pub fn sync_surface_layout(&self, bounds: Bounds<Pixels>, window: &mut Window, cx: &mut App) {
        self.entity.update(cx, |view, cx| {
            view.sync_surface_layout_for_host(bounds, window, cx)
        });
    }

    #[cfg(target_os = "macos")]
    pub fn set_pane_clip(
        &self,
        bounds: Bounds<Pixels>,
        radius: f32,
        header_color: Hsla,
        chrome_alpha: f32,
        window: &Window,
        cx: &mut App,
    ) {
        self.entity.update(cx, |view, _| {
            view.set_pane_header_color(header_color);
            view.set_pane_chrome_alpha(chrome_alpha);
            view.set_pane_clip(bounds, radius, window);
        });
    }

    #[cfg(not(target_os = "macos"))]
    pub fn set_theme(
        &self,
        theme: &TerminalTheme,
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
        cx: &mut App,
    ) {
        let is_dark = theme.name.to_lowercase().contains("dark");
        if let Some(terminal) = self.entity.read(cx).terminal() {
            if let Err(err) = terminal.update_appearance(
                colors,
                font_family,
                font_fallback,
                font_size,
                background_opacity,
                background_blur,
                cursor_style,
                background_image,
                background_image_opacity,
                background_image_position,
                background_image_fit,
                background_image_repeat,
            ) {
                log::error!("Failed to update Ghostty surface appearance: {}", err);
            }
            terminal.set_color_scheme(is_dark);
        }
    }

    pub fn clear_scrollback(&self, cx: &mut App) {
        if let Some(terminal) = self.entity.read(cx).terminal()
            && let Err(err) = terminal.clear_screen_and_scrollback()
        {
            log::error!("Failed to clear Ghostty scrollback: {}", err);
        }
    }

    #[cfg(not(target_os = "macos"))]
    pub fn set_clipboard_write_enabled(&self, enabled: bool, cx: &App) -> Result<(), String> {
        if let Some(terminal) = self.entity.read(cx).terminal() {
            terminal.set_clipboard_write_enabled(enabled)?;
        }
        Ok(())
    }

    pub fn notify(&self, cx: &mut App) {
        self.entity.update(cx, |_, cx| cx.notify());
    }

    pub fn set_native_view_visible(&self, visible: bool, cx: &App) {
        self.entity.read(cx).set_visible(visible);
    }

    #[cfg(target_os = "macos")]
    pub fn set_handoff_menu_entry_enabled(&self, enabled: bool, cx: &App) {
        self.entity.read(cx).set_handoff_menu_entry_enabled(enabled);
    }

    #[cfg(target_os = "macos")]
    pub fn set_native_transition_underlay_visible(&self, visible: bool, cx: &App) {
        self.entity
            .read(cx)
            .set_transition_underlay_visible(visible);
    }

    pub fn shutdown_surface(&self, window: Option<&mut Window>, cx: &mut App) {
        self.entity
            .update(cx, |view, cx| view.shutdown_surface(window, cx));
    }

    pub fn set_focus_state(&self, focused: bool, cx: &mut App) {
        self.entity
            .update(cx, |view, _| view.set_surface_focus_state(focused));
    }

    pub fn refresh_surface(&self, cx: &App) {
        if let Some(terminal) = self.entity.read(cx).terminal() {
            terminal.refresh();
        }
    }

    pub fn drain_surface_state_with_native_scroll(
        &self,
        sync_native_scroll: bool,
        cx: &mut App,
    ) -> bool {
        self.entity.update(cx, |view, cx| {
            view.drain_surface_state(sync_native_scroll, cx)
        })
    }

    pub fn pump_surface_deferred_work(&self, cx: &mut App) -> bool {
        self.entity
            .update(cx, |view, cx| view.pump_deferred_work(cx))
    }

    pub fn sync_window_background_blur(&self, cx: &mut App) {
        self.entity
            .update(cx, |view, _| view.sync_window_background_blur());
    }

    #[cfg(target_os = "macos")]
    pub fn mark_native_layout_pending(&self, cx: &mut App) {
        self.entity
            .update(cx, |view, cx| view.mark_native_layout_pending(cx));
    }

    pub fn selection_text(&self, cx: &App) -> Option<String> {
        self.entity.read(cx).selection_text()
    }

    pub fn release_mouse_selection(&self, cx: &mut App) {
        self.entity
            .update(cx, |view, cx| view.release_mouse_selection(cx));
    }

    #[cfg(target_os = "macos")]
    pub(crate) fn install_native_agent_context(&self, cx: &mut App) {
        self.entity.update(cx, |view, _| {
            view.native_agent_state = Some(self.native_agent.clone());
        });
    }

    pub(crate) fn saved_native_session(
        &self,
        cx: &App,
    ) -> Option<con_core::native_session::NativeAgentSession> {
        let mut reference = self.native_agent.borrow().reference.clone()?;
        if let Some(size) = self
            .surface_instance(cx)
            .and_then(|terminal| terminal.upgrade())
            .map(|terminal| terminal.size())
            && size.width_px > 0
            && size.height_px > 0
        {
            reference.viewport_pixels = Some([size.width_px, size.height_px]);
        }
        Some(reference)
    }

    #[cfg(target_os = "macos")]
    pub(crate) fn prepare_native_resume(&self, window: &mut Window, cx: &mut App) {
        self.entity.update(cx, |view, cx| {
            view.ensure_native_resume_terminal(window, cx)
        });
    }

    pub(crate) fn request_native_session_action(&self, forget: bool, cx: &mut App) {
        #[cfg(target_os = "macos")]
        self.entity.update(cx, |_, cx| {
            cx.emit(crate::ghostty_view::GhosttyNativeSessionRequested(forget))
        });
        #[cfg(not(target_os = "macos"))]
        let _ = (forget, cx);
    }

    pub(crate) fn notify_native_agent(&self, cx: &mut App) {
        self.entity.update(cx, |_, cx| cx.notify());
    }

    pub(crate) fn move_to_window(&self, window: &mut Window, cx: &mut App) {
        self.entity
            .update(cx, |view, cx| view.move_to_window(window, cx));
    }

    pub fn entity_id(&self) -> EntityId {
        self.entity.entity_id()
    }

    pub fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.entity.focus_handle(cx)
    }

    pub fn focus(&self, window: &mut Window, cx: &mut App) {
        self.focus_handle(cx).focus(window, cx);
    }

    pub fn is_focused(&self, window: &Window, cx: &App) -> bool {
        self.focus_handle(cx).is_focused(window)
    }

    pub fn render_child(&self) -> AnyElement {
        self.entity.clone().into_any_element()
    }

    pub fn content_lines(&self, n: usize, cx: &App) -> Vec<String> {
        self.entity
            .read(cx)
            .terminal()
            .map(|terminal| terminal.read_screen_text(n))
            .unwrap_or_default()
    }

    pub fn recent_lines(&self, n: usize, cx: &App) -> Vec<String> {
        self.entity
            .read(cx)
            .terminal()
            .map(|terminal| terminal.read_recent_lines(n))
            .unwrap_or_default()
    }

    pub fn last_command(&self, _cx: &App) -> Option<String> {
        None
    }

    pub fn last_exit_code(&self, cx: &App) -> Option<i32> {
        self.entity
            .read(cx)
            .terminal()
            .and_then(|terminal| terminal.last_exit_code())
    }

    pub fn take_command_finished(&self, cx: &App) -> Option<(Option<i32>, std::time::Duration)> {
        self.entity
            .read(cx)
            .terminal()
            .and_then(|terminal| terminal.take_command_finished())
            .map(|signal| (signal.exit_code, signal.duration))
    }

    pub fn last_command_duration(&self, cx: &App) -> Option<std::time::Duration> {
        self.entity
            .read(cx)
            .terminal()
            .and_then(|terminal| terminal.last_command_duration())
    }

    pub fn input_generation(&self, cx: &App) -> u64 {
        self.entity
            .read(cx)
            .terminal()
            .map(|terminal| terminal.input_generation())
            .unwrap_or(0)
    }

    pub fn recover_shell_prompt_state(&self, cx: &App) {
        if let Some(terminal) = self.entity.read(cx).terminal() {
            terminal.recover_shell_prompt_state();
        }
    }

    pub fn observation_frame(&self, recent_output_lines: usize, cx: &App) -> PaneObservationFrame {
        let visible_output = self.content_lines(recent_output_lines, cx);
        let recent_output = self.recent_lines(recent_output_lines, cx);
        let title = self.title(cx);
        PaneObservationFrame {
            title: title.clone(),
            cwd: self.current_dir(cx),
            foreground_process_group_id: self.foreground_process_group_id(cx),
            tty_name: self.tty_name(cx),
            screen_hints: derive_screen_hints(
                title.as_deref(),
                if visible_output.is_empty() {
                    &recent_output
                } else {
                    &visible_output
                },
            ),
            recent_output: if recent_output.is_empty() {
                visible_output
            } else {
                recent_output
            },
            last_command: self.last_command(cx),
            last_exit_code: self.last_exit_code(cx),
            last_command_duration_secs: self.last_command_duration(cx).map(|d| d.as_secs_f64()),
            support: self.observation_support(cx),
            has_shell_integration: self.has_shell_integration(cx),
            is_alt_screen: self.is_alt_screen(cx),
            is_busy: self.is_busy(cx),
            input_generation: self.input_generation(cx),
            last_command_finished_input_generation: self
                .entity
                .read(cx)
                .terminal()
                .map(|terminal| terminal.last_command_finished_input_generation())
                .unwrap_or(0),
        }
    }

    pub fn grid_size(&self, cx: &App) -> (usize, usize) {
        let size = self
            .entity
            .read(cx)
            .terminal()
            .map(|terminal| terminal.size());
        match size {
            Some(size) => (size.columns as usize, size.rows as usize),
            None => (80, 24),
        }
    }

    pub fn search_text(&self, pattern: &str, limit: usize, cx: &App) -> Vec<(usize, String)> {
        self.entity
            .read(cx)
            .terminal()
            .map(|terminal| terminal.search_text(pattern, limit))
            .unwrap_or_default()
    }
}

pub fn subscribe_terminal_pane(
    pane: &TerminalPane,
    window: &mut Window,
    cx: &mut Context<ConWorkspace>,
) {
    // Ownership follows the terminal, not its original workspace/window.
    let mut subscriptions = pane.subscriptions.borrow_mut();
    subscriptions.clear();
    #[cfg(any(target_os = "windows", target_os = "linux"))]
    pane.entity.update(cx, |view, cx| {
        // Input-bar broadcast targets are not keyboard focus. Report only
        // the GPUI leaf focus in an active window, including modal blur.
        let focus = view.focus_handle(cx);
        subscriptions.push(cx.on_focus(&focus, window, GhosttyView::sync_terminal_focus));
        subscriptions.push(cx.on_blur(&focus, window, GhosttyView::sync_terminal_focus));
        subscriptions.push(cx.observe_window_activation(window, GhosttyView::sync_terminal_focus));
        view.sync_terminal_focus(window, cx);
    });
    #[cfg(target_os = "macos")]
    subscriptions.push(cx.subscribe_in(
        &pane.entity,
        window,
        ConWorkspace::on_native_session_requested,
    ));
    #[cfg(target_os = "macos")]
    subscriptions.push(cx.subscribe_in(
        &pane.entity,
        window,
        ConWorkspace::on_terminal_file_requested,
    ));
    subscriptions.push(cx.subscribe_in(
        &pane.entity,
        window,
        ConWorkspace::on_terminal_focus_changed,
    ));
    subscriptions.push(cx.subscribe_in(
        &pane.entity,
        window,
        ConWorkspace::on_terminal_process_exited,
    ));
    subscriptions.push(cx.subscribe_in(
        &pane.entity,
        window,
        ConWorkspace::on_terminal_title_changed,
    ));
    subscriptions.push(cx.subscribe_in(&pane.entity, window, ConWorkspace::on_terminal_bell));
    #[cfg(any(target_os = "windows", target_os = "linux"))]
    subscriptions.push(cx.subscribe_in(
        &pane.entity,
        window,
        ConWorkspace::on_terminal_desktop_notification,
    ));
    subscriptions.push(cx.subscribe_in(
        &pane.entity,
        window,
        ConWorkspace::on_terminal_cwd_changed,
    ));
    subscriptions.push(cx.subscribe_in(
        &pane.entity,
        window,
        ConWorkspace::on_terminal_progress_changed,
    ));
    subscriptions.push(cx.subscribe_in(
        &pane.entity,
        window,
        ConWorkspace::on_terminal_split_requested,
    ));
}
