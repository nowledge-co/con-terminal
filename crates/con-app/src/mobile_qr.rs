//! Shared material, actions and pixel-aligned codes for phone pairing.
use gpui::{
    Bounds, InteractiveElement as _, IntoElement, Styled as _, canvas, fill, point, px, rgb, size,
};
use qrcode::{Color, QrCode};
use std::sync::Arc;

use gpui_component::{
    ActiveTheme as _, FocusableExt as _, Theme,
    button::{Button, ButtonCustomVariant, ButtonVariants as _},
};

/// Give the invitation a broad, low-contrast wash. The terminal artwork carries
/// the saturated colour; controls and secondary panels have neutral surfaces.
pub(crate) fn surface(theme: &Theme, prominent: bool) -> gpui::Background {
    let base = theme.popover.alpha(1.);
    if !prominent {
        return base.blend(theme.foreground.opacity(0.035)).into();
    }
    let tint = gpui::rgb(if theme.is_dark() { 0x818ca5 } else { 0xbac7db });
    gpui::linear_gradient(
        116.,
        gpui::linear_color_stop(base.blend(tint.opacity(0.21).into()), 0.),
        gpui::linear_color_stop(base.blend(tint.opacity(0.08).into()), 1.),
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
    let paper = theme.popover;
    let (label, face, hover, pressed) = if prominent {
        (
            paper,
            ink,
            ink.blend(paper.opacity(0.12)),
            ink.blend(paper.opacity(0.20)),
        )
    } else {
        (
            ink,
            gpui::transparent_black(),
            ink.opacity(0.065),
            ink.opacity(0.12),
        )
    };
    let button = button
        .custom(
            ButtonCustomVariant::new(cx)
                .foreground(label)
                .color(face)
                .hover(hover)
                .active(pressed)
                .shadow(false),
        )
        .focus_ring(false);
    // The component tints the resting custom background towards transparent.
    // A primary action needs an opaque face for its reversed label.
    let button = if prominent { button.bg(face) } else { button };
    button
        .focus_visible(|style| style.underline())
        .h(px(34.))
        .px(px(if prominent { 14. } else { 10. }))
        .rounded(px(9.))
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
