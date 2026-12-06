//! How the answer sheet looks (design.md, Answer sheet): its card, its
//! questions and their choices and boxes, its last row, and Claude Code's
//! question in it.

use gpui::{
    AnyElement, Context, Div, Entity, Focusable as _, IntoElement, ScrollHandle, SharedString,
    Window, div, prelude::*,
};
use gpui_component::Sizable as _;
use gpui_component::input::{IndentInline, OutdentInline, Textarea, TextareaState};
use gpui_component::scroll::{Scrollbar, ScrollbarMode};
use leon_core::Question;
use leon_domain::{AskedQuestion, ConversationId, NOT_SURE, Shortcut};

use super::out_of_sight;
use crate::icons::{Icon, icon};
use crate::theme;
use crate::widgets::{primary, text_action, with_key};
use crate::workspace::Workspace;

impl Workspace {
    /// Claude Code's question (CONV-9): a click on a choice answers it; the
    /// message box takes an answer in the user's words.
    pub(super) fn cli_question(
        conversation: ConversationId,
        q: &Question,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let choices = q
            .options
            .iter()
            .map(String::as_str)
            .chain([NOT_SURE])
            .enumerate()
            .map(|(ix, choice)| {
                let (question, answer) = (q.id.clone(), choice.to_owned());
                choice_chip(("q", ix), choice, false).on_click(cx.listener(
                    move |this, event: &gpui::ClickEvent, _, _| {
                        this.answer_card(conversation, &question, &answer, event.click_count());
                    },
                ))
            })
            .map(IntoElement::into_any_element)
            .collect();
        let context = (!q.detail.is_empty()).then(|| q.detail.clone());
        sheet_card(div().child(sheet_label("Question")))
            .child(question_block(
                None,
                &q.title,
                context.as_deref(),
                choices,
                None,
            ))
            .into_any_element()
    }

    /// The questions `asked` (CONV-23): how many are answered, how many
    /// more are above, each question, how many more are below, then Skip
    /// and Send.
    pub(super) fn asked_sheet(
        &mut self,
        conversation: ConversationId,
        asked: &[AskedQuestion],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        self.sync_sheet(conversation, asked, window, cx);
        let given = self.sheet_answers(conversation, cx);
        let mut blocks = Vec::new();
        for (ix, q) in asked.iter().enumerate() {
            let answered = given.iter().any(|a| a.answers(q));
            if let Some(block) = self.answer_block(conversation, q, answered, window, cx) {
                blocks.push(block.when(ix > 0, |d| {
                    d.border_t_1().border_color(theme::border()).pt_3()
                }));
            }
        }
        let (count, scroll) = (asked.len(), self.sheets.scroll.clone());
        let shown = out_of_sight(&scroll, count);
        let (above, below) = shown;
        sheet_card(sheet_header(count, given.len()))
            .children(more(above, "above"))
            .child(with_scrollbar(
                div()
                    // Counted from the last frame's layout: once this one's
                    // (a scroll to a focused answer, a box grown, the
                    // scrollbar dragged) changes them, one more frame shows
                    // them right.
                    .on_children_prepainted(move |_, window, _| {
                        if out_of_sight(&scroll, count) != shown {
                            window.request_animation_frame();
                        }
                    })
                    .id("sheet-questions")
                    .track_scroll(&self.sheets.scroll)
                    // Long, it scrolls: the transcript stays in sight.
                    .max_h(theme::rem(320.))
                    .overflow_y_scroll()
                    // "N more above" and "below" follow the scrolling.
                    .on_scroll(cx.listener(|_, _, _, cx| cx.notify()))
                    .flex()
                    .flex_col()
                    .gap_3()
                    .children(blocks),
                &self.sheets.scroll,
            ))
            .children(more(below, "below"))
            .child(self.sheet_footer(conversation, given.len(), cx))
            .into_any_element()
    }

    /// One question with its choices and its box; `None` before its
    /// answer is kept.
    fn answer_block(
        &self,
        conversation: ConversationId,
        q: &AskedQuestion,
        answered: bool,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<Div> {
        let a = self.sheets.answers.get(&conversation)?.get(&q.number)?;
        let number = q.number;
        let choices = q.choices.iter().map(String::as_str).chain([NOT_SURE]);
        let chips = choices
            .enumerate()
            .map(|(n, choice)| {
                let picked = choice.to_owned();
                let id = SharedString::from(format!("choice-{number}-{n}"));
                choice_chip(id, choice, a.choice.as_deref() == Some(choice))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.choose(conversation, number, &picked);
                        cx.notify();
                    }))
                    .into_any_element()
            })
            .collect();
        let focused = a.words.focus_handle(cx).is_focused(window);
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
        Some(question_block(
            Some(number_mark(number, answered)),
            &q.title,
            q.context.as_deref(),
            chips,
            Some(words.into_any_element()),
        ))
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

/// "QUESTIONS · 6" and, at its right, "2 of 6 answered".
fn sheet_header(n: usize, k: usize) -> Div {
    div()
        .flex()
        .items_center()
        .child(sheet_label(&format!("Questions · {n}")))
        .child(
            div()
                .ml_auto()
                .text_size(theme::rem(12.))
                .text_color(theme::fg_muted())
                .child(format!("{k} of {n} answered")),
        )
}

/// Over or under the scroll area while questions start out of sight on
/// that `side`: "2 more above", "3 more below".
fn more(n: usize, side: &str) -> Option<Div> {
    (n > 0).then(|| {
        div()
            .text_size(theme::rem(12.))
            .text_color(theme::fg_muted())
            .child(format!("{n} more {side}"))
    })
}

/// The box for the user's own words, `accent` while it has the keyboard.
fn words_box(words: &Entity<TextareaState>, focused: bool) -> Div {
    div()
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
pub(super) fn sheet_card(header: Div) -> Div {
    div()
        .p_3()
        .rounded_lg()
        .border_1()
        .border_color(theme::warn())
        .bg(theme::panel())
        .flex()
        .flex_col()
        .gap_3()
        .child(header)
}

/// "QUESTIONS · 6", in the colour of what needs the user.
pub(super) fn sheet_label(text: &str) -> Div {
    div()
        .text_size(theme::rem(10.5))
        .font_weight(gpui::FontWeight::SEMIBOLD)
        .text_color(theme::warn())
        .child(text.to_uppercase())
}

/// A question's number, a green check once answered.
pub(super) fn number_mark(number: u32, answered: bool) -> AnyElement {
    let mark = div().w(theme::rem(18.)).flex_none().pt(theme::rem(1.));
    if answered {
        mark.child(icon(Icon::Passed, theme::ok(), 14.))
            .into_any_element()
    } else {
        mark.text_size(theme::rem(12.))
            .text_color(theme::fg_faint())
            .child(number.to_string())
            .into_any_element()
    }
}

/// One question: its mark, its title (semibold), its context (muted), its
/// choices, then the box for the user's words.
pub(super) fn question_block(
    mark: Option<AnyElement>,
    title: &str,
    context: Option<&str>,
    choices: Vec<AnyElement>,
    words: Option<AnyElement>,
) -> Div {
    div().flex().items_start().gap_1().children(mark).child(
        div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .gap_2()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(theme::rem(2.))
                    .child(
                        div()
                            .text_size(theme::rem(13.))
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(theme::fg())
                            .child(title.to_owned()),
                    )
                    .children(context.map(|c| {
                        div()
                            .text_size(theme::rem(12.5))
                            .text_color(theme::fg_muted())
                            .child(c.to_owned())
                    })),
            )
            .child(div().flex().flex_wrap().gap_1().children(choices))
            .children(words),
    )
}

/// An answer to pick: a chip, `accent` once picked.
pub(super) fn choice_chip(
    id: impl Into<gpui::ElementId>,
    text: &str,
    chosen: bool,
) -> gpui::Stateful<Div> {
    div()
        .id(id)
        .px(theme::rem(8.))
        .py(theme::rem(2.))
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
            d.bg(theme::surface_2())
                .border_color(theme::surface_2())
                .text_color(theme::fg_muted())
                .hover(|s| s.text_color(theme::fg()))
        })
        .child(text.to_owned())
}
