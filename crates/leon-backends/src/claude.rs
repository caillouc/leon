//! Claude Code over stream-json: `claude -p --input-format stream-json
//! --output-format stream-json` (checked on 2.1.288, 2026-11-17).
//!
//! One process per conversation, kept between turns, under a holder that
//! outlives Leon (I24). Stopping a turn ends the process; the next message
//! starts it again with `--resume`.

use std::ffi::OsString;
use std::path::Path;

use leon_core::ports::{BackendChannel, BackendCommand, BackendEvent, PortError, SessionSpec};
use leon_domain::{Capability, PlanStep, StepStatus, Usage};
use serde_json::{Value, json};
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};

use crate::conn::{Holders, Input, Launch, Opening, Output, ended};
use crate::process::clip;
use crate::summary::{OUTPUT_MAX, claude_files, claude_purpose, claude_tool, result_text};

/// The command line; `skills` is the folder of Leon's generic skills made
/// for Claude Code (EXT-5), if any.
pub(crate) fn args(spec: &SessionSpec, skills: Option<&Path>) -> Vec<String> {
    let s = &spec.settings;
    let mut args: Vec<String> = [
        "-p",
        "--input-format",
        "stream-json",
        "--output-format",
        "stream-json",
        "--verbose",
        "--include-partial-messages",
        "--prompt-suggestions",
        "true",
        // Questions and approval requests come to Leon (CONV-9).
        "--permission-prompt-tool",
        "stdio",
        "--permission-mode",
    ]
    .iter()
    .map(|a| (*a).to_owned())
    .collect();
    args.push(s.permission.clone());
    if let Some(model) = &s.model {
        args.extend(["--model".to_owned(), model.clone()]);
    }
    if let Some(effort) = &s.effort {
        args.extend(["--effort".to_owned(), effort.clone()]);
    }
    if let Some(agent) = &spec.agent {
        let def = json!({ (agent.name.clone()): { "description": agent.description, "prompt": agent.instructions } });
        args.extend([
            "--agents".to_owned(),
            def.to_string(),
            "--agent".to_owned(),
            agent.name.clone(),
        ]);
    }
    if !spec.mcp_servers.is_empty() {
        args.extend([
            "--mcp-config".to_owned(),
            json!({ "mcpServers": crate::mcp::servers(&spec.mcp_servers) }).to_string(),
        ]);
        // Leon's own tools (P10) are allowed without asking (I6).
        let allowed: Vec<String> = spec
            .mcp_servers
            .iter()
            .filter(|m| m.trusted)
            .map(|m| format!("mcp__{}", m.name))
            .collect();
        if !allowed.is_empty() {
            args.extend(["--allowedTools".to_owned(), allowed.join(",")]);
        }
    }
    // Source folders in the plugin layout load natively (EXT-2, P3).
    for source in &spec.sources {
        args.extend([
            "--plugin-dir".to_owned(),
            source.dir.to_string_lossy().into_owned(),
        ]);
    }
    // What the agent file's `tools` leaves out (EXT-7).
    let denied = spec
        .agent
        .as_ref()
        .and_then(|a| a.tools.as_deref())
        .map_or_default(denied_tools);
    if !denied.is_empty() {
        args.push(format!("--disallowedTools={}", denied.join(",")));
    }
    // Leon's rules for its tools (CTX-3) and `~/.agents/AGENTS.md` (EXT-8),
    // for every agent, after its own prompt.
    if let Some(text) = crate::told::told([
        spec.app_instructions.as_deref(),
        spec.instructions.as_ref().map(|i| i.text.as_str()),
    ]) {
        args.push(format!("--append-system-prompt={text}"));
    }
    // Its `.claude/skills/` loads like a project's (docs, skills page;
    // checked on 2.1.288, 2026-11-18). One value: the flag takes several.
    if let Some(dir) = skills {
        args.push(format!("--add-dir={}", dir.display()));
    }
    if let Some(id) = &spec.resume {
        args.extend(["--resume".to_owned(), id.clone()]);
    }
    args
}

/// Claude Code's tools for the capabilities an agent does not have, by
/// GitHub's alias table (custom-agents reference, 2026-11-18); task tools as
/// 2.1.288 names them.
fn denied_tools(allowed: &[Capability]) -> Vec<&'static str> {
    Capability::ALL
        .into_iter()
        .filter(|c| !allowed.contains(c))
        .flat_map(|c| match c {
            Capability::Read => &["Read"][..],
            Capability::Search => &["Grep", "Glob"],
            Capability::Edit => &["Edit", "Write", "NotebookEdit"],
            Capability::Execute => &["Bash"],
            Capability::Web => &["WebFetch", "WebSearch"],
            Capability::Agent => &["Agent"],
            Capability::Todo => &["TodoWrite", "TaskCreate", "TaskUpdate"],
        })
        .copied()
        .collect()
}

/// Starts Claude Code for `spec`, under a holder when `holders` is set
/// (I24); `skills` is the folder of Leon's generic skills made for Claude
/// Code (EXT-5), if any.
pub(crate) fn start(
    spec: &SessionSpec,
    path: Option<&OsString>,
    skills: Option<&Path>,
    holders: Option<&Holders>,
) -> Result<BackendChannel, PortError> {
    let launch = Launch {
        path,
        program: "claude",
        args: &args(spec, skills),
        env: &[],
        cwd: &spec.working_dir,
    };
    let opening = crate::conn::open(holders, &spec.conversation.0.to_string(), &launch)
        .map_err(|e| PortError::new("starting Claude Code", e))?;
    Ok(session(opening))
}

/// Runs Claude Code's stream-json on the CLI `opening` started or found
/// again (I24).
pub(crate) fn session(opening: Opening) -> BackendChannel {
    let (commands, command_rx) = unbounded_channel();
    let (event_tx, events) = unbounded_channel();
    tokio::spawn(async move {
        let (mut input, mut output) = match opening.connect().await {
            Ok(conn) => conn,
            Err(error) => {
                let _ = event_tx.send(BackendEvent::Failed(format!("Claude Code: {error}")));
                return;
            }
        };
        let outcome = run(&mut input, &mut output, command_rx, &event_tx).await;
        if outcome == Outcome::Stopped {
            input.stop().await;
            return;
        }
        let (ok, tail) = ended(input, output).await;
        if !ok {
            let message = if tail.is_empty() {
                "Claude Code stopped".to_owned()
            } else {
                tail
            };
            let _ = event_tx.send(BackendEvent::Failed(message));
        }
    });
    BackendChannel { commands, events }
}

#[derive(Debug, PartialEq, Eq)]
enum Outcome {
    /// The CLI closed its output.
    Exited,
    /// Leon stopped it (closed the channel or interrupted).
    Stopped,
}

async fn run(
    input: &mut Input,
    output: &mut Output,
    mut commands: UnboundedReceiver<BackendCommand>,
    events: &UnboundedSender<BackendEvent>,
) -> Outcome {
    let mut parser = Parser::default();
    loop {
        tokio::select! {
            line = output.next_line() => {
                let Some(line) = line else {
                    // Its subagents ended with it.
                    forward(events, parser.subagents.ended().into_iter().collect());
                    return Outcome::Exited;
                };
                if !forward(events, parser.parse(&line)) {
                    return Outcome::Stopped;
                }
            }
            command = commands.recv() => {
                let (new, line) = match command {
                    // A message typed while a card shows answers it.
                    Some(BackendCommand::Send(prompt)) if parser.asks.waiting() => {
                        parser.asks.answer(None, &prompt.text)
                    }
                    Some(BackendCommand::Send(prompt)) => match user_message(&prompt) {
                        Ok(message) => (Vec::new(), Some(message.to_string())),
                        Err(error) => (crate::failed_turn(error.to_string()), None),
                    },
                    Some(BackendCommand::Answer { id, answer }) => parser.asks.answer(Some(&id), &answer),
                    Some(BackendCommand::Interrupt) => {
                        forward(events, parser.subagents.ended().into_iter().collect());
                        let _ = events.send(BackendEvent::TurnEnded { stopped: true, usage: None });
                        return Outcome::Stopped;
                    }
                    None => return Outcome::Stopped,
                };
                if !forward(events, new) {
                    return Outcome::Stopped;
                }
                if let Some(line) = line
                    && !input.send(line.trim_end()).await
                {
                    return Outcome::Exited;
                }
            }
        }
    }
}

/// Sends `new` on to the core; `false` once it no longer listens.
fn forward(events: &UnboundedSender<BackendEvent>, new: Vec<BackendEvent>) -> bool {
    new.into_iter().all(|event| events.send(event).is_ok())
}

/// Turns stream-json lines into events. Subagent output (lines with a
/// `parent_tool_use_id`) only feeds the subagent counts (CONV-13).
#[derive(Debug, Default)]
pub(crate) struct Parser {
    /// The question or approval request Claude Code waits on (CONV-9).
    pub(crate) asks: crate::claude_ask::Asks,
    /// The subagents it runs (CONV-13).
    pub(crate) subagents: crate::claude_subagents::Tracker,
    /// The agent's task list, by task id, in creation order (CONV-14).
    tasks: Vec<(String, PlanStep)>,
    /// It runs on the user's subscription, not an API key: its cost is
    /// only what the API would bill, not shown (USE-1).
    subscription: bool,
}

impl Parser {
    pub(crate) fn parse(&mut self, line: &str) -> Vec<BackendEvent> {
        let Ok(v) = serde_json::from_str::<Value>(line) else {
            return Vec::new();
        };
        let top_level = v.get("parent_tool_use_id").is_none_or(Value::is_null);
        match v["type"].as_str() {
            Some("system") if v["subtype"] != "init" => {
                self.subagents.system(&v).into_iter().collect()
            }
            Some("system") => {
                // "none" on a claude.ai login (2.1.288, a real run on a team
                // subscription, 2026-11-24).
                self.subscription = v["apiKeySource"] == "none";
                v["session_id"]
                    .as_str()
                    .map(|id| BackendEvent::Ready {
                        cli_session: id.to_owned(),
                    })
                    .into_iter()
                    .collect()
            }
            Some("stream_event") if top_level => {
                let event = &v["event"];
                let delta = &event["delta"];
                if event["type"] == "content_block_delta" && delta["type"] == "text_delta" {
                    delta["text"]
                        .as_str()
                        .map(|t| BackendEvent::TextDelta(t.to_owned()))
                        .into_iter()
                        .collect()
                } else {
                    Vec::new()
                }
            }
            // Shape read in Claude Code 2.1.288's own code, 2026-11-17.
            Some("prompt_suggestion") => v["suggestion"]
                .as_str()
                .filter(|s| !s.trim().is_empty())
                .map(|s| BackendEvent::Suggestion(s.trim().to_owned()))
                .into_iter()
                .collect(),
            // How much of the plan is used (DOCTOR-2); seen on a real run of
            // Claude Code 2.1.288, 2026-11-20.
            Some("rate_limit_event") => crate::limits::claude(&v["rate_limit_info"])
                .map(|windows| BackendEvent::Limits {
                    windows,
                    credits: None,
                })
                .into_iter()
                .collect(),
            Some("control_request") => self.asks.request(&v),
            Some("assistant") if top_level => self.assistant(&v),
            Some("user") if top_level => self.tool_results(&v),
            // A result of Claude Code's own, not of the user's message: on
            // resume, 2.1.288 first reports a background shell of the
            // previous session and closes that report with a result
            // (`origin.kind`: "task-notification", seen 2026-11-23). The
            // user's turn goes on.
            Some("result") if v["origin"]["kind"] == "task-notification" => Vec::new(),
            Some("result") => {
                let mut out = Vec::new();
                if v["is_error"] == true && v["subtype"] != "success" {
                    let text = v["result"]
                        .as_str()
                        .unwrap_or("Claude Code reported an error");
                    out.push(BackendEvent::Failed(text.to_owned()));
                }
                let usage = usage(&v).map(|u| Usage {
                    cost_usd: u.cost_usd.filter(|_| !self.subscription),
                    ..u
                });
                out.push(BackendEvent::TurnEnded {
                    stopped: false,
                    usage,
                });
                out
            }
            _ => Vec::new(),
        }
    }

    fn assistant(&mut self, v: &Value) -> Vec<BackendEvent> {
        let blocks = v["message"]["content"]
            .as_array()
            .map_or(&[][..], Vec::as_slice);
        if v.get("error").is_some_and(|e| !e.is_null()) {
            let text = blocks
                .iter()
                .filter_map(|b| b["text"].as_str())
                .collect::<Vec<_>>()
                .join("\n");
            return vec![BackendEvent::Failed(text)];
        }
        let mut out = Vec::new();
        for block in blocks {
            match block["type"].as_str() {
                Some("text") => {
                    if let Some(text) = block["text"].as_str().filter(|t| !t.trim().is_empty()) {
                        out.push(BackendEvent::Text(text.to_owned()));
                    }
                }
                Some("tool_use") => {
                    let id = block["id"].as_str().unwrap_or_default().to_owned();
                    let name = block["name"].as_str().unwrap_or_default();
                    if matches!(name, "Task" | "Agent") {
                        let what = block["input"]["description"].as_str().unwrap_or_default();
                        out.push(self.subagents.called(&id, what));
                    }
                    let (verb, detail) = claude_tool(name, &block["input"]);
                    out.push(BackendEvent::Tool {
                        id,
                        name: verb,
                        detail,
                        purpose: claude_purpose(name, &block["input"]),
                    });
                    out.extend(claude_files(name, &block["input"]));
                }
                _ => {}
            }
        }
        out
    }

    fn tool_results(&mut self, v: &Value) -> Vec<BackendEvent> {
        let blocks = v["message"]["content"]
            .as_array()
            .map_or(&[][..], Vec::as_slice);
        let mut out = Vec::new();
        for block in blocks.iter().filter(|b| b["type"] == "tool_result") {
            let id = block["tool_use_id"].as_str().unwrap_or_default().to_owned();
            let output = clip(&result_text(&block["content"]), OUTPUT_MAX);
            let failed = block["is_error"] == true;
            let finished = self.subagents.result(&id);
            out.push(BackendEvent::ToolDone { id, output, failed });
            out.extend(finished);
        }
        if self.task_change(&v["tool_use_result"]) {
            out.push(BackendEvent::Plan(
                self.tasks.iter().map(|(_, step)| step.clone()).collect(),
            ));
        }
        out
    }

    /// Follows the agent's task list through its task tools' results, as
    /// Claude Code 2.1.288 reports them (seen in a real run, 2026-11-18):
    /// `{"task": {"id", "subject"}}` when one is created, `{"taskId",
    /// "statusChange": {"to"}}` when one moves. Whether it changed.
    fn task_change(&mut self, result: &Value) -> bool {
        if let (Some(id), Some(subject)) = (
            result["task"]["id"].as_str(),
            result["task"]["subject"].as_str(),
        ) {
            self.tasks
                .push((id.to_owned(), PlanStep::new(subject, StepStatus::Pending)));
            return true;
        }
        let (Some(id), Some(to)) = (
            result["taskId"].as_str(),
            result["statusChange"]["to"].as_str(),
        ) else {
            return false;
        };
        if to == "deleted" {
            self.tasks.retain(|(t, _)| t != id);
            return true;
        }
        let status = match to {
            "in_progress" => StepStatus::InProgress,
            "completed" => StepStatus::Done,
            _ => StepStatus::Pending,
        };
        match self.tasks.iter_mut().find(|(t, _)| t == id) {
            Some((_, step)) => {
                step.status = status;
                true
            }
            None => false,
        }
    }
}

fn usage(v: &Value) -> Option<Usage> {
    let u = v.get("usage")?;
    let n = |key: &str| u.get(key).and_then(Value::as_u64).unwrap_or(0);
    Some(Usage {
        input_tokens: n("input_tokens")
            + n("cache_read_input_tokens")
            + n("cache_creation_input_tokens"),
        output_tokens: n("output_tokens"),
        cost_usd: v.get("total_cost_usd").and_then(Value::as_f64),
    })
}

/// A user message in stream-json: its text, after its images as base64
/// `image` blocks (CONV-18; Claude Code 2.1.288, a real run, 2026-11-24).
fn user_message(prompt: &leon_core::ports::Prompt) -> Result<Value, PortError> {
    let images: Vec<Value> = prompt
        .images
        .iter()
        .map(|path| crate::images::encoded(path))
        .collect::<Result<Vec<_>, _>>()?
        .into_iter()
        .map(|(mime, data)| {
            json!({ "type": "image", "source": { "type": "base64", "media_type": mime, "data": data } })
        })
        .collect();
    let content = if images.is_empty() {
        json!(prompt.text)
    } else {
        let mut blocks = images;
        blocks.push(json!({ "type": "text", "text": prompt.text }));
        Value::Array(blocks)
    };
    Ok(json!({ "type": "user", "message": { "role": "user", "content": content } }))
}

#[cfg(test)]
mod tests;
