//! `remember` (PW-13): an agent of a Project workspace flow notes what it
//! learned; Leon keeps it at once (PW-14). Offered to those conversations
//! only.

use leon_core::ports::AppToolCall;
use leon_domain::{Note, NoteKind};
use serde_json::{Value, json};

use crate::tools::{ToolError, optional_text, text};

pub(crate) const REMEMBER: &str = "remember";

/// `remember` in `tools/list`.
pub(crate) fn tool() -> Value {
    let kinds: Vec<&str> = NoteKind::ALL.iter().map(|k| k.word()).collect();
    json!({
        "name": REMEMBER,
        "description": "Note what you learned for later agents of this Project workspace: \
            Leon keeps it at once in its folder (do not write that file yourself) and the user \
            can undo it. Note: a lesson when the user corrects you, or when a rule would have \
            saved you time; a decision when the user chooses between options or gives a \
            direction; a fact you verified about a member that its profile lacks or has wrong; \
            a feature you finished that crosses members; a record of something worth a dated \
            account (a release, an audit, a review) with its evidence. Leon refuses a lesson \
            about this change only, a note without its source, and one already kept, and says \
            why.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "kind": { "type": "string", "enum": kinds },
                "line": {
                    "type": "string",
                    "description": "One line that says it all: \"Start the local database \
                        before the tests.\"",
                },
                "about": {
                    "type": "string",
                    "description": "The members it is about, comma-separated, a group, or \
                        `all` (the default); for a fact, its one member.",
                },
                "skill": {
                    "type": "string",
                    "description": "For a lesson correcting one of the Project workspace's \
                        skills: the skill's name. Leon adds it to that skill instead.",
                },
                "source": {
                    "type": "string",
                    "description": "Where it comes from: the user's words, quoted, or the \
                        file you checked.",
                },
                "for_later_work": {
                    "type": "boolean",
                    "description": "For a lesson: true when it holds beyond this change.",
                },
                "detail": {
                    "type": "string",
                    "description": "The rest, Markdown. A decision's: `## Context`, `## \
                        Decision` in the user's own words, `## Options considered`, `## \
                        Consequences`. A feature's: each member's part and the order to \
                        release them. A record's: what was done, the checks run, their \
                        results.",
                },
            },
            "required": ["kind", "line", "source"],
        },
    })
}

/// A `remember` call's arguments: the source and whether a lesson holds
/// later may be left out, the core then says why it keeps nothing.
pub(crate) fn parse(arguments: &Value) -> Result<AppToolCall, ToolError> {
    let kind = text(arguments, "kind")?;
    let kind = NoteKind::from_word(kind.trim()).ok_or_else(|| {
        let kinds: Vec<&str> = NoteKind::ALL.iter().map(|k| k.word()).collect();
        ToolError::Arguments(format!("`kind` is one of: {}", kinds.join(", ")))
    })?;
    let for_later = match arguments.get("for_later_work") {
        None | Some(Value::Null) => None,
        Some(Value::Bool(later)) => Some(*later),
        Some(_) => {
            return Err(ToolError::Arguments(
                "`for_later_work` must be true or false".to_owned(),
            ));
        }
    };
    Ok(AppToolCall::Remember(Note {
        kind,
        line: text(arguments, "line")?,
        about: optional_text(arguments, "about")?,
        skill: optional_text(arguments, "skill")?,
        detail: optional_text(arguments, "detail")?,
        source: optional_text(arguments, "source")?,
        for_later,
    }))
}

#[cfg(test)]
mod tests {
    use leon_core::ports::AppToolCall;
    use leon_domain::{Note, NoteKind};
    use serde_json::json;

    use super::parse;
    use crate::tools::ToolError;

    /// Each kind by its word, the optional parts left out or given.
    #[test]
    fn each_kind_becomes_a_note() {
        for kind in NoteKind::ALL {
            let call = parse(&json!({
                "kind": kind.word(),
                "line": "Start the database first.",
                "source": "the user: \"start it first\"",
            }));
            assert_eq!(
                call,
                Ok(AppToolCall::Remember(Note {
                    kind,
                    line: "Start the database first.".into(),
                    about: None,
                    skill: None,
                    detail: None,
                    source: Some("the user: \"start it first\"".into()),
                    for_later: None,
                })),
                "{kind:?}"
            );
        }
        let call = parse(&json!({
            "kind": "lesson",
            "line": "Tag from main only.",
            "about": "atlas",
            "skill": "release",
            "detail": "Why: CI builds main.",
            "source": "RELEASING.md",
            "for_later_work": true,
        }));
        assert_eq!(
            call,
            Ok(AppToolCall::Remember(Note {
                kind: NoteKind::Lesson,
                line: "Tag from main only.".into(),
                about: Some("atlas".into()),
                skill: Some("release".into()),
                detail: Some("Why: CI builds main.".into()),
                source: Some("RELEASING.md".into()),
                for_later: Some(true),
            }))
        );
    }

    #[test]
    fn wrong_arguments_say_what_is_expected() {
        let cases = [
            (json!({ "line": "A" }), "`kind` is required"),
            (
                json!({ "kind": "rumour", "line": "A" }),
                "`kind` is one of: lesson",
            ),
            (json!({ "kind": "fact" }), "`line` is required"),
            (
                json!({ "kind": "lesson", "line": "A", "for_later_work": "yes" }),
                "`for_later_work` must be true or false",
            ),
        ];
        for (arguments, expected) in cases {
            match parse(&arguments) {
                Err(ToolError::Arguments(message)) => {
                    assert!(message.contains(expected), "{arguments}: {message}");
                }
                other => panic!("{arguments}: {other:?}"),
            }
        }
    }
}
