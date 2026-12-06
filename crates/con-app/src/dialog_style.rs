//! Shared action hierarchy for con-authored dialogs; retain component behavior.
use gpui::{App, FontWeight, InteractiveElement as _, Styled, px};
use gpui_component::{
    ActiveTheme, FocusableExt as _, Sizable,
    button::{Button, ButtonCustomVariant, ButtonVariants},
};

pub(crate) trait DialogButtonStyle {
    fn dialog_primary(self, cx: &App) -> Self;
    fn dialog_secondary(self, cx: &App) -> Self;
    fn dialog_destructive(self, cx: &App) -> Self;
}

fn action(button: Button, cx: &App, destructive: bool, primary: bool) -> Button {
    let theme = cx.theme();
    let ink = if destructive {
        theme.danger
    } else if primary {
        theme.primary
    } else {
        theme.foreground
    };
    let fill = if primary {
        if theme.is_dark() { 0.18 } else { 0.10 }
    } else {
        if theme.is_dark() { 0.075 } else { 0.045 }
    };
    let material = if primary && !destructive {
        crate::theme::current_tint(theme)
    } else {
        ink
    };
    button
        .small()
        .custom(
            ButtonCustomVariant::new(cx)
                .color(material.opacity(fill))
                .foreground(ink)
                .hover(material.opacity(fill + 0.035))
                .active(material.opacity(fill + 0.07))
                .shadow(false),
        )
        .h(crate::ui_scale::ui_px(theme, 32.0))
        .px(crate::ui_scale::ui_px(theme, 12.0))
        .rounded(crate::ui_scale::ui_px(theme, 10.0))
        .font_weight(if primary {
            FontWeight::MEDIUM
        } else {
            FontWeight::NORMAL
        })
}

impl DialogButtonStyle for Button {
    fn dialog_primary(self, cx: &App) -> Self {
        action(self, cx, false, true)
    }
    fn dialog_secondary(self, cx: &App) -> Self {
        action(self, cx, false, false)
    }
    fn dialog_destructive(self, cx: &App) -> Self {
        action(self, cx, true, false)
    }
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

/// Open an external destination with the same hit target and keyboard behavior as other actions.
pub(crate) fn destination(
    id: &'static str,
    label: &'static str,
    url: &'static str,
    cx: &App,
) -> Button {
    action_button(Button::new(id), cx, false)
        .role(gpui::Role::Link)
        .label(label)
        .icon(
            gpui_component::Icon::default()
                .path("phosphor/arrow-square-out.svg")
                .text_color(cx.theme().muted_foreground),
        )
        .on_click(move |_, _, cx| cx.open_url(url))
}

/// A quiet, single-material action with distinct hover and press states.
pub(crate) fn inset_action(button: Button, cx: &App) -> Button {
    let theme = cx.theme();
    let ink = crate::theme::interface_ink(theme);
    let fill = if theme.is_dark() { 0.12 } else { 0.075 };
    action_button(button, cx, false)
        .custom(
            ButtonCustomVariant::new(cx)
                .foreground(ink)
                .color(ink.opacity(fill))
                .hover(ink.opacity(fill + 0.04))
                .active(ink.opacity(fill + 0.08))
                .shadow(false),
        )
        .h(crate::ui_scale::ui_px(theme, 32.))
        .px(crate::ui_scale::ui_px(theme, 12.))
        .rounded(px(8.))
}
