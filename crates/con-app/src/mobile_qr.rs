//! Shared material, actions and pixel-aligned codes for phone pairing.
use gpui::{Bounds, IntoElement, Styled as _, canvas, fill, point, px, rgb, size};
use qrcode::{Color, QrCode};
use std::sync::Arc;

use gpui_component::{
    ActiveTheme as _, Theme,
    button::{Button, ButtonCustomVariant, ButtonVariants as _},
};

/// The web companion uses daylight blue and lilac around its terminal artwork.
/// Mix them into the local surface so a custom theme retains its luminance.
pub(crate) fn surface(theme: &Theme, prominent: bool) -> gpui::Background {
    let dark = theme.is_dark();
    let base = theme.popover.alpha(1.);
    let strength = match (dark, prominent) {
        (true, true) => 0.47,
        (false, true) => 0.46,
        (true, false) => 0.19,
        (false, false) => 0.17,
    };
    let blue = gpui::rgb(if dark { 0x586ea4 } else { 0xb5d3ff });
    let lilac = gpui::rgb(if dark { 0x845d88 } else { 0xe3c4ed });
    gpui::linear_gradient(
        116.,
        gpui::linear_color_stop(base.blend(blue.opacity(strength).into()), 0.),
        gpui::linear_color_stop(base.blend(lilac.opacity(strength * 0.86).into()), 1.),
    )
}

pub(crate) fn terminal_mark(side: f32) -> impl IntoElement {
    gpui::img("mobile/session-terminal.webp")
        .size(px(side))
        .flex_none()
}

pub(crate) fn action_button(button: Button, cx: &gpui::App, prominent: bool) -> Button {
    let theme = cx.theme();
    let ink = theme.foreground;
    let press = theme
        .popover
        .blend(ink.opacity(if theme.is_dark() { 0.18 } else { 0.10 }));
    button
        .custom(
            ButtonCustomVariant::new(cx)
                .foreground(ink)
                .color(theme.popover)
                .hover(press)
                .active(press.blend(ink.opacity(0.06)))
                .shadow(false),
        )
        .bg(surface(theme, prominent))
        .text_color(ink)
        .h(px(34.))
        .px(px(13.))
        .rounded(px(11.))
        .font_weight(gpui::FontWeight::MEDIUM)
}

const QUIET_ZONE: usize = 4;

pub(crate) fn qr_view(code: Arc<QrCode>, side: f32) -> impl IntoElement {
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
    .size(px(side))
}
