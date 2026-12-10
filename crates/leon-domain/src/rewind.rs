//! Going back to one of the user's messages (CONV-7, CONV-8): what it
//! keeps and what it drops, said the same before (the warning over the
//! message box) and after (the note in the conversation).

use crate::{Entry, TimedEntry};

/// What sending the edited message does to the agent's CLI session.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rewind {
    /// The user's last message, in a session the CLI can resume: the same
    /// session goes on, told the new text replaces the old (CONV-8). The
    /// agent still remembers everything, the dropped part included.
    KeepsSession,
    /// An earlier message, or no session to resume: a new session starts,
    /// given only a text summary of what came before (CONV-7).
    NewSession,
}

/// Put before the new text when the session goes on.
pub const REPLACES: &str = "This replaces my previous message, which you can disregard:";

impl Rewind {
    /// Going back to user message `entry` of `entries`; `session`: the
    /// conversation has a CLI session to resume.
    pub fn of(entries: &[TimedEntry], entry: usize, session: bool) -> Self {
        let later_message = entries
            .iter()
            .skip(entry + 1)
            .any(|e| matches!(e.entry, Entry::User { .. }));
        if session && !later_message {
            Self::KeepsSession
        } else {
            Self::NewSession
        }
    }
}

/// What the user sees after user message `entry`, in words: "1 answer,
/// 2 tool calls"; "nothing else" when nothing follows it.
pub fn dropped(entries: &[TimedEntry], entry: usize) -> String {
    let (mut messages, mut answers, mut tools) = (0, 0, 0);
    for e in entries.iter().skip(entry + 1) {
        match e.entry {
            Entry::User { .. } | Entry::FromAgent { .. } | Entry::ForYou { .. } => messages += 1,
            Entry::Agent { .. } => answers += 1,
            Entry::Tool { .. } => tools += 1,
            Entry::Notice { .. }
            | Entry::Stopped { .. }
            | Entry::Error { .. }
            | Entry::TurnEnd { .. } => {}
        }
    }
    let parts: Vec<String> = [
        (messages, "message"),
        (answers, "answer"),
        (tools, "tool call"),
    ]
    .into_iter()
    .filter(|(n, _)| *n > 0)
    .map(|(n, word)| format!("{n} {word}{}", if n == 1 { "" } else { "s" }))
    .collect();
    if parts.is_empty() {
        "nothing else".to_owned()
    } else {
        parts.join(", ")
    }
}

#[cfg(test)]
mod tests {
    use super::{Rewind, dropped};
    use crate::{Entry, TimedEntry};

    fn at(entry: Entry) -> TimedEntry {
        TimedEntry { at: 0, entry }
    }

    fn user() -> TimedEntry {
        at(Entry::User { text: "Go".into() })
    }

    fn answer() -> TimedEntry {
        at(Entry::Agent {
            text: "Done".into(),
        })
    }

    fn tool() -> TimedEntry {
        at(Entry::Tool {
            id: "t".into(),
            name: "Ran".into(),
            detail: "ls".into(),
            purpose: None,
            output: Some(String::new()),
            failed: false,
        })
    }

    fn end() -> TimedEntry {
        at(Entry::TurnEnd { usage: None })
    }

    #[test]
    fn only_the_last_message_keeps_a_session_that_exists() {
        let entries = [user(), answer(), end(), user(), tool(), end()];
        let cases = [
            (3, true, Rewind::KeepsSession),
            (3, false, Rewind::NewSession),
            (0, true, Rewind::NewSession),
        ];
        for (entry, session, expected) in cases {
            assert_eq!(
                Rewind::of(&entries, entry, session),
                expected,
                "{entry} {session}"
            );
        }
    }

    #[test]
    fn what_follows_a_message_is_counted_as_the_user_sees_it() {
        let entries = [
            user(),
            tool(),
            tool(),
            answer(),
            end(),
            user(),
            answer(),
            end(),
        ];
        let cases = [
            (0, "1 message, 2 answers, 2 tool calls"),
            (5, "1 answer"),
            (7, "nothing else"),
        ];
        for (entry, expected) in cases {
            assert_eq!(dropped(&entries, entry), expected, "{entry}");
        }
    }
}
