use super::*;
use con_ghostty::terminal::{AlertStyle, alert_style, notification_preferences_url};

#[derive(Default)]
pub(super) struct Alerts {
    style: AlertStyle,
    task: Option<Task<()>>,
    requesting: bool,
}

impl SettingsPanel {
    pub(super) fn refresh_alerts(&mut self, request: bool, cx: &mut Context<Self>) {
        // A permission sheet can reactivate the window before its callback returns.
        if self.alerts.requesting {
            return;
        }
        self.alerts.requesting = request;
        self.alerts.task = Some(cx.spawn(async move |this, cx| {
            let style = alert_style(request).await;
            let _ = this.update(cx, |panel, cx| {
                panel.alerts.style = style;
                panel.alerts.requesting = false;
                cx.notify();
            });
        }));
        if request {
            cx.notify();
        }
    }

    pub(super) fn notification_card(&self, compact: bool, cx: &Context<Self>) -> Div {
        let theme = cx.theme();
        let (title, hint) = match self.alerts.style {
            AlertStyle::NotRequested => (
                "Terminal notifications",
                "Allow alerts from terminal apps, then choose Persistent to keep them visible until dismissed.",
            ),
            AlertStyle::Denied => (
                "Notifications are off",
                "Allow notifications for con in System Settings, then choose Persistent to keep alerts visible.",
            ),
            AlertStyle::DesktopOff => (
                "Desktop alerts are off",
                "Select Desktop and choose Persistent to keep alerts visible until dismissed.",
            ),
            AlertStyle::Temporary => (
                "Temporary alerts",
                "Alerts disappear automatically. Choose Persistent in System Settings to keep them visible until dismissed.",
            ),
            AlertStyle::Persistent => (
                "Persistent alerts",
                "Alerts stay on screen until you dismiss them. Click an alert to return to its terminal.",
            ),
            AlertStyle::Unknown => (
                "Terminal notifications",
                "In System Settings, open Notifications and choose Persistent for con to keep alerts visible.",
            ),
        };
        let request = self.alerts.style == AlertStyle::NotRequested;
        let action =
            crate::dialog_style::action_button(Button::new("notification-settings"), cx, false)
                .label(if request {
                    "Allow Notifications"
                } else {
                    "System Settings"
                })
                .disabled(self.alerts.requesting)
                .on_click(cx.listener(move |this, _, _, cx| {
                    if request {
                        this.refresh_alerts(true, cx);
                    } else {
                        cx.open_url(&notification_preferences_url());
                    }
                }));
        div()
            .flex()
            .flex_col()
            .gap(px(8.0))
            .child(group_label("Notifications", theme))
            .child(
                card(theme, self.card_opacity()).child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(12.0))
                        .px(rems(1.0))
                        .py(px(12.0))
                        .when(compact, |row| row.flex_col().items_start())
                        .child(
                            div()
                                .min_w_0()
                                .flex()
                                .flex_col()
                                .gap(px(3.0))
                                .when(!compact, |copy| copy.flex_1())
                                .child(div().text_sm().font_weight(FontWeight::MEDIUM).child(title))
                                .child(
                                    div()
                                        .debug_selector(|| "alert-hint".into())
                                        .text_xs()
                                        .line_height(rems(1.125))
                                        .text_color(theme.muted_foreground)
                                        .child(hint),
                                ),
                        )
                        .child(
                            div()
                                .debug_selector(|| "alert-action".into())
                                .flex_shrink_0()
                                .child(action),
                        ),
                ),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::{AlertStyle, Arc, Config, ModelRegistry, SettingsPanel, px, size};

    #[gpui::test]
    fn notification_actions_clear_the_hint_at_both_layouts(cx: &mut gpui::TestAppContext) {
        con_core::release_channel::init();
        cx.update(gpui_component::init);
        let runtime = Arc::new(tokio::runtime::Runtime::new().unwrap());
        let (panel, view) = cx.add_window_view(|window, cx| {
            let mut panel = SettingsPanel::new(
                &Config::default(),
                ModelRegistry::new(),
                runtime,
                window,
                cx,
            );
            panel.visible = true;
            panel.standalone = true;
            panel
        });
        for width in [375., 920.] {
            view.simulate_resize(size(px(width), px(900.)));
            for style in [
                AlertStyle::NotRequested,
                AlertStyle::Temporary,
                AlertStyle::Persistent,
                AlertStyle::Denied,
                AlertStyle::DesktopOff,
            ] {
                panel.update(view, |panel, cx| {
                    panel.alerts.style = style;
                    cx.notify();
                });
                view.run_until_parked();
                let hint = view.debug_bounds("alert-hint").unwrap();
                let action = view.debug_bounds("alert-action").unwrap();
                assert!(action.right() <= px(width));
                assert!(action.left() > hint.right() || action.top() > hint.bottom());
            }
        }
    }
}
