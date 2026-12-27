// A split includes its 1pt divider; exterior canvas + pane padding must match it.
pub(crate) const CARD_GAP: f32 = 5.0;
pub(crate) const PANE_INSET: f32 = (CARD_GAP - 1.0) * 0.5;
pub(crate) const CANVAS_INSET: f32 = CARD_GAP - PANE_INSET;
#[cfg(target_os = "macos")]
pub(crate) const AGENT_CONTENT_INSET: f32 = 2.0;
// Keep the resize target wider than its visible gutter without shifting its center.
pub(crate) const PANE_RESIZE_HIT_WIDTH: f32 = 7.0;
pub(crate) const PANE_RADIUS: f32 = 8.0;
#[cfg(target_os = "macos")]
pub(crate) const CARD_OUTER_INSET: f32 = CANVAS_INSET + PANE_INSET;
pub(crate) fn pane_card_geometry(split: bool, depth: f32) -> (f32, f32) {
    let depth = if split { 1.0 } else { depth.clamp(0.0, 1.0) };
    (PANE_INSET * depth, PANE_RADIUS * depth)
}
