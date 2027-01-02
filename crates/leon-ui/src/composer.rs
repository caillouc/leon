//! The message box under a transcript: question card, status line, text,
//! pickers (CONV-3..6, CONV-9).

use gpui::{
    AnyElement, Context, Div, Entity, Focusable, IntoElement, SharedString, Window, div, prelude::*,
};
use gpui_component::input::{IndentInline, OutdentInline, Textarea, TextareaState};
use leon_core::Intent;
use leon_domain::{ConversationId, Shortcut, Status};

use crate::icons::{Icon, icon};
use crate::picker::Look;
use crate::theme;
use crate::widgets::{button, primary, with_key};
use crate::workspace::Workspace;

/// The message box, the same in a conversation and a new flow (design.md):
/// the text, the `/` command's arguments in grey, then a row of `settings`
/// and, kept right, `end` (Send, Stop, Start). The row wraps rather than
/// overflows with large text (SETTINGS-2).
pub(crate) fn message_box(
    input_box: Div,
    text: &Entity<TextareaState>,
    ghosts: impl IntoIterator<Item = AnyElement>,
    settings: impl IntoIterator<Item = AnyElement>,
    end: AnyElement,
) -> Div {
    input_box
        .p_2()
        .rounded_lg()
        .border_1()
        .border_color(theme::border_strong())
        .bg(theme::surface())
        .flex()
        .flex_col()
        .gap_2()
        .child(Textarea::new(text).appearance(false))
        .children(ghosts)
        .child(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap_1()
                .children(settings)
                .child(div().ml_auto().min_w_0().child(end)),
        )
}

impl Workspace {
    pub(crate) fn render_composer(
        &mut self,
        conversation: ConversationId,
        jump: Option<AnyElement>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Some(s) = self.snapshot.conversations.get(&conversation).cloned() else {
            return div().into_any_element();
        };
        let running = s.status == Status::Running;
        let mut column = div()
            .flex_none()
            .px_6()
            .pb_4()
            .pt_1()
            .flex()
            .flex_col()
            .gap_2();

        if let Some(q) = &s.question {
            column = column.child(self.question_card(conversation, q, cx));
        }
        let sheet = self.question_sheet(&s, window, cx);
        // The sheet says what the status line would: it needs the user.
        let sheet_shown = sheet.is_some();
        column = column.children(sheet);
        if let Some((_, entry)) = self.rewind.filter(|(id, _)| *id == conversation) {
            let warning = self.rewind_warning(&s, entry);
            column = column.child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .px_3()
                    .py_2()
                    .rounded_lg()
                    .border_1()
                    .border_color(theme::warn())
                    .text_size(crate::theme::rem(12.))
                    .child(div().flex_1().min_w_0().child(warning))
                    .child(button(
                        "rewind-cancel",
                        "Cancel",
                        cx.listener(|this, _, window, cx| {
                            this.rewind = None;
                            this.composer
                                .update(cx, |state, cx| state.set_value("", window, cx));
                            cx.notify();
                        }),
                    )),
            );
        }
        if !s.plan.is_empty() {
            column = column.child(plan_card(&s.plan));
        }
        // While it works, or a subagent it started works in the background,
        // what it is doing this moment, live, and the agents it waits for;
        // else those agents, or why it stopped.
        let live = if s.shown_status() == Status::Running {
            self.live_lines(&s)
        } else {
            self.waiting_lines(&s)
        };
        if !live.is_empty() {
            column = column.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(crate::theme::rem(4.))
                    .children(live),
            );
        } else if !sheet_shown && let Some(line) = Self::status_line(&s) {
            column = column.child(
                div()
                    .text_size(crate::theme::rem(12.))
                    .text_color(theme::fg_muted())
                    .child(line),
            );
        }
        // The messages waiting for the answer to end, right above the box.
        column = column.children(self.queued_lines(&s, cx));

        let settings = s.conversation.settings.clone();
        let [backend, model, effort, permission] = self.setting_pickers(
            Look::Inline,
            "session",
            &settings,
            cx,
            move |this, next, _, _| {
                this.core.send(Intent::ChangeSettings {
                    conversation,
                    settings: next,
                });
            },
        );
        let agent = s.name.clone();
        let action = if running {
            let stop = with_key(
                button(
                    "stop",
                    "Stop",
                    cx.listener(move |this, _, _, _| this.core.send(Intent::Stop(conversation))),
                ),
                self.key_label(Shortcut::Stop, cx),
            );
            // Something written: it can wait for the answer's end (CONV-19).
            let written = !crate::workspace::text_of(&self.composer, cx)
                .trim()
                .is_empty();
            div()
                .flex()
                .gap_1()
                .child(stop)
                .when(written, |d| {
                    d.child(with_key(
                        primary(
                            "queue",
                            "Queue",
                            cx.listener(|this, _, window, cx| this.send_composer(window, cx)),
                        ),
                        self.key_label(Shortcut::Send, cx),
                    ))
                })
                .into_any_element()
        } else {
            with_key(
                primary(
                    "send",
                    "Send",
                    cx.listener(|this, _, window, cx| this.send_composer(window, cx)),
                ),
                self.key_label(Shortcut::Send, cx),
            )
            .into_any_element()
        };
        let project = self
            .snapshot
            .flow(s.conversation.flow)
            .map(|c| c.flow.project);
        let slash = self.slash_list(&self.composer.clone(), project, cx);
        let ghost = self.argument_ghost(&self.composer, project, cx);
        let suggestion = (!running && !sheet_shown && self.rewind.is_none())
            .then(|| s.suggestions.first().cloned())
            .flatten();
        self.show_suggestion(suggestion.as_deref(), window, cx);
        let tab = (!self.drawer_open())
            .then(|| Self::suggestion_tab(&self.composer, suggestion.as_deref(), cx))
            .flatten();
        // Tab: the first `/` command while the list shows, else the
        // first answer or suggestion in an empty box. Shift+Tab: back to the
        // answer sheet's last answer while it shows (CONV-25).
        let input_box = Self::paste_aware(div(), &self.composer, cx)
            .capture_action(cx.listener(move |this, _: &IndentInline, window, cx| {
                let composer = this.composer.clone();
                if this.complete_slash(&composer, project, window, cx)
                    || (sheet_shown
                        && composer.read(cx).text().len() == 0
                        && this.focus_answer(conversation, None, false, window, cx))
                {
                    cx.stop_propagation();
                } else if let Some(text) = &suggestion {
                    this.accept_suggestion(text, window, cx);
                }
            }))
            .capture_action(cx.listener(move |this, _: &OutdentInline, window, cx| {
                if this.focus_answer(conversation, None, true, window, cx) {
                    cx.stop_propagation();
                }
            }));
        let agent = div()
            .px_2()
            .text_size(crate::theme::rem(12.))
            .font_weight(gpui::FontWeight::MEDIUM)
            .child(agent)
            .into_any_element();
        // Back to the user's last message, by the send button: it takes no
        // room from the text.
        let end = div()
            .flex()
            .items_center()
            .gap_1()
            .children(jump)
            .child(action)
            .into_any_element();
        column
            .children(slash)
            .child(message_box(
                input_box,
                &self.composer,
                ghost.into_iter().chain(tab),
                [agent, backend, model, effort, permission],
                end,
            ))
            .into_any_element()
    }

    /// Sends the composer's text to the shown conversation (CONV-1).
    pub(crate) fn send_composer(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(conversation) = self.current_conversation() {
            self.send_composer_to(conversation, window, cx);
        }
    }

    /// Sends the composer's text to `conversation`: the shown one, or the
    /// one a review goes to (GIT-5).
    pub(crate) fn send_composer_to(
        &mut self,
        conversation: ConversationId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // While the agent answers, the core keeps it until the end (CONV-19).
        let content = self.composer.read(cx).content();
        let text = crate::message_input::message(&content, &self.put.pasted);
        if text.is_empty() {
            return;
        }
        // The diff comments that went with it are sent (GIT-5).
        for review in self.right.review.values_mut() {
            review.retain(|pending| !text.contains(&pending.added));
        }
        let images = crate::attach::images_in(&content, &self.put.images);
        self.put = crate::attach::Put::default();
        if self.requeue(conversation, text.clone(), images.clone(), window, cx) {
            return;
        }
        // A card waiting: what is typed answers it (CONV-9).
        let question = self
            .snapshot
            .conversations
            .get(&conversation)
            .and_then(|s| s.question.as_ref())
            .filter(|_| images.is_empty())
            .map(|q| q.id.clone());
        match (self.rewind.take(), question) {
            (Some((id, entry)), _) if id == conversation => {
                self.core.send(Intent::Rewind {
                    conversation,
                    entry,
                    text,
                    images,
                });
            }
            (_, Some(question)) => self.core.send(Intent::Answer {
                conversation,
                question,
                answer: text,
            }),
            _ => self.core.send(Intent::Send {
                conversation,
                text,
                images,
            }),
        }
        self.composer
            .update(cx, |state, cx| state.set_value("", window, cx));
    }

    /// What sending an edited message of `s` will do (CONV-7, CONV-8): what
    /// leaves the conversation, and whether the agent keeps its session or
    /// restarts from a summary, losing part of what it knew.
    fn rewind_warning(&self, s: &leon_core::ConversationView, entry: usize) -> String {
        let entries = self
            .snapshot
            .transcripts
            .get(&s.conversation.id)
            .map_or(&[][..], |t| t.entries.as_slice());
        let dropped = leon_domain::dropped(entries, entry);
        match leon_domain::Rewind::of(entries, entry, s.conversation.cli_session.is_some()) {
            leon_domain::Rewind::KeepsSession => format!(
                "Editing your last message: sending replaces it, and what came after it ({dropped}) leaves the conversation. The agent keeps its session: it is told your new text replaces the old one and still remembers everything. Files it changed stay as they are."
            ),
            leon_domain::Rewind::NewSession => format!(
                "Editing an earlier message: sending removes it and everything after it ({dropped}). The agent then restarts in a new session that only gets a text summary of the conversation before it: your messages and its answers, not its tool calls, their output or the files it read, so part of what it knew is lost. Files it changed stay as they are."
            ),
        }
    }

    /// Puts an earlier message of the user back in the message box; sending
    /// it goes back to before it (CONV-7, CONV-8).
    pub(crate) fn start_edit(
        &mut self,
        conversation: ConversationId,
        entry: usize,
        text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self
            .snapshot
            .conversations
            .get(&conversation)
            .is_some_and(|s| s.status == Status::Running)
        {
            return;
        }
        self.rewind = Some((conversation, entry));
        let text = SharedString::from(text.to_owned());
        self.composer
            .update(cx, |state, cx| state.set_value(text, window, cx));
        self.composer.focus_handle(cx).focus(window, cx);
        cx.notify();
    }
}

/// The agent's plan (CONV-14): its steps, the one being worked on stressed,
/// finished ones dimmed, and how many are done.
fn plan_card(plan: &[leon_domain::PlanStep]) -> AnyElement {
    use leon_domain::StepStatus;
    let done = plan.iter().filter(|s| s.status == StepStatus::Done).count();
    let steps = plan.iter().map(|step| {
        let (glyph, color, text) = match step.status {
            StepStatus::Done => (Icon::Passed, theme::ok(), theme::fg_faint()),
            StepStatus::InProgress => (Icon::Working, theme::accent(), theme::fg()),
            StepStatus::Pending => (Icon::Pending, theme::fg_faint(), theme::fg_muted()),
        };
        div()
            .flex()
            .items_start()
            .gap_2()
            .child(
                div()
                    .pt(crate::theme::rem(2.))
                    .child(icon(glyph, color, 13.)),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .text_color(text)
                    .when(step.status == StepStatus::InProgress, |d| {
                        d.font_weight(gpui::FontWeight::MEDIUM)
                    })
                    .when(step.status == StepStatus::Done, gpui::Styled::line_through)
                    .child(step.text.clone()),
            )
    });
    div()
        .id("plan")
        .max_h(crate::theme::rem(180.))
        .overflow_y_scroll()
        .px_3()
        .py_2()
        .flex()
        .flex_col()
        .gap(crate::theme::rem(5.))
        .rounded_lg()
        .border_1()
        .border_color(theme::border())
        .bg(theme::panel())
        .text_size(crate::theme::rem(12.5))
        .child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .text_size(crate::theme::rem(11.5))
                .text_color(theme::fg_muted())
                .child(div().font_weight(gpui::FontWeight::SEMIBOLD).child("Plan"))
                .child(format!("{done}/{} done", plan.len())),
        )
        .children(steps)
        .into_any_element()
}
