//! The tools: what `tools/list` shows a conversation, and how `tools/call`
//! arguments become an [`AppToolCall`].

use std::path::PathBuf;

use leon_core::ports::AppToolCall;
use serde_json::{Value, json};

const START_AGENT: &str = "start_agent";
const MESSAGE_AGENT: &str = "message_agent";
const RENAME_FLOW: &str = "rename_flow";
const SET_WORKING_DIRECTORY: &str = "set_working_directory";
const LINK_GITHUB: &str = "link_github";
const LIST_GITHUB: &str = "list_github";

/// What every conversation is told (CTX-3): Leon shows the user the
/// agents' work only as well as they keep it up to date.
pub(crate) const INSTRUCTIONS: &str = "You run inside Leon, an app that shows the user \
what every agent of this flow is doing. Leon is only the app around you: unless the user \
names another project, their questions are about the folder you were started in. Keep it \
up to date with the tools of its \
`leon` MCP server, each time it applies, without being asked:
- Each time you start working in another folder (a git worktree you create or enter, \
another repository), call `set_working_directory` with its absolute path, before you work \
there.
- Once the subject of the flow is clear, and when it changes, call `rename_flow` \
with a short title.
- Each time you create a GitHub or GitLab issue, pull request or merge request, or start \
working on one, call `link_github` with its link (or, on GitLab, `group/repo#12` for an issue, \
`group/repo!12` for a merge request); when a pull request must wait for others to be merged first \
(stacked pull requests, an order to merge in), or an issue for others to be closed, name them \
in its `after` (a pull request only after pull requests, an issue only after issues); \
`list_github` shows what is linked and the orders Leon shows, to read before changing them.
- When a step is left for the user to do later, once something outside the work happens \
(someone's answer, a date, an outside event), call `add_todo` with its `when` and `what`; \
`list_todos` shows the flow's to-dos first, so none is added twice. A step the user can take \
now is not a to-do: say it in your answer. Not for a ticket's routine: merging, deploying, \
reviewing, checking it worked. Not for your own steps while you work. When the user says \
they did one, call `mark_todo_done`; when one is no longer needed, `remove_todo`.
- When you have questions for the user (a choice to make, something only they know), ask \
them all in one `ask_questions` call, each with the answers you expect, never as a list at \
the end of your answer; then end your turn: the answers come in a later message from the user.
- When the user asks you to start an agent for them (they will review and continue it \
themselves), call `start_agent` with `for_user: true`: its answers go to the user, not \
back to you.
- Leon names this flow's conversations for the user as `[From …]` messages show them \
(`planner`, `coder`, `coder 2`, `Pickle`…): when the user names one, pass that name to \
`message_agent`.";

/// Why a `tools/call` could not become an [`AppToolCall`].
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum ToolError {
    /// No tool has this name.
    Unknown,
    /// The arguments are wrong; the message is for the agent.
    Arguments(String),
}

/// The `tools/list` result; `remember` adds that tool, for a conversation
/// of a Project workspace flow (PW-13).
pub(crate) fn list(remember: bool) -> Value {
    let mut tools = vec![
        start_agent_tool(),
        json!({
            "name": MESSAGE_AGENT,
            "description": "Send a follow-up message to another conversation of this flow. \
                Returns at once: do not wait for it. When that agent finishes its answer, the \
                answer arrives in this conversation as a new message starting with `[From \
                <name> · conversation <id>]`.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "conversation": {
                        "type": "string",
                        "description": "The conversation: its name as Leon shows it to the \
                            user (`coder 2`; a later conversation with the name of an \
                            earlier one in this flow gets a number), or its id (`14`), as \
                            start_agent returned them or a `[From <name> · conversation <id>]` \
                            message shows them.",
                    },
                    "text": { "type": "string", "description": "The message." },
                },
                "required": ["conversation", "text"],
            },
        }),
        json!({
            "name": RENAME_FLOW,
            "description": "Rename this flow in Leon's list of flows. Use a short title that \
                says what the work is about.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "title": { "type": "string", "description": "The new title, a few words." },
                },
                "required": ["title"],
            },
        }),
        json!({
            "name": SET_WORKING_DIRECTORY,
            "description": "Tell Leon this conversation now also works in another folder: a \
                git worktree you created or entered, or another repository. Leon then shows \
                that folder's changes and pull request with the flow's other folders. Call it \
                each time you start working in a new folder, before you work there.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "path": { "type": "string", "description": "Absolute path of the folder." },
                },
                "required": ["path"],
            },
        }),
        json!({
            "name": LINK_GITHUB,
            "description": "Link a GitHub issue or pull request, or a GitLab issue or merge \
                request, to this flow: Leon then shows it in the flow's Info, with its state, labels and checks. Call it each time \
                you create an issue or a pull request, or start working on one. When a pull \
                request must wait for others to be merged first (stacked pull requests, an \
                order to merge in), or an issue for others to be closed, give them in \
                `after`: Leon shows them in that order.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "url": {
                        "type": "string",
                        "description": "Its link: https://github.com/<owner>/<repo>/issues/<n> \
                            or …/pull/<n>; on GitLab its link, or <group>/<repo>#<n> for \
                            an issue and <group>/<repo>!<n> for a merge request.",
                    },
                    "after": {
                        "type": "array",
                        "items": { "type": "string" },
                        "description": "For a pull request, the links (or GitLab references) of the pull requests \
                            to merge before it, e.g. the one a stacked pull request builds on; \
                            for an issue, the links of the issues to close before it. Never \
                            the other kind. Replaces the list given before for this one; [] \
                            clears it; left out, it stays. Those not linked yet are linked \
                            too.",
                    },
                },
                "required": ["url"],
            },
        }),
        json!({
            "name": LIST_GITHUB,
            "description": "List the issues and pull requests linked to this flow, as Leon \
                shows them in Info: each with its link and state, and the orders set with \
                `link_github`'s `after`, the pull requests' merge order and the issues' order \
                (done, next, waiting for which). Read it before changing an order.",
            "inputSchema": { "type": "object", "properties": {}, "required": [] },
        }),
    ];
    tools.push(crate::ask_tool::tool());
    tools.extend(crate::todo_tools::list());
    if remember {
        tools.push(crate::remember_tool::tool());
    }
    json!({ "tools": tools })
}

/// `start_agent` in `tools/list`.
fn start_agent_tool() -> Value {
    json!({
        "name": START_AGENT,
        "description": "Start another agent in a new conversation of this flow and send it \
            a first message. Returns at once with the new conversation's name and id: do \
            not wait for it. When that agent finishes its answer, the answer arrives in \
            this conversation as a new message starting with `[From <name> · \
            conversation <id>]`. Meanwhile, keep working or end your turn. Send it \
            follow-ups with message_agent.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "agent": {
                    "type": "string",
                    "description": "Name of the agent to start, as in its agent file. \
                        Leave it out to start the CLI's own agent, without an agent file.",
                },
                "prompt": {
                    "type": "string",
                    "description": "First message to the agent. It starts a new \
                        conversation and does not see this one, so give it everything it \
                        needs.",
                },
                "working_directory": {
                    "type": "string",
                    "description": "Absolute path of the folder it works in, e.g. a git \
                        worktree. Defaults to this conversation's working directory.",
                },
                "for_user": {
                    "type": "boolean",
                    "description": "true when the user will review and continue this \
                        conversation themselves: its answers go to the user, never back \
                        to you. Defaults to false: its answer comes back to you.",
                },
                "continues": {
                    "type": "string",
                    "description": "The conversation of this flow whose work the new one \
                        carries on, if any: its name as Leon shows it (`coder 2`) or its id, \
                        as for message_agent. Set it when the new conversation picks up \
                        what another one did: reviews, tests, fixes or continues its \
                        changes. Leon's flow diagram then shows the new conversation \
                        following it.",
                },
            },
            "required": ["prompt"],
        },
    })
}

/// Turns a `tools/call`'s `name` and `arguments` into a call to the core;
/// `remember` only when offered.
pub(crate) fn parse(
    name: &str,
    arguments: &Value,
    remember: bool,
) -> Result<AppToolCall, ToolError> {
    Ok(match name {
        START_AGENT => AppToolCall::StartAgent {
            agent: optional_text(arguments, "agent")?,
            prompt: text(arguments, "prompt")?,
            working_directory: optional_text(arguments, "working_directory")?
                .map(|_| path(arguments, "working_directory"))
                .transpose()?,
            for_user: arguments
                .get("for_user")
                .and_then(Value::as_bool)
                .unwrap_or(false),
            continues: optional_conversation(arguments, "continues")?,
        },
        MESSAGE_AGENT => AppToolCall::MessageAgent {
            conversation: optional_conversation(arguments, "conversation")?
                .ok_or_else(|| required("conversation"))?,
            text: text(arguments, "text")?,
        },
        RENAME_FLOW => AppToolCall::RenameFlow {
            title: text(arguments, "title")?,
        },
        SET_WORKING_DIRECTORY => AppToolCall::SetWorkingDirectory {
            path: path(arguments, "path")?,
        },
        LINK_GITHUB => AppToolCall::LinkGithub {
            url: text(arguments, "url")?,
            after: optional_texts(arguments, "after")?,
        },
        LIST_GITHUB => AppToolCall::ListGithub,
        crate::ask_tool::ASK_QUESTIONS => crate::ask_tool::parse(arguments)?,
        crate::remember_tool::REMEMBER if remember => crate::remember_tool::parse(arguments)?,
        _ => return crate::todo_tools::parse(name, arguments).unwrap_or(Err(ToolError::Unknown)),
    })
}

/// A required, non-blank string argument.
pub(crate) fn text(arguments: &Value, key: &str) -> Result<String, ToolError> {
    match arguments.get(key).and_then(Value::as_str) {
        Some(value) if !value.trim().is_empty() => Ok(value.to_owned()),
        _ => Err(required(key)),
    }
}

fn required(key: &str) -> ToolError {
    ToolError::Arguments(format!("`{key}` is required: a non-empty string"))
}

/// A conversation named as the user sees it, or its id, also given as a
/// number; left out, null or blank is `None`.
fn optional_conversation(arguments: &Value, key: &str) -> Result<Option<String>, ToolError> {
    match arguments.get(key).and_then(Value::as_i64) {
        Some(id) => Ok(Some(id.to_string())),
        None => optional_text(arguments, key),
    }
}

/// An optional string argument: left out, null or blank is `None`.
pub(crate) fn optional_text(arguments: &Value, key: &str) -> Result<Option<String>, ToolError> {
    match arguments.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(value)) if value.trim().is_empty() => Ok(None),
        Some(Value::String(value)) => Ok(Some(value.clone())),
        Some(_) => Err(ToolError::Arguments(format!("`{key}` must be a string"))),
    }
}

/// An optional list of strings: left out or null is `None`.
pub(crate) fn optional_texts(
    arguments: &Value,
    key: &str,
) -> Result<Option<Vec<String>>, ToolError> {
    let wrong = || ToolError::Arguments(format!("`{key}` must be a list of strings"));
    match arguments.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Array(items)) => items
            .iter()
            .map(|item| item.as_str().map(str::to_owned).ok_or_else(wrong))
            .collect::<Result<_, _>>()
            .map(Some),
        Some(_) => Err(wrong()),
    }
}

/// A required absolute path argument.
fn path(arguments: &Value, key: &str) -> Result<PathBuf, ToolError> {
    let path = PathBuf::from(text(arguments, key)?);
    if path.is_absolute() {
        Ok(path)
    } else {
        Err(ToolError::Arguments(format!(
            "`{key}` must be an absolute path, got {}",
            path.display()
        )))
    }
}

#[cfg(test)]
mod tests;
