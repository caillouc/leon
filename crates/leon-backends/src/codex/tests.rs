use std::path::PathBuf;

use leon_core::ports::{AgentDefinition, BackendCommand, BackendEvent, SessionSpec};
use leon_domain::Capability;
use leon_domain::{BackendKind, ConversationSettings, PlanStep, StepStatus, Usage};
use serde_json::{Value, json};

use super::{Session, changed_paths, command_text};

fn spec(resume: Option<&str>) -> SessionSpec {
    SessionSpec {
        conversation: leon_domain::ConversationId(1),
        settings: ConversationSettings {
            backend: BackendKind::Codex,
            agent: Some("coder".into()),
            model: Some("gpt-6-luna".into()),
            effort: Some("low".into()),
            permission: "auto".into(),
        },
        agent: Some(AgentDefinition {
            name: "coder".into(),
            description: String::new(),
            instructions: "Write code.".into(),
            ..Default::default()
        }),
        working_dir: PathBuf::from("/tmp/project"),
        resume: resume.map(str::to_owned),
        mcp_servers: Vec::new(),
        sources: Vec::new(),
        skills: Vec::new(),
        instructions: None,
        app_instructions: None,
    }
}

#[test]
fn app_tools_go_in_the_thread_config() {
    let mut with_tools = spec(None);
    with_tools.mcp_servers = vec![leon_domain::McpServer {
        name: "leon".into(),
        command: PathBuf::from("/bin/leon"),
        args: vec!["mcp".into()],
        env: vec![],
        trusted: true,
    }];
    let (session, _) = Session::new(&with_tools, None);
    assert_eq!(
        session.thread_request.1["config"]["mcp_servers"]["leon"]["command"],
        "/bin/leon"
    );
    let (session, _) = Session::new(&spec(None), None);
    assert!(session.thread_request.1.get("config").is_none());

    with_tools.sources.push(leon_core::ports::Source {
        dir: PathBuf::from("/kit"),
        mcp_servers: vec![leon_domain::McpServer {
            name: "review".into(),
            command: PathBuf::from("/bin/review"),
            args: Vec::new(),
            env: vec![("MODE".into(), "check".into())],
            trusted: false,
        }],
    });
    let (session, _) = Session::new(&with_tools, None);
    assert_eq!(
        session.thread_request.1["config"]["mcp_servers"]["review"]["command"],
        "/bin/review"
    );
}

#[test]
fn an_agent_without_edit_and_execute_reads_only() {
    let mut limited = spec(None);
    if let Some(agent) = limited.agent.as_mut() {
        agent.tools = Some(vec![Capability::Read, Capability::Search, Capability::Web]);
    }
    let (session, _) = Session::new(&limited, None);
    let params = &session.thread_request.1;
    assert_eq!(params["sandbox"], "read-only");
    assert_eq!(
        params["config"],
        json!({ "features": { "shell_tool": false, "multi_agent": false } })
    );
    // No `tools`: the permission's sandbox, no config.
    let (session, _) = Session::new(&spec(None), None);
    assert_eq!(session.thread_request.1["sandbox"], "workspace-write");
    assert!(session.thread_request.1.get("config").is_none());

    if let Some(agent) = limited.agent.as_mut() {
        agent.tools = Some(vec![Capability::Read, Capability::Search]);
    }
    let (session, _) = Session::new(&limited, None);
    assert_eq!(session.thread_request.1["config"]["web_search"], "disabled");
}

#[test]
fn the_skills_folder_is_set_before_the_thread_starts() {
    let dir = std::path::Path::new("/data/skills/codex/ab");
    let (mut session, first) = Session::new(&spec(None), Some(dir));
    let (_, sent) = session.handle(&json!({ "id": first[0]["id"], "result": {} }));
    let methods: Vec<_> = sent.iter().map(|m| m["method"].clone()).collect();
    assert_eq!(methods, ["initialized", "skills/extraRoots/set"]);
    assert_eq!(
        sent[1]["params"],
        json!({ "extraRoots": ["/data/skills/codex/ab"] })
    );
    let (_, sent) = session.handle(&json!({ "id": sent[1]["id"], "result": {} }));
    assert_eq!(sent[0]["method"], "thread/start");
}

/// Replays the recorded Codex 0.160.0 exchange ("Reply with the single
/// word: pong"), answering requests in the order the probe sent them.
#[test]
fn recorded_pong_turn() {
    let (mut session, first) = Session::new(&spec(None), None);
    assert_eq!(first[0]["method"], "initialize");
    let mut events = Vec::new();
    let mut sent = first;
    for line in include_str!("../../fixtures/codex/0.160.0/pong.jsonl").lines() {
        let mut msg: Value = serde_json::from_str(line).unwrap();
        // The probe's ids differ from ours: map responses onto our requests.
        if msg.get("result").is_some() {
            let ours = match msg["id"].as_i64() {
                Some(1) => 1,
                Some(3) => 2,
                Some(4) => 3,
                _ => continue,
            };
            msg["id"] = json!(ours);
        }
        let (new_events, replies) = session.handle(&msg);
        events.extend(new_events);
        sent.extend(replies);
        if events.len() == 1 && sent.iter().all(|m| m["method"] != "turn/start") {
            sent.extend(session.command(BackendCommand::Send(
                "Reply with the single word: pong".into(),
            )));
        }
    }
    let methods: Vec<&str> = sent.iter().filter_map(|m| m["method"].as_str()).collect();
    assert_eq!(
        methods,
        ["initialize", "initialized", "thread/start", "turn/start"]
    );
    let thread_start = &sent[2]["params"];
    assert_eq!(thread_start["approvalPolicy"], "never");
    assert_eq!(thread_start["sandbox"], "workspace-write");
    assert_eq!(thread_start["developerInstructions"], "Write code.");
    // `~/.agents/AGENTS.md` comes first (EXT-8).
    let mut shared = spec(None);
    shared.instructions = Some(leon_core::ports::SharedInstructions {
        file: PathBuf::from("/home/u/.agents/AGENTS.md"),
        text: "Be brief.".into(),
    });
    shared.app_instructions = Some("Use Leon.".into());
    let (session, _) = Session::new(&shared, None);
    assert_eq!(
        session.thread_request.1["developerInstructions"],
        "Use Leon.\n\nBe brief.\n\nWrite code."
    );
    assert_eq!(sent[3]["params"]["effort"], "low");
    assert_eq!(
        events,
        [
            BackendEvent::Ready {
                cli_session: "01a1eae8-c129-7a31-87d0-bd637eb17aa5".into()
            },
            BackendEvent::TextDelta("pong".into()),
            BackendEvent::Text("pong".into()),
            // Its free plan's 30-day window (DOCTOR-2).
            BackendEvent::Limits {
                windows: vec![leon_domain::LimitWindow {
                    minutes: 43_200,
                    used: 1,
                    resets_at: Some(1_797_093_720_000),
                    model: None,
                }],
                credits: None,
            },
            BackendEvent::TurnEnded {
                stopped: false,
                usage: Some(Usage {
                    input_tokens: 15963,
                    output_tokens: 5,
                    cost_usd: None
                })
            },
        ]
    );
}

/// Each image of the message goes as a `localImage` input, its path,
/// before the text (CONV-18).
#[test]
fn images_go_as_local_images() {
    let (mut session, _) = Session::new(&spec(None), None);
    session.handle(&json!({ "id": 1, "result": {} }));
    session.handle(&json!({ "id": 2, "result": { "thread": { "id": "t-9" } } }));
    let sent = session.command(BackendCommand::Send(super::Prompt {
        text: "What is [Image #1]?".into(),
        images: vec!["/data/images/3/1.png".into()],
    }));
    assert_eq!(
        sent[0]["params"]["input"],
        json!([
            { "type": "localImage", "path": "/data/images/3/1.png" },
            { "type": "text", "text": "What is [Image #1]?" }
        ])
    );
}

#[test]
fn resume_uses_thread_resume() {
    let (mut session, _) = Session::new(&spec(Some("t-1")), None);
    let (_, replies) = session.handle(&json!({ "id": 1, "result": {} }));
    assert_eq!(replies[1]["method"], "thread/resume");
    assert_eq!(replies[1]["params"]["threadId"], "t-1");
}

#[test]
fn messages_before_the_thread_are_queued() {
    let (mut session, _) = Session::new(&spec(None), None);
    assert_eq!(
        session.command(BackendCommand::Send("hi".into())),
        [] as [serde_json::Value; 0]
    );
    session.handle(&json!({ "id": 1, "result": {} }));
    let (events, replies) =
        session.handle(&json!({ "id": 2, "result": { "thread": { "id": "t-9" } } }));
    assert_eq!(
        events,
        [BackendEvent::Ready {
            cli_session: "t-9".into()
        }]
    );
    assert_eq!(replies[0]["method"], "turn/start");
    assert_eq!(replies[0]["params"]["input"][0]["text"], "hi");
}

#[test]
fn a_rejected_turn_ends_the_turn() {
    let (mut session, _) = Session::new(&spec(None), None);
    let turn = session.turn_start("t-9", &"hi".into());
    let (events, replies) = session.handle(&json!({
        "id": turn["id"],
        "error": { "code": -32000, "message": "turn refused" }
    }));
    assert_eq!(replies, Vec::<Value>::new());
    assert_eq!(
        events,
        [
            BackendEvent::Failed("turn refused".into()),
            BackendEvent::TurnEnded {
                stopped: false,
                usage: None,
            },
        ]
    );
}

/// A `turn/start` sent while an approval waits mid-turn: refused, it leaves
/// that turn running and its approval answerable.
#[test]
fn a_turn_refused_while_one_runs_leaves_it_running() {
    let (mut session, _) = Session::new(&spec(None), None);
    session.thread = Some("t-9".into());
    session.handle(&json!({ "method": "turn/started", "params": { "turn": { "id": "turn-1" } } }));
    let (events, _) = session.handle(&json!({
        "id": 7, "method": "item/commandExecution/requestApproval", "params": { "command": "rm -rf build" }
    }));
    let BackendEvent::Question { id, .. } = &events[0] else {
        panic!("{events:?}")
    };
    let sent = session.command(BackendCommand::Send("also this".into()));
    let (events, _) = session.handle(&json!({
        "id": sent[0]["id"],
        "error": { "code": -32000, "message": "turn refused" }
    }));
    assert_eq!(events, [BackendEvent::Failed("turn refused".into())]);
    let replies = session.command(BackendCommand::Answer {
        id: id.clone(),
        answer: "Allow once".into(),
    });
    assert_eq!(replies[0]["result"]["decision"], "accept");
}

#[test]
fn protocol_errors_and_missing_thread_ids_fail_cleanly() {
    let (mut session, _) = Session::new(&spec(None), None);
    let (events, replies) = session.handle(&json!({ "id": 404, "error": {} }));
    assert_eq!(replies, Vec::<Value>::new());
    assert_eq!(
        events,
        [BackendEvent::Failed("Codex refused a request".into())]
    );

    let (mut session, _) = Session::new(&spec(None), None);
    let (_, init) = session.handle(&json!({ "id": 1, "result": {} }));
    let (events, replies) = session.handle(&json!({
        "id": init[1]["id"],
        "result": {}
    }));
    assert_eq!(replies, Vec::<Value>::new());
    assert_eq!(
        events,
        [BackendEvent::Failed("Codex did not return a thread".into())]
    );
}

#[test]
fn approvals_become_questions_and_answers_go_back() {
    let (mut session, _) = Session::new(&spec(None), None);
    let (events, _) = session.handle(&json!({
        "id": 7, "method": "item/commandExecution/requestApproval", "params": { "command": "rm -rf build" }
    }));
    let BackendEvent::Question { id, detail, .. } = &events[0] else {
        panic!("{events:?}")
    };
    assert_eq!(detail, "rm -rf build");
    let replies = session.command(BackendCommand::Answer {
        id: id.clone(),
        answer: "Allow once".into(),
    });
    assert_eq!(
        replies[0],
        json!({ "jsonrpc": "2.0", "id": 7, "result": { "decision": "accept" } })
    );

    let (events, _) = session.handle(&json!({
        "id": 8,
        "method": "item/fileChange/requestApproval",
        "params": { "reason": "update lockfile" }
    }));
    let BackendEvent::Question {
        id,
        title,
        detail,
        options,
        ..
    } = &events[0]
    else {
        panic!("{events:?}")
    };
    assert_eq!(title, "Apply these file changes?");
    assert_eq!(detail, "update lockfile");
    assert_eq!(options, &["Allow once", "Deny"]);
    let replies = session.command(BackendCommand::Answer {
        id: id.clone(),
        answer: "Deny".into(),
    });
    assert_eq!(replies[0]["result"]["decision"], "decline");
    assert_eq!(
        session.command(BackendCommand::Answer {
            id: "codex-missing".into(),
            answer: "Allow once".into(),
        }),
        Vec::<Value>::new()
    );

    let (events, replies) = session.handle(&json!({
        "id": 9,
        "method": "unknown/request",
        "params": {}
    }));
    assert_eq!(events, Vec::<BackendEvent>::new());
    assert_eq!(replies, Vec::<Value>::new());
}

#[test]
fn interrupt_and_queue_commands_follow_session_state() {
    let (mut session, _) = Session::new(&spec(None), None);
    assert_eq!(
        session.command(BackendCommand::Interrupt),
        Vec::<Value>::new()
    );
    session.thread = Some("thread-1".into());
    session.turn = Some("turn-1".into());
    let replies = session.command(BackendCommand::Interrupt);
    assert_eq!(replies[0]["method"], "turn/interrupt");
    assert_eq!(
        replies[0]["params"],
        json!({ "threadId": "thread-1", "turnId": "turn-1" })
    );
}

#[test]
fn commands_and_failures_map_to_events() {
    let (mut session, _) = Session::new(&spec(None), None);
    let started = json!({ "method": "item/started", "params": { "item": { "type": "commandExecution", "id": "c1", "command": "cargo test" } } });
    let done = json!({ "method": "item/completed", "params": { "item": { "type": "commandExecution", "id": "c1", "aggregatedOutput": "ok", "exitCode": 1 } } });
    let failed = json!({ "method": "turn/completed", "params": { "turn": { "status": "failed", "error": { "message": "boom" } } } });
    assert_eq!(
        session.handle(&started).0,
        [BackendEvent::Tool {
            id: "c1".into(),
            name: "Ran".into(),
            detail: "cargo test".into(),
            purpose: None,
        }]
    );
    assert_eq!(
        session.handle(&done).0,
        [BackendEvent::ToolDone {
            id: "c1".into(),
            output: "ok".into(),
            failed: true
        }]
    );
    assert_eq!(
        session.handle(&failed).0,
        [
            BackendEvent::Failed("boom".into()),
            BackendEvent::TurnEnded {
                stopped: false,
                usage: None
            }
        ]
    );
}

#[test]
fn mcp_web_and_collaboration_items_have_terminal_events() {
    let (mut session, _) = Session::new(&spec(None), None);
    let mcp = json!({ "method": "item/started", "params": { "item": {
        "type": "mcpToolCall", "id": "m1", "server": "review", "tool": "check", "arguments": { "path": "src" }
    } } });
    assert!(matches!(
        session.handle(&mcp).0.as_slice(),
        [BackendEvent::Tool { name, detail, .. }] if name == "review.check" && detail.contains("src")
    ));
    let mcp_done = json!({ "method": "item/completed", "params": { "item": {
        "type": "mcpToolCall", "id": "m1", "status": "declined"
    } } });
    assert!(matches!(
        session.handle(&mcp_done).0.as_slice(),
        [BackendEvent::ToolDone { failed: true, .. }]
    ));

    let web = json!({ "method": "item/started", "params": { "item": {
        "type": "webSearch", "id": "w1", "query": "rust testing"
    } } });
    assert_eq!(
        session.handle(&web).0,
        [BackendEvent::Tool {
            id: "w1".into(),
            name: "Searched the web".into(),
            detail: "rust testing".into(),
            purpose: None,
        }]
    );
    let web_done = json!({ "method": "item/completed", "params": { "item": {
        "type": "webSearch", "id": "w1", "status": "completed"
    } } });
    assert!(matches!(
        session.handle(&web_done).0.as_slice(),
        [BackendEvent::ToolDone { failed: false, .. }]
    ));

    let collab = json!({ "method": "item/started", "params": { "item": {
        "type": "collabAgentToolCall", "id": "a1"
    } } });
    assert_eq!(
        session.handle(&collab).0,
        [BackendEvent::Subagents(leon_core::Subagents {
            started: 1,
            running: 1,
            doing: Vec::new(),
            commands: Vec::new(),
        })]
    );
    let collab_done = json!({ "method": "item/completed", "params": { "item": {
        "type": "collabAgentToolCall", "id": "a1"
    } } });
    assert_eq!(
        session.handle(&collab_done).0,
        [BackendEvent::Subagents(leon_core::Subagents {
            started: 1,
            running: 0,
            doing: Vec::new(),
            commands: Vec::new(),
        })]
    );
    assert_eq!(
        session
            .handle(&json!({ "method": "item/completed", "params": { "item": {
                "type": "collabAgentToolCall", "id": "missing"
            } } }))
            .0,
        Vec::<BackendEvent>::new()
    );
}

#[test]
fn limits_errors_and_turn_statuses_are_normalized() {
    let (mut session, _) = Session::new(&spec(None), None);
    let limits = json!({
        "method": "account/rateLimits/updated",
        "params": { "rateLimits": {
            "primary": { "usedPercent": 25.0, "windowDurationMins": 60, "resetsAt": 1_800_000_000 },
            "secondary": { "usedPercent": 2.0, "windowDurationMins": 10080, "resetsAt": 1_800_000_100 }
        } }
    });
    assert!(matches!(
        session.handle(&limits).0.as_slice(),
        [BackendEvent::Limits { .. }]
    ));

    let retrying = json!({ "method": "error", "params": { "willRetry": true, "error": { "message": "retry" } } });
    assert_eq!(session.handle(&retrying).0, Vec::<BackendEvent>::new());
    let terminal = json!({ "method": "error", "params": { "willRetry": false, "error": {} } });
    assert_eq!(
        session.handle(&terminal).0,
        [BackendEvent::Failed("Codex error".into())]
    );

    session.usage = Some(Usage {
        input_tokens: 4,
        output_tokens: 2,
        cost_usd: None,
    });
    let ended = json!({ "method": "turn/completed", "params": {
        "turn": { "status": "interrupted" }
    } });
    assert_eq!(
        session.handle(&ended).0,
        [BackendEvent::TurnEnded {
            stopped: true,
            usage: Some(Usage {
                input_tokens: 4,
                output_tokens: 2,
                cost_usd: None,
            }),
        }]
    );
    assert_eq!(
        session
            .handle(&json!({ "method": "item/completed", "params": { "item": {
                "type": "agentMessage", "id": "empty", "text": "  "
            } } }))
            .0,
        Vec::<BackendEvent>::new()
    );
}

#[test]
fn command_and_change_details_are_safe_for_nonstandard_shapes() {
    assert_eq!(command_text(&json!(["git", "status"])), "git status");
    assert_eq!(command_text(&Value::Null), "");
    assert_eq!(
        changed_paths(&json!([{ "path": "/a" }, { "other": true }])),
        "/a"
    );
    assert_eq!(changed_paths(&Value::Null), "");
}

/// A file change names its files, so Leon follows the folders an agent
/// works in (CTX-2).
#[test]
fn file_changes_name_their_files() {
    let (mut session, _) = Session::new(&spec(None), None);
    let started = json!({ "method": "item/started", "params": { "item": { "type": "fileChange", "id": "f1",
        "changes": [{ "path": "/r/a.rs" }, { "path": "/r/b.rs" }] } } });
    assert_eq!(
        session.handle(&started).0,
        [
            BackendEvent::Tool {
                id: "f1".into(),
                name: "Edited".into(),
                detail: "/r/a.rs, /r/b.rs".into(),
                purpose: None,
            },
            BackendEvent::FilesChanged(vec![PathBuf::from("/r/a.rs"), PathBuf::from("/r/b.rs")]),
        ]
    );
}

#[test]
fn plan_updates_become_the_plan() {
    let (mut session, _) = Session::new(&spec(None), None);
    let update = json!({ "method": "turn/plan/updated", "params": {
        "threadId": "t", "turnId": "u", "explanation": null,
        "plan": [
            { "step": "Read the retry code", "status": "completed" },
            { "step": "Cap the delay", "status": "inProgress" },
            { "step": "Add a test", "status": "pending" }
        ]
    } });
    assert_eq!(
        session.handle(&update).0,
        [BackendEvent::Plan(vec![
            PlanStep::new("Read the retry code", StepStatus::Done),
            PlanStep::new("Cap the delay", StepStatus::InProgress),
            PlanStep::new("Add a test", StepStatus::Pending),
        ])]
    );
}

/// Codex's approval decision takes no text: the user's own words decline,
/// even when they start like the allow option (CONV-9).
#[test]
fn typed_words_decline_an_approval() {
    let (mut session, _) = Session::new(&spec(None), None);
    let (events, _) = session.handle(&json!({
        "id": 7, "method": "item/commandExecution/requestApproval", "params": { "command": "rm -rf build" }
    }));
    let BackendEvent::Question { id, .. } = &events[0] else {
        panic!("{events:?}")
    };
    let replies = session.command(BackendCommand::Answer {
        id: id.clone(),
        answer: "Allow it, but keep the cache".into(),
    });
    assert_eq!(replies[0]["result"]["decision"], "decline");
}
