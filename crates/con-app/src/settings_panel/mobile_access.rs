//! The desktop setup form for phone pairing.
use super::*;
use crate::dialog_style::action_button;
use crate::mobile_qr::{surface, terminal_mark};
use con_core::config::MobileAccessConfig;
use std::time::Duration;

#[derive(Clone, Copy)]
enum PublicConnection {
    Checking,
    Reachable,
    AccessLogin,
    Gateway,
    Unexpected,
    Unreachable,
}

impl PublicConnection {
    fn from_response(status: u16, marker: bool, protected: bool) -> Self {
        match status {
            200 if marker => Self::Reachable,
            301..=399 | 401 | 403 if protected => Self::AccessLogin,
            500..=599 => Self::Gateway,
            _ => Self::Unexpected,
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Checking => "Checking public URL…",
            Self::Reachable => "Connected to con",
            Self::AccessLogin => "Sign in to Cloudflare Access to connect",
            Self::Gateway => "The gateway could not reach con. Check the tunnel.",
            Self::Unexpected => "Public URL did not return con. Check the tunnel route.",
            Self::Unreachable => "Public URL could not be reached from this desktop.",
        }
    }
}

async fn check_public_connection(origin: String, protected: bool) -> PublicConnection {
    let Ok(client) = reqwest::Client::builder()
        .timeout(Duration::from_secs(8))
        .redirect(reqwest::redirect::Policy::none())
        .build()
    else {
        return PublicConnection::Unreachable;
    };
    let Ok(response) = client
        .head(origin)
        .header("Cache-Control", "no-cache")
        .send()
        .await
    else {
        return PublicConnection::Unreachable;
    };
    PublicConnection::from_response(
        response.status().as_u16(),
        response
            .headers()
            .get("x-con-mobile")
            .is_some_and(|value| value == "1"),
        protected,
    )
}

const SETUP_GUIDE: &str = "https://con.nowledge.co/docs/mobile-access/";

const SETUP_PROMPT: &str = "Read https://raw.githubusercontent.com/nowledge-co/con-terminal/main/skills/con-mobile-access/SKILL.md and help me pair my phone with con on this computer. Use view and control for this phone. Reuse my existing setup if available.";

pub(super) struct MobileAccessFields {
    prompt_copied: bool,
    show_connection: bool,
    show_advanced: bool,
    public_connection: Option<(String, PublicConnection)>,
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
            show_connection: false,
            public_connection: None,
            show_advanced: !settings.access_team.is_empty() || !settings.access_audience.is_empty(),
            origin: input(&settings.origin, "https://mobile.example.com"),
            team: input(&settings.access_team, "example-team.cloudflareaccess.com"),
            audience: input(&settings.access_audience, "Cloudflare Access audience tag"),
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

#[derive(Clone, Copy)]
enum Companion {
    Ios,
    Android,
}

impl Companion {
    fn title(self) -> &'static str {
        match self {
            Self::Ios => "iPhone & iPad",
            Self::Android => "Android",
        }
    }
    fn url(self) -> &'static str {
        match self {
            Self::Ios => "https://testflight.apple.com/join/am1WZ2dx",
            Self::Android => "https://con.nowledge.co/download/android",
        }
    }
    fn destination(self) -> &'static str {
        match self {
            Self::Ios => "TestFlight",
            Self::Android => "Signed APK",
        }
    }
    fn instructions(self) -> &'static str {
        match self {
            Self::Ios => {
                "Scan on your iPhone or iPad to check TestFlight availability. If enrollment is closed, use the browser invitation."
            }
            Self::Android => {
                "Scan on an Android 9 or later phone to download the signed app. The app checks GitHub Releases for updates."
            }
        }
    }
}

pub(crate) fn open_ios_download(cx: &mut App) {
    CompanionDownload::open(Companion::Ios, cx);
}
pub(crate) fn open_android_download(cx: &mut App) {
    CompanionDownload::open(Companion::Android, cx);
}

struct CompanionDownload {
    platform: Companion,
    code: Arc<qrcode::QrCode>,
    focus: FocusHandle,
    copied: bool,
}

impl CompanionDownload {
    fn open(platform: Companion, cx: &mut App) {
        // These are fixed public distribution links; never put a host or an invitation in this QR.
        let code = Arc::new(
            qrcode::QrCode::new(platform.url()).expect("fixed public download URL fits a QR"),
        );
        let result = cx.open_window(
            gpui::WindowOptions {
                titlebar: Some(floating_titlebar_options(platform.title().into())),
                window_bounds: Some(gpui::WindowBounds::centered(
                    gpui::size(px(400.), px(455.)),
                    cx,
                )),
                window_min_size: Some(gpui::size(px(350.), px(435.))),
                ..Default::default()
            },
            move |window, cx| {
                let view = cx.new(|cx| {
                    let focus = cx.focus_handle();
                    focus.focus(window, cx);
                    Self {
                        platform,
                        code,
                        focus,
                        copied: false,
                    }
                });
                cx.new(|cx| gpui_component::Root::new(view, window, cx))
            },
        );
        if let Err(error) = result {
            log::warn!("Could not open companion download: {error}");
        }
    }
}

impl Render for CompanionDownload {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let title = format!("Get con for {}", self.platform.title());
        div()
            .id("companion-download")
            .role(gpui::Role::Dialog)
            .aria_label(title.clone())
            .track_focus(&self.focus)
            .size_full()
            .flex()
            .flex_col()
            .justify_between()
            .bg(surface(theme, false))
            .text_color(theme.foreground)
            .px(px(22.))
            .pt(px(40.))
            .pb(px(18.))
            .on_key_down(|event, window, cx| {
                if event.keystroke.key == "escape" {
                    cx.stop_propagation();
                    window.remove_window();
                }
            })
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(7.))
                    .child(
                        div().flex().items_center().gap(px(9.))
                            .child(terminal_mark(34.))
                            .child(div().text_base().text_color(crate::theme::interface_ink(theme)).font_weight(FontWeight::SEMIBOLD).child(title)),
                    )
                    .child(
                        div()
                            .text_sm()
                            .text_color(theme.muted_foreground)
                            .child(self.platform.instructions()),
                    ),
            )
            .child(
                div().flex().justify_center().items_center().child(
                    div()
                        .id("companion-download-qr")
                        .role(gpui::Role::Image)
                        .aria_label(format!(
                            "Public {} download QR code",
                            self.platform.destination()
                        ))
                        .bg(gpui::white()).rounded(px(14.)).p(px(5.)).child(crate::mobile_qr::qr_view(self.code.clone(), 176.)),
                ),
            )
            .child(
                div().text_xs().text_color(theme.muted_foreground).child(
                    match self.platform { Companion::Ios => "Once installed, scan this computer’s pairing invitation from inside con.", Companion::Android => "Once installed, share or paste this computer’s pairing invitation into con." },
                ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(8.))
                    .child(
                        div().debug_selector(|| "mobile-public-download-copy".into()).child(action_button(Button::new("copy-download-link"), cx, false)
                            .label(if self.copied {
                                "Link copied"
                            } else {
                                "Copy download link"
                            })
                            .on_click(cx.listener(|view, _, _, cx| {
                                cx.write_to_clipboard(gpui::ClipboardItem::new_string(
                                    view.platform.url().to_owned(),
                                ));
                                view.copied = true;
                                cx.notify();
                            }))),
                    )
                    .child(
                        action_button(Button::new("done-download"), cx, true)
                            .label("Done")
                            .on_click(|_, window, _| window.remove_window()),
                    ),
            )
    }
}

impl SettingsPanel {
    fn check_mobile_public_url(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(fields) = &mut self.mobile_access_fields else {
            return;
        };
        let origin = fields.origin.read(cx).value().trim().to_owned();
        let settings = MobileAccessConfig {
            origin: origin.clone(),
            ..self.config.mobile.clone()
        };
        if crate::workspace::validate_mobile_access_settings(&settings).is_err()
            || matches!(
                fields.public_connection,
                Some((_, PublicConnection::Checking))
            )
        {
            return;
        }

        fields.public_connection = Some((origin.clone(), PublicConnection::Checking));
        cx.notify();
        let protected = !settings.access_team.is_empty();
        let request = self
            .oauth_runtime
            .spawn(check_public_connection(origin.clone(), protected));
        cx.spawn_in(window, async move |this, window| {
            let outcome = request.await.unwrap_or(PublicConnection::Unreachable);
            let _ = window.update(|_, cx| {
                let _ = this.update(cx, |panel, cx| {
                    if let Some(fields) = &mut panel.mobile_access_fields {
                        fields.public_connection = Some((origin, outcome));
                        cx.notify();
                    }
                });
            });
        })
        .detach();
    }

    pub(super) fn render_mobile_access(
        &self,
        fields: &MobileAccessFields,
        compact: bool,
        cx: &Context<Self>,
    ) -> Div {
        let theme = cx.theme();
        let saved = self
            .preview_snapshot
            .as_ref()
            .map(|s| &s.mobile)
            .unwrap_or(&self.config.mobile);
        let configured = crate::workspace::validate_mobile_access_settings(saved).is_ok();
        let saved_matches = fields
            .read(saved, self.config.mobile.start_on_launch, cx)
            .is_ok_and(|read| read == *saved);
        let ink = crate::theme::interface_ink(theme);
        let muted = theme.muted_foreground;
        let copy_setup = div().debug_selector(|| "mobile-setup-copy".into()).child(
            crate::dialog_style::inset_action(
                Button::new("copy-mobile-setup").icon(
                    Icon::default()
                        .path(if fields.prompt_copied {
                            "phosphor/check.svg"
                        } else {
                            "phosphor/clipboard-text.svg"
                        })
                        .text_color(ink),
                ),
                cx,
            )
            .label(if fields.prompt_copied {
                "Prompt copied"
            } else {
                "Copy setup prompt"
            })
            .on_click(cx.listener(|this, _, _, cx| {
                cx.write_to_clipboard(gpui::ClipboardItem::new_string(SETUP_PROMPT.to_owned()));
                if let Some(fields) = &mut this.mobile_access_fields {
                    fields.prompt_copied = true;
                }
                cx.notify();
            })),
        );
        let invite = |id: &'static str, label, capability| {
            let view_only = capability == con_remote::Capability::View;
            let icon = if view_only {
                "phosphor/eye.svg"
            } else {
                "phosphor/cursor-click.svg"
            };
            let button = action_button(
                Button::new(id).label(label).icon(
                    Icon::default().path(icon).text_color(if view_only {
                        ink
                    } else {
                        theme.popover
                    }),
                ),
                cx,
                !view_only,
            )
            .disabled(!saved_matches)
            .when(!saved_matches, |button| button.opacity(0.52));
            div()
                .debug_selector(move || id.into())
                .child(button.on_click(cx.listener(move |_, _, _, cx| {
                    cx.emit(MobileAccessRequested::Invite(capability))
                })))
        };
        let description = if !configured {
            "Copy the setup prompt into your agent on this computer. Already have a tunnel? Enter its URL in Connection settings."
        } else if saved_matches {
            "Choose what your phone can do, scan the QR code, then confirm the matching code here."
        } else {
            "Save your connection changes to create an invitation."
        };
        let actions = div()
            .flex()
            .items_center()
            .flex_wrap()
            .gap(px(8.))
            .when(configured, |row| {
                row.child(invite(
                    "mobile-pair-control",
                    "View and control",
                    con_remote::Capability::Control,
                ))
                .child(invite(
                    "mobile-pair-view",
                    "View only",
                    con_remote::Capability::View,
                ))
            })
            .when(!configured, |row| {
                row.child(copy_setup)
                    .child(crate::dialog_style::destination(
                        "mobile-access-guide",
                        "Setup guide",
                        SETUP_GUIDE,
                        cx,
                    ))
            });
        let host = Url::parse(&saved.origin)
            .ok()
            .and_then(|url| url.host_str().map(str::to_owned));
        let hero = div()
            .rounded(px(16.))
            .bg(theme.popover.alpha(1.).blend(ink.opacity(0.035)))
            .p(if compact { px(16.) } else { px(20.) })
            .flex()
            .items_start()
            .gap(px(16.))
            .when(compact, |row| row.flex_col().gap(px(10.)))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(8.))
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .items_baseline()
                            .gap(px(9.))
                            .child(
                                div()
                                    .text_base()
                                    .text_color(ink)
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(if configured {
                                        "Pair in a browser"
                                    } else {
                                        "Connect this computer"
                                    }),
                            )
                            .children(host.map(|host| {
                                div()
                                    .min_w_0()
                                    .truncate()
                                    .text_xs()
                                    .text_color(muted)
                                    .child(host)
                            })),
                    )
                    .child(
                        div()
                            .max_w(px(460.))
                            .text_sm()
                            .line_height(px(20.))
                            .text_color(muted)
                            .child(description),
                    )
                    .child(div().mt(px(5.)).child(actions))
                    .when(configured && saved_matches, |group| {
                        group.child(
                            div()
                                .text_xs()
                                .text_color(muted)
                                .child("Control lets you type and open new tabs or panes."),
                        )
                    }),
            )
            .child(
                gpui::img("mobile-pair.webp")
                    .size(px(if compact { 64. } else { 100. }))
                    .flex_none()
                    .object_fit(gpui::ObjectFit::Contain),
            );
        let mut companions = div().flex().gap(px(8.)).when(compact, |row| row.flex_col());
        for (platform, id) in [
            (Companion::Ios, "mobile-download-ios"),
            (Companion::Android, "mobile-download-android"),
        ] {
            let open = match platform {
                Companion::Ios => open_ios_download,
                Companion::Android => open_android_download,
            };
            let child = action_button(Button::new(id), cx, false)
                .w_full()
                .h(px(58.))
                .px(px(15.))
                .rounded(px(12.))
                .accessibility_label(format!(
                    "Show {} download QR code for {}",
                    platform.destination(),
                    platform.title()
                ))
                .child(
                    div()
                        .w_full()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(8.))
                        .child(
                            div()
                                .min_w_0()
                                .flex()
                                .flex_col()
                                .items_start()
                                .gap(px(3.))
                                .child(
                                    div()
                                        .text_sm()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .child(platform.title()),
                                )
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(muted)
                                        .child(platform.destination()),
                                ),
                        )
                        .child(
                            svg()
                                .path("phosphor/arrow-line-down.svg")
                                .size(px(16.))
                                .text_color(muted),
                        ),
                )
                .on_click(move |_, _, cx| open(cx));
            companions = companions.child(
                div()
                    .debug_selector(move || id.into())
                    .min_w_0()
                    .flex_1()
                    .rounded(px(12.))
                    .bg(surface(theme, false))
                    .child(child),
            );
        }
        let disclosure = |id: &'static str, label: &'static str, open: bool| {
            action_button(Button::new(id), cx, false)
                .small()
                .icon(
                    Icon::default()
                        .path(if open {
                            "phosphor/caret-down.svg"
                        } else {
                            "phosphor/caret-right.svg"
                        })
                        .text_color(muted),
                )
                .label(label)
                .accessibility_label(if open {
                    label.to_string()
                } else {
                    format!("Show {label}")
                })
        };
        let local_running = crate::workspace::ConWorkspace::mobile_host_running(cx);
        let public_status = fields
            .public_connection
            .as_ref()
            .filter(|(origin, _)| origin == fields.origin.read(cx).value().trim());
        let checking = matches!(
            fields.public_connection,
            Some((_, PublicConnection::Checking))
        );
        let connection = div()
            .rounded(px(12.))
            .when(fields.show_connection, |row| row.bg(surface(theme, false)))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .justify_between()
                    .p(px(8.))
                    .child(
                        div()
                            .debug_selector(|| "mobile-connection-details".into())
                            .child(
                                disclosure(
                                    "mobile-connection",
                                    if fields.show_connection {
                                        "Hide connection settings"
                                    } else {
                                        "Connection settings"
                                    },
                                    fields.show_connection,
                                )
                                .on_click(cx.listener(
                                    |this, _, _, cx| {
                                        if let Some(fields) = &mut this.mobile_access_fields {
                                            fields.show_connection = !fields.show_connection;
                                        }
                                        cx.notify();
                                    },
                                )),
                            ),
                    )
                    .when(local_running, |row| {
                        row.child(
                            action_button(Button::new("manage-mobile-devices"), cx, false)
                                .small()
                                .label("Paired devices")
                                .on_click(cx.listener(|_, _, _, cx| {
                                    cx.emit(MobileAccessRequested::ManageDevices)
                                })),
                        )
                    }),
            )
            .when(fields.show_connection, |card| {
                card.child(row_field("Public URL", &fields.origin, compact))
                    .child(
                        div()
                            .px(rems(1.))
                            .pb(px(8.))
                            .flex()
                            .flex_col()
                            .gap(px(5.))
                            .child(
                                div()
                                    .flex()
                                    .flex_wrap()
                                    .items_center()
                                    .justify_between()
                                    .gap(px(8.))
                                    .child(div().text_sm().text_color(muted).child(
                                        if local_running {
                                            "Local service running"
                                        } else {
                                            "Local service off"
                                        },
                                    ))
                                    .child(
                                        action_button(
                                            Button::new("mobile-check-public"),
                                            cx,
                                            false,
                                        )
                                        .small()
                                        .label(if checking {
                                            "Checking…"
                                        } else {
                                            "Check public URL"
                                        })
                                        .disabled(!configured || !saved_matches || checking)
                                        .on_click(
                                            cx.listener(|this, _, window, cx| {
                                                this.check_mobile_public_url(window, cx)
                                            }),
                                        ),
                                    ),
                            )
                            .when_some(public_status, |row, (_, status)| {
                                row.child(div().text_sm().text_color(muted).child(status.label()))
                            }),
                    )
                    .child(toggle_row(
                        "Reconnect on launch",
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
                    ))
                    .child(
                        div().px(rems(1.)).pb(px(8.)).child(
                            disclosure(
                                "mobile-advanced",
                                if fields.show_advanced {
                                    "Hide advanced settings"
                                } else {
                                    "Advanced settings"
                                },
                                fields.show_advanced,
                            )
                            .on_click(cx.listener(|this, _, _, cx| {
                                if let Some(fields) = &mut this.mobile_access_fields {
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
                        .child(row_field(
                            "Application audience (AUD)",
                            &fields.audience,
                            compact,
                        ))
                        .child(row_input_with_hint(
                            "Local port",
                            "Point your tunnel to 127.0.0.1 on this port.",
                            &fields.port,
                            theme,
                            compact,
                        ))
                    })
            });
        section_content(
            "Mobile Access",
            "Open your desktop terminals from a phone or tablet. No app required.",
            theme,
        )
        .child(hero)
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(6.))
                .child(group_label("Get the app", theme))
                .child(companions),
        )
        .child(connection)
    }
}

#[cfg(test)]
mod tests {
    use super::{Config, MobileAccessConfig, ModelRegistry, PublicConnection, SettingsPanel};

    #[test]
    fn public_check_distinguishes_con_from_other_gateway_responses() {
        use PublicConnection::*;
        assert!(matches!(
            PublicConnection::from_response(200, true, false),
            Reachable
        ));
        assert!(matches!(
            PublicConnection::from_response(200, false, false),
            Unexpected
        ));
        assert!(matches!(
            PublicConnection::from_response(302, false, true),
            AccessLogin
        ));
        assert!(matches!(
            PublicConnection::from_response(302, false, false),
            Unexpected
        ));
        assert!(matches!(
            PublicConnection::from_response(530, false, false),
            Gateway
        ));
    }
    use gpui::{px, size};
    use std::sync::Arc;

    #[gpui::test]
    fn companion_qr_copies_only_the_public_distribution_address(cx: &mut gpui::TestAppContext) {
        cx.update(gpui_component::init);
        for platform in [super::Companion::Ios, super::Companion::Android] {
            let (_, view) = cx.add_window_view(|window, cx| {
                let focus = cx.focus_handle();
                focus.focus(window, cx);
                super::CompanionDownload {
                    platform,
                    code: Arc::new(qrcode::QrCode::new(platform.url()).unwrap()),
                    focus,
                    copied: false,
                }
            });
            view.simulate_resize(size(px(350.), px(435.)));
            let copy = view.debug_bounds("mobile-public-download-copy").unwrap();
            view.simulate_click(copy.center(), gpui::Modifiers::default());
            view.update(|_, cx| {
                let url = cx.read_from_clipboard().unwrap().text().unwrap();
                assert_eq!(url, platform.url());
                let url = url::Url::parse(&url).unwrap();
                assert_eq!(url.scheme(), "https");
                assert!(url.query().is_none() && url.fragment().is_none());
            });
        }
    }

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
            panel.show_mobile_setup(cx);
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
        assert!(view.debug_bounds("mobile-download-ios").is_some());
        assert!(view.debug_bounds("mobile-download-android").is_some());
        assert!(
            view.debug_bounds("settings-field-Public URL-control")
                .is_none()
        );
        click(view, "mobile-connection-details");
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
