//! What a conversation is called, the same for the user and the agents
//! (FLOW-2): its agent file's name, else a short word of its own.

use leon_domain::{ConversationId, FlowId};

use crate::state::{ConversationState, State};

/// The names of conversations started without an agent file (the CLI's
/// own agent): one word each, all different, picked by the conversation's
/// id so a name never changes and needs nothing saved.
const NAMES: [&str; 60] = [
    "Pickle",
    "Noodle",
    "Biscuit",
    "Waffle",
    "Muffin",
    "Pretzel",
    "Dumpling",
    "Nugget",
    "Pancake",
    "Crumpet",
    "Turnip",
    "Radish",
    "Parsnip",
    "Sprout",
    "Pebble",
    "Button",
    "Bobbin",
    "Doodle",
    "Sprocket",
    "Wombat",
    "Otter",
    "Badger",
    "Puffin",
    "Narwhal",
    "Walrus",
    "Llama",
    "Hamster",
    "Gecko",
    "Platypus",
    "Penguin",
    "Ferret",
    "Marmot",
    "Quokka",
    "Axolotl",
    "Lemur",
    "Tapir",
    "Mongoose",
    "Kiwi",
    "Mango",
    "Coconut",
    "Nutmeg",
    "Pepper",
    "Ginger",
    "Paprika",
    "Truffle",
    "Toffee",
    "Fudge",
    "Marzipan",
    "Jellybean",
    "Gumdrop",
    "Zigzag",
    "Bumble",
    "Wobble",
    "Tumble",
    "Comet",
    "Pogo",
    "Kazoo",
    "Banjo",
    "Tuba",
    "Teapot",
];

/// A conversation's name before numbering: its agent file's, else the word
/// of [`NAMES`] its id picks.
fn label(s: &ConversationState) -> &str {
    let c = &s.conversation;
    c.settings.agent.as_deref().unwrap_or_else(|| {
        NAMES[usize::try_from(c.id.0.unsigned_abs()).map_or(0, |n| n % NAMES.len())]
    })
}

impl State {
    /// A conversation's name, the same for the user and the agents: its
    /// agent (else its word); the later ones of that name in its flow are
    /// numbered in start order: "coder", "coder 2"; "Pickle", "Pickle 2".
    pub(crate) fn conversation_name(&self, id: ConversationId) -> String {
        let Some(s) = self.conversations.get(&id) else {
            return format!("conversation {}", id.0);
        };
        let name = label(s);
        let ix = self
            .conversations
            .values()
            .filter(|o| {
                o.conversation.flow == s.conversation.flow && label(o).eq_ignore_ascii_case(name)
            })
            .position(|o| o.conversation.id == id)
            .unwrap_or(0);
        match ix {
            0 => name.to_owned(),
            _ => format!("{name} {}", ix + 1),
        }
    }

    /// The conversation of flow `flow` that `to` names: its name as the user
    /// sees it ("coder 2", any case), its id, or "conversation <id>".
    pub(crate) fn find_conversation(&self, flow: FlowId, to: &str) -> Option<ConversationId> {
        let to = to.trim();
        let id = to
            .strip_prefix("conversation ")
            .unwrap_or(to)
            .trim()
            .parse::<i64>()
            .ok()
            .map(ConversationId);
        self.conversations_of(flow)
            .into_iter()
            .find(|c| Some(*c) == id || self.conversation_name(*c).eq_ignore_ascii_case(to))
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use leon_domain::{BackendKind, Conversation, ConversationId, ConversationSettings, FlowId};

    use super::NAMES;
    use crate::state::{ConversationState, State};

    /// Conversations `(id, flow, agent)`, started in id order.
    fn state(conversations: &[(i64, i64, Option<&str>)]) -> State {
        let mut state = State::default();
        for &(id, flow, agent) in conversations {
            let conversation = Conversation {
                id: ConversationId(id),
                flow: FlowId(flow),
                started_by: None,
                continues: None,
                settings: ConversationSettings {
                    backend: BackendKind::ClaudeCode,
                    agent: agent.map(Into::into),
                    model: None,
                    effort: None,
                    permission: "auto".into(),
                },
                working_dir: PathBuf::new(),
                cli_session: None,
                unread: false,
                folder: None,
                tab_closed: false,
                failed: false,
                stopped: false,
            };
            state
                .conversations
                .insert(ConversationId(id), ConversationState::new(conversation));
        }
        state
    }

    #[test]
    fn the_names_are_distinct_single_words() {
        for (ix, name) in NAMES.iter().enumerate() {
            assert!(name.chars().all(|c| c.is_ascii_alphabetic()), "{name}");
            assert!(!NAMES[..ix].contains(name), "{name} twice");
        }
    }

    #[test]
    fn a_conversation_is_called_by_its_agent_else_by_a_word_its_id_picks() {
        // 1 and 61 pick the same word in flow 1; 121 picks it in flow 2.
        let s = state(&[
            (1, 1, None),
            (2, 1, Some("coder")),
            (3, 1, Some("coder")),
            (4, 1, Some("planner")),
            (61, 1, None),
            (62, 2, None),
            (121, 2, None),
        ]);
        let cases = [
            (1, "Noodle"),
            (61, "Noodle 2"),
            (2, "coder"),
            (3, "coder 2"),
            (4, "planner"),
            (62, "Biscuit"),
            (121, "Noodle"),
            (999, "conversation 999"),
        ];
        for (id, name) in cases {
            assert_eq!(s.conversation_name(ConversationId(id)), name, "{id}");
        }
    }

    #[test]
    fn a_conversation_is_found_by_its_name_in_any_case_or_its_id() {
        let s = state(&[
            (1, 1, None),
            (2, 1, Some("coder")),
            (61, 1, None),
            (62, 2, None),
        ]);
        let cases = [
            (1, "noodle 2", Some(61)),
            (1, " NOODLE ", Some(1)),
            (1, "Noodle 1", None),
            (1, "Coder", Some(2)),
            (1, "conversation 2", Some(2)),
            (2, "biscuit", Some(62)),
            (2, "Noodle 2", None),
        ];
        for (flow, to, found) in cases {
            assert_eq!(
                s.find_conversation(FlowId(flow), to),
                found.map(ConversationId),
                "{to}"
            );
        }
    }
}
