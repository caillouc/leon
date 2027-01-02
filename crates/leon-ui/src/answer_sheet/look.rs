//! How the answer sheet looks (design.md, Answer sheet): its card, its
//! questions and their choices and boxes, and its last row.

use gpui::{
    AnyElement, Context, Div, Entity, Focusable as _, IntoElement, ScrollHandle, SharedString,
    Window, div, prelude::*,
};
use gpui_component::Sizable as _;
use gpui_component::input::{IndentInline, OutdentInline, Textarea, TextareaState};
use gpui_component::scroll::{Scrollbar, ScrollbarMode};
use leon_domain::{AskedQuestion, ConversationId, NOT_SURE, Shortcut};

use super::out_of_sight;
use crate::icons::{Icon, icon};
use crate::theme;
use crate::widgets::{primary, text_action, with_key};
use crate::workspace::Workspace;

impl Workspace {
    /// The questions `asked` (CONV-25): how many are answered, how many
    /// more are above, each question, how many more are below, then Skip
    /// and Send.
    pub(super) fn asked_sheet(
        &mut self,
        conversation: ConversationId,
        asked: &[AskedQuestion],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let sheet = &self.sheets[&conversation];
        let mut given = 0;
        let mut focus = None;
        let mut blocks = Vec::with_capacity(asked.len());
        for (ix, q) in asked.iter().enumerate() {
            let a = &sheet.answers[&q.number];
            let answered = a.given(cx);
            given += usize::from(answered);
            let focused = a.words.focus_handle(cx).is_focused(window);
            if focused {
                focus = Some(ix);
            }
            let block = Self::answer_block(conversation, q, a, answered, focused, cx);
            blocks.push(block.when(ix > 0, |d| {
                d.border_t_1()
                    .border_color(theme::border())
                    .pt(theme::rem(6.))
            }));
        }
        let scroll = sheet.scroll.clone();
        let count = asked.len();
        let shown = out_of_sight(&scroll, count);
        sheet_card(sheet_header(count, given, shown))
            .child(with_scrollbar(
                div()
                    .on_children_prepainted({
                        let scroll = scroll.clone();
                        let prior = focus.and_then(|i| scroll.bounds_for_item(i));
                        move |_, window, _| {
                            // Reflow can hide the caret. Leave deliberate scrolling alone.
                            if let Some(ix) = focus
                                && let Some(b) = scroll.bounds_for_item(ix)
                                && prior.is_none_or(|old| old.size != b.size)
                                && b.bottom() + scroll.offset().y
                                    > scroll.bounds().bottom() + gpui::px(1.)
                            {
                                super::scroll_to_answer(&scroll, ix);
                                window.request_animation_frame();
                            } else if out_of_sight(&scroll, count) != shown {
                                window.request_animation_frame();
                            }
                        }
                    })
                    .id("sheet-questions")
                    .track_scroll(&scroll)
                    // Long, it scrolls: the transcript stays in sight.
                    .max_h(theme::rem(320.))
                    .overflow_y_scroll()
                    // "N more above" and "below" follow the scrolling.
                    .on_scroll(cx.listener(|_, _, _, cx| cx.notify()))
                    .flex()
                    .flex_col()
                    .gap(theme::rem(6.))
                    .children(blocks),
                &scroll,
            ))
            .child(self.sheet_footer(conversation, given, cx))
            .into_any_element()
    }

    /// One question, including its choices and free text.
    fn answer_block(
        conversation: ConversationId,
        q: &AskedQuestion,
        a: &super::Answering,
        answered: bool,
        focused: bool,
        cx: &mut Context<Self>,
    ) -> Div {
        let number = q.number;
        let choices = q.choices.iter().map(String::as_str).chain([NOT_SURE]);
        let chips = choices
            .enumerate()
            .map(|(n, choice)| {
                let picked = SharedString::from(choice.to_owned());
                choice_chip(
                    ("choice", n),
                    picked.clone(),
                    a.choice.as_deref() == Some(choice),
                )
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.choose(conversation, number, &picked, window, cx);
                    cx.notify();
                }))
                .into_any_element()
            })
            .collect();
        let words = words_box(&a.words, focused)
            // Tab and Shift+Tab: the next and the previous answer, the
            // message box after the last.
            .capture_action(cx.listener(move |this, _: &IndentInline, window, cx| {
                this.focus_answer(conversation, Some(number), false, window, cx);
                cx.stop_propagation();
            }))
            .capture_action(cx.listener(move |this, _: &OutdentInline, window, cx| {
                this.focus_answer(conversation, Some(number), true, window, cx);
                cx.stop_propagation();
            }));
        question_block(q, answered, chips, words)
    }

    /// "Skip the rest", and "Send N answers" once one is answered.
    fn sheet_footer(&self, conversation: ConversationId, k: usize, cx: &mut Context<Self>) -> Div {
        let send = (k > 0).then(|| {
            let label = if k == 1 {
                "Send 1 answer".to_owned()
            } else {
                format!("Send {k} answers")
            };
            let send = cx.listener(move |this, _, window, cx| {
                this.send_answers(conversation, window, cx);
            });
            with_key(
                primary("send-answers", label, send),
                self.key_label(Shortcut::SendAnswers, cx),
            )
        });
        div()
            .flex()
            .items_center()
            .min_h(theme::rem(28.))
            .child(text_action(
                "skip-questions",
                "Skip the rest",
                cx.listener(move |this, _, _, cx| this.skip_questions(conversation, cx)),
            ))
            .child(div().ml_auto().children(send))
    }
}

/// `area`, scrolled by `scroll`, with the widget library's vertical
/// scrollbar in the card's padding at its right: always shown while the
/// questions overflow it (the library hides it otherwise), never over an
/// answer box.
fn with_scrollbar(area: impl IntoElement, scroll: &ScrollHandle) -> Div {
    div().relative().child(area).child(
        div()
            .absolute()
            .top_0()
            .bottom_0()
            // The card's 12 of padding, past the area's edge; the bar's
            // track is 16 wide, its thumb 4 in from its right.
            .right(theme::rem(-12.))
            .w(theme::rem(16.))
            .child(
                Scrollbar::vertical(scroll)
                    .id("sheet-scrollbar")
                    .mode(ScrollbarMode::Always)
                    .viewport_from_layout(),
            ),
    )
}

/// Keep the scroll hints in the header so scrolling never moves the sheet.
fn sheet_header(n: usize, k: usize, (above, below): (usize, usize)) -> Div {
    let title = if n == 1 { "Question" } else { "Questions" };
    let hidden = match (above, below) {
        (0, 0) => None,
        (a, 0) => Some(format!("↑ {a} above")),
        (0, b) => Some(format!("↓ {b} below")),
        (a, b) => Some(format!("↑ {a}  ↓ {b}")),
    };
    div()
        .flex()
        .items_center()
        .gap_2()
        .text_size(theme::rem(12.))
        .text_color(theme::fg_muted())
        .child(icon(Icon::Chat, theme::warn(), 14.))
        .child(
            div()
                .text_size(theme::rem(14.))
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .text_color(theme::fg())
                .child(title),
        )
        .children(hidden)
        .child(
            div()
                .ml_auto()
                .when(k == n, |d| d.text_color(theme::ok()))
                .child(format!("{k} of {n} answered")),
        )
}

/// The box for the user's own words, `accent` while it has the keyboard.
fn words_box(words: &Entity<TextareaState>, focused: bool) -> Div {
    div()
        .flex_1()
        .min_w(theme::rem(180.))
        .px(theme::rem(4.))
        .py(theme::rem(2.))
        .rounded_md()
        .border_1()
        .border_color(if focused {
            theme::accent()
        } else {
            theme::border_strong()
        })
        .bg(theme::surface())
        .child(
            Textarea::new(words)
                .appearance(false)
                .xsmall()
                .text_size(theme::rem(13.)),
        )
}

/// The sheet's card: an amber edge, as what needs the user, on `panel`.
fn sheet_card(header: Div) -> Div {
    div()
        .p_3()
        .rounded_lg()
        .border_1()
        .border_color(theme::warn())
        .bg(theme::panel())
        .flex()
        .flex_col()
        .gap_2()
        .child(header)
}

/// A question’s number, a green check once answered.
fn number_mark(number: u32, answered: bool) -> AnyElement {
    let mark = div().w(theme::rem(18.)).flex_none().pt(theme::rem(1.));
    if answered {
        mark.child(icon(Icon::Passed, theme::ok(), 14.))
            .into_any_element()
    } else {
        mark.text_size(theme::rem(12.))
            .text_color(theme::fg_muted())
            .child(number.to_string())
            .into_any_element()
    }
}

/// One question: its mark, its title (semibold), its context (muted), its
/// choices, then the box for the user's words.
fn question_block(q: &AskedQuestion, answered: bool, choices: Vec<AnyElement>, words: Div) -> Div {
    div()
        .flex()
        .items_start()
        .gap_1()
        .child(number_mark(q.number, answered))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .child(
                    div()
                        .text_size(theme::rem(13.))
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .text_color(theme::fg())
                        .child(q.title.clone()),
                )
                .children(q.context.as_ref().map(|c| {
                    div()
                        .mt(theme::rem(2.))
                        .text_size(theme::rem(12.5))
                        .text_color(theme::fg_muted())
                        .child(c.to_owned())
                }))
                .child(
                    div()
                        .mt_1()
                        .id(("answer", q.number as usize))
                        .flex()
                        .items_start()
                        .flex_wrap()
                        .gap_1()
                        .child(
                            div()
                                .max_w_full()
                                .flex()
                                .flex_wrap()
                                .gap_1()
                                .children(choices),
                        )
                        .child(words),
                ),
        )
}

/// An answer to pick: a chip, `accent` once picked.
fn choice_chip(
    id: impl Into<gpui::ElementId>,
    text: SharedString,
    chosen: bool,
) -> gpui::Stateful<Div> {
    div()
        .id(id)
        .px(theme::rem(8.))
        .py(theme::rem(3.))
        .rounded(theme::rem(4.))
        .border_1()
        .text_size(theme::rem(12.))
        .cursor_pointer()
        // A long choice wraps inside its chip, never past the sheet.
        .max_w_full()
        .when(chosen, |d| {
            d.bg(theme::accent_soft())
                .border_color(theme::accent())
                .text_color(theme::accent())
        })
        .when(!chosen, |d| {
            d.when(text.as_ref() == NOT_SURE, |d| {
                d.border_color(theme::border_strong())
                    .text_color(theme::fg_muted())
            })
            .when(text.as_ref() != NOT_SURE, |d| {
                d.bg(theme::surface_2())
                    .border_color(theme::surface_2())
                    .text_color(theme::fg())
            })
            .hover(|s| s.border_color(theme::accent()).text_color(theme::fg()))
        })
        .child(text)
}
