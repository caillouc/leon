//! Text put at the end of the message being written, a line apart from what
//! is there, and taken back out: a quote to comment (CONV-22), a comment on
//! a diff's lines (GIT-5).

use gpui::{Context, Window};
use gpui_component::input::TextareaState;

/// What to add after `draft` so that `block` follows it, a blank line apart.
pub(crate) fn after(draft: &str, block: &str) -> String {
    let gap = if draft.trim().is_empty() || draft.ends_with("\n\n") {
        ""
    } else if draft.ends_with('\n') {
        "\n"
    } else {
        "\n\n"
    };
    format!("{gap}{block}")
}

/// `added` at the end of the message, the caret after it, in view.
pub(crate) fn add_at_end(
    input: &mut TextareaState,
    added: String,
    window: &mut Window,
    cx: &mut Context<TextareaState>,
) {
    let end = input.text().len();
    input.set_selected_range(end..end, cx);
    input.insert(added, window, cx);
    // Placing the caret scrolled the box to where the text ended before,
    // and the box keeps that over its own scroll to the caret: scroll it to
    // its end, where the caret now is (clamped at the next layout).
    input.set_scroll_y_f64(-1_000_000., cx);
}

/// Where `block` is in `text`, with the blank line [`after`] put before it:
/// what taking it out removes.
fn place_of(text: &str, block: &str) -> Option<std::ops::Range<usize>> {
    let at = text.find(block)?;
    let newlines = text[..at].len() - text[..at].trim_end_matches('\n').len();
    Some(at - newlines.min(2)..at + block.len())
}

/// `block` out of the message, with the blank line before it, when it is
/// still there as it was put; the rest as it is.
pub(crate) fn take_out(
    input: &mut TextareaState,
    block: &str,
    window: &mut Window,
    cx: &mut Context<TextareaState>,
) {
    let Some(range) = place_of(&input.text().to_string(), block) else {
        return;
    };
    input.set_selected_range(range, cx);
    input.replace("", window, cx);
}

#[cfg(test)]
mod tests {
    use super::{after, place_of};

    #[test]
    fn a_block_goes_a_blank_line_after_the_draft() {
        let cases = [
            ("", "b\n", "b\n"),
            ("  ", "b\n", "b\n"),
            ("Look:", "b\n", "\n\nb\n"),
            ("Look:\n", "b\n", "\nb\n"),
            ("Look:\n\n", "b\n", "b\n"),
        ];
        for (draft, block, added) in cases {
            assert_eq!(after(draft, block), added, "{draft:?} + {block:?}");
        }
    }

    #[test]
    fn taking_a_block_out_takes_its_blank_line_too() {
        let cases = [
            ("b\n", "b\n", Some(0..2)),
            ("Look:\n\nb\nthen", "b\n", Some(5..9)),
            ("Look:\nb\n", "b\n", Some(5..8)),
            ("Look:", "b\n", None),
        ];
        for (text, block, place) in cases {
            assert_eq!(place_of(text, block), place, "{text:?}");
        }
    }
}

#[cfg(all(test, feature = "preview"))]
mod window_tests {
    use gpui::{Context, Entity, IntoElement, Render, TestAppContext, Window, div, prelude::*, px};
    use gpui_component::input::{Textarea, TextareaState};

    /// The message box, as tall as the workspace lets it grow.
    struct MessageBox(Entity<TextareaState>);

    impl Render for MessageBox {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div().w(px(400.)).child(Textarea::new(&self.0))
        }
    }

    fn open(cx: &mut TestAppContext) -> (Entity<TextareaState>, &mut gpui::VisualTestContext) {
        cx.update(|cx| {
            gpui_component::init(cx);
            crate::theme::install(cx);
        });
        let (view, cx) = cx.add_window_view(|window, cx| {
            MessageBox(cx.new(|cx| TextareaState::new(window, cx).auto_grow(3, 12)))
        });
        let input = view.read_with(cx, |view, _| view.0.clone());
        cx.update(|window, cx| window.draw(cx).clear(cx));
        (input, cx)
    }

    /// A long block added to the message box shows where the comment goes:
    /// the caret, after it, is in the box's visible part.
    #[gpui::test]
    fn a_long_block_leaves_the_caret_in_view(cx: &mut TestAppContext) {
        let (input, cx) = open(cx);
        let block = "> A quoted line.\n".repeat(30);
        cx.update(|window, cx| {
            input.update(cx, |input, cx| super::add_at_end(input, block, window, cx));
        });
        for _ in 0..3 {
            cx.update(|window, cx| window.draw(cx).clear(cx));
            cx.run_until_parked();
        }
        let caret = input
            .read_with(cx, |input, _| input.prepaint_caret_geometry())
            .unwrap_or_else(|| unreachable!("the caret was drawn"));
        let top = caret.cursor_bounds().top();
        let shown = caret.input_bounds();
        assert!(
            top >= shown.top() && top < shown.bottom(),
            "caret at {top:?}, box {shown:?}"
        );
    }

    /// A block taken out leaves the message as it was before it.
    #[gpui::test]
    fn a_block_taken_out_leaves_the_rest(cx: &mut TestAppContext) {
        let (input, cx) = open(cx);
        cx.update(|window, cx| {
            input.update(cx, |input, cx| {
                input.set_value("Look:", window, cx);
                let first = super::after("Look:", "`a.rs:1`\n> x\n\nWhy?\n");
                super::add_at_end(input, first, window, cx);
                let text = input.text().to_string();
                let second = super::after(&text, "`a.rs:2`\n> y\n\nAnd?\n");
                super::add_at_end(input, second, window, cx);
                super::take_out(input, "`a.rs:1`\n> x\n\nWhy?\n", window, cx);
            });
        });
        let text = input.read_with(cx, |input, _| input.text().to_string());
        assert_eq!(text, "Look:\n`a.rs:2`\n> y\n\nAnd?\n");
    }
}
