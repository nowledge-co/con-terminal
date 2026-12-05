//! Shared material, actions and pixel-aligned codes for phone pairing.
use gpui::{Bounds, IntoElement, Styled as _, canvas, fill, point, px, rgb, size};
use qrcode::{Color, QrCode};
use std::sync::Arc;

use gpui_component::Theme;

/// Give the invitation a broad, low-contrast wash. The terminal artwork carries
/// the saturated colour; controls and secondary panels have neutral surfaces.
pub(crate) fn surface(theme: &Theme, prominent: bool) -> gpui::Background {
    let base = theme.popover.alpha(1.);
    if !prominent {
        return base.blend(theme.foreground.opacity(0.035)).into();
    }
    let tint = crate::theme::current_tint(theme);
    gpui::linear_gradient(
        116.,
        gpui::linear_color_stop(base.blend(tint.opacity(0.10)), 0.),
        gpui::linear_color_stop(base.blend(tint.opacity(0.025)), 1.),
    )
}

pub(crate) fn terminal_mark(side: f32) -> impl IntoElement {
    gpui::img("mobile/session-terminal.webp")
        .size(px(side))
        .flex_none()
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
