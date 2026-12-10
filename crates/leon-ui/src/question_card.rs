//! A question card (CONV-9): what the CLI asks, a button per option, and
//! a field for an answer none of them gives.

use gpui::{AnyElement, Context, IntoElement, SharedString, Window, div, prelude::*};
use gpui_component::Sizable;
use gpui_component::input::Input;
use leon_core::{Intent, Question};
use leon_domain::ConversationId;

use crate::theme;
use crate::widgets::{button, primary, with_key};
use crate::workspace::Workspace;

impl Workspace {
    /// The card for `q`, asked in `conversation`.
    pub(crate) fn question_card(
        &self,
        conversation: ConversationId,
        q: &Question,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let options = q.options.iter().enumerate().map(|(ix, option)| {
            let answer = option.clone();
            let question = q.id.clone();
            let make = if ix == 0 { primary } else { button };
            make(
                SharedString::from(format!("q-{ix}")),
                option.clone(),
                cx.listener(move |this, event: &gpui::ClickEvent, window, cx| {
                    let clicks = event.click_count();
                    this.click_option(
                        conversation,
                        question.clone(),
                        answer.clone(),
                        clicks,
                        window,
                        cx,
                    );
                }),
            )
        });
        div()
            .p_3()
            .rounded_lg()
            .border_1()
            .border_color(theme::warn())
            .bg(theme::surface())
            .flex()
            .flex_col()
            .gap_2()
            .child(
                div()
                    .text_size(crate::theme::rem(10.5))
                    .text_color(theme::warn())
                    .child("QUESTION"),
            )
            .child(
                div()
                    .font_weight(gpui::FontWeight::MEDIUM)
                    .child(q.title.clone()),
            )
            .when(!q.detail.is_empty(), |d| {
                d.child(
                    // What waits for approval, e.g. the command: the
                    // most important text of the card.
                    div()
                        .px_2()
                        .py_1()
                        .rounded_md()
                        .bg(theme::surface_2())
                        .text_size(crate::theme::rem(12.5))
                        .text_color(theme::fg())
                        .font_family(theme::MONO)
                        .child(q.detail.clone()),
                )
            })
            // The options, then on their right a field for an answer none
            // of them gives: framed as a button is, no focus ring.
            .child(
                // Stretched: the field as tall as the buttons.
                div()
                    .flex()
                    .flex_wrap()
                    .items_stretch()
                    .gap_2()
                    .children(options)
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .flex_1()
                            .min_w(crate::theme::rem(180.))
                            .px_1()
                            .rounded_md()
                            .border_1()
                            .border_color(theme::border_strong())
                            .child(
                                Input::new(&self.own_answer)
                                    .appearance(false)
                                    .xsmall()
                                    .text_size(crate::theme::rem(12.)),
                            ),
                    )
                    .child(with_key(
                        button(
                            "q-own",
                            "Answer",
                            cx.listener(|this, _, window, cx| {
                                this.send_own_answer(window, cx);
                            }),
                        ),
                        Some("↵".to_owned()),
                    )),
            )
            .into_any_element()
    }

    /// Answers the card `question` of `conversation` with `answer`; what
    /// was typed in the card goes with it.
    fn answer_card(
        &mut self,
        conversation: ConversationId,
        question: String,
        answer: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.core.send(Intent::Answer {
            conversation,
            question,
            answer,
        });
        self.own_answer
            .update(cx, |input, cx| input.set_value("", window, cx));
    }

    /// An option clicked on the card. Only a single click answers: a
    /// double-click's second would answer the next card, drawn in the same
    /// place (CONV-9).
    pub(crate) fn click_option(
        &mut self,
        conversation: ConversationId,
        question: String,
        answer: String,
        clicks: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if clicks == 1 {
            self.answer_card(conversation, question, answer, window, cx);
        }
    }

    /// The answer typed in the shown card, when there is one (CONV-9).
    pub(crate) fn send_own_answer(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let answer = self.own_answer.read(cx).value().trim().to_owned();
        let Some(conversation) = self.current_conversation() else {
            return;
        };
        let question = self
            .snapshot
            .conversations
            .get(&conversation)
            .and_then(|s| s.question.as_ref())
            .map(|q| q.id.clone());
        if let Some(question) = question.filter(|_| !answer.is_empty()) {
            self.answer_card(conversation, question, answer, window, cx);
        }
    }
}
