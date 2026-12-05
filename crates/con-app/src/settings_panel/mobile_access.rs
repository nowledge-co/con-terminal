//! The desktop setup form for phone pairing.
use super::*;
use con_core::config::MobileAccessConfig;
use gpui_component::link::Link;

const SETUP_GUIDE: &str = "https://con.nowledge.co/docs/mobile-access/";

const SETUP_PROMPT: &str = "Read https://raw.githubusercontent.com/nowledge-co/con-terminal/main/skills/con-mobile-access/SKILL.md and help me pair my phone with con on this computer. Start with view-only access. Reuse my existing setup if available.";

pub(super) struct MobileAccessFields {
    prompt_copied: bool,
    show_advanced: bool,
    origin: Entity<InputState>,
    team: Entity<InputState>,
    audience: Entity<InputState>,
    port: Entity<InputState>,
}

impl MobileAccessFields {
    pub fn new(settings: &MobileAccessConfig, window: &mut Window, cx: &mut App) -> Self {
        let mut input = |value: &str, placeholder| {
            cx.new(|cx| {
                let mut view = InputState::new(window, cx);
                view.set_placeholder(placeholder, window, cx);
                view.set_value(value.to_owned(), window, cx);
                view
            })
        };
        Self {
            prompt_copied: false,
            show_advanced: !settings.access_team.is_empty() || !settings.access_audience.is_empty(),
            origin: input(&settings.origin, "https://mobile.example.com"),
            team: input(&settings.access_team, "example-team.cloudflareaccess.com"),
            audience: input(&settings.access_audience, "Application AUD tag"),
            port: input(&settings.port.to_string(), "7846"),
        }
    }

    pub fn reset(&self, settings: &MobileAccessConfig, window: &mut Window, cx: &mut App) {
        for (input, value) in [
            (&self.origin, settings.origin.clone()),
            (&self.team, settings.access_team.clone()),
            (&self.audience, settings.access_audience.clone()),
            (&self.port, settings.port.to_string()),
        ] {
            input.update(cx, |state, cx| state.set_value(value, window, cx));
        }
    }

    pub fn read(
        &self,
        previous: &MobileAccessConfig,
        start_on_launch: bool,
        cx: &App,
    ) -> Result<MobileAccessConfig, String> {
        let read = |input: &Entity<InputState>| input.read(cx).value().trim().to_string();
        let port = read(&self.port);
        let settings = MobileAccessConfig {
            origin: read(&self.origin),
            access_team: read(&self.team),
            access_audience: read(&self.audience),
            port: if port.is_empty() {
                MobileAccessConfig::default().port
            } else {
                port.parse()
                    .map_err(|_| "Enter a mobile host port between 1 and 65535.")?
            },
            start_on_launch,
        };
        if settings == *previous {
            return Ok(settings);
        }
        let enabled = settings.start_on_launch
            || !settings.origin.is_empty()
            || !settings.access_team.is_empty()
            || !settings.access_audience.is_empty();
        if settings.port == 0 {
            return Err("Enter a mobile host port between 1 and 65535.".into());
        }
        if enabled {
            crate::workspace::validate_mobile_access_settings(&settings)
                .map_err(|error| error.to_string())?;
        }
        Ok(settings)
    }
}

impl SettingsPanel {
    pub(super) fn render_mobile_access(
        &self,
        fields: &MobileAccessFields,
        compact: bool,
        cx: &Context<Self>,
    ) -> Div {
        let theme = cx.theme();
        let can_pair = self.preview_snapshot.as_ref().is_some_and(|saved| {
            crate::workspace::validate_mobile_access_settings(&saved.mobile).is_ok()
                && fields
                    .read(&saved.mobile, self.config.mobile.start_on_launch, cx)
                    .is_ok_and(|current| current == saved.mobile)
        });
        let setup = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(8.))
            .child(
                div().debug_selector(|| "mobile-setup-copy".into()).child(
                    Button::new("copy-mobile-setup")
                        .small()
                        .dialog_secondary(cx)
                        .label(if fields.prompt_copied {
                            "Prompt copied"
                        } else {
                            "Copy setup prompt"
                        })
                        .on_click(cx.listener(|this, _, _, cx| {
                            cx.write_to_clipboard(gpui::ClipboardItem::new_string(
                                SETUP_PROMPT.to_owned(),
                            ));
                            if let Some(fields) = this.mobile_access_fields.as_mut() {
                                fields.prompt_copied = true;
                            }
                            cx.notify();
                        })),
                ),
            )
            .child(
                Link::new("mobile-access-guide")
                    .href(SETUP_GUIDE)
                    .text_xs()
                    .child("Setup guide"),
            );
        let invite = |id: &'static str, label: &'static str, capability| {
            let button = Button::new(id).small().label(label).disabled(!can_pair);
            let button = if capability == con_remote::Capability::View {
                button.dialog_primary(cx)
            } else {
                button.dialog_secondary(cx)
            };
            div()
                .debug_selector(move || id.into())
                .child(button.on_click(cx.listener(move |_, _, _, cx| {
                    cx.emit(MobileAccessRequested::Invite(capability))
                })))
        };
        let header = div().flex().flex_col().gap(px(6.)).px(rems(1.)).pt(rems(0.85)).pb(px(8.))
            .child(div().text_sm().font_weight(FontWeight::SEMIBOLD)
                .child(if can_pair { "Invite a phone" } else { "Connect your computer" }))
            .child(div().text_sm().text_color(theme.muted_foreground).child(if can_pair {
                "View only lets the phone read terminals. Control also lets it type and create tabs or panes."
            } else {
                "Set up an HTTPS tunnel on this computer, then save its public URL. Your phone will use it to reach con."
            }))
            .when(can_pair, |row| row.child(div().flex().flex_wrap().gap(px(6.))
                .child(invite("mobile-pair-view", "Invite to view…", con_remote::Capability::View))
                .child(invite("mobile-pair-control", "Invite with control…", con_remote::Capability::Control))))
            .when(!can_pair, |row| row.child(setup))
            .when(crate::workspace::ConWorkspace::mobile_host_running(cx), |row| row.child(
                Button::new("manage-mobile-devices").small().ghost().label("Manage paired devices…")
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(MobileAccessRequested::ManageDevices)))
            ));
        div()
            .flex()
            .flex_col()
            .gap(px(8.0))
            .child(group_label("Mobile Access", theme))
            .child(
                card(theme, self.card_opacity())
                    .child(header)
                    .child(row_field("Public URL", &fields.origin, compact))
                    .child(
                        div().px(rems(1.)).child(
                            Button::new("mobile-advanced")
                                .ghost()
                                .small()
                                .label(if fields.show_advanced {
                                    "Hide advanced settings"
                                } else {
                                    "Advanced settings…"
                                })
                                .on_click(cx.listener(|this, _, _, cx| {
                                    if let Some(fields) = this.mobile_access_fields.as_mut() {
                                        fields.show_advanced = !fields.show_advanced;
                                    }
                                    cx.notify();
                                })),
                        ),
                    )
                    .when(fields.show_advanced, |card| {
                        card.child(row_field(
                            "Access team domain (optional)",
                            &fields.team,
                            compact,
                        ))
                        .child(row_field("Application Audience", &fields.audience, compact))
                        .child(row_input_with_hint(
                            "Local Port",
                            "Use this port in your Tunnel’s loopback service URL.",
                            &fields.port,
                            theme,
                            compact,
                        ))
                    })
                    .child(toggle_row(
                        "Reconnect on Launch",
                        "Let approved phones reconnect when con opens.",
                        Switch::new("mobile-start-on-launch")
                            .small()
                            .checked(self.config.mobile.start_on_launch)
                            .on_click(cx.listener(|this, checked: &bool, _, cx| {
                                this.config.mobile.start_on_launch = *checked;
                                cx.notify();
                            })),
                        theme,
                        compact,
                    )),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::{Config, MobileAccessConfig, ModelRegistry, SettingsPanel};
    use gpui::{px, size};
    use std::sync::Arc;

    #[gpui::test]
    fn remote_setup_keeps_inputs_visible_and_checks_changed_values(cx: &mut gpui::TestAppContext) {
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
            panel.standalone = true;
            panel.visible = true;
            panel
        });
        let requested = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
        view.update(|_, cx| {
            let requested = requested.clone();
            cx.subscribe(&panel, move |_, event: &super::MobileAccessRequested, _| {
                requested.borrow_mut().push(*event);
            })
            .detach();
        });
        view.simulate_resize(size(px(920.), px(800.)));
        let click = |view: &mut gpui::VisualTestContext, selector| {
            let button = view.debug_bounds(selector).unwrap();
            view.simulate_click(button.center(), gpui::Modifiers::default());
        };
        click(view, "mobile-setup-copy");
        view.update(|_, cx| {
            assert_eq!(
                cx.read_from_clipboard().unwrap().text().unwrap(),
                super::SETUP_PROMPT
            );
        });
        assert!(view.debug_bounds("mobile-pair-control").is_none());
        assert!(requested.borrow().is_empty());
        view.update(|window, cx| {
            panel.update(cx, |panel, cx| {
                panel.config.mobile.origin = "https://terminal.example.com".into();
                panel.mobile_access_fields.as_ref().unwrap().reset(
                    &panel.config.mobile,
                    window,
                    cx,
                );
                panel.preview_snapshot = Some(panel.config.clone());
                cx.notify();
            });
        });
        click(view, "mobile-pair-view");
        click(view, "mobile-pair-control");
        assert_eq!(
            *requested.borrow(),
            [
                super::MobileAccessRequested::Invite(con_remote::Capability::View),
                super::MobileAccessRequested::Invite(con_remote::Capability::Control)
            ]
        );
        for width in [920., 375.] {
            view.simulate_resize(size(px(width), px(800.)));
            let label = view
                .debug_bounds("settings-field-Public URL-label")
                .unwrap();
            let field = view
                .debug_bounds("settings-field-Public URL-control")
                .unwrap();
            assert!(label.size.width >= px(80.));
            assert!(field.size.width >= px(140.));
            if width < 400. {
                assert!(label.bottom() <= field.top());
            } else {
                assert!(label.right() <= field.left());
            }
        }
        view.update(|window, cx| {
            panel.update(cx, |panel, cx| {
                let saved = MobileAccessConfig::default();
                let fields = panel.mobile_access_fields.as_ref().unwrap();
                fields.reset(&saved, window, cx);
                assert!(fields.read(&saved, false, cx).is_ok());
                assert!(fields.read(&saved, true, cx).is_err());
                let configured = MobileAccessConfig {
                    origin: "https://terminal.example.com".into(),
                    access_team: "example-team".into(),
                    access_audience: "example-audience".into(),
                    port: 8123,
                    start_on_launch: true,
                };
                fields.reset(&configured, window, cx);
                assert_eq!(fields.read(&saved, true, cx).unwrap(), configured);
            });
        });
    }
}
