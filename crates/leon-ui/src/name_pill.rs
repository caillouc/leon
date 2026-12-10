//! A conversation's name where another one shows it (FLOW-2): in a
//! transcript, a notice, a "Waiting for" line; a pill in its agent's
//! colour, with its CLI, model and effort on hover.

use std::collections::HashMap;

use gpui::{
    AnyElement, Context, Div, ElementId, IntoElement, Render, Rgba, Window, div, prelude::*,
};
use leon_domain::ConversationId;

use crate::theme;
use crate::workspace::Workspace;

/// How a transcript shows a conversation of its flow.
#[derive(Debug)]
pub(crate) struct Speaker {
    pub name: String,
    pub color: Rgba,
    /// Shown on hover, each with what it is: CLI, model, effort; a value
    /// not known yet is left out.
    pub about: Vec<(&'static str, String)>,
}

impl Workspace {
    /// The conversations of `conversation`'s flow, as its transcript shows
    /// them.
    pub(crate) fn speakers(
        &self,
        conversation: ConversationId,
    ) -> HashMap<ConversationId, Speaker> {
        let Some(flow) = self
            .snapshot
            .conversations
            .get(&conversation)
            .and_then(|c| self.snapshot.flow(c.conversation.flow))
        else {
            return HashMap::new();
        };
        let conversations = self.snapshot.conversations_of(flow);
        conversations
            .iter()
            .map(|c| {
                let settings = &c.conversation.settings;
                let (model, effort) = self.model_and_effort(settings);
                let about = [
                    ("CLI", settings.backend.display_name().to_owned()),
                    ("Model", model),
                    ("Effort", effort),
                ]
                .into_iter()
                .filter(|(_, value)| !value.is_empty())
                .collect();
                let speaker = Speaker {
                    name: c.name.clone(),
                    color: crate::agent_color::agent_color(&conversations, c),
                    about,
                };
                (c.conversation.id, speaker)
            })
            .collect()
    }
}

/// A piece of a line that names conversations.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Part {
    /// Words, their spaces included.
    Words(&'static str),
    /// A conversation, drawn as its name pill.
    Name(ConversationId),
}

/// `parts` on one line, wrapping between them, each name its pill; their
/// element ids start with `id`.
pub(crate) fn said(id: &str, parts: &[Part], speakers: &HashMap<ConversationId, Speaker>) -> Div {
    div()
        .flex()
        .flex_wrap()
        .items_center()
        .children(parts.iter().enumerate().map(|(k, part)| {
            match part {
                Part::Words(words) => div().child(*words).into_any_element(),
                Part::Name(c) => match speakers.get(c) {
                    Some(speaker) => {
                        name_pill(ElementId::Name(format!("{id}-{k}").into()), speaker)
                    }
                    None => {
                        crate::widgets::pill(format!("conversation {}", c.0), theme::fg_muted(), 1.)
                            .into_any_element()
                    }
                },
            }
        }))
}

/// "Stopped by you", and who still works for the conversation (CONV-6,
/// FLOW-1): "Stopped by you. Pickle and coder are still working: their
/// answers will wait."
pub(crate) fn stopped_note(working: &[ConversationId]) -> Vec<Part> {
    let Some((last, rest)) = working.split_last() else {
        return vec![Part::Words("Stopped by you")];
    };
    let mut parts = vec![Part::Words("Stopped by you. ")];
    for (k, c) in rest.iter().enumerate() {
        let next = if k + 1 < rest.len() { ", " } else { " and " };
        parts.extend([Part::Name(*c), Part::Words(next)]);
    }
    parts.extend([
        Part::Name(*last),
        Part::Words(if rest.is_empty() {
            " is still working: its answer will wait."
        } else {
            " are still working: their answers will wait."
        }),
    ]);
    parts
}

/// `speaker`'s name as a pill, what runs it shown on hover.
pub(crate) fn name_pill(id: ElementId, speaker: &Speaker) -> AnyElement {
    let about = speaker.about.clone();
    crate::widgets::pill(speaker.name.clone(), speaker.color, 1.)
        .id(id)
        .tooltip(move |_, cx| cx.new(|_| About(about.clone())).into())
        .into_any_element()
}

/// The card shown on hover: one line per value, what it is muted.
struct About(Vec<(&'static str, String)>);

impl Render for About {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            // Drawn outside the window's root: its text size is set here.
            .text_size(theme::rem(12.))
            .px_3()
            .py_2()
            .rounded_lg()
            .border_1()
            .border_color(theme::border_strong())
            .bg(theme::overlay())
            .shadow_lg()
            .flex()
            .flex_col()
            .gap_1()
            .children(self.0.iter().map(|(what, value)| {
                div()
                    .flex()
                    .gap_3()
                    .child(
                        div()
                            .w(theme::rem(44.))
                            .text_color(theme::fg_muted())
                            .child(*what),
                    )
                    .child(div().text_color(theme::fg()).child(value.clone()))
            }))
    }
}

#[cfg(test)]
mod tests {
    use leon_domain::ConversationId;

    use super::Part::{Name, Words};
    use super::stopped_note;

    #[test]
    fn a_stop_names_who_still_works_as_pills() {
        let (a, b, c) = (ConversationId(1), ConversationId(2), ConversationId(3));
        let still = " is still working: its answer will wait.";
        let still_all = " are still working: their answers will wait.";
        let cases = [
            (vec![], vec![Words("Stopped by you")]),
            (
                vec![a],
                vec![Words("Stopped by you. "), Name(a), Words(still)],
            ),
            (
                vec![a, b],
                vec![
                    Words("Stopped by you. "),
                    Name(a),
                    Words(" and "),
                    Name(b),
                    Words(still_all),
                ],
            ),
            (
                vec![a, b, c],
                vec![
                    Words("Stopped by you. "),
                    Name(a),
                    Words(", "),
                    Name(b),
                    Words(" and "),
                    Name(c),
                    Words(still_all),
                ],
            ),
        ];
        for (working, parts) in cases {
            assert_eq!(stopped_note(&working), parts, "{working:?}");
        }
    }
}

#[cfg(all(test, feature = "preview"))]
mod workspace_tests {
    use std::sync::Arc;

    use gpui::TestAppContext;
    use leon_core::ports::{BackendOptions, ModelOption};
    use leon_domain::{BackendKind, ConversationId};

    use crate::test_data::conversation;
    use crate::workspace_tests::{one_flow, workspace};

    /// Conversation 3 (Codex, its defaults) waits for conversation 4
    /// (Claude Code, its own model and effort): both names, in its
    /// transcript, its notices and its "Waiting for" line, show what runs
    /// them on hover.
    #[gpui::test]
    fn a_name_shows_its_cli_model_and_effort_on_hover(cx: &mut TestAppContext) {
        let mut snapshot = one_flow();
        Arc::make_mut(&mut snapshot.options).insert(
            BackendKind::Codex,
            BackendOptions {
                models: vec![ModelOption {
                    id: "gpt-6-codex".into(),
                    label: "GPT-6 Codex".into(),
                    aliases: Vec::new(),
                    efforts: vec!["high".into()],
                }],
                default_effort: Some("high".into()),
                ..BackendOptions::default()
            },
        );
        let mut other = conversation(4, Some(3));
        other.name = "Pickle".into();
        let settings = &mut other.conversation.settings;
        settings.backend = BackendKind::ClaudeCode;
        settings.model = Some("claude-opus-5".into());
        settings.effort = Some("max".into());
        let conversations = Arc::make_mut(&mut snapshot.conversations);
        conversations.insert(ConversationId(4), other);
        if let Some(me) = conversations.get_mut(&ConversationId(3)) {
            me.waiting_for = vec![ConversationId(4)];
        }
        Arc::make_mut(&mut snapshot.flows)[0]
            .conversations
            .push(ConversationId(4));
        let (view, _, cx) = workspace(cx, snapshot);
        view.update(cx, |w, _| {
            let speakers = w.speakers(ConversationId(3));
            let about = |id| {
                let speaker = &speakers[&ConversationId(id)];
                (speaker.name.as_str(), speaker.about.clone())
            };
            let strings = |values: [(&'static str, &str); 3]| {
                values
                    .map(|(what, value)| (what, value.to_owned()))
                    .to_vec()
            };
            assert_eq!(
                about(3),
                (
                    "conversation 3",
                    strings([
                        ("CLI", "Codex"),
                        ("Model", "GPT-6 Codex"),
                        ("Effort", "high")
                    ])
                )
            );
            assert_eq!(
                about(4),
                (
                    "Pickle",
                    strings([
                        ("CLI", "Claude Code"),
                        ("Model", "claude-opus-5"),
                        ("Effort", "max"),
                    ])
                )
            );
            // The "Waiting for" line names those its conversation waits for.
            let me = &w.snapshot.conversations[&ConversationId(3)];
            let waited: Vec<ConversationId> = w.waited(me).map(|o| o.conversation.id).collect();
            assert!(waited.iter().all(|id| speakers.contains_key(id)));
            assert_eq!(waited, [ConversationId(4)]);
            // A conversation the snapshot does not hold has no flow to show.
            assert!(w.speakers(ConversationId(9)).is_empty());
        });
    }
}
