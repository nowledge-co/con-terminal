//! Desktop pairing invitation and the local approval that follows a scan.
use std::{sync::Arc, time::Duration};

use con_remote::{Capability, PairingRequest, http::RemoteOrigin};
use gpui::{
    App, AppContext as _, Bounds, ClipboardItem, Context, FocusHandle, FontWeight,
    InteractiveElement as _, IntoElement, ParentElement as _, Render, Styled as _, Window,
    WindowBackgroundAppearance, WindowBounds, WindowOptions, canvas, div, fill, point, px, rgb,
    size,
};
use gpui_component::{ActiveTheme as _, button::Button};
use qrcode::{Color, QrCode};
use uuid::Uuid;

use crate::dialog_style::DialogButtonStyle as _;

const QR_SIZE: f32 = 188.;
const QUIET_ZONE: usize = 4;

struct Invitation {
    origin: RemoteOrigin,
    id: Uuid,
    link: url::Url,
}

impl Drop for Invitation {
    fn drop(&mut self) {
        self.origin.cancel_pairing(self.id);
    }
}

struct MobilePairing {
    invitation: Invitation,
    capability: Capability,
    focus: FocusHandle,
    qr: Arc<QrCode>,
    request: Option<PairingRequest>,
    expired: bool,
    copied: bool,
}

pub(super) fn open(
    origin: RemoteOrigin,
    id: Uuid,
    link: url::Url,
    capability: Capability,
    cx: &mut App,
) -> anyhow::Result<()> {
    let invitation = Invitation { origin, id, link };
    // Keep the invitation URL out of errors and logs.
    let qr = QrCode::new(invitation.link.as_str())
        .map_err(|_| anyhow::anyhow!("The mobile access address is too long for a QR code."))?;
    let bounds = WindowBounds::centered(size(px(380.), px(410.)), cx);
    cx.open_window(
        WindowOptions {
            titlebar: Some(gpui::TitlebarOptions {
                title: Some("Pair a Phone".into()),
                appears_transparent: false,
                traffic_light_position: None,
            }),
            window_bounds: Some(bounds),
            window_min_size: Some(size(px(380.), px(410.))),
            window_background: WindowBackgroundAppearance::Opaque,
            ..Default::default()
        },
        move |window, cx| {
            cx.new(|cx: &mut Context<MobilePairing>| {
                let focus = cx.focus_handle();
                focus.focus(window, cx);
                cx.spawn(async move |pairing, cx| {
                    loop {
                        cx.background_executor()
                            .timer(Duration::from_millis(350))
                            .await;
                        if !pairing
                            .update(cx, |panel, cx| panel.refresh(cx))
                            .unwrap_or(false)
                        {
                            break;
                        }
                    }
                })
                .detach();
                MobilePairing {
                    invitation,
                    capability,
                    focus,
                    qr: Arc::new(qr),
                    request: None,
                    expired: false,
                    copied: false,
                }
            })
        },
    )?;
    Ok(())
}

impl MobilePairing {
    fn refresh(&mut self, cx: &mut Context<Self>) -> bool {
        let invitation = &self.invitation;
        let request = invitation.origin.pending_pairing(invitation.id);
        self.expired = !invitation.origin.pairing_is_current(invitation.id);
        let changed = self.request.is_some() != request.is_some();
        self.request = request;
        if changed || self.expired {
            cx.notify();
        }
        !self.expired
    }
}

fn qr_view(code: Arc<QrCode>) -> impl IntoElement {
    let edge = code.width() + 2 * QUIET_ZONE;
    canvas(
        move |bounds, window, _| {
            let scale = window.scale_factor();
            let module = ((f32::from(bounds.size.width) * scale) / edge as f32).floor() / scale;
            let outer = px(module * edge as f32);
            let snap = |value: f32| px((value * scale).round() / scale);
            let origin = point(
                snap(f32::from(
                    bounds.origin.x + (bounds.size.width - outer) / 2.,
                )),
                snap(f32::from(
                    bounds.origin.y + (bounds.size.height - outer) / 2.,
                )),
            );
            (origin, outer, px(module))
        },
        {
            move |_, (origin, outer, module), window, _| {
                window.paint_quad(fill(Bounds::new(origin, size(outer, outer)), rgb(0xffffff)));
                for row in 0..code.width() {
                    for column in 0..code.width() {
                        if code[(column, row)] == Color::Dark {
                            let top_left = origin
                                + point(
                                    module * (column + QUIET_ZONE) as f32,
                                    module * (row + QUIET_ZONE) as f32,
                                );
                            window.paint_quad(fill(
                                Bounds::new(top_left, size(module, module)),
                                rgb(0x100f0f),
                            ));
                        }
                    }
                }
            }
        },
    )
    .size(px(QR_SIZE))
}

impl Render for MobilePairing {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let foreground = theme.foreground;
        let muted = theme.muted_foreground;
        let permission = match self.capability {
            Capability::View => "View terminals",
            Capability::Control => "View, type and open tabs or panes",
        };
        let close = Button::new("cancel-phone-pairing")
            .label(if self.expired { "Close" } else { "Cancel" })
            .dialog_secondary(cx)
            .on_click(|_, window, _| window.remove_window());
        let fields = |heading: &'static str, subheading: &'static str| {
            div()
                .flex()
                .flex_col()
                .gap(px(5.))
                .child(
                    div()
                        .text_size(px(21.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(heading),
                )
                .child(div().text_sm().text_color(muted).child(subheading))
        };
        let (body, action) = if self.expired {
            (
                fields("Link expired", "Start a new pairing to connect your phone."),
                None,
            )
        } else if let Some(request) = &self.request {
            let allow = cx.listener(|view, _, window, cx| {
                let invitation = &view.invitation;
                if invitation.origin.resolve_pairing(invitation.id, true) {
                    window.remove_window();
                } else {
                    view.refresh(cx);
                }
            });
            let card = div()
                .flex()
                .flex_col()
                .gap(px(11.))
                .p(px(15.))
                .rounded(px(12.))
                .bg(foreground.opacity(0.05))
                .child(div().text_xs().text_color(muted).child("Confirmation code"))
                .child(
                    div()
                        .font_family("IoskeleyMono")
                        .text_size(px(29.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(request.confirmation.clone()),
                )
                .child(
                    div()
                        .min_w_0()
                        .whitespace_normal()
                        .text_sm()
                        .font_weight(FontWeight::MEDIUM)
                        .child(
                            request
                                .email
                                .clone()
                                .unwrap_or_else(|| "Device pairing".into()),
                        ),
                )
                .child(div().text_xs().text_color(muted).child(permission));
            (
                fields(
                    "Check the code",
                    "Allow access if your phone shows the same code.",
                )
                .gap(px(10.))
                .child(card),
                Some(
                    Button::new("allow-phone")
                        .label("Allow")
                        .dialog_primary(cx)
                        .on_click(allow),
                ),
            )
        } else {
            let copy = cx.listener(|view, _, _, cx| {
                let invitation = &view.invitation;
                if invitation.origin.pairing_is_current(invitation.id) {
                    cx.write_to_clipboard(ClipboardItem::new_string(invitation.link.to_string()));
                    view.copied = true;
                    cx.notify();
                } else {
                    view.refresh(cx);
                }
            });
            (
                fields(
                    "Scan with your phone",
                    "Scan with your phone, then compare the code on both screens.",
                )
                .child(
                    div()
                        .flex()
                        .justify_center()
                        .py(px(9.))
                        .mt(px(10.))
                        .rounded(px(12.))
                        .bg(foreground.opacity(0.035))
                        .child(
                            div()
                                .debug_selector(|| "phone-pairing-code".into())
                                .child(qr_view(Arc::clone(&self.qr))),
                        ),
                )
                .child(
                    div()
                        .mt(px(4.))
                        .text_xs()
                        .text_color(muted)
                        .child(permission),
                ),
                Some(
                    Button::new("copy-phone-link")
                        .label(if self.copied {
                            "Link copied"
                        } else {
                            "Copy link"
                        })
                        .dialog_secondary(cx)
                        .on_click(copy),
                ),
            )
        };
        div()
            .id("pair-phone")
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
    }
}
