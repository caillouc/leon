//! The user's messages waiting for the answer to end (CONV-19): a line each
//! above the message box, with Edit and Remove. Edited, a message takes the
//! box alone — what was written there is put aside — and, sent again, goes
//! back to its place among the others, what was written coming back.

use gpui::{Context, Div, Focusable, SharedString, Window, div, prelude::*};
use gpui_component::input::InputContent;
use leon_core::{ConversationView, Intent};
use leon_domain::ConversationId;

use crate::drafts::Draft;
use crate::theme;
use crate::workspace::Workspace;

/// A queued message being edited in the message box.
pub(crate) struct QueuedEdit {
    pub(crate) conversation: ConversationId,
    /// Its place among the waiting messages.
    pub(crate) at: usize,
    /// What the box held before, its pastes and images: back once sent.
    pub(crate) aside: Draft,
}

impl Workspace {
    /// A line per message of `s` waiting for the answer to end: "Queued",
    /// its first line, "Edit" (none while one is edited) and "Remove".
    pub(crate) fn queued_lines(&self, s: &ConversationView, cx: &mut Context<Self>) -> Vec<Div> {
        let conversation = s.conversation.id;
        let editing = self
            .queued_edit
            .as_ref()
            .is_some_and(|e| e.conversation == conversation);
        s.queued
            .iter()
            .enumerate()
            .map(|(ix, (text, _))| {
                let first = text.lines().next().unwrap_or_default().to_owned();
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .text_size(crate::theme::rem(12.))
                    .text_color(theme::fg_muted())
                    .child(
                        div()
                            .flex_none()
                            .text_color(theme::accent())
                            .child("Queued"),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_ellipsis()
                            .child(first),
                    )
                    .when(!editing, |d| {
                        d.child(crate::widgets::text_action(
                            SharedString::from(format!("edit-queued-{ix}")),
                            "Edit",
                            cx.listener(move |this, _, window, cx| {
                                this.edit_queued(conversation, ix, window, cx);
                            }),
                        ))
                    })
                    .child(crate::widgets::text_action(
                        SharedString::from(format!("unqueue-{ix}")),
                        "Remove",
                        cx.listener(move |this, _, _, _| {
                            this.core.send(Intent::Unqueue(conversation, ix));
                        }),
                    ))
            })
            .collect()
    }

    /// Queued message `ix` alone in the message box, to change it; what
    /// the box held is put aside. It leaves the queue until sent again.
    fn edit_queued(
        &mut self,
        conversation: ConversationId,
        ix: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some((text, images)) = self
            .snapshot
            .conversations
            .get(&conversation)
            .and_then(|s| s.queued.get(ix))
            .cloned()
        else {
            return;
        };
        let aside = Draft {
            content: self.composer.read(cx).content(),
            put: std::mem::take(&mut self.put),
        };
        let (content, put) = crate::attach::restore(&text, &images);
        self.put.images = put;
        self.set_composer(content, window, cx);
        self.composer.focus_handle(cx).focus(window, cx);
        self.queued_edit = Some(QueuedEdit {
            conversation,
            at: ix,
            aside,
        });
        self.core.send(Intent::Unqueue(conversation, ix));
    }

    /// A message sent: the box holds again what was put aside to edit a
    /// queued message (`queued`), else nothing.
    pub(crate) fn finish_send(
        &mut self,
        queued: Option<QueuedEdit>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Draft { content, put } = queued.map_or_default(|edit| edit.aside);
        self.put = put;
        self.set_composer(content, window, cx);
    }

    /// The message box holds `content`, the caret at its end.
    fn set_composer(&mut self, content: InputContent, window: &mut Window, cx: &mut Context<Self>) {
        let end = content.text().len();
        self.composer.update(cx, |state, cx| {
            state.set_value(content, window, cx);
            state.set_selected_range(end..end, cx);
        });
    }
}

#[cfg(all(test, feature = "preview"))]
mod tests {
    use gpui::TestAppContext;
    use leon_core::Intent;
    use leon_domain::ConversationId;

    use crate::message_input::write_in;
    use crate::workspace::text_of;
    use crate::workspace_tests::{one_flow, workspace};

    #[gpui::test]
    fn editing_a_queued_message_requeues_it_and_restores_the_draft(cx: &mut TestAppContext) {
        let conversation = ConversationId(3);
        let mut snapshot = one_flow();
        let agent = std::sync::Arc::make_mut(&mut snapshot.conversations)
            .get_mut(&conversation)
            .expect("one_flow has the conversation");
        agent.queued = vec![
            ("first".into(), vec![]),
            ("second\ncontinued".into(), vec![]),
            ("third".into(), vec![]),
        ];
        let (view, mut core, cx) = workspace(cx, snapshot);

        cx.update(|window, cx| {
            view.update(cx, |w, cx| {
                w.select(leon_domain::FlowId(1), cx);
                assert_eq!(
                    core.intents.try_recv().unwrap(),
                    Intent::View(Some(leon_domain::FlowId(1)))
                );
                write_in(&w.composer, "draft".into(), window, cx);
                w.edit_queued(conversation, 1, window, cx);
                assert_eq!(text_of(&w.composer, cx), "second\ncontinued");
                assert_eq!(
                    core.intents.try_recv().unwrap(),
                    Intent::Unqueue(conversation, 1)
                );

                write_in(&w.composer, "second, edited".into(), window, cx);
                w.send_composer(window, cx);
                assert_eq!(
                    core.intents.try_recv().unwrap(),
                    Intent::Requeue {
                        conversation,
                        at: 1,
                        text: "second, edited".into(),
                        images: vec![],
                    }
                );
                assert_eq!(text_of(&w.composer, cx), "draft");
                assert!(w.queued_edit.is_none());
            });
        });
    }

    #[gpui::test]
    fn a_queued_edit_confirmed_elsewhere_gives_back_the_draft(cx: &mut TestAppContext) {
        let conversation = ConversationId(3);
        let mut snapshot = one_flow();
        std::sync::Arc::make_mut(&mut snapshot.conversations)
            .get_mut(&conversation)
            .expect("one_flow has the conversation")
            .queued = vec![("first".into(), vec![])];
        let (view, mut core, cx) = workspace(cx, snapshot.clone());
        let (content, images) = crate::attach::restore(
            "first [Image #1]",
            &[leon_core::ports::Image::File("image.png".into())],
        );
        cx.update(|window, cx| {
            view.update(cx, |w, cx| {
                w.select(leon_domain::FlowId(1), cx);
                write_in(&w.composer, "draft".into(), window, cx);
                w.edit_queued(conversation, 0, window, cx);
                w.set_composer(content, window, cx);
                w.put.images = images;
                w.send_composer(window, cx);
                w.screen = crate::workspace::Screen::Nothing;
                w.switch_draft(Some(conversation), None, window, cx);
            });
        });
        snapshot.submission = (1, Some(conversation));
        core.publish.send(snapshot.into()).unwrap();
        cx.run_until_parked();
        cx.update(|window, cx| {
            view.update(cx, |w, cx| {
                w.select(leon_domain::FlowId(1), cx);
                w.switch_draft(None, Some(conversation), window, cx);
                assert_eq!(text_of(&w.composer, cx), "draft");
                assert!(w.queued_edit.is_none());
            });
        });
        assert!(
            std::iter::from_fn(|| core.intents.try_recv().ok())
                .any(|i| matches!(i, Intent::Requeue { at: 0, .. }))
        );
    }
}
