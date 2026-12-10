//! What the user was writing, kept per conversation (CONV-1): the message
//! box is one for every conversation, so on leaving one its text, and the
//! long pastes (CONV-12) and images (CONV-18) it refers to, are put aside,
//! and given back when it is shown again; another conversation gets its
//! own, or an empty box.

use std::collections::HashMap;

use gpui::{Context, Window};
use gpui_component::input::InputContent;
use leon_domain::{ConversationId, FlowId, GhRef};

use crate::attach::Put;
use crate::queued::QueuedEdit;
use crate::workspace::{Screen, Tab, Workspace};

/// The input stays editable until the core has saved it. Comparing the
/// original content protects anything typed while the write was in flight.
pub(crate) enum Pending {
    /// The flow a conversation is added to (else a new flow), the issue
    /// linked, the text sent.
    Form(Option<FlowId>, Option<GhRef>, InputContent),
    /// A message; the edit it sends goes with it, so that once saved it is
    /// not sent again, whatever is shown or typed meanwhile.
    Message {
        conversation: ConversationId,
        content: InputContent,
        rewind: Option<(ConversationId, usize)>,
        queued: Option<QueuedEdit>,
    },
    /// A flow Leon started for the user (a baseline, PW-7): it opens.
    Flow,
}

/// A message being written: its text with its tokens (an image's, a long
/// paste's), and what they stand for. The tokens are kept, not only the
/// text: an "[Image #1]" without its token would send no image.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Draft {
    pub content: InputContent,
    pub put: Put,
}

impl Default for Draft {
    fn default() -> Self {
        Self {
            content: InputContent::new(""),
            put: Put::default(),
        }
    }
}

/// The drafts put aside, by conversation. `None` is the forms starting a
/// flow or a conversation: their text stays in their own box, only their
/// pastes and images are kept here.
#[derive(Debug, Default)]
pub(crate) struct Drafts(HashMap<Option<ConversationId>, Draft>);

impl Drafts {
    pub(crate) fn prune(&mut self, snapshot: &leon_core::Snapshot) {
        self.0
            .retain(|id, _| id.is_none_or(|id| snapshot.conversations.contains_key(&id)));
    }

    /// Puts aside `leaving`, the draft of `from` (forgotten when empty), and
    /// gives back the one of `to` (empty if none).
    fn switch(
        &mut self,
        from: Option<ConversationId>,
        leaving: Draft,
        to: Option<ConversationId>,
    ) -> Draft {
        if leaving.content.text().trim().is_empty() && leaving.put.is_empty() {
            self.0.remove(&from);
        } else {
            self.0.insert(from, leaving);
        }
        self.0.remove(&to).unwrap_or_default()
    }
}

impl Workspace {
    pub(crate) fn submission_finished(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(pending) = self.pending.take() else {
            return;
        };
        let added = self.snapshot.submission.1;
        match pending {
            Pending::Form(target, issue, content) => {
                if let Some(id) = added {
                    self.form_saved(id, target, issue.as_ref(), &content, window, cx);
                }
            }
            Pending::Message {
                conversation,
                content,
                queued,
                ..
            } if added == Some(conversation) => {
                if self.current_conversation() == Some(conversation) {
                    if self.composer.read(cx).content() == content {
                        self.finish_send(queued, window, cx);
                    }
                } else if let Some(draft) = self.drafts.0.get_mut(&Some(conversation))
                    && draft.content == content
                {
                    *draft = queued.map_or_default(|edit| edit.aside);
                }
            }
            // Not saved: sent again, it is the same edit.
            Pending::Message {
                conversation,
                rewind,
                queued,
                ..
            } => {
                self.rewind = self.rewind.or(rewind);
                if let Some(edit) = queued {
                    self.queued_edit.entry(conversation).or_insert(edit);
                }
            }
            Pending::Flow => {
                if let Some(added) = added.and_then(|id| self.snapshot.conversations.get(&id)) {
                    self.select(added.conversation.flow, cx);
                }
            }
        }
    }

    /// The flow or conversation started from the form is saved as `id`: it
    /// opens, and the form is emptied unless written in meanwhile.
    fn form_saved(
        &mut self,
        id: ConversationId,
        target: Option<FlowId>,
        issue: Option<&GhRef>,
        content: &InputContent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(added) = self.snapshot.conversations.get(&id) else {
            return;
        };
        let flow = added.conversation.flow;
        if self.form.issue.as_ref() == issue {
            self.form.issue = None;
        }
        if self.form_text.read(cx).content() == *content {
            self.form_text
                .update(cx, |state, cx| state.set_value("", window, cx));
            self.form.changed = false;
            if self.current_conversation().is_none() {
                self.put = Put::default();
            } else {
                self.drafts.0.remove(&None);
            }
        }
        match target {
            None if self.screen == Screen::NewFlow => self.select(flow, cx),
            Some(parent) if flow == parent && self.tabs.get(&flow) == Some(&Tab::New) => {
                self.tabs.insert(flow, Tab::Conversation(id));
            }
            _ => {}
        }
    }

    /// The conversation shown changed from `from` to `to`: the message box,
    /// its pastes and images become `to`'s draft.
    pub(crate) fn switch_draft(
        &mut self,
        from: Option<ConversationId>,
        to: Option<ConversationId>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let leaving = Draft {
            // The message box is a conversation's; a form keeps its own.
            content: from.map_or_else(
                || InputContent::new(""),
                |_| self.composer.read(cx).content(),
            ),
            put: std::mem::take(&mut self.put),
        };
        let coming = self.drafts.switch(from, leaving, to);
        self.drafts.prune(&self.snapshot);
        self.prune_sheets();
        self.put = coming.put;
        self.composer
            .update(cx, |state, cx| state.set_value(coming.content, window, cx));
    }
}

#[cfg(test)]
mod tests {
    use gpui_component::input::InputContent;
    use leon_core::ports::Image;
    use leon_domain::ConversationId;

    use super::{Draft, Drafts};
    use crate::attach::Put;

    fn draft(text: &str, pasted: &[&str]) -> Draft {
        Draft {
            content: InputContent::new(text.to_owned()),
            put: Put {
                pasted: pasted.iter().map(|p| (*p).to_owned()).collect(),
                images: Vec::new(),
            },
        }
    }

    #[test]
    fn each_conversation_gets_back_what_was_written_in_it() {
        let (a, b) = (Some(ConversationId(1)), Some(ConversationId(2)));
        let mut drafts = Drafts::default();
        // Written in a, then b shown: b's box is empty.
        assert_eq!(drafts.switch(a, draft("Fix the", &[]), b), Draft::default());
        // Written in b too, then back to a: a's text, not b's.
        assert_eq!(
            drafts.switch(b, draft("[Pasted #1]", &["log"]), a),
            draft("Fix the", &[])
        );
        // Sent in a (an empty box), then b: b's, with its paste.
        assert_eq!(
            drafts.switch(a, Draft::default(), b),
            draft("[Pasted #1]", &["log"])
        );
        // a's empty draft was forgotten.
        assert_eq!(drafts.switch(b, Draft::default(), a), Draft::default());
        // An image alone keeps a draft, its token with it: back, it is
        // still an image, not the text "[Image #1]".
        let image = Image::File("/shot.png".into());
        let (content, images) = crate::attach::restore("[Image #1]", std::slice::from_ref(&image));
        let shot = Draft {
            content,
            put: Put {
                pasted: Vec::new(),
                images,
            },
        };
        assert_eq!(drafts.switch(a, shot.clone(), b), Draft::default());
        let back = drafts.switch(b, Draft::default(), a);
        assert_eq!(back, shot);
        assert_eq!(
            crate::attach::images_in(&back.content, &back.put.images),
            [image]
        );
        // A form's pastes come back to the form.
        assert_eq!(
            drafts.switch(None, draft("", &["diff"]), a),
            Draft::default()
        );
        assert_eq!(
            drafts.switch(a, Draft::default(), None),
            draft("", &["diff"])
        );
    }

    #[cfg(feature = "preview")]
    #[gpui::test]
    fn failed_attachment_submission_keeps_tokens_for_retry(cx: &mut gpui::TestAppContext) {
        use crate::workspace_tests::{one_flow, workspace};
        let (view, mut core, cx) = workspace(cx, one_flow());
        let id = ConversationId(3);
        let (content, images) =
            crate::attach::restore("Look [Image #1]", &[Image::File("image.png".into())]);
        cx.update(|window, cx| {
            view.update(cx, |w, cx| {
                w.select(leon_domain::FlowId(1), cx);
                w.composer
                    .update(cx, |input, cx| input.set_value(content.clone(), window, cx));
                w.put.images.clone_from(&images);
                w.send_composer(window, cx);
                assert!(w.pending.is_some());
                w.send_composer(window, cx);
                assert!(matches!(
                    core.intents.try_recv().map(|(_, intent)| intent),
                    Ok(leon_core::Intent::View(_))
                ));
                assert!(matches!(
                    core.intents.try_recv().map(|(_, intent)| intent),
                    Ok(leon_core::Intent::Send { .. })
                ));
                assert!(core.intents.try_recv().is_err());
            });
        });
        let mut snapshot = one_flow();
        snapshot.submission = (1, None);
        core.publish.send(snapshot.clone().into()).unwrap();
        cx.run_until_parked();
        cx.update(|window, cx| {
            view.update(cx, |w, cx| {
                assert_eq!(w.composer.read(cx).content(), content);
                assert_eq!(w.put.images, images);
                w.send_composer(window, cx);
            });
        });
        snapshot.submission = (2, Some(id));
        core.publish.send(snapshot.into()).unwrap();
        cx.run_until_parked();
        view.update(cx, |w, cx| {
            assert!(w.composer.read(cx).content().text().is_empty());
            assert!(w.put.is_empty());
        });
    }

    /// An edit of message 4 of conversation 3, with an image, sent.
    #[cfg(feature = "preview")]
    fn send_an_image_edit(
        w: &mut crate::workspace::Workspace,
        window: &mut gpui::Window,
        cx: &mut gpui::Context<crate::workspace::Workspace>,
    ) {
        let (content, images) =
            crate::attach::restore("Look [Image #1]", &[Image::File("image.png".into())]);
        w.select(leon_domain::FlowId(1), cx);
        w.start_edit(ConversationId(3), 4, "original", window, cx);
        w.composer
            .update(cx, |input, cx| input.set_value(content, window, cx));
        w.put.images = images;
        w.send_composer(window, cx);
    }

    #[cfg(feature = "preview")]
    fn sent(core: &mut leon_core::Detached) -> Vec<leon_core::Intent> {
        std::iter::from_fn(|| core.intents.try_recv().ok().map(|(_, intent)| intent))
            .filter(|i| !matches!(i, leon_core::Intent::View(_)))
            .collect()
    }

    #[cfg(feature = "preview")]
    #[gpui::test]
    fn an_image_edit_confirmed_elsewhere_is_not_sent_again(cx: &mut gpui::TestAppContext) {
        use leon_core::Intent;

        use crate::message_input::write_in;
        use crate::workspace::{Screen, text_of};
        use crate::workspace_tests::{one_flow, workspace};

        let (view, mut core, cx) = workspace(cx, one_flow());
        let id = ConversationId(3);
        cx.update(|window, cx| {
            view.update(cx, |w, cx| {
                send_an_image_edit(w, window, cx);
                // Another screen is shown before the core confirms.
                w.screen = Screen::Nothing;
                w.switch_draft(Some(id), None, window, cx);
            });
        });
        let mut snapshot = one_flow();
        snapshot.submission = (1, Some(id));
        core.publish.send(snapshot.into()).unwrap();
        cx.run_until_parked();
        cx.update(|window, cx| {
            view.update(cx, |w, cx| {
                w.select(leon_domain::FlowId(1), cx);
                w.switch_draft(None, Some(id), window, cx);
                assert_eq!(text_of(&w.composer, cx), "");
                assert!(w.put.is_empty());
                write_in(&w.composer, "next".into(), window, cx);
                w.send_composer(window, cx);
            });
        });
        let sent = sent(&mut core);
        assert!(
            matches!(
                sent.as_slice(),
                [Intent::Rewind { entry: 4, .. }, Intent::Send { text, .. }] if text == "next"
            ),
            "{sent:?}"
        );
    }

    #[cfg(feature = "preview")]
    #[gpui::test]
    fn an_image_edit_is_kept_on_failure_and_text_typed_meanwhile_too(
        cx: &mut gpui::TestAppContext,
    ) {
        use leon_core::Intent;

        use crate::message_input::write_in;
        use crate::workspace::text_of;
        use crate::workspace_tests::{one_flow, workspace};

        let (view, mut core, cx) = workspace(cx, one_flow());
        cx.update(|window, cx| view.update(cx, |w, cx| send_an_image_edit(w, window, cx)));
        let mut snapshot = one_flow();
        snapshot.submission = (1, None);
        core.publish.send(snapshot.clone().into()).unwrap();
        cx.run_until_parked();
        cx.update(|window, cx| {
            view.update(cx, |w, cx| {
                // Failed: sent again, it is still the edit.
                w.send_composer(window, cx);
                // A message without an image does not wait for it.
                write_in(&w.composer, "plain".into(), window, cx);
                w.send_composer(window, cx);
                write_in(&w.composer, "more".into(), window, cx);
            });
        });
        snapshot.submission = (2, Some(ConversationId(3)));
        core.publish.send(snapshot.into()).unwrap();
        cx.run_until_parked();
        cx.update(|window, cx| {
            view.update(cx, |w, cx| {
                assert_eq!(text_of(&w.composer, cx), "more");
                w.send_composer(window, cx);
            });
        });
        let sent = sent(&mut core);
        assert!(
            matches!(
                sent.as_slice(),
                [
                    Intent::Rewind { entry: 4, .. },
                    Intent::Rewind { entry: 4, .. },
                    Intent::Send { text: plain, .. },
                    Intent::Send { text: more, .. },
                ] if plain == "plain" && more == "more"
            ),
            "{sent:?}"
        );
    }
}
