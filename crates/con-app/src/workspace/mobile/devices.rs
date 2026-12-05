//! Local device management. This window never receives credential material.
use con_remote::{Capability, PairedDevice, Scope, http::RemoteOrigin};
use gpui::{
    AppContext as _, Context, FontWeight, InteractiveElement as _, IntoElement, ParentElement as _,
    Render, StatefulInteractiveElement as _, Styled as _, Window, WindowBackgroundAppearance,
    WindowBounds, WindowOptions, div, prelude::FluentBuilder as _, px, size,
};
use gpui_component::{ActiveTheme as _, button::Button};

use crate::dialog_style::DialogButtonStyle as _;

pub(super) struct MobileDevices {
    origin: RemoteOrigin,
    devices: Vec<PairedDevice>,
    revocation_failed: bool,
    focus: gpui::FocusHandle,
}

pub(super) fn open(origin: RemoteOrigin, cx: &mut gpui::App) -> anyhow::Result<()> {
    let bounds = WindowBounds::centered(size(px(480.), px(380.)), cx);
    cx.open_window(
        WindowOptions {
            titlebar: Some(gpui::TitlebarOptions {
                title: Some("Mobile Devices".into()),
                appears_transparent: false,
                traffic_light_position: None,
            }),
            window_bounds: Some(bounds),
            window_background: WindowBackgroundAppearance::Opaque,
            ..Default::default()
        },
        |window, cx| {
            let view = cx.new(|cx: &mut Context<MobileDevices>| {
                cx.spawn(async move |panel, cx| {
                    loop {
                        cx.background_executor()
                            .timer(std::time::Duration::from_secs(1))
                            .await;
                        if panel.update(cx, |panel, cx| panel.refresh(cx)).is_err() {
                            break;
                        }
                    }
                })
                .detach();
                let focus = cx.focus_handle();
                focus.focus(window, cx);
                MobileDevices {
                    focus,
                    devices: origin.paired_devices(),
                    revocation_failed: false,
                    origin,
                }
            });
            cx.new(|cx| gpui_component::Root::new(view, window, cx).bg(cx.theme().background))
        },
    )?;
    Ok(())
}

impl MobileDevices {
    fn refresh(&mut self, cx: &mut Context<Self>) {
        let devices = self.origin.paired_devices();
        if !devices
            .iter()
            .map(|d| d.id)
            .eq(self.devices.iter().map(|d| d.id))
        {
            self.devices = devices;
            cx.notify();
        }
    }
}

impl Render for MobileDevices {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let foreground = theme.foreground;
        let muted = theme.muted_foreground;
        let empty = self.devices.is_empty();
        let body = div()
            .id("mobile-device-list")
            .flex()
            .flex_col()
            .gap(px(6.))
            .min_h_0()
            .overflow_y_scroll()
            .children(self.devices.iter().map(|device| {
                let capability = match device.capability {
                    Capability::View => "View only",
                    Capability::Control => "View and control",
                };
                let scope = match device.scope {
                    Scope::Host => "Workspace",
                    Scope::Surface(_) => "One terminal",
                };
                let mut detail = format!("{capability} · {scope}");
                if let Some(code) = &device.confirmation {
                    detail.push_str(&format!(" · Code {code}"));
                }
                let id = device.id;
                let revoke = cx.listener(move |view, _, _, cx| {
                    view.revocation_failed = view.origin.revoke(id).is_err();
                    view.refresh(cx);
                    cx.notify();
                });
                div()
                    .debug_selector(|| format!("mobile-device-{}", id.as_uuid()))
                    .id(gpui::SharedString::from(format!(
                        "mobile-device-{}",
                        id.as_uuid()
                    )))
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .p(px(10.))
                    .rounded(px(8.))
                    .bg(foreground.opacity(0.05))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap(px(3.))
                            .child(
                                div().truncate().font_weight(FontWeight::MEDIUM).child(
                                    device
                                        .email
                                        .clone()
                                        .unwrap_or_else(|| "Paired device".into()),
                                ),
                            )
                            .child(div().text_xs().text_color(muted).child(detail)),
                    )
                    .child(
                        div()
                            .flex_none()
                            .debug_selector(|| format!("revoke-mobile-{}", id.as_uuid()))
                            .child(
                                Button::new(gpui::SharedString::from(format!(
                                    "revoke-mobile-{}",
                                    id.as_uuid()
                                )))
                                .label("Revoke access")
                                .dialog_destructive(cx)
                                .on_click(revoke),
                            ),
                    )
            }));
        div()
            .id("paired-devices")
            .role(gpui::Role::Dialog)
            .aria_label("Paired devices")
            .track_focus(&self.focus)
            .on_key_down(|event, window, cx| {
                if event.keystroke.key.eq_ignore_ascii_case("escape") {
                    cx.stop_propagation();
                    window.remove_window();
                }
            })
            .size_full()
            .flex()
            .flex_col()
            .gap(px(14.))
            .p(px(20.))
            .bg(cx.theme().background)
            .text_color(foreground)
            .text_sm()
            .child(
                div()
                    .text_lg()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child("Paired devices"),
            )
            .child(div().text_sm().text_color(muted).child(if empty {
                "No paired devices. Create an invitation in Mobile Access to connect a phone."
            } else {
                "Revoking access disconnects that device. It needs a new invitation to reconnect."
            }))
            .child(body)
            .when(self.revocation_failed, |view| {
                view.child(
                    div()
                        .text_xs()
                        .text_color(cx.theme().danger)
                        .child("Could not revoke access. Try again."),
                )
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use con_remote::{DeviceId, cloudflare::AccessVerifier};
    use gpui::TestAppContext;
    use std::time::{Duration, Instant};

    #[gpui::test]
    fn remote_device_rows_fit_long_account_labels_and_keep_revoke_actions_visible(
        cx: &mut TestAppContext,
    ) {
        cx.update(gpui_component::init);
        let first = uuid::Uuid::from_u128(1);
        let second = uuid::Uuid::from_u128(2);
        let now = Instant::now();
        let (_, cx) = cx.add_window_view(|_, cx| MobileDevices {
            focus: cx.focus_handle(),
            origin: RemoteOrigin::new(
                "https://con.example",
                AccessVerifier::new("example", "test").unwrap(),
                Duration::from_mins(10),
            )
            .unwrap(),
            revocation_failed: false,
            devices: [first, second]
                .into_iter()
                .map(|id| PairedDevice {
                    id: DeviceId::from_uuid(id),
                    email: Some(format!("{}@example.test", "long-account-name-".repeat(8))),
                    confirmation: Some("123456".into()),
                    scope: Scope::Host,
                    capability: Capability::Control,
                    paired_at: now,
                    expires: now + Duration::from_mins(10),
                })
                .collect(),
        });
        let first_row = cx
            .debug_bounds("mobile-device-00000000-0000-0000-0000-000000000001")
            .unwrap();
        let first_button = cx
            .debug_bounds("revoke-mobile-00000000-0000-0000-0000-000000000001")
            .unwrap();
        let second_row = cx
            .debug_bounds("mobile-device-00000000-0000-0000-0000-000000000002")
            .unwrap();
        let second_button = cx
            .debug_bounds("revoke-mobile-00000000-0000-0000-0000-000000000002")
            .unwrap();
        assert!(first_row.bottom() <= second_row.top());
        assert_eq!(first_button.origin.x, second_button.origin.x);
        assert!(first_button.right() <= first_row.right());
        assert!(second_button.right() <= second_row.right());
    }
}
