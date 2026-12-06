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
    ghost: Option<AnyElement>,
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
        .children(ghost)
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

        // A permission request keeps its card; a question shows as a sheet.
        if let Some(q) = s.question.as_ref().filter(|q| q.permission) {
            let options = q.options.iter().enumerate().map(|(ix, option)| {
                let answer = option.clone();
                let question = q.id.clone();
                let make = if ix == 0 { primary } else { button };
                make(
                    SharedString::from(format!("q-{ix}")),
                    option.clone(),
                    cx.listener(move |this, event: &gpui::ClickEvent, _, _| {
                        this.answer_card(conversation, &question, &answer, event.click_count());
                    }),
                )
            });
            column = column.child(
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
                    .child(div().flex().gap_2().children(options)),
            );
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
                    .child(div().flex_1().child(warning))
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
        let suggestion = (!running && self.rewind.is_none())
            .then(|| s.suggestions.first().cloned())
            .flatten();
        self.show_suggestion(suggestion.as_deref(), s.question.is_some(), window, cx);
        // Tab: the first `/` command while the list shows, else the
        // suggestion in an empty box, else a tab. Shift+Tab: back to the
        // answer sheet's last answer while it shows (CONV-23).
        let input_box = Self::paste_aware(div(), &self.composer, cx)
            .capture_action(cx.listener(move |this, _: &IndentInline, window, cx| {
                let composer = this.composer.clone();
                if this.complete_slash(&composer, project, window, cx) {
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
                ghost,
                [agent, backend, model, effort, permission],
                end,
            ))
            .into_any_element()
    }

    /// Answers the question card with `answer`. Only a single click does:
    /// a double-click's second would answer the next card, drawn in the
    /// same place (CONV-9).
    pub(crate) fn answer_card(
        &self,
        conversation: ConversationId,
        question: &str,
        answer: &str,
        clicks: usize,
    ) {
        if clicks > 1 {
            return;
        }
        self.core.send(Intent::Answer {
            conversation,
            question: question.to_owned(),
            answer: answer.to_owned(),
        });
    }

    /// Sends the composer's text to the shown conversation (CONV-1).
    pub(crate) fn send_composer(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // While the agent answers, the core keeps it until the end (CONV-19).
        let Some(conversation) = self.current_conversation() else {
            return;
        };
        let content = self.composer.read(cx).content();
        let text = crate::message_input::message(&content, &self.put.pasted);
        if text.is_empty() {
            return;
        }
        let images = crate::attach::images_in(&content, &self.put.images);
        let confirm = !images.is_empty();
        // One send waits for confirmation at a time; others go out at once.
        if confirm && self.pending.is_some() {
            return;
        }
        let queued = self.queued_edit.remove(&conversation);
        let rewind = if queued.is_none() {
            self.rewind.take_if(|(id, _)| *id == conversation)
        } else {
            None
        };
        let intent = if let Some(edit) = &queued {
            Intent::Requeue {
                conversation,
                at: edit.at,
                text,
                images,
            }
        } else if let Some((_, entry)) = rewind {
            Intent::Rewind {
                conversation,
                entry,
                text,
                images,
            }
        } else {
            Intent::Send {
                conversation,
                text,
                images,
            }
        };
        self.core.send(intent);
        if confirm {
            self.pending = Some(crate::drafts::Pending::Message {
                conversation,
                content,
                rewind,
                queued,
            });
        } else {
            self.finish_send(queued, window, cx);
        }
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
