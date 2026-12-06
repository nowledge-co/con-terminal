//! Desktop pairing invitation and the local approval that follows a scan.
use std::{sync::Arc, time::Duration};

use con_remote::{Capability, PairingRequest, http::RemoteOrigin};
use gpui::{
    App, AppContext as _, ClipboardItem, Context, FocusHandle, FontWeight, InteractiveElement as _,
    IntoElement, ParentElement as _, Render, StatefulInteractiveElement as _, Styled as _, Window,
    WindowBackgroundAppearance, WindowBounds, WindowOptions, div, px, size,
};
use gpui_component::{ActiveTheme as _, button::Button};
use qrcode::QrCode;
use uuid::Uuid;

use crate::dialog_style::action_button;
use crate::mobile_qr::{surface, terminal_mark};

const QR_SIZE: f32 = 188.;

struct Invitation {
    origin: RemoteOrigin,
    id: Uuid,
    link: url::Url,
}

impl Invitation {
    fn issue(
        origin: RemoteOrigin,
        base: &url::Url,
        capability: Capability,
    ) -> anyhow::Result<(Self, Arc<QrCode>)> {
        let offer = origin
            .offer_pairing(con_remote::Scope::Host, capability)
            .map_err(|_| anyhow::anyhow!("Could not create a pairing invitation."))?;
        let mut link = base.clone();
        link.set_fragment(Some(&format!("pair={}", offer.code.expose())));
        let invitation = Self {
            origin,
            id: offer.id,
            link,
        };
        let qr = QrCode::new(invitation.link.as_str())
            .map_err(|_| anyhow::anyhow!("The mobile access address is too long for a QR code."))?;
        Ok((invitation, Arc::new(qr)))
    }
}

impl Drop for Invitation {
    fn drop(&mut self) {
        self.origin.cancel_pairing(self.id);
    }
}

struct MobilePairing {
    host_id: Uuid,
    host_ended: bool,
    invitation: Invitation,
    capability: Capability,
    focus: FocusHandle,
    qr: Arc<QrCode>,
    request: Option<PairingRequest>,
    expired: bool,
    copied: bool,
}

pub(super) fn open(
    host_id: Uuid,
    origin: RemoteOrigin,
    base: &url::Url,
    capability: Capability,
    cx: &mut App,
) -> anyhow::Result<()> {
    let (invitation, qr) = Invitation::issue(origin, base, capability)?;
    let bounds = WindowBounds::centered(size(px(456.), px(460.)), cx);
    cx.open_window(
        WindowOptions {
            titlebar: Some(gpui::TitlebarOptions {
                title: Some("Pair a Phone".into()),
                appears_transparent: false,
                traffic_light_position: None,
            }),
            window_bounds: Some(bounds),
            window_min_size: Some(size(px(456.), px(460.))),
            window_background: WindowBackgroundAppearance::Opaque,
            ..Default::default()
        },
        move |window, cx| {
            let view = cx.new(|cx: &mut Context<MobilePairing>| {
                let focus = cx.focus_handle();
                focus.focus(window, cx);
                let panel = MobilePairing {
                    host_id,
                    host_ended: false,
                    invitation,
                    capability,
                    focus,
                    qr,
                    request: None,
                    expired: false,
                    copied: false,
                };
                panel.watch(window, cx);
                panel
            });
            cx.new(|cx| gpui_component::Root::new(view, window, cx).bg(cx.theme().background))
        },
    )?;
    Ok(())
}

impl MobilePairing {
    fn watch(&self, window: &mut Window, cx: &mut Context<Self>) {
        let id = self.invitation.id;
        cx.spawn_in(window, async move |pairing, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(350))
                    .await;
                if !pairing
                    .update_in(cx, |panel, window, cx| {
                        panel.invitation.id == id && panel.refresh(window, cx)
                    })
                    .unwrap_or(false)
                {
                    break;
                }
            }
        })
        .detach();
    }

    fn change_permission(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.refresh(window, cx) || self.request.is_some() {
            return;
        }
        let next = match self.capability {
            Capability::View => Capability::Control,
            Capability::Control => Capability::View,
        };
        self.replace_invitation(next, window, cx);
    }

    fn replace_invitation(
        &mut self,
        next: Capability,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if cx
            .try_global::<super::MobileHost>()
            .is_some_and(|host| host.0.as_ref().map(|host| host.incarnation) != Some(self.host_id))
        {
            self.host_ended = true;
            self.expired = true;
            Self::show_change(window, cx);
            return;
        }
        let invitation = &self.invitation;
        match Invitation::issue(invitation.origin.clone(), &invitation.link, next) {
            Ok((invitation, qr)) => {
                self.invitation = invitation;
                self.qr = qr;
                self.capability = next;
                self.copied = false;
                self.expired = false;
                self.request = None;
                self.watch(window, cx);
            }
            Err(_) => self.expired = true,
        }
        Self::show_change(window, cx);
    }

    fn show_change(window: &mut Window, cx: &mut Context<Self>) {
        cx.notify();
        window.on_next_frame(|window, _| window.refresh());
    }

    fn refresh(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let invitation = &self.invitation;
        let request = invitation.origin.pending_pairing(invitation.id);
        self.expired = !invitation.origin.pairing_is_current(invitation.id);
        let changed = self.request.is_some() != request.is_some();
        self.request = request;
        if changed || self.expired {
            Self::show_change(window, cx);
        }
        !self.expired
    }
}

impl Render for MobilePairing {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let foreground = theme.foreground;
        let muted = theme.muted_foreground;
        let permission = match self.capability {
            Capability::View => "View only",
            Capability::Control => "View and control",
        };
        let close = action_button(
            Button::new("cancel-phone-pairing").label(if self.expired {
                "Done"
            } else if self.request.is_some() {
                "Decline"
            } else {
                "Cancel invitation"
            }),
            cx,
            false,
        )
        .on_click(|_, window, _| window.remove_window());
        let access_detail = match self.capability {
            Capability::View => "Read terminal output on this computer.",
            Capability::Control => "Read output, type in terminals and create tabs or panes.",
        };
        let fields = |heading: &'static str, subheading: &'static str| {
            div()
                .flex()
                .flex_col()
                .gap(px(5.))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(10.))
                        .child(terminal_mark(41.))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .flex()
                                .flex_col()
                                .child(
                                    div()
                                        .text_size(px(21.))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .child(heading),
                                )
                                .child(
                                    div().truncate().text_xs().text_color(muted).child(
                                        self.invitation
                                            .link
                                            .host_str()
                                            .unwrap_or_default()
                                            .to_owned(),
                                    ),
                                ),
                        ),
                )
                .child(div().text_sm().text_color(muted).child(subheading))
        };
        let (body, action) = if self.host_ended {
            (
                fields(
                    "Mobile access ended",
                    "Open the phone button in con to start a new connection.",
                ),
                None,
            )
        } else if self.expired {
            (
                fields(
                    "Invitation ended",
                    "Create a new code with the same access, then scan it on your phone.",
                ),
                Some(
                    action_button(
                        Button::new("renew-invitation").label("New invitation"),
                        cx,
                        true,
                    )
                    .on_click(cx.listener(|view, _, window, cx| {
                        view.replace_invitation(view.capability, window, cx)
                    })),
                ),
            )
        } else if let Some(request) = &self.request {
            let allow = cx.listener(|view, _, window, cx| {
                let invitation = &view.invitation;
                if invitation.origin.resolve_pairing(invitation.id, true) {
                    window.remove_window();
                } else {
                    view.refresh(window, cx);
                }
            });
            let card = div()
                .flex()
                .flex_col()
                .gap(px(11.))
                .p(px(15.))
                .rounded(px(12.))
                .bg(surface(theme, true))
                .child(div().text_xs().text_color(muted).child("Verification code"))
                .child(
                    div()
                        .id("mobile-verification-code")
                        .role(gpui::Role::Label)
                        .aria_label(format!(
                            "Verification code {}",
                            request
                                .confirmation
                                .chars()
                                .map(|n| n.to_string())
                                .collect::<Vec<_>>()
                                .join(" ")
                        ))
                        .debug_selector(|| "mobile-verification-code".into())
                        .font_family("IoskeleyMono")
                        .text_size(px(34.))
                        .font_weight(FontWeight::MEDIUM)
                        .child(
                            request
                                .confirmation
                                .split_at_checked(3)
                                .map(|(first, last)| format!("{first} {last}"))
                                .unwrap_or_else(|| request.confirmation.clone()),
                        ),
                )
                .children(
                    request
                        .email
                        .as_ref()
                        .map(|email| div().text_sm().truncate().child(email.clone())),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(3.))
                        .child(
                            div()
                                .text_sm()
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(permission),
                        )
                        .child(div().text_xs().text_color(muted).child(access_detail)),
                );
            (
                fields(
                    "Approve this phone?",
                    "Compare the six digits with your phone. If they differ, decline this request.",
                )
                .gap(px(10.))
                .child(card),
                Some(
                    action_button(
                        Button::new("allow-phone").label(match self.capability {
                            Capability::View => "Allow viewing",
                            Capability::Control => "Allow control",
                        }),
                        cx,
                        true,
                    )
                    .on_click(allow),
                ),
            )
        } else {
            let copy = cx.listener(|view, _, window, cx| {
                let invitation = &view.invitation;
                if invitation.origin.pairing_is_current(invitation.id) {
                    cx.write_to_clipboard(ClipboardItem::new_string(invitation.link.to_string()));
                    view.copied = true;
                    Self::show_change(window, cx);
                } else {
                    view.refresh(window, cx);
                }
            });
            (
                fields(
                    "Pair your phone",
                    "Scan in con or with your phone’s camera. The code is valid for 10 minutes.",
                )
                .child(div().flex().items_center().gap(px(14.)).mt(px(6.))
                    .p(px(10.)).rounded(px(16.)).bg(surface(theme, true))
                    .child(div().flex_none().p(px(2.)).rounded(px(10.)).bg(gpui::white())
                        .child(div().id("invitation-qr").role(gpui::Role::Image)
                            .aria_label("Private pairing QR code. You can also copy the invitation link.")
                            .debug_selector(|| "phone-pairing-code".into())
                            .child(crate::mobile_qr::qr_view(Arc::clone(&self.qr), QR_SIZE))))
                    .child(div().flex().flex_col().flex_1().min_w_0().gap(px(5.))
                        .child(div().text_sm().font_weight(FontWeight::SEMIBOLD).child(permission))
                        .child(div().text_xs().text_color(muted).child(access_detail))
                        .child(div().flex().mt(px(5.)).child(action_button(Button::new("change-invite-permission")
                            .label(match self.capability { Capability::View => "Switch to control", Capability::Control => "Switch to view only" }), cx, false)
                            .on_click(cx.listener(|view, _, window, cx| view.change_permission(window, cx)))))))
                .child(div().flex().items_center().gap(px(7.)).mt(px(8.))
                    .child(div().flex_1().text_sm().font_weight(FontWeight::MEDIUM).child("Get the app"))
                    .child(action_button(Button::new("get-ios-companion").label("iPhone & iPad"), cx, false)
                        .on_click(|_, _, cx| crate::settings_panel::open_ios_download(cx)))
                    .child(action_button(Button::new("get-android-companion").label("Android"), cx, false)
                        .on_click(|_, _, cx| crate::settings_panel::open_android_download(cx)))),
                Some(action_button(Button::new("copy-phone-link")
                        .label(if self.copied { "Link copied" } else { "Copy invitation link" }), cx, true)
                        .on_click(copy),
                ),
            )
        };
        div()
            .id("pair-phone")
            .role(gpui::Role::Dialog)
            .aria_label(if self.expired {
                "Invitation ended"
            } else if self.request.is_some() {
                "Approve this phone?"
            } else {
                "Scan your invitation"
            })
            .track_focus(&self.focus)
            .on_key_down(|event, window, cx| {
                if event.keystroke.key.eq_ignore_ascii_case("escape") {
                    cx.stop_propagation();
                    window.remove_window();
                }
            })
            .size_full()
            .bg(theme.background)
            .text_color(foreground)
            .flex()
            .flex_col()
            .justify_between()
            .gap(px(12.))
            .p(px(22.))
            .child(body)
            .child(
                div()
                    .flex()
                    .justify_end()
                    .items_center()
                    .gap(px(7.))
                    .child(close)
                    .children(action),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use con_remote::{Scope, cloudflare::AccessVerifier};

    fn panel(cx: &mut Context<MobilePairing>) -> MobilePairing {
        let origin = RemoteOrigin::new(
            "https://mobile.example",
            AccessVerifier::new("example", "fixture").unwrap(),
            Duration::from_mins(10),
        )
        .unwrap();
        let offer = origin
            .offer_pairing(Scope::Host, Capability::Control)
            .unwrap();
        let link = url::Url::parse(&format!(
            "https://mobile.example/#pair={}",
            offer.code.expose()
        ))
        .unwrap();
        MobilePairing {
            host_id: Uuid::new_v4(),
            host_ended: false,
            qr: Arc::new(QrCode::new(link.as_str()).unwrap()),
            invitation: Invitation {
                origin,
                id: offer.id,
                link,
            },
            capability: Capability::Control,
            focus: cx.focus_handle(),
            request: None,
            expired: false,
            copied: false,
        }
    }

    #[gpui::test]
    fn remote_pairing_replaces_the_qr_with_local_approval(cx: &mut gpui::TestAppContext) {
        cx.update(gpui_component::init);
        let (view, cx) = cx.add_window_view(|_, cx| panel(cx));
        cx.update(|window, cx| {
            view.update(cx, |panel, cx| {
                let previous = panel.invitation.id;
                panel.change_permission(window, cx);
                assert_eq!(panel.capability, Capability::View);
                assert_ne!(panel.invitation.id, previous);
                assert!(!panel.invitation.origin.pairing_is_current(previous));
                assert!(
                    panel
                        .invitation
                        .origin
                        .pairing_is_current(panel.invitation.id)
                );
            })
        });
        let code = cx.debug_bounds("phone-pairing-code").expect("scan code");
        assert_eq!(code.size.height, px(QR_SIZE));
        view.update(cx, |panel, cx| {
            panel.request = Some(PairingRequest {
                id: panel.invitation.id,
                email: Some("long-account-name".repeat(12) + "@example.test"),
                confirmation: "962307".into(),
                scope: Scope::Host,
                capability: Capability::Control,
            });
            cx.notify();
        });
        cx.run_until_parked();
        assert!(cx.debug_bounds("phone-pairing-code").is_none());
        assert!(cx.debug_bounds("mobile-verification-code").is_some());
        view.update(cx, |panel, cx| {
            panel.expired = true;
            cx.notify();
        });
        cx.run_until_parked();
        assert!(cx.debug_bounds("mobile-verification-code").is_none());
        cx.update(|window, cx| {
            view.update(cx, |panel, cx| {
                let old = panel.invitation.id;
                panel.invitation.origin.cancel_pairing(old);
                panel.replace_invitation(panel.capability, window, cx);
                assert_ne!(old, panel.invitation.id);
                assert_eq!(panel.capability, Capability::View);
                assert!(!panel.expired && !panel.copied && panel.request.is_none());
                assert!(
                    panel
                        .invitation
                        .origin
                        .pairing_is_current(panel.invitation.id)
                );
            })
        });
        cx.run_until_parked();
        assert!(cx.debug_bounds("phone-pairing-code").is_some());
    }
}
