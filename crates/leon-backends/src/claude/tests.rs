/// A message with images: base64 `image` blocks, then the text; without,
/// the text alone (CONV-18).
#[test]
fn images_go_as_base64_blocks_before_the_text() {
    let dir = tempfile::tempdir().unwrap();
    let image = dir.path().join("1.png");
    std::fs::write(&image, b"png bytes").unwrap();
    let with = super::user_message(&leon_core::ports::Prompt {
        text: "What is [Image #1]?".into(),
        images: vec![image],
    })
    .unwrap();
    assert_eq!(
        with["message"]["content"],
        serde_json::json!([
            { "type": "image", "source": { "type": "base64", "media_type": "image/png", "data": "cG5nIGJ5dGVz" } },
            { "type": "text", "text": "What is [Image #1]?" }
        ])
    );
    let without = super::user_message(&"hi".into()).unwrap();
    assert_eq!(without["message"]["content"], "hi");
}

#[test]
fn a_missing_image_is_an_error_instead_of_being_dropped() {
    let dir = tempfile::tempdir().unwrap();
    let missing = dir.path().join("1.png");
    let error = super::user_message(&leon_core::ports::Prompt {
        text: "What is [Image #1]?".into(),
        images: vec![missing],
    })
    .unwrap_err();
    assert!(error.to_string().contains("could not read"));
}

use std::path::PathBuf;

use leon_core::ports::{AgentDefinition, BackendEvent, SessionSpec};
use leon_domain::{BackendKind, ConversationSettings, PlanStep, StepStatus};
use serde_json::{Value, json};

#[tokio::test]
async fn a_held_session_sends_the_prompt_and_stops_on_interrupt() {
    use crate::conn::Opening;
    use crate::holder::{OUT, SOCK};
    use leon_core::ports::BackendCommand;
    use tokio::io::{AsyncBufReadExt as _, BufReader};

    let root = tempfile::tempdir().unwrap();
    let dir = root.path();
    std::fs::write(dir.join(OUT), "").unwrap();
    let mut listener = leon_core::ipc::Listener::bind(&dir.join(SOCK)).unwrap();
    let mut channel = super::session(Opening::Held {
        dir: dir.to_owned(),
        from: 0,
    });
    let exchange = async {
        let mut lines = BufReader::new(listener.accept().await.unwrap()).lines();
        assert_eq!(lines.next_line().await.unwrap().as_deref(), Some("!leon"));
        channel
            .commands
            .send(BackendCommand::Send("one\ntwo".into()))
            .unwrap();
        let request = lines.next_line().await.unwrap().unwrap();
        let message: Value = serde_json::from_str(request.strip_prefix('>').unwrap()).unwrap();
        assert_eq!(
            message["message"],
            json!({"role": "user", "content": "one\ntwo"})
        );
        channel.commands.send(BackendCommand::Interrupt).unwrap();
        assert_eq!(
            channel.events.recv().await,
            Some(BackendEvent::TurnEnded {
                stopped: true,
                usage: None
            })
        );
        assert_eq!(lines.next_line().await.unwrap().as_deref(), Some("!stop"));
        assert_eq!(channel.events.recv().await, None);
    };
    tokio::time::timeout(std::time::Duration::from_secs(5), exchange)
        .await
        .unwrap();
}

#[tokio::test]
async fn a_missing_image_fails_the_turn_instead_of_sending_text_alone() {
    use crate::conn::Opening;
    use crate::holder::{OUT, SOCK};
    use leon_core::ports::BackendCommand;

    let root = tempfile::tempdir().unwrap();
    let dir = root.path();
    std::fs::write(dir.join(OUT), "").unwrap();
    let mut listener = leon_core::ipc::Listener::bind(&dir.join(SOCK)).unwrap();
    let mut channel = super::session(Opening::Held {
        dir: dir.to_owned(),
        from: 0,
    });
    let exchange = async {
        let _connection = listener.accept().await.unwrap();
        channel
            .commands
            .send(BackendCommand::Send(leon_core::ports::Prompt {
                text: "What is [Image #1]?".into(),
                images: vec![dir.join("missing.png")],
            }))
            .unwrap();
        let Some(BackendEvent::Failed(error)) = channel.events.recv().await else {
            panic!("the missing image should fail the turn");
        };
        assert!(error.contains("could not read"), "{error}");
        assert_eq!(
            channel.events.recv().await,
            Some(BackendEvent::TurnEnded {
                stopped: false,
                usage: None
            })
        );
        drop(channel.commands);
    };
    tokio::time::timeout(std::time::Duration::from_secs(5), exchange)
        .await
        .unwrap();
}

use super::{Parser, args};

fn parse_all(lines: &str) -> Vec<BackendEvent> {
    let mut parser = Parser::default();
    lines.lines().flat_map(|l| parser.parse(l)).collect()
}

/// Recorded from Claude Code 2.1.288 (login expired, 2026-11-17): the CLI
/// reports the failure as an assistant message with an `error` field.
#[test]
fn recorded_auth_failure() {
    let events = parse_all(include_str!(
        "../../fixtures/claude/2.1.288/auth-failure.jsonl"
    ));
    assert!(matches!(&events[0], BackendEvent::Ready { cli_session } if !cli_session.is_empty()));
    assert!(matches!(&events[1], BackendEvent::Failed(text) if text.contains("authenticate")));
    assert!(matches!(
        events.last(),
        Some(BackendEvent::TurnEnded { stopped: false, .. })
    ));
}

/// Recorded from Claude Code 2.1.288 resumed on a conversation, 2026-11-23
/// (its first four lines; the turn after them in the documented shapes):
/// it first reports a background shell of the previous session, with a
/// `result` of its own (`origin: task-notification`), then answers the
/// user. Only the user's turn ends: the first result ends nothing.
#[test]
fn a_task_notification_on_resume_ends_no_turn() {
    let events = parse_all(include_str!(
        "../../fixtures/claude/2.1.288/resume-task-notification.jsonl"
    ));
    let ended: Vec<&BackendEvent> = events
        .iter()
        .filter(|e| matches!(e, BackendEvent::TurnEnded { .. }))
        .collect();
    assert_eq!(ended.len(), 1, "{events:?}");
    assert!(matches!(
        events.last(),
        Some(BackendEvent::TurnEnded { .. })
    ));
    assert!(
        events
            .iter()
            .any(|e| matches!(e, BackendEvent::Text(t) if t == "Looking at the code."))
    );
}

/// On a subscription Claude Code still says what the API would cost:
/// Leon leaves it out; with an API key it shows (USE-1).
#[test]
fn the_cost_shows_only_with_an_api_key() {
    let turn = |source: &str| {
        let lines = [
            format!(r#"{{"type":"system","subtype":"init","session_id":"s1","apiKeySource":"{source}"}}"#),
            r#"{"type":"result","subtype":"success","is_error":false,"total_cost_usd":0.016211,"usage":{"input_tokens":10,"output_tokens":3}}"#.to_owned(),
        ];
        parse_all(&lines.join("\n"))
            .into_iter()
            .find_map(|e| match e {
                BackendEvent::TurnEnded { usage, .. } => usage.and_then(|u| u.cost_usd),
                _ => None,
            })
    };
    assert_eq!(turn("none"), None);
    assert_eq!(turn("ANTHROPIC_API_KEY"), Some(0.016_211));
}

/// Documented stream-json shapes (⚠️ not recorded yet: needs a logged-in
/// CLI): text deltas, a tool call and its result, a subagent, the result.
#[test]
fn documented_turn() {
    let lines = [
        r#"{"type":"system","subtype":"init","session_id":"s1"}"#,
        r#"{"type":"stream_event","parent_tool_use_id":null,"event":{"type":"content_block_delta","delta":{"type":"text_delta","text":"Hel"}}}"#,
        r#"{"type":"assistant","parent_tool_use_id":null,"message":{"content":[{"type":"text","text":"Hello"},{"type":"tool_use","id":"t1","name":"Bash","input":{"command":"ls"}}]}}"#,
        r#"{"type":"user","parent_tool_use_id":null,"message":{"content":[{"type":"tool_result","tool_use_id":"t1","content":"a.rs","is_error":false}]}}"#,
        r#"{"type":"assistant","parent_tool_use_id":null,"message":{"content":[{"type":"tool_use","id":"t2","name":"Task","input":{"description":"explore"}}]}}"#,
        r#"{"type":"assistant","parent_tool_use_id":"t2","message":{"content":[{"type":"text","text":"inside the subagent"}]}}"#,
        r#"{"type":"user","parent_tool_use_id":null,"message":{"content":[{"type":"tool_result","tool_use_id":"t2","content":[{"type":"text","text":"done"}]}]}}"#,
        r#"{"type":"result","subtype":"success","is_error":false,"total_cost_usd":0.01,"usage":{"input_tokens":10,"cache_read_input_tokens":5,"output_tokens":3}}"#,
    ];
    let events = parse_all(&lines.join("\n"));
    let expected = [
        BackendEvent::Ready {
            cli_session: "s1".into(),
        },
        BackendEvent::TextDelta("Hel".into()),
        BackendEvent::Text("Hello".into()),
        BackendEvent::Tool {
            id: "t1".into(),
            name: "Ran".into(),
            detail: "ls".into(),
            purpose: None,
        },
        BackendEvent::ToolDone {
            id: "t1".into(),
            output: "a.rs".into(),
            failed: false,
        },
        BackendEvent::Subagents(leon_core::Subagents {
            started: 1,
            running: 1,
            doing: vec!["explore".into()],
            commands: Vec::new(),
        }),
        BackendEvent::Tool {
            id: "t2".into(),
            name: "Started a subagent".into(),
            detail: "explore".into(),
            purpose: None,
        },
        BackendEvent::ToolDone {
            id: "t2".into(),
            output: "done".into(),
            failed: false,
        },
        BackendEvent::Subagents(leon_core::Subagents {
            started: 1,
            running: 0,
            doing: Vec::new(),
            commands: Vec::new(),
        }),
        BackendEvent::TurnEnded {
            stopped: false,
            usage: Some(leon_domain::Usage {
                input_tokens: 15,
                output_tokens: 3,
                cost_usd: Some(0.01),
            }),
        },
    ];
    assert_eq!(events, expected);
}

#[test]
fn garbage_lines_are_ignored() {
    assert_eq!(parse_all("not json\n{\"type\":\"unknown\"}"), Vec::new());
}

#[test]
fn parser_handles_limits_errors_and_nested_streams() {
    let lines = [
        r#"{"type":"rate_limit_event","rate_limit_info":{"unifiedWindows":{"five_hour":{"utilization":0.5,"resetsAt":10}}}}"#,
        r#"{"type":"stream_event","parent_tool_use_id":"subagent","event":{"type":"content_block_delta","delta":{"type":"text_delta","text":"hidden"}}}"#,
        r#"{"type":"assistant","parent_tool_use_id":null,"error":"failed","message":{"content":[{"type":"text","text":"the tool failed"}]}}"#,
        r#"{"type":"result","is_error":true,"subtype":"error","result":"the turn failed"}"#,
    ];
    let events = parse_all(&lines.join("\n"));
    assert!(matches!(
        &events[0],
        BackendEvent::Limits { windows, credits: None } if windows[0].used == 50
    ));
    assert_eq!(events[1], BackendEvent::Failed("the tool failed".into()));
    assert_eq!(events[2], BackendEvent::Failed("the turn failed".into()));
    assert_eq!(
        events[3],
        BackendEvent::TurnEnded {
            stopped: false,
            usage: None
        }
    );
}

#[test]
fn a_failed_tool_result_is_preserved() {
    let lines = [
        r#"{"type":"system","subtype":"init","session_id":"s1"}"#,
        r#"{"type":"assistant","parent_tool_use_id":null,"message":{"content":[{"type":"tool_use","id":"t1","name":"Bash","input":{"command":"cargo test"}}]}}"#,
        r#"{"type":"user","parent_tool_use_id":null,"message":{"content":[{"type":"tool_result","tool_use_id":"t1","content":"compiler error","is_error":true}]}}"#,
    ];
    assert_eq!(
        parse_all(&lines.join("\n")),
        [
            BackendEvent::Ready {
                cli_session: "s1".into(),
            },
            BackendEvent::Tool {
                id: "t1".into(),
                name: "Ran".into(),
                detail: "cargo test".into(),
                purpose: None,
            },
            BackendEvent::ToolDone {
                id: "t1".into(),
                output: "compiler error".into(),
                failed: true,
            },
        ]
    );
}

#[test]
fn args_pass_every_choice_explicitly() {
    let spec = SessionSpec {
        conversation: leon_domain::ConversationId(1),
        settings: ConversationSettings {
            backend: BackendKind::ClaudeCode,
            agent: Some("planner".into()),
            model: Some("opus".into()),
            effort: Some("high".into()),
            permission: "auto".into(),
        },
        agent: Some(AgentDefinition {
            name: "planner".into(),
            description: "Plans".into(),
            instructions: "Plan.".into(),
            ..Default::default()
        }),
        working_dir: PathBuf::from("/tmp"),
        resume: Some("s1".into()),
        mcp_servers: vec![leon_domain::McpServer {
            name: "leon".into(),
            command: PathBuf::from("/bin/leon"),
            args: vec!["mcp".into()],
            env: vec![],
            trusted: true,
        }],
        sources: vec![leon_core::ports::Source {
            dir: PathBuf::from("/kit"),
            mcp_servers: Vec::new(),
        }],
        skills: Vec::new(),
        instructions: None,
        app_instructions: None,
    };
    let list = args(&spec, None);
    assert!(list.join(" ").contains("--plugin-dir /kit --resume s1"));
    let at = list.iter().position(|a| a == "--mcp-config").unwrap();
    let config: Value = serde_json::from_str(&list[at + 1]).unwrap();
    assert_eq!(
        config,
        json!({ "mcpServers": { "leon": { "command": "/bin/leon", "args": ["mcp"], "env": {} } } })
    );
    assert_eq!(list[at + 2..at + 4], ["--allowedTools", "mcp__leon"]);
    let a = list.join(" ");
    assert!(a.contains("--permission-mode auto"));
    // Questions and approvals come to Leon (CONV-9).
    assert!(a.contains("--permission-prompt-tool stdio"));
    assert!(a.contains("--model opus"));
    assert!(a.contains("--effort high"));
    assert!(a.contains("--agent planner"));
    assert!(a.contains(r#"--agents {"planner":{"description":"Plans","prompt":"Plan."}}"#));
    assert!(a.ends_with("--resume s1"));
    // An agent that may only read and search (EXT-7).
    let mut limited = spec.clone();
    if let Some(agent) = limited.agent.as_mut() {
        agent.tools = Some(vec![
            leon_domain::Capability::Read,
            leon_domain::Capability::Search,
        ]);
    }
    assert!(args(&limited, None).contains(
        &"--disallowedTools=Edit,Write,NotebookEdit,Bash,WebFetch,WebSearch,Agent,TodoWrite,TaskCreate,TaskUpdate"
            .to_owned()
    ));
    assert!(!a.contains("--disallowedTools"));
    // Shared instructions (EXT-8), as one value.
    let mut shared = spec.clone();
    shared.instructions = Some(leon_core::ports::SharedInstructions {
        file: PathBuf::from("/home/u/.agents/AGENTS.md"),
        text: "Be brief.".into(),
    });
    assert!(args(&shared, None).contains(&"--append-system-prompt=Be brief.".to_owned()));
    // Leon's rules for its tools come first (CTX-3).
    shared.app_instructions = Some("Use Leon.".into());
    assert!(
        args(&shared, None).contains(&"--append-system-prompt=Use Leon.\n\nBe brief.".to_owned())
    );
    // Leon's generic skills folder (EXT-5), as one value.
    let with_skills = args(&spec, Some(std::path::Path::new("/data/skills/claude/ab")));
    assert!(
        with_skills
            .join(" ")
            .contains("--add-dir=/data/skills/claude/ab --resume s1")
    );
}

#[test]
fn prompt_suggestions_become_suggestions() {
    let events = parse_all(
        r#"{"type":"prompt_suggestion","suggestion":"Run the tests","uuid":"u","session_id":"s"}
{"type":"prompt_suggestion","suggestion":"  "}"#,
    );
    assert_eq!(
        events,
        vec![BackendEvent::Suggestion("Run the tests".into())]
    );
}

/// The tool results of Claude Code 2.1.288's task tools, as seen in a
/// real run on 2026-11-18 (three tasks created, two moved).
#[test]
fn task_tools_make_the_plan() {
    let result = |id: &str, extra: &str| {
        format!(
            r#"{{"type":"user","parent_tool_use_id":null,"message":{{"content":[{{"type":"tool_result","tool_use_id":"{id}","content":"ok"}}]}},"tool_use_result":{extra}}}"#
        )
    };
    let lines = [
        result("t1", r#"{"task":{"id":"1","subject":"alpha"}}"#),
        result("t2", r#"{"task":{"id":"2","subject":"beta"}}"#),
        result("t3", r#"{"task":{"id":"3","subject":"gamma"}}"#),
        result(
            "t4",
            r#"{"success":true,"taskId":"1","updatedFields":["status"],"statusChange":{"from":"pending","to":"completed"}}"#,
        ),
        result(
            "t5",
            r#"{"success":true,"taskId":"2","updatedFields":["status"],"statusChange":{"from":"pending","to":"in_progress"}}"#,
        ),
    ];
    let plans: Vec<Vec<PlanStep>> = parse_all(&lines.join("\n"))
        .into_iter()
        .filter_map(|e| match e {
            BackendEvent::Plan(steps) => Some(steps),
            _ => None,
        })
        .collect();
    assert_eq!(plans.len(), 5);
    assert_eq!(
        plans.last().unwrap(),
        &[
            PlanStep::new("alpha", StepStatus::Done),
            PlanStep::new("beta", StepStatus::InProgress),
            PlanStep::new("gamma", StepStatus::Pending),
        ]
    );

    let deleted = format!(
        "{}\n{}",
        result("t6", r#"{"task":{"id":"4","subject":"remove me"}}"#),
        result(
            "t7",
            r#"{"success":true,"taskId":"4","statusChange":{"to":"deleted"}}"#,
        )
    );
    let plans: Vec<Vec<PlanStep>> = parse_all(&deleted)
        .into_iter()
        .filter_map(|e| match e {
            BackendEvent::Plan(steps) => Some(steps),
            _ => None,
        })
        .collect();
    assert_eq!(plans.last(), Some(&Vec::new()));
}

#[test]
fn forwarding_stops_when_the_receiver_is_gone() {
    let (sender, mut receiver) = tokio::sync::mpsc::unbounded_channel();
    assert!(super::forward(
        &sender,
        vec![BackendEvent::Text("hello".into())]
    ));
    assert_eq!(
        receiver.try_recv().unwrap(),
        BackendEvent::Text("hello".into())
    );
    drop(receiver);
    assert!(!super::forward(
        &sender,
        vec![BackendEvent::Text("gone".into())]
    ));
}
