use std::ops::Range;

use gpui::*;
use unicode_width::UnicodeWidthStr;

pub(crate) trait TerminalImeView: Sized + 'static {
    fn ime_marked_text(&self) -> Option<&str>;
    fn ime_selected_range(&self) -> Option<Range<usize>>;
    fn set_ime_state(&mut self, marked_text: Option<String>, selected_range: Option<Range<usize>>);
    fn clear_ime_state(&mut self);
    fn send_ime_text(&mut self, text: &str, cx: &mut Context<Self>);
    fn prepare_ime_marked_text(&mut self, _marked_text: &str, _cx: &mut Context<Self>) {}
    fn ime_cursor_bounds(&self) -> Option<Bounds<Pixels>>;
}

pub(crate) struct TerminalImeInputHandler<V> {
    view: WeakEntity<V>,
}

impl<V> TerminalImeInputHandler<V> {
    pub(crate) fn new(view: WeakEntity<V>) -> Self {
        Self { view }
    }
}

// Only the preedit belongs to the IME. Never expose terminal history or
// interpret a replacement range as permission to erase committed PTY input.
fn marked_slice(text: &str, range: Range<usize>) -> (&str, Range<usize>) {
    let mut units = 0;
    let mut start = (0, 0);
    let mut end = (0, 0);
    for (byte, ch) in text.char_indices() {
        let next = units + ch.len_utf16();
        if next <= range.start {
            start = (byte + ch.len_utf8(), next);
        }
        if units >= range.end {
            break;
        }
        end = (byte + ch.len_utf8(), next);
        units = next;
    }
    if range.is_empty() {
        end = start;
    }
    (&text[start.0..end.0], start.1..end.1)
}

fn selected_range_for_text(
    selected_range: Option<Range<usize>>,
    text: &str,
) -> Option<Range<usize>> {
    if text.is_empty() {
        return None;
    }

    let text_len = text.encode_utf16().count();
    let range = selected_range.unwrap_or(text_len..text_len);
    let start = range.start.min(text_len);
    let end = range.end.min(text_len);
    Some(start.min(end)..start.max(end))
}

fn prefix_cell_width(text: &str, utf16_index: usize) -> usize {
    let mut consumed_utf16 = 0;
    for (byte_index, ch) in text.char_indices() {
        let next_utf16 = consumed_utf16 + ch.len_utf16();
        if next_utf16 > utf16_index {
            return UnicodeWidthStr::width(&text[..byte_index]);
        }
        consumed_utf16 = next_utf16;
    }

    UnicodeWidthStr::width(text)
}

impl<V: TerminalImeView> InputHandler for TerminalImeInputHandler<V> {
    fn selected_text_range(
        &mut self,
        _ignore_disabled_input: bool,
        _window: &mut Window,
        cx: &mut App,
    ) -> Option<UTF16Selection> {
        let range = self
            .view
            .read_with(cx, |view, _| view.ime_selected_range())
            .ok()
            .flatten()
            .unwrap_or(0..0);
        Some(UTF16Selection {
            range,
            reversed: false,
        })
    }

    fn marked_text_range(&mut self, _window: &mut Window, cx: &mut App) -> Option<Range<usize>> {
        self.view
            .read_with(cx, |view, _| {
                view.ime_marked_text()
                    .map(|text| 0..text.encode_utf16().count())
            })
            .ok()
            .flatten()
    }

    fn text_for_range(
        &mut self,
        range_utf16: Range<usize>,
        adjusted_range: &mut Option<Range<usize>>,
        _window: &mut Window,
        cx: &mut App,
    ) -> Option<String> {
        self.view
            .read_with(cx, |view, _| {
                let (text, range) =
                    marked_slice(view.ime_marked_text().unwrap_or_default(), range_utf16);
                *adjusted_range = Some(range);
                text.to_owned()
            })
            .ok()
    }

    fn replace_text_in_range(
        &mut self,
        _replacement_range: Option<Range<usize>>,
        text: &str,
        window: &mut Window,
        cx: &mut App,
    ) {
        let _ = self.view.update(cx, |view, cx| {
            let had_preedit = view.ime_marked_text().is_some();
            view.clear_ime_state();
            if !text.is_empty() {
                view.send_ime_text(text, cx);
            }
            if had_preedit || !text.is_empty() {
                cx.notify();
            }
        });
        window.invalidate_character_coordinates();
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        _range_utf16: Option<Range<usize>>,
        new_text: &str,
        new_selected_range: Option<Range<usize>>,
        window: &mut Window,
        cx: &mut App,
    ) {
        let _ = self.view.update(cx, |view, cx| {
            view.prepare_ime_marked_text(new_text, cx);
            view.set_ime_state(
                (!new_text.is_empty()).then(|| new_text.to_string()),
                selected_range_for_text(new_selected_range, new_text),
            );
            cx.notify();
        });
        window.invalidate_character_coordinates();
    }

    fn unmark_text(&mut self, window: &mut Window, cx: &mut App) {
        let _ = self.view.update(cx, |view, cx| {
            view.clear_ime_state();
            cx.notify();
        });
        window.invalidate_character_coordinates();
    }

    fn bounds_for_range(
        &mut self,
        range_utf16: Range<usize>,
        _window: &mut Window,
        cx: &mut App,
    ) -> Option<Bounds<Pixels>> {
        self.view
            .read_with(cx, |view, _| {
                let mut bounds = view.ime_cursor_bounds()?;
                let cell_width = bounds.size.width;
                let cell_offset = view
                    .ime_marked_text()
                    .map(|text| prefix_cell_width(text, range_utf16.start))
                    .unwrap_or(range_utf16.start);
                bounds.origin.x += cell_width * cell_offset as f32;
                Some(bounds)
            })
            .ok()
            .flatten()
    }

    fn character_index_for_point(
        &mut self,
        _point: Point<Pixels>,
        _window: &mut Window,
        _cx: &mut App,
    ) -> Option<usize> {
        Some(0)
    }

    fn prefers_ime_for_printable_keys(&mut self, _window: &mut Window, _cx: &mut App) -> bool {
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn marked_ranges_bound_surrogate_pairs_and_never_read_past_preedit() {
        let text = "你😀ab";
        assert_eq!(marked_slice(text, 2..3), ("😀", 1..3));
        assert_eq!(marked_slice(text, 1..2), ("😀", 1..3));
        assert_eq!(marked_slice(text, 2..2), ("", 1..1));
        assert_eq!(marked_slice(text, 3..usize::MAX), ("ab", 3..5));
        assert_eq!(marked_slice(text, 9..10), ("", 5..5));
        assert_eq!(marked_slice("", 0..usize::MAX), ("", 0..0));
        assert_eq!(prefix_cell_width(text, 3), 4);
    }
}
#[cfg(test)]
mod qa {
    use super::*;
    use ::core::prelude::v1::test;
    #[derive(Default)]
    struct Probe {
        mark: Option<String>,
        selected: Option<Range<usize>>,
        sent: Vec<String>,
    }
    impl TerminalImeView for Probe {
        fn ime_marked_text(&self) -> Option<&str> {
            self.mark.as_deref()
        }
        fn ime_selected_range(&self) -> Option<Range<usize>> {
            self.selected.clone()
        }
        fn set_ime_state(&mut self, m: Option<String>, s: Option<Range<usize>>) {
            self.mark = m;
            self.selected = s;
        }
        fn clear_ime_state(&mut self) {
            self.mark = None;
            self.selected = None;
        }
        fn send_ime_text(&mut self, t: &str, _: &mut Context<Self>) {
            self.sent.push(t.into());
        }
        fn ime_cursor_bounds(&self) -> Option<Bounds<Pixels>> {
            Some(Bounds::new(point(px(10.), px(5.)), size(px(8.), px(16.))))
        }
    }
    #[gpui::test]
    fn repeated_preedit_commit_and_cancel(cx: &mut TestAppContext) {
        let view = cx.new(|_| Probe::default());
        let w = cx.add_window(|_, _| Empty);
        cx.update_window(w.into(), |_, win, cx| {
            let mut h = TerminalImeInputHandler::new(view.downgrade());
            for n in 0..500 {
                for t in ["n", "ni", "你", "你好", "你😀", "你好世界"] {
                    h.replace_and_mark_text_in_range(None, t, None, win, cx);
                    assert_eq!(
                        h.marked_text_range(win, cx),
                        Some(0..t.encode_utf16().count())
                    );
                    assert_eq!(
                        h.text_for_range(0..usize::MAX, &mut None, win, cx)
                            .as_deref(),
                        Some(t)
                    );
                }
                assert_eq!(h.bounds_for_range(2..2, win, cx).unwrap().origin.x, px(42.));
                assert_eq!(view.read(cx).sent.len(), n);
                h.replace_text_in_range(None, "你好世界", win, cx);
                h.replace_and_mark_text_in_range(None, "cancel", None, win, cx);
                h.replace_text_in_range(None, "", win, cx);
                assert!(h.marked_text_range(win, cx).is_none());
                assert_eq!(view.read(cx).sent.len(), n + 1);
                assert_eq!(view.read(cx).sent[n], "你好世界");
            }
        })
        .unwrap();
    }
}
