use gpui::*;
use gpui_component::input::InputState;
use gpui_component::scroll::ScrollableElement;
use gpui_component::{ActiveTheme, input::Input};

use crate::motion::{MotionValue, vertical_reveal_offset};
use crate::ui_scale::ui_icon_px;

actions!(command_palette, [ToggleCommandPalette]);

/// A command palette action entry
#[derive(Clone)]
struct PaletteAction<'a> {
    id: &'a str,
    label: &'a str,
    shortcut: &'static str,
    category: &'static str,
}

// Shortcut strings are parsed by `Keystroke::parse` and rendered by
// `Kbd`, so `secondary-` shows as ⌘ on macOS and Ctrl on Windows/Linux.
#[cfg(target_os = "macos")]
const TOGGLE_PANE_ZOOM_SHORTCUT: &str = "secondary-shift-enter";
#[cfg(not(target_os = "macos"))]
const TOGGLE_PANE_ZOOM_SHORTCUT: &str = "alt-shift-enter";
#[cfg(target_os = "macos")]
const TOGGLE_LEFT_SIDEBAR_SHORTCUT: &str = "secondary-b";
#[cfg(not(target_os = "macos"))]
const TOGGLE_LEFT_SIDEBAR_SHORTCUT: &str = "ctrl-shift-b";
#[cfg(target_os = "macos")]
const FOCUS_FILES_SHORTCUT: &str = "secondary-alt-e";
#[cfg(not(target_os = "macos"))]
const FOCUS_FILES_SHORTCUT: &str = "secondary-shift-e";
const SEARCH_FILES_SHORTCUT: &str = "secondary-shift-f";
#[cfg(target_os = "macos")]
const NEW_SURFACE_SHORTCUT: &str = "secondary-alt-t";
#[cfg(not(target_os = "macos"))]
const NEW_SURFACE_SHORTCUT: &str = "alt-shift-t";
#[cfg(target_os = "macos")]
const NEW_SURFACE_SPLIT_RIGHT_SHORTCUT: &str = "secondary-alt-d";
#[cfg(not(target_os = "macos"))]
const NEW_SURFACE_SPLIT_RIGHT_SHORTCUT: &str = "alt-shift-right";
#[cfg(target_os = "macos")]
const NEW_SURFACE_SPLIT_DOWN_SHORTCUT: &str = "secondary-alt-shift-d";
#[cfg(not(target_os = "macos"))]
const NEW_SURFACE_SPLIT_DOWN_SHORTCUT: &str = "alt-shift-down";
#[cfg(target_os = "macos")]
const NEXT_SURFACE_SHORTCUT: &str = "secondary-ctrl-]";
#[cfg(not(target_os = "macos"))]
const NEXT_SURFACE_SHORTCUT: &str = "alt-shift-]";
#[cfg(target_os = "macos")]
const PREVIOUS_SURFACE_SHORTCUT: &str = "secondary-ctrl-[";
#[cfg(not(target_os = "macos"))]
const PREVIOUS_SURFACE_SHORTCUT: &str = "alt-shift-[";
#[cfg(target_os = "macos")]
const RENAME_SURFACE_SHORTCUT: &str = "secondary-alt-r";
#[cfg(not(target_os = "macos"))]
const RENAME_SURFACE_SHORTCUT: &str = "alt-shift-r";
#[cfg(target_os = "macos")]
const CLOSE_SURFACE_SHORTCUT: &str = "secondary-alt-shift-w";
#[cfg(not(target_os = "macos"))]
const CLOSE_SURFACE_SHORTCUT: &str = "alt-shift-x";

const PALETTE_ACTIONS: &[PaletteAction<'static>] = &[
    #[cfg(any(target_os = "macos", target_os = "windows", target_os = "linux"))]
    PaletteAction {
        id: "pair-mobile-control",
        label: "Pair Phone (Control)…",
        shortcut: "",
        category: "Workspace",
    },
    #[cfg(any(target_os = "macos", target_os = "windows", target_os = "linux"))]
    PaletteAction {
        id: "pair-mobile-view",
        label: "Pair Phone (View Only)…",
        shortcut: "",
        category: "Workspace",
    },
    #[cfg(any(target_os = "macos", target_os = "windows", target_os = "linux"))]
    PaletteAction {
        id: "mobile-devices",
        label: "Mobile Devices…",
        shortcut: "",
        category: "Workspace",
    },
    #[cfg(any(target_os = "macos", target_os = "windows", target_os = "linux"))]
    PaletteAction {
        id: "start-mobile-access",
        label: "Start Mobile Access",
        shortcut: "",
        category: "Workspace",
    },
    #[cfg(any(target_os = "macos", target_os = "windows", target_os = "linux"))]
    PaletteAction {
        id: "stop-mobile-access",
        label: "Stop Mobile Access",
        shortcut: "",
        category: "Workspace",
    },
    PaletteAction {
        id: "review-program-resume",
        label: "Review Program Resume…",
        shortcut: "",
        category: "Terminal",
    },
    #[cfg(target_os = "macos")]
    PaletteAction {
        id: "handoff-agent",
        label: "Handoff Agent…",
        shortcut: "",
        category: "Agent",
    },
    PaletteAction {
        id: "new-window",
        label: "New Window",
        shortcut: "secondary-n",
        category: "App",
    },
    #[cfg(target_os = "macos")]
    PaletteAction {
        id: "minimize-window",
        label: "Minimize Window",
        shortcut: "secondary-m",
        category: "App",
    },
    #[cfg(target_os = "macos")]
    PaletteAction {
        id: "quick-terminal",
        label: "Quick Terminal",
        shortcut: "",
        category: "App",
    },
    PaletteAction {
        id: "new-tab",
        label: "New Tab",
        shortcut: "secondary-t",
        category: "Terminal",
    },
    PaletteAction {
        id: "export-workspace-layout",
        label: "Save Layout Profile",
        shortcut: "",
        category: "Workspace",
    },
    PaletteAction {
        id: "add-workspace-layout-tabs",
        label: "Add Tabs from Layout Profile",
        shortcut: "",
        category: "Workspace",
    },
    PaletteAction {
        id: "open-workspace-layout-window",
        label: "Open Layout Profile in New Window",
        shortcut: "",
        category: "Workspace",
    },
    PaletteAction {
        id: "next-tab",
        label: "Next Tab",
        shortcut: "ctrl-tab",
        category: "Terminal",
    },
    PaletteAction {
        id: "previous-tab",
        label: "Previous Tab",
        shortcut: "ctrl-shift-tab",
        category: "Terminal",
    },
    PaletteAction {
        id: "close-tab",
        label: "Close Tab",
        shortcut: "secondary-w",
        category: "Terminal",
    },
    PaletteAction {
        id: "clear-terminal",
        label: "Clear Terminal",
        shortcut: "secondary-k",
        category: "Terminal",
    },
    #[cfg(any(target_os = "macos", target_os = "linux", target_os = "windows"))]
    PaletteAction {
        id: "find-in-terminal",
        label: "Find in Terminal",
        shortcut: "",
        category: "Terminal",
    },
    PaletteAction {
        id: "clear-restored-terminal-history",
        label: "Clear Restored Terminal History",
        shortcut: "",
        category: "Privacy",
    },
    PaletteAction {
        id: "focus-terminal",
        label: "Focus Terminal",
        shortcut: "",
        category: "Terminal",
    },
    PaletteAction {
        id: "toggle-agent",
        label: "Toggle Agent Panel",
        shortcut: "secondary-l",
        category: "Agent",
    },
    PaletteAction {
        id: "cycle-input-mode",
        label: "Cycle Input Mode",
        shortcut: "secondary-;",
        category: "Input",
    },
    PaletteAction {
        id: "split-right",
        label: "Split Right",
        shortcut: "secondary-d",
        category: "Pane",
    },
    PaletteAction {
        id: "split-down",
        label: "Split Down",
        shortcut: "secondary-shift-d",
        category: "Pane",
    },
    PaletteAction {
        id: "split-left",
        label: "Split Left",
        shortcut: "",
        category: "Pane",
    },
    PaletteAction {
        id: "split-up",
        label: "Split Up",
        shortcut: "",
        category: "Pane",
    },
    PaletteAction {
        id: "toggle-pane-zoom",
        label: "Toggle Pane Zoom",
        shortcut: TOGGLE_PANE_ZOOM_SHORTCUT,
        category: "Pane",
    },
    PaletteAction {
        id: "new-surface",
        label: "New Surface Tab",
        shortcut: NEW_SURFACE_SHORTCUT,
        category: "Surface",
    },
    PaletteAction {
        id: "new-surface-split-right",
        label: "New Surface Pane Right",
        shortcut: NEW_SURFACE_SPLIT_RIGHT_SHORTCUT,
        category: "Surface",
    },
    PaletteAction {
        id: "new-surface-split-down",
        label: "New Surface Pane Down",
        shortcut: NEW_SURFACE_SPLIT_DOWN_SHORTCUT,
        category: "Surface",
    },
    PaletteAction {
        id: "next-surface",
        label: "Next Surface Tab",
        shortcut: NEXT_SURFACE_SHORTCUT,
        category: "Surface",
    },
    PaletteAction {
        id: "previous-surface",
        label: "Previous Surface Tab",
        shortcut: PREVIOUS_SURFACE_SHORTCUT,
        category: "Surface",
    },
    PaletteAction {
        id: "rename-surface",
        label: "Rename Current Surface",
        shortcut: RENAME_SURFACE_SHORTCUT,
        category: "Surface",
    },
    PaletteAction {
        id: "close-surface",
        label: "Close Current Surface",
        shortcut: CLOSE_SURFACE_SHORTCUT,
        category: "Surface",
    },
    PaletteAction {
        id: "toggle-input-bar",
        label: "Toggle Input Bar",
        shortcut: "ctrl-`",
        category: "View",
    },
    PaletteAction {
        id: "toggle-left-sidebar",
        label: "Toggle Left Sidebar",
        shortcut: TOGGLE_LEFT_SIDEBAR_SHORTCUT,
        category: "View",
    },
    PaletteAction {
        id: "focus-files",
        label: "Focus Files",
        shortcut: FOCUS_FILES_SHORTCUT,
        category: "Workspace",
    },
    PaletteAction {
        id: "search-files",
        label: "Search Files",
        shortcut: SEARCH_FILES_SHORTCUT,
        category: "Workspace",
    },
    PaletteAction {
        id: "settings",
        label: "Open Settings",
        shortcut: "secondary-,",
        category: "Settings",
    },
    PaletteAction {
        id: "check-for-updates",
        label: "Check for Updates",
        shortcut: "",
        category: "App",
    },
    PaletteAction {
        id: "quit",
        label: "Quit",
        shortcut: "secondary-q",
        category: "App",
    },
];

/// Command palette overlay — searchable action list
pub struct CommandPalette {
    visible: bool,
    query: Entity<InputState>,
    query_text: String,
    profile_commands: Vec<(String, String)>,
    selected_index: usize,
    reveal_selected: bool,
    focus_handle: FocusHandle,
    scroll_handle: ScrollHandle,
    ui_opacity: f32,
    overlay_motion: MotionValue,
    handoff_enabled: bool,
    program_resume_available: bool,
    #[cfg(any(target_os = "macos", target_os = "windows", target_os = "linux"))]
    mobile_configured: bool,
    #[cfg(any(target_os = "macos", target_os = "windows", target_os = "linux"))]
    mobile_running: bool,
}

/// Emitted when the user selects an action
pub struct PaletteSelect {
    pub action_id: String,
}

/// Emitted when the palette is dismissed without selecting an action.
pub struct PaletteDismissed;

impl EventEmitter<PaletteSelect> for CommandPalette {}
impl EventEmitter<PaletteDismissed> for CommandPalette {}

impl CommandPalette {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let query = cx.new(|cx| {
            let mut state = InputState::new(window, cx);
            state.set_placeholder("Search commands", window, cx);
            state
        });

        Self {
            visible: false,
            query,
            query_text: String::new(),
            profile_commands: Vec::new(),
            selected_index: 0,
            reveal_selected: false,
            focus_handle: cx.focus_handle(),
            scroll_handle: ScrollHandle::new(),
            ui_opacity: 0.90,
            overlay_motion: MotionValue::new(0.0),
            handoff_enabled: true,
            program_resume_available: false,
            #[cfg(any(target_os = "macos", target_os = "windows", target_os = "linux"))]
            mobile_configured: false,
            #[cfg(any(target_os = "macos", target_os = "windows", target_os = "linux"))]
            mobile_running: false,
        }
    }

    /// Gate the experimental Handoff entry; the workspace refreshes this from
    /// config every time the palette opens.
    pub fn set_handoff_enabled(&mut self, enabled: bool) {
        self.handoff_enabled = enabled;
    }

    pub fn set_program_resume_available(&mut self, available: bool) {
        self.program_resume_available = available;
    }

    #[cfg(any(target_os = "macos", target_os = "windows", target_os = "linux"))]
    pub fn set_mobile_actions(&mut self, configured: bool, running: bool) {
        self.mobile_configured = configured;
        self.mobile_running = running;
    }

    pub fn toggle(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.visible {
            self.show(window, cx);
        } else {
            self.visible = false;
            self.overlay_motion
                .set_target(0.0, std::time::Duration::from_millis(150));
            cx.notify();
        }
    }

    pub fn show(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let was_visible = self.visible;
        self.visible = true;
        self.overlay_motion
            .set_target(1.0, std::time::Duration::from_millis(180));
        if !was_visible {
            self.query_text.clear();
            self.selected_index = 0;
            self.reveal_selected = true;
            self.query.update(cx, |s, cx| {
                s.set_value("", window, cx);
            });
        }
        self.query.update(cx, |s, cx| {
            s.focus(window, cx);
        });
        cx.notify();
    }

    fn dismiss(&mut self, cx: &mut Context<Self>) {
        if !self.visible {
            return;
        }
        self.visible = false;
        self.overlay_motion
            .set_target(0.0, std::time::Duration::from_millis(150));
        cx.emit(PaletteDismissed);
        cx.notify();
    }

    pub fn is_visible(&self) -> bool {
        self.visible || self.overlay_motion.is_animating()
    }

    pub fn set_ui_opacity(&mut self, opacity: f32) {
        self.ui_opacity = opacity.clamp(0.35, 1.0);
    }

    pub fn set_profiles(&mut self, profiles: &con_core::config::ProfilesConfig) {
        self.profile_commands.clear();
        if cfg!(any(windows, target_os = "linux")) || cfg!(test) {
            for (profile, label) in profiles.named_choices() {
                for (operation, title) in [
                    ("tab", "New Tab"),
                    ("right", "Split Right"),
                    ("down", "Split Down"),
                ] {
                    self.profile_commands.push((
                        format!("profile/{operation}/{}", profile.id),
                        format!("{title} with {label}"),
                    ));
                }
            }
        }
    }

    fn filtered_actions(&self) -> Vec<PaletteAction<'_>> {
        let handoff_enabled = self.handoff_enabled;
        let program_resume_available = self.program_resume_available;
        let available = |action: &PaletteAction| match action.id {
            "handoff-agent" => handoff_enabled,
            "review-program-resume" => program_resume_available,
            #[cfg(any(target_os = "macos", target_os = "windows", target_os = "linux"))]
            "pair-mobile-view" | "pair-mobile-control" => self.mobile_configured,
            #[cfg(any(target_os = "macos", target_os = "windows", target_os = "linux"))]
            "mobile-devices" | "stop-mobile-access" => self.mobile_running,
            #[cfg(any(target_os = "macos", target_os = "windows", target_os = "linux"))]
            "start-mobile-access" => self.mobile_configured && !self.mobile_running,
            _ => true,
        };
        let query = self.query_text.to_lowercase();
        PALETTE_ACTIONS
            .iter()
            .cloned()
            .filter(available)
            .chain(
                self.profile_commands
                    .iter()
                    .map(|(id, label)| PaletteAction {
                        id,
                        label,
                        shortcut: "",
                        category: "Profiles",
                    }),
            )
            .filter(|a| {
                query.is_empty()
                    || a.label.to_lowercase().contains(&query)
                    || a.category.to_lowercase().contains(&query)
                    || a.id.contains(&query)
            })
            .collect()
    }

    fn select_action(&mut self, cx: &mut Context<Self>) {
        if !self.visible {
            return;
        }
        let actions = self.filtered_actions();
        if let Some(action) = actions.get(self.selected_index) {
            let id = action.id.to_string();
            self.visible = false;
            self.overlay_motion
                .set_target(0.0, std::time::Duration::from_millis(150));
            cx.emit(PaletteSelect { action_id: id });
            cx.notify();
        }
    }
}

impl Focusable for CommandPalette {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

fn palette_results_height(action_count: usize, viewport_height: f32, top: f32) -> f32 {
    const SEARCH_HEIGHT: f32 = 68.0;
    const BOTTOM_INSET: f32 = 20.0;
    const MAX_RESULTS_HEIGHT: f32 = 360.0;
    let content_height = if action_count == 0 {
        74.0
    } else {
        16.0 + action_count as f32 * 40.0
    };
    let available = (viewport_height - top - SEARCH_HEIGHT - BOTTOM_INSET).max(0.0);
    content_height.min(MAX_RESULTS_HEIGHT).min(available)
}

impl Render for CommandPalette {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let overlay_progress = self.overlay_motion.value(window, cx);
        if !self.visible && overlay_progress <= 0.001 {
            return div().id("palette-overlay");
        }

        // Read current query text from input state
        let previous_query = self.query_text.clone();
        self.query_text = self.query.read(cx).value().to_string();
        if self.query_text != previous_query {
            self.selected_index = 0;
            self.reveal_selected = true;
        }
        let actions = self.filtered_actions();
        let action_count = actions.len();
        let selected = if !actions.is_empty() {
            self.selected_index.min(actions.len().saturating_sub(1))
        } else {
            0
        };

        let theme = cx.theme();
        let selected_bg = theme.foreground.opacity(0.075);
        let selected_hover_bg = theme.foreground.opacity(0.095);
        let row_hover_bg = theme.foreground.opacity(0.045);
        let selected_marker = theme.primary.opacity(0.82);

        let mut list_content = div()
            .id("palette-list")
            .flex()
            .flex_col()
            .size_full()
            .py(px(8.0))
            .px(px(8.0))
            .overflow_y_scroll()
            .track_scroll(&self.scroll_handle);

        for (i, action) in actions.iter().enumerate() {
            let is_selected = i == selected;
            let idx = i;
            let shortcut = if action.shortcut.is_empty() {
                div()
                    .min_w(px(96.0))
                    .flex()
                    .justify_end()
                    .into_any_element()
            } else {
                div()
                    .min_w(px(96.0))
                    .flex()
                    .justify_end()
                    .child(crate::keycaps::keycaps_for_binding(action.shortcut, theme))
                    .into_any_element()
            };

            list_content = list_content.child(
                div()
                    .id(SharedString::from(format!("palette-{}", action.id)))
                    .role(Role::ListBoxOption)
                    .aria_selected(is_selected)
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(12.0))
                    .px(px(10.0))
                    .py(px(7.0))
                    .rounded(px(8.0))
                    .cursor_pointer()
                    .bg(if is_selected {
                        selected_bg
                    } else {
                        theme.transparent
                    })
                    .text_color(theme.foreground)
                    .hover(move |s| {
                        s.bg(if is_selected {
                            selected_hover_bg
                        } else {
                            row_hover_bg
                        })
                    })
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, _, cx| {
                            this.selected_index = idx;
                            this.select_action(cx);
                        }),
                    )
                    .on_mouse_move(cx.listener(move |this, _: &MouseMoveEvent, _, cx| {
                        if this.selected_index != idx {
                            this.selected_index = idx;
                            cx.notify();
                        }
                    }))
                    .child(
                        div()
                            .flex()
                            .flex_1()
                            .items_center()
                            .gap(px(12.0))
                            .overflow_x_hidden()
                            .child(
                                div()
                                    .w(px(3.0))
                                    .h(px(18.0))
                                    .rounded(px(2.0))
                                    .flex_shrink_0()
                                    .bg(if is_selected {
                                        selected_marker
                                    } else {
                                        theme.transparent
                                    }),
                            )
                            .child(
                                div()
                                    .text_size(px(11.0))
                                    .line_height(px(14.0))
                                    .font_weight(FontWeight::MEDIUM)
                                    .flex_shrink_0()
                                    .text_color(if is_selected {
                                        theme.foreground.opacity(0.68)
                                    } else {
                                        theme.muted_foreground.opacity(0.58)
                                    })
                                    .min_w(px(78.0))
                                    .child(action.category.to_uppercase()),
                            )
                            .child(
                                div()
                                    .min_w_0()
                                    .truncate()
                                    .text_size(px(13.0))
                                    .line_height(px(18.0))
                                    .font_weight(if is_selected {
                                        FontWeight::MEDIUM
                                    } else {
                                        FontWeight::NORMAL
                                    })
                                    .text_color(if is_selected {
                                        theme.foreground.opacity(0.94)
                                    } else {
                                        theme.foreground.opacity(0.82)
                                    })
                                    .child(action.label.to_owned()),
                            ),
                    )
                    .child(shortcut),
            );
        }

        if actions.is_empty() {
            list_content = list_content.child(
                div()
                    .px(px(16.0))
                    .py(px(20.0))
                    .text_size(px(13.0))
                    .line_height(px(18.0))
                    .text_color(theme.muted_foreground.opacity(0.74))
                    .child("No matching commands"),
            );
        }

        if self.reveal_selected && !actions.is_empty() {
            self.scroll_handle.scroll_to_item(selected);
            self.reveal_selected = false;
        }

        let viewport = window.viewport_size();
        let top = (viewport.height.as_f32() * 0.08).clamp(12.0, 60.0);
        let results_height = palette_results_height(action_count, viewport.height.as_f32(), top);
        let list = div()
            .id("palette-results")
            .role(Role::ListBox)
            .relative()
            .h(px(results_height))
            .child(list_content)
            .vertical_scrollbar(&self.scroll_handle);

        let backdrop = div()
            .id("palette-backdrop")
            .occlude()
            .absolute()
            .size_full()
            .bg(theme.background.opacity(0.72 * overlay_progress))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    this.dismiss(cx);
                }),
            );

        let card = div()
            .absolute()
            .top(px(top))
            .left_0()
            .right_0()
            .mx_auto()
            .w(px(560.0))
            .max_w((viewport.width - px(32.0)).max(px(0.0)))
            .rounded(px(16.0))
            .bg(theme.popover.opacity(self.ui_opacity))
            .opacity(overlay_progress)
            .flex()
            .flex_col()
            .overflow_hidden()
            .occlude()
            .font_family(theme.font_family.clone())
            .pt(vertical_reveal_offset(overlay_progress, 16.0))
            .track_focus(&self.focus_handle)
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| {
                let count = this.filtered_actions().len();
                match event.keystroke.key.as_str() {
                    "escape" => this.dismiss(cx),
                    "enter" => this.select_action(cx),
                    "up" if count > 0 => {
                        this.selected_index = if this.selected_index == 0 {
                            count - 1
                        } else {
                            this.selected_index - 1
                        };
                        this.reveal_selected = true;
                        cx.notify();
                    }
                    "down" if count > 0 => {
                        this.selected_index = (this.selected_index + 1) % count;
                        this.reveal_selected = true;
                        cx.notify();
                    }
                    _ => {}
                }
            }))
            .child(
                div().p(px(12.0)).child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(10.0))
                        .h(px(44.0))
                        .px(px(12.0))
                        .rounded(px(12.0))
                        .bg(crate::theme::current_surface(theme, 0.075))
                        .child(
                            svg()
                                .path("phosphor/list-magnifying-glass.svg")
                                .size(ui_icon_px(theme, 15.0))
                                .flex_shrink_0()
                                .text_color(theme.muted_foreground.opacity(0.72)),
                        )
                        .child(
                            div().flex_1().min_w_0().child(
                                Input::new(&self.query)
                                    .appearance(false)
                                    .text_size(px(15.0))
                                    .line_height(px(20.0))
                                    .text_color(theme.foreground.opacity(0.90)),
                            ),
                        ),
                ),
            )
            .child(list);

        div()
            .id("palette-overlay")
            .absolute()
            .size_full()
            .child(backdrop)
            .child(card)
    }
}

#[cfg(test)]
mod tests {
    use std::{cell::RefCell, rc::Rc};

    use super::{
        CommandPalette, PALETTE_ACTIONS, PaletteDismissed, PaletteSelect, palette_results_height,
    };
    use gpui::TestAppContext;

    #[test]
    fn results_have_a_definite_height_without_exceeding_the_viewport() {
        assert_eq!(palette_results_height(40, 900.0, 60.0), 360.0);
        assert_eq!(palette_results_height(1, 900.0, 60.0), 56.0);
        assert_eq!(palette_results_height(0, 900.0, 60.0), 74.0);
        assert_eq!(palette_results_height(40, 240.0, 20.0), 132.0);
    }

    #[gpui::test]
    fn profiles_filter_and_dispatch_stable_ids(cx: &mut TestAppContext) {
        cx.update(gpui_component::init);
        let (palette, cx) = cx.add_window_view(CommandPalette::new);
        let config =
            con_core::Config::parse_ghostty("con.profiles.local:test.name = My Shell").unwrap();
        palette.update(cx, |palette, _| {
            palette.set_profiles(&config.profiles);
            palette.query_text = "my shell".into();
            let actions = palette.filtered_actions();
            assert_eq!(
                actions.iter().map(|a| a.id).collect::<Vec<_>>(),
                [
                    "profile/tab/local:test",
                    "profile/right/local:test",
                    "profile/down/local:test"
                ]
            );
            assert_eq!(actions[0].label, "New Tab with My Shell");
        });
    }

    #[gpui::test]
    fn search_matches_category_and_action_id(cx: &mut TestAppContext) {
        cx.update(gpui_component::init);
        let (palette, cx) = cx.add_window_view(CommandPalette::new);

        palette.update(cx, |palette, _| {
            palette.query_text = "privacy".into();
            let matches = palette.filtered_actions();
            assert_eq!(matches.len(), 1);
            let action = &matches[0];
            assert_eq!(action.id, "clear-restored-terminal-history");
            let action_id = action.id.to_owned();

            palette.query_text = "clear-restored-terminal-history".into();
            assert_eq!(palette.filtered_actions()[0].id, action_id);
        });
    }

    #[gpui::test]
    fn keyboard_wraps_and_confirm_dispatches_once(cx: &mut TestAppContext) {
        cx.update(gpui_component::init);
        let selected = Rc::new(RefCell::new(Vec::new()));
        let selected_for_event = selected.clone();
        let (palette, cx) = cx.add_window_view(|window, cx| {
            let mut palette = CommandPalette::new(window, cx);
            palette.show(window, cx);
            palette
        });
        cx.update(|_, cx| {
            cx.subscribe(&palette, move |_, event: &PaletteSelect, _| {
                selected_for_event
                    .borrow_mut()
                    .push(event.action_id.clone());
            })
            .detach();
        });

        cx.simulate_keystrokes("up enter enter");
        cx.update(|_, cx| {
            let expected = PALETTE_ACTIONS.last().unwrap().id;
            assert_eq!(selected.borrow().as_slice(), &[expected]);
            assert!(!palette.read(cx).visible);
        });
    }

    #[gpui::test]
    fn escape_dismisses_immediately_with_nonempty_query(cx: &mut TestAppContext) {
        cx.update(gpui_component::init);
        let dismissed = Rc::new(RefCell::new(0));
        let dismissed_for_event = dismissed.clone();
        let (palette, cx) = cx.add_window_view(|window, cx| {
            let mut palette = CommandPalette::new(window, cx);
            palette.show(window, cx);
            palette
        });
        cx.update(|_, cx| {
            cx.subscribe(&palette, move |_, _: &PaletteDismissed, _| {
                *dismissed_for_event.borrow_mut() += 1;
            })
            .detach();
        });

        cx.simulate_input("settings");
        cx.simulate_keystrokes("escape escape");
        cx.update(|_, cx| {
            assert!(!palette.read(cx).visible);
            assert_eq!(*dismissed.borrow(), 1);
        });
    }
}
