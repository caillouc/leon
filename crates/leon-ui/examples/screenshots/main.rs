//! Renders Leon's main screens offscreen with sample data and saves them as
//! PNG files. `cargo run -p leon-ui --example screenshots --features preview
//! -- <folder>`; with `--bench` after the folder, times the game's frames
//! over the shots named (GAME-1); with `--readme`, renders the README's two
//! pictures from their own sample (`readme.rs`).

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

use leon_core::ports::{AgentDefinition, BackendOptions, SlashCommand};
use leon_core::{ConversationView, Detail, FlowView, Question, Snapshot, TranscriptView};
use leon_domain::{
    AskedQuestion, BackendKind, Conversation, ConversationId, ConversationSettings, Entry, Flow,
    FlowId, PlanStep, Project, ProjectId, Settings, Status, StepStatus, TimedEntry, Usage,
};
use leon_ui::preview::{Shot, capture};

mod readme;
mod repo;
mod workspace;

fn models(items: &[(&str, &str)]) -> Vec<leon_core::ports::ModelOption> {
    items
        .iter()
        .map(|(id, label)| leon_core::ports::ModelOption {
            aliases: Vec::new(),
            id: (*id).into(),
            label: (*label).into(),
            efforts: Vec::new(),
        })
        .collect()
}

/// To-dos of the first two flows, one added by an agent, one done, one
/// with a long when and a what of several lines (TODO-1).
fn todos() -> Vec<leon_domain::Todo> {
    let todo = |id, flow, (when, what): (&str, &str), done, by: Option<i64>| leon_domain::Todo {
        id: leon_domain::TodoId(id),
        flow: FlowId(flow),
        when: when.into(),
        what: what.into(),
        done,
        by: by.map(ConversationId),
        // Added a day apart, the first 3 days ago (open since, TODO-3).
        added_at: hours_ago(24 * (4 - id)),
    };
    vec![
        todo(
            1,
            1,
            ("Once the deploy is done", "Run the backfill"),
            false,
            None,
        ),
        todo(
            2,
            1,
            (
                "After the release sign-off, outside the nightly test runs and the morning deploy window",
                "Merge #412, then:\n- close the release issue\n- tell the team the fix is live",
            ),
            false,
            Some(1),
        ),
        todo(3, 1, ("", "Tell support about the new delay"), true, None),
        todo(4, 2, ("Next Monday", "Rotate the token"), false, None),
        todo(
            5,
            2,
            (
                "Once the deploy is green",
                "Run:\n```sh\nleon-cli migrate --env prod\n```\nthen tell `#ops`.",
            ),
            false,
            Some(5),
        ),
    ]
}

/// A mouse pressed at `x`, `y` then moved down `step` a frame, and a little
/// to the right, ten times.
fn down_and_right(x: f32, y: f32, step: f32) -> Vec<(f32, f32)> {
    let mut path = vec![(x, y), (x + 1., y + 2.)];
    path.extend((1..=10_u8).map(|i| {
        let i = f32::from(i);
        (x + 1. + 3. * i, y + 2. + step * i)
    }));
    path
}

fn strings(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| (*s).to_owned()).collect()
}

fn conversation(
    id: i64,
    flow: i64,
    agent: &str,
    backend: BackendKind,
    status: Status,
) -> ConversationView {
    ConversationView {
        conversation: Conversation {
            id: ConversationId(id),
            flow: FlowId(flow),
            // The planner (1) starts two coders (2, 5) and two reviewers
            // (4, 6); the user also asks the second reviewer directly.
            started_by: match id {
                2 | 4 | 5 | 6 => Some(ConversationId(1)),
                _ => None,
            },
            continues: None,
            settings: ConversationSettings {
                backend,
                agent: Some(agent.to_owned()),
                model: Some("claude-opus-5-5".to_owned()),
                effort: Some("high".to_owned()),
                permission: "auto".to_owned(),
            },
            working_dir: PathBuf::from("/code/payments-api/.worktrees/fix-webhook-retry"),
            cli_session: Some("s".to_owned()),
            // The reviewer's answer to the user is not read yet.
            unread: id == 4,
            folder: None,
            tab_closed: false,
            failed: false,
            stopped: false,
        },
        status,
        subagents: if id == 1 {
            leon_core::Subagents {
                started: 2,
                running: 1,
                doing: vec!["Find where retries stop: Read src/webhooks/retry.rs".into()],
                commands: vec!["Run the full test suite".into()],
            }
        } else {
            leon_core::Subagents::default()
        },
        plan: if id == 1 {
            vec![
                PlanStep::new("Find where retries stop", StepStatus::Done),
                PlanStep::new("Raise the window to 15 minutes", StepStatus::Done),
                PlanStep::new("Cap each delay at 2 minutes", StepStatus::InProgress),
                PlanStep::new("Test the delay sequence", StepStatus::Pending),
            ]
        } else {
            Vec::new()
        },
        question: (id == 3).then(|| Question {
            id: "q".into(),
            title: "Access paths outside trusted directories".into(),
            detail: "$ cd /code/api && git worktree add -q ../api-fix -b fix origin/main && cd \
                     ../api-fix && make sync >/tmp/sync.log 2>&1; git log --oneline -1\n\
                     /code/api-fix/sync\n/code/api-fix/log"
                .into(),
            options: strings(&["Allow once", "Always allow", "Deny"]),
            typed: false,
        }),
        suggestions: if id == 3 {
            strings(&["Run the tests", "Open a draft PR"])
        } else {
            Vec::new()
        },
        // Named as the core names them: two coders, two reviewers in
        // the first flow.
        name: match id {
            5 => "coder 2".into(),
            6 => "reviewer 2".into(),
            _ => agent.into(),
        },
        // The second coder and reviewer work on the web dashboard (CTX-2).
        folder: match id {
            1 | 2 | 4 => Some(repo::API.into()),
            5 | 6 => Some(repo::WEB.into()),
            _ => None,
        },
        // The planner waits for the second reviewer's report.
        waiting_for: if id == 1 {
            vec![ConversationId(6)]
        } else {
            Vec::new()
        },
        // Two messages the user wrote while the planner works (CONV-19).
        queued: if id == 1 {
            vec![
                ("Also check the retry tests".into(), Vec::new()),
                ("and update the docs once done".into(), Vec::new()),
            ]
        } else {
            Vec::new()
        },
        // The release notes' writer asked six questions (CONV-25).
        asked: if id == 7 { asked() } else { Vec::new() },
    }
}

/// A question an agent asks (CONV-25).
fn q(number: u32, title: &str, context: Option<&str>, choices: &[&str]) -> AskedQuestion {
    AskedQuestion {
        number,
        title: title.into(),
        context: context.map(Into::into),
        choices: strings(choices),
    }
}

/// What the release notes' writer asks before it finishes (CONV-25).
fn asked() -> Vec<AskedQuestion> {
    vec![
        q(
            1,
            "List the webhook retry change as a fix or as new behaviour?",
            Some(
                "Retries now run for 15 minutes instead of 30 s: integrators may see later deliveries.",
            ),
            &["As a fix", "As new behaviour"],
        ),
        q(
            2,
            "Which version is it?",
            Some("The last tag is v2.2.4; one config key was renamed."),
            &["v2.3.0", "v3.0.0"],
        ),
        q(
            3,
            "Credit outside contributors by name?",
            Some("Two of the 14 merged pull requests come from outside the team."),
            &["Yes", "No"],
        ),
        q(
            4,
            "Include the TOML config migration?",
            Some("It changes nothing for users until v2.4."),
            &["Leave it out", "One line under Internal"],
        ),
        q(
            5,
            "Where do the notes go?",
            None,
            &["CHANGELOG.md", "GitHub release", "Both"],
        ),
        q(
            6,
            "Anything to hold back until the security advisory is public?",
            None,
            &[],
        ),
    ]
}

/// Twenty questions, as many as `ask_questions` takes: the first at the
/// longest title and context, with eight choices of the longest.
fn twenty() -> Vec<AskedQuestion> {
    let choices = [
        "Drop it in v2.3 and say so at the top of the notes, with the migration guide's link",
        "Keep it in v2.3, mark it deprecated in the notes, and drop it in v2.4 without notice",
        "Keep it until the three sandbox integrators confirm they moved to `retry-after-ms`",
        "Keep it for good: 24 bytes per payload are not worth breaking anyone, even in sandbox",
        "Drop it for new webhooks only; webhooks created before v2.3 keep sending the header",
        "Ask the integrations team first and leave the line out of the notes until they answer",
        "Drop it, and add a one-month grace period where it is sent only when a client asks",
        "Move the decision to the v2.4 notes and leave the header untouched in this release",
    ];
    let mut all = vec![q(
        1,
        "Keep the deprecated `retry_after` header in the webhook payload for integrators still on \
         version 1 of the API, or drop it in v2.3 now that every documented client reads \
         `retry-after-ms` instead, as the migration guide published with v2.0 asked them to?",
        Some(
            "Three integrators still sent requests that read `retry_after` last month, all of \
             them on the sandbox; the production logs show none since August. Dropping it \
             shrinks each payload by 24 bytes and removes the last v1 field.",
        ),
        &choices,
    )];
    all.extend(asked().into_iter().map(|a| AskedQuestion {
        number: a.number + 1,
        ..a
    }));
    all.extend((8..=20).map(|n| {
        q(
            n,
            &format!("Name pull request #{} in the notes?", 400 + n),
            None,
            &["Yes", "No"],
        )
    }));
    all
}

fn flow(id: i64, project: i64, title: &str, unread: bool, pinned: bool) -> Flow {
    Flow {
        id: FlowId(id),
        project: ProjectId(project),
        title: title.into(),
        pinned,
        archived: None,
        unread,
        updated_at: hours_ago(id * 5),
        // The first flow works in two repositories (CTX-2).
        folders: if id == 1 {
            vec![repo::API.into(), repo::WEB.into()]
        } else {
            Vec::new()
        },
        // The first flow was started for issue #401; a first pull request
        // of it is merged.
        links: if id == 1 {
            vec![
                leon_domain::GhRef::issue("acme/payments-api", 401),
                leon_domain::GhRef::pull_request("acme/payments-api", 398),
                leon_domain::GhRef::pull_request("acme/payments-api", 412),
                leon_domain::GhRef::pull_request("acme/web-dashboard", 77),
                leon_domain::GhRef::issue("acme/web-dashboard", 31),
                leon_domain::GhRef::issue("acme/payments-api", 395),
            ]
        } else {
            Vec::new()
        },
        // Its agents marked a merge order (GH-10): #398, then #412, then the
        // dashboard's #77; and an issue order: #395 (closed), then #401,
        // then the dashboard's #31. The other flows have none: their Info is
        // as before.
        after: if id == 1 {
            let mark = |link, after| leon_domain::LinkAfter { link, after };
            let api = |n| leon_domain::GhRef::pull_request("acme/payments-api", n);
            let web = leon_domain::GhRef::pull_request("acme/web-dashboard", 77);
            let issue = |n| leon_domain::GhRef::issue("acme/payments-api", n);
            vec![
                mark(api(412), api(398)),
                mark(web, api(412)),
                mark(issue(401), issue(395)),
                mark(
                    leon_domain::GhRef::issue("acme/web-dashboard", 31),
                    issue(401),
                ),
            ]
        } else {
            Vec::new()
        },
        todo_position: id,
        map: false,
    }
}

/// A time `hours` before now, Unix milliseconds.
pub fn hours_ago(hours: i64) -> i64 {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX));
    now - hours * 3_600_000
}

/// An entry from two minutes ago: a command still running shows "2m".
fn timed(entry: Entry) -> TimedEntry {
    TimedEntry {
        at: hours_ago(0) - 2 * 60_000,
        entry,
    }
}

/// Transcripts of the sample conversations.
fn transcripts() -> HashMap<ConversationId, Arc<TranscriptView>> {
    let transcript = vec![
        timed(Entry::User { text: "/ticket 398 webhook retries give up after 30 seconds".into() }),
        timed(Entry::Tool { id: "1".into(), name: "Read".into(), detail: "src/webhooks/retry.rs".into(), purpose: None, output: Some("…".into()), failed: false }),
        timed(Entry::Agent { text: "The window is a constant: checking the tests that pin it.".into() }),
        timed(Entry::Tool { id: "2".into(), name: "Ran".into(), detail: "cargo test -p webhooks --test webhook_retry -- --nocapture delay_sequence attempt_zero 2>&1 | tail -20 && git -C ~/src/webhooks diff --stat origin/main".into(), purpose: Some("Run the retry tests".into()), output: Some("test result: ok. 6 passed".into()), failed: false }),
        timed(Entry::Agent {
            text: "**Recap.** Deliveries stop retrying after 30 s (`MAX_ELAPSED` in `src/webhooks/retry.rs:13`).\n\n**Plan**\n1. Raise the retry window to 15 minutes.\n2. Cap each delay at 2 minutes.\n3. Test the delay sequence.\n\n| File | Change | Risk |\n|---|---|---|\n| `src/webhooks/retry.rs` | cap each delay at 2 minutes | low |\n| `src/webhooks/mod.rs` | retry for 15 minutes | medium |\n| `tests/webhook_retry.rs` | delay sequence, attempt 0 | none |\n\n```rust\nconst MAX_DELAY: Duration = Duration::from_secs(120);\n```\n\n**TLDR:** retries stop at 30 s; the plan raises the window to 15 minutes. Approve it to start.".into(),
        }),
        timed(Entry::TurnEnd { usage: Some(Usage { input_tokens: 41_200, output_tokens: 1_830, cost_usd: Some(0.42) }) }),
        timed(Entry::User { text: "Go ahead".into() }),
        timed(Entry::FromAgent {
            from: ConversationId(4),
            text: "Before you merge: add a test for attempt 0.".into(),
            answer: false,
        }),
        timed(Entry::FromAgent {
            from: ConversationId(2),
            text: "Done: the window is 15 minutes and each delay is capped at 2 minutes.".into(),
            answer: true,
        }),
        timed(Entry::Notice { text: "From your next message: model sonnet.".into() }),
        timed(Entry::Tool { id: "3".into(), name: "Edited".into(), detail: "src/webhooks/retry.rs".into(), purpose: None, output: None, failed: false }),
    ];
    let mut transcripts = HashMap::new();
    transcripts.insert(
        ConversationId(1),
        Arc::new(TranscriptView {
            entries: Arc::new(transcript.clone()),
            partial: Some("Editing the retry loop: the delay now".into()),
        }),
    );
    transcripts.insert(ConversationId(4), review());
    transcripts.insert(
        ConversationId(2),
        Arc::new(TranscriptView {
            entries: Arc::new(vec![
                timed(Entry::FromAgent {
                    from: ConversationId(1),
                    text: "Implement steps 1 and 2 of the plan in `src/webhooks/retry.rs`.".into(),
                    answer: false,
                }),
                timed(Entry::Tool {
                    id: "c1".into(),
                    name: "Edited".into(),
                    detail: "src/webhooks/retry.rs".into(),
                    purpose: None,
                    output: Some(String::new()),
                    failed: false,
                }),
                timed(Entry::Agent {
                    text: "Done: the window is 15 minutes and each delay is capped at 2 minutes."
                        .into(),
                }),
                timed(Entry::TurnEnd { usage: None }),
            ]),
            partial: None,
        }),
    );
    helpers(&mut transcripts);
    transcripts.insert(
        ConversationId(7),
        Arc::new(TranscriptView {
            entries: Arc::new(vec![
                timed(Entry::User {
                    text: "Draft the release notes for v2.3 from what was merged since v2.2.4."
                        .into(),
                }),
                timed(Entry::Agent {
                    text: "I read the 14 pull requests merged since v2.2.4 and drafted the notes in `docs/release-notes/v2.3.md`. A few choices are yours before I finish.".into(),
                }),
                timed(Entry::TurnEnd { usage: None }),
            ]),
            partial: None,
        }),
    );
    transcripts.insert(
        ConversationId(3),
        Arc::new(TranscriptView {
            entries: Arc::new(transcript[..4].to_vec()),
            partial: None,
        }),
    );
    transcripts
}

/// The first reviewer: the planner's request, its review, then the user's
/// question and its answer, for the README's conversation picture.
fn review() -> Arc<TranscriptView> {
    let read = |id: &str, path: &str| {
        timed(Entry::Tool {
            id: id.into(),
            name: "Read".into(),
            detail: path.into(),
            purpose: None,
            output: Some("…".into()),
            failed: false,
        })
    };
    let usage = |input_tokens, output_tokens, cost| Entry::TurnEnd {
        usage: Some(Usage {
            input_tokens,
            output_tokens,
            cost_usd: Some(cost),
        }),
    };
    Arc::new(TranscriptView {
        entries: Arc::new(vec![
            timed(Entry::FromAgent {
                from: ConversationId(1),
                text: "Review the retry change in `src/webhooks/retry.rs`: the window is now 15 minutes and each delay is capped at 2 minutes.".into(),
                answer: false,
            }),
            read("r1", "src/webhooks/retry.rs"),
            timed(Entry::Tool {
                id: "r2".into(),
                name: "Ran".into(),
                detail: "cargo test webhook".into(),
                purpose: None,
                output: Some("test result: ok. 6 passed".into()),
                failed: false,
            }),
            timed(Entry::Agent {
                text: "**Review of the retry change**\n\nThe window and the cap are right, and the 6 webhook tests pass. Two findings:\n\n1. **No test for attempt 0.** The first retry calls `next_delay(0)`, which waits 1 s; nothing checks it.\n2. **`MAX_DELAY` is hard-coded** in `src/webhooks/retry.rs:14`:\n\n   ```rust\n   const MAX_DELAY: Duration = Duration::from_secs(120);\n   ```\n\n   Fine for now; worth a setting if ops want:\n   - 5 minutes for slow receivers\n   - 30 s in the sandbox\n\nI would block on the first one only.".into(),
            }),
            timed(usage(18_400, 620, 0.11)),
            timed(Entry::User {
                text: "Is attempt 0 really reachable? I thought retries start at 1.".into(),
            }),
            read("r3", "src/webhooks/mod.rs"),
            timed(Entry::Agent {
                text: "Yes. The first retry passes the number of failures so far, which is 0 (`src/webhooks/mod.rs:41`):\n\n```rust\nlet delay = next_delay(failures); // 0 on the first retry\n```\n\nSo the first retry waits 2⁰ = 1 second. A test that pins it down:\n\n```rust\n#[test]\nfn first_retry_waits_one_second() {\n    assert_eq!(next_delay(0), Duration::from_secs(1));\n}\n```".into(),
            }),
            timed(usage(21_900, 310, 0.06)),
        ]),
        partial: None,
    })
}

/// The second coder and the tester of the first flow.
fn helpers(transcripts: &mut HashMap<ConversationId, Arc<TranscriptView>>) {
    let from = |id: i64, text: &str, answer: bool| {
        timed(Entry::FromAgent {
            from: ConversationId(id),
            text: text.into(),
            answer,
        })
    };
    let turn = |text: &str| {
        [
            timed(Entry::Agent { text: text.into() }),
            timed(Entry::TurnEnd { usage: None }),
        ]
    };
    let mut coder_2 = vec![from(1, "Write the tests for the capped delays.", false)];
    coder_2.extend(turn("Added 4 tests; all pass."));
    transcripts.insert(
        ConversationId(5),
        Arc::new(TranscriptView {
            entries: Arc::new(coder_2),
            partial: None,
        }),
    );
    let mut tester = vec![from(1, "Review the tests for the capped delays.", false)];
    tester.extend(turn("12 of 12 deliveries retried as expected."));
    tester.push(timed(Entry::User {
        text: "Also try a 20-minute outage.".into(),
    }));
    transcripts.insert(
        ConversationId(6),
        Arc::new(TranscriptView {
            entries: Arc::new(tester),
            partial: Some("Simulating a 20-minute outage".into()),
        }),
    );
}

/// What the sample CLIs offer.
pub fn options() -> HashMap<BackendKind, BackendOptions> {
    HashMap::from([
        (
            BackendKind::ClaudeCode,
            BackendOptions {
                models: models(&[
                    ("claude-opus-5-5", "Opus 5.5"),
                    ("claude-sonnet-5-5", "Sonnet 5.5"),
                    ("claude-haiku-4-5", "Haiku 4.5"),
                ]),
                efforts: strings(&["low", "medium", "high", "xhigh", "max"]),
                default_effort: Some("high".into()),
                permissions: strings(&["auto", "bypassPermissions", "acceptEdits", "manual"]),
            },
        ),
        (
            BackendKind::Codex,
            BackendOptions {
                models: models(&[
                    ("gpt-6-luna", "GPT-6-Luna"),
                    ("gpt-5.6-terra", "GPT-5.6-Terra"),
                ]),
                efforts: strings(&["low", "medium", "high"]),
                default_effort: Some("medium".into()),
                permissions: strings(&["auto", "full access", "on request", "read only"]),
            },
        ),
    ])
}

fn sample() -> Snapshot {
    let flows = vec![
        FlowView {
            // Unread: the reviewer's answer is not read yet.
            flow: flow(1, 1, "Fix webhook retry timeout", true, false),
            status: Status::Running,
            conversations: vec![
                ConversationId(1),
                ConversationId(2),
                ConversationId(4),
                ConversationId(5),
                ConversationId(6),
            ],
            folders: vec![repo::API.into(), repo::WEB.into()],
            issues: vec![
                leon_domain::GhRef::issue("acme/payments-api", 401),
                leon_domain::GhRef::issue("acme/web-dashboard", 31),
                leon_domain::GhRef::issue("acme/payments-api", 395),
            ],
        },
        FlowView {
            flow: flow(2, 2, "Migrate config to TOML", true, false),
            status: Status::NeedsInput,
            conversations: vec![ConversationId(3)],
            folders: vec!["/code/infra-tools".into()],
            issues: vec![],
        },
        FlowView {
            flow: flow(3, 1, "Draft release notes v2.3", true, true),
            status: Status::NeedsInput,
            conversations: vec![ConversationId(7)],
            folders: vec![],
            issues: vec![],
        },
        FlowView {
            flow: flow(4, 2, "Investigate flaky login e2e test", true, false),
            status: Status::Error,
            conversations: vec![],
            folders: vec![],
            issues: vec![],
        },
    ];
    let conversations = [
        conversation(1, 1, "planner", BackendKind::ClaudeCode, Status::Running),
        conversation(2, 1, "coder", BackendKind::Codex, Status::Idle),
        conversation(3, 2, "coder", BackendKind::Codex, Status::NeedsInput),
        conversation(4, 1, "reviewer", BackendKind::ClaudeCode, Status::Idle),
        conversation(5, 1, "coder", BackendKind::Codex, Status::Idle),
        conversation(6, 1, "reviewer", BackendKind::ClaudeCode, Status::Running),
        conversation(7, 3, "writer", BackendKind::ClaudeCode, Status::Idle),
    ];
    let transcripts = transcripts();
    let options = options();
    let agents = HashMap::from([(
        ProjectId(1),
        vec![
            AgentDefinition {
                name: "planner".into(),
                description: "Understands the issue and writes the plan.".into(),
                instructions: String::new(),
                ..Default::default()
            },
            AgentDefinition {
                name: "coder".into(),
                description: "Implements an approved plan in the worktree it is given: \
                              writes the code and its tests, runs them, and reports what \
                              changed. Use it once the plan is approved, never to explore \
                              or to decide what to build."
                    .into(),
                instructions: String::new(),
                ..Default::default()
            },
        ],
    )]);
    let command = |name: &str, description: &str, hint: Option<&str>| SlashCommand {
        name: name.into(),
        description: description.into(),
        argument_hint: hint.map(Into::into),
    };
    let commands = HashMap::from([(
        ProjectId(1),
        vec![
            command("deploy", "Deploy a branch", Some("[environment] [version]")),
            command("deps-audit", "Check dependencies for advisories", None),
            command("review", "Review the current branch", Some("[pr-number]")),
        ],
    )]);
    // One file marked reviewed, its diff unchanged since (GIT-8).
    let api = std::path::Path::new(repo::API);
    let reviewed = repo::git()[api]
        .changes
        .iter()
        .filter(|f| f.path == "src/webhooks/mod.rs")
        .map(|f| leon_domain::Reviewed::of(api, leon_domain::DiffTab::Changes, f))
        .collect();
    let mut snapshot = Snapshot {
        loaded: true,
        reviewed: Arc::new(reviewed),
        commands: Arc::new(commands),
        settings: Settings {
            diff_fold: vec![
                "glob:**/*.lock".into(),
                "glob:**/tests/**".into(),
                "re:^generated/".into(),
            ],
            sources: vec!["~/agent-kit".into()],
            cli_order: vec![leon_domain::BackendKind::Codex],
            ..Settings::default()
        },
        projects: Arc::new(vec![
            Project {
                id: ProjectId(1),
                name: "payments-api".into(),
                path: "/code/payments-api".into(),
                collapsed: false,
            },
            Project {
                id: ProjectId(2),
                name: "infra-tools".into(),
                path: "/code/infra-tools".into(),
                collapsed: false,
            },
        ]),
        flows: Arc::new(flows),
        conversations: Arc::new(
            conversations
                .into_iter()
                .map(|s| (s.conversation.id, s))
                .collect(),
        ),
        transcripts,
        agents: Arc::new(agents),
        options: Arc::new(options),
        git: repo::git(),
        prs: repo::prs(),
        linked_prs: repo::linked_prs(),
        linked_issues: repo::linked_issues(),
        usage: repo::usage(),
        my_issues: repo::my_issues(),
        my_prs: repo::my_prs(),
        todos: Arc::new(todos()),
        fold: repo::fold(),
        doctor: Some(repo::doctor()),
        accounts: repo::accounts(),
        shared_tools: repo::shared_tools(),
        shared_tools_path: "~/.config/leon/mcp.json".into(),
        tools: Some(repo::tools()),
        folders: Arc::new(vec![
            leon_core::ports::AgentFolder {
                label: "~/.agents".into(),
                added: false,
                agents: 3,
                skills: 5,
            },
            leon_core::ports::AgentFolder {
                label: "~/.claude".into(),
                added: false,
                agents: 5,
                skills: 1,
            },
            leon_core::ports::AgentFolder {
                label: "/home/user/agent-kit".into(),
                added: true,
                agents: 1,
                skills: 2,
            },
        ]),
        notifications: Arc::new(Vec::new()),
        ..Snapshot::default()
    };
    let title = "Ship release 2.4 across services";
    let platform = flow(
        workspace::FLOW.0,
        workspace::PLATFORM.0,
        title,
        false,
        false,
    );
    workspace::add(&mut snapshot, platform);
    snapshot
}

fn main() {
    tracing_subscriber::fmt()
        .with_writer(std::io::stderr)
        .init();
    let out = PathBuf::from(
        std::env::args()
            .nth(1)
            .unwrap_or_else(|| "target/screenshots".to_owned()),
    );
    let _ = std::fs::create_dir_all(&out);
    // The shots named after the folder, else every one: `-- <folder> todos
    // settings` takes a second, all of them about twenty.
    // `--bench` times the game's frames over these shots instead.
    let bench = std::env::args().any(|a| a == "--bench");
    let readme = std::env::args().any(|a| a == "--readme");
    let only: Vec<String> = std::env::args()
        .skip(2)
        .filter(|a| a != "--bench" && a != "--readme")
        .collect();
    let (all, snapshot) = if readme {
        (readme::shots(), readme::sample())
    } else {
        (
            shots()
                .into_iter()
                .chain(doctor_shots())
                .chain(answer_shots())
                .chain(workspace::shots())
                .chain(game_shots())
                .collect(),
            sample(),
        )
    };
    let shots: Vec<_> = all
        .into_iter()
        .filter(|(name, _)| only.is_empty() || only.contains(name))
        .collect();
    let (core, _detached) = leon_core::detached(snapshot);
    gpui_platform::application()
        .with_assets(leon_ui::Assets)
        .run(move |cx| {
            if bench {
                leon_ui::preview::bench(&core, shots, cx);
            } else {
                capture(&core, shots, out, cx);
            }
        });
}

/// Doctor's coding CLIs installed and updated by Leon (DOCTOR-4), each
/// shot with three states, one per CLI; the first at 150 % (SETTINGS-2),
/// the others back at 100 %.
fn doctor_shots() -> Vec<(String, Shot)> {
    use leon_domain::{CliAction, CliUpdate, Update};
    let cli = |installed: Option<&str>, latest: Option<&str>| CliUpdate {
        installed: installed.map(str::to_owned),
        latest: latest.map(str::to_owned),
        ..CliUpdate::default()
    };
    let claude_newer = || cli(Some("2.1.288"), Some("2.1.337"));
    let codex_newer = || cli(Some("0.160.0"), Some("0.174.0"));
    let missing = || cli(None, None);
    // Managed and newer: Update; not managed and newer: the notice;
    // missing: Install with Leon.
    let newer = || {
        repo::doctor_with([
            (claude_newer(), true),
            (codex_newer(), false),
            (missing(), false),
        ])
    };
    let shot =
        |name: &str, clis, update, zoom| (name.to_owned(), Shot::DoctorReport(clis, update, zoom));
    vec![
        shot("doctor-cli-zoom-150", newer(), Update::UpToDate, 150),
        shot("doctor-cli-newer", newer(), Update::UpToDate, 100),
        // Up to date, managed or not.
        shot(
            "doctor-cli-latest",
            repo::doctor_with([
                (cli(Some("2.1.288"), Some("2.1.288")), true),
                (cli(Some("0.160.0"), Some("0.160.0")), false),
                (cli(Some("1.0.113"), Some("1.0.113")), true),
            ]),
            Update::UpToDate,
            100,
        ),
        // GitHub could not be asked: Leon's card says it, once.
        shot(
            "doctor-cli-unchecked",
            repo::doctor_with([
                (cli(Some("2.1.288"), None), true),
                (cli(Some("0.160.0"), None), false),
                (missing(), false),
            ]),
            Update::Unknown("gh: To get started with GitHub CLI, please run: gh auth login".into()),
            100,
        ),
        // An update and an install under way.
        shot(
            "doctor-cli-running",
            repo::doctor_with([
                (
                    CliUpdate {
                        running: Some(CliAction::Update),
                        ..claude_newer()
                    },
                    true,
                ),
                (codex_newer(), false),
                (
                    CliUpdate {
                        running: Some(CliAction::Install),
                        ..missing()
                    },
                    false,
                ),
            ]),
            Update::UpToDate,
            100,
        ),
        // A failed update, a failed install, an install that went well.
        shot(
            "doctor-cli-failed",
            repo::doctor_with([
                (
                    said(CliAction::Update, Err(CLAUDE_FAILED), claude_newer()),
                    true,
                ),
                (
                    said(CliAction::Install, Err(CODEX_FAILED), missing()),
                    false,
                ),
                (
                    said(
                        CliAction::Install,
                        Ok(COPILOT_INSTALLED),
                        cli(Some("1.0.121"), Some("1.0.121")),
                    ),
                    true,
                ),
            ]),
            Update::UpToDate,
            100,
        ),
    ]
}

/// The answer sheet's shots (CONV-25), a CLI's question (CONV-9) and
/// "Answer" on an agent's list item (CONV-26).
fn answer_shots() -> Vec<(String, Shot)> {
    vec![
        // CONV-25: six questions, two answered, the third's box focused and
        // scrolled to.
        ("answer-sheet".to_owned(), Shot::Sheet(FlowId(3), None, 3)),
        // One question, no choices: the user's own words.
        (
            "answer-sheet-one".to_owned(),
            Shot::Sheet(
                FlowId(3),
                Some(vec![q(1, "What should the release be called?", None, &[])]),
                1,
            ),
        ),
        // Twenty, the longest title, context and choices first; the
        // twelfth's box focused, questions out of sight above and below.
        (
            "answer-sheet-twenty".to_owned(),
            Shot::Sheet(FlowId(3), Some(twenty()), 12),
        ),
        // Claude Code's own question (one of the two its `AskUserQuestion`
        // asks, shown one after the other) on its card (CONV-9).
        (
            "question-card".to_owned(),
            Shot::Asking(
                FlowId(3),
                Box::new(Question {
                    id: "ask#0".into(),
                    title: "Which retry window should the notes give?".into(),
                    detail: "15 minutes: The window this release ships\n\
                             Configurable: Say the window becomes a setting in v2.4"
                        .into(),
                    options: strings(&["15 minutes", "Configurable"]),
                    typed: true,
                }),
            ),
        ),
        // CONV-26: "Answer" on the reviewer's first finding, hovered.
        (
            "answer-item".to_owned(),
            Shot::Hover(
                Box::new(Shot::Agent(FlowId(1), ConversationId(4))),
                (600., 452.),
            ),
        ),
    ]
}

/// `cli` after `action` printed `out`.
fn said(
    action: leon_domain::CliAction,
    out: Result<&str, &str>,
    cli: leon_domain::CliUpdate,
) -> leon_domain::CliUpdate {
    leon_domain::CliUpdate {
        said: Some((action, out.map(str::to_owned).map_err(str::to_owned))),
        ..cli
    }
}

/// What a failed `claude update` printed.
const CLAUDE_FAILED: &str = "Error: EACCES: permission denied, rename \
    '/usr/local/lib/node_modules/@anthropic-ai/claude-code' -> \
    '/usr/local/lib/node_modules/@anthropic-ai/.claude-code-2DTsDk1V'";

/// What Codex's installer printed in PowerShell, offline.
const CODEX_FAILED: &str = "irm : Unable to connect to the remote server\n\
    At line:1 char:1\n\
    + irm https://chatgpt.com/codex/install.ps1 | iex\n\
    + ~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~\n    \
    + CategoryInfo          : InvalidOperation: (System.Net.HttpWebRequest:HttpWebRequest) \
    [Invoke-RestMethod], WebException\n    \
    + FullyQualifiedErrorId : WebCmdletWebResponseException,\
    Microsoft.PowerShell.Commands.InvokeRestMethodCommand";

/// What `winget install GitHub.Copilot` printed.
const COPILOT_INSTALLED: &str = "Found GitHub Copilot CLI [GitHub.Copilot] Version 1.0.121\n\
    Downloading https://github.com/github/copilot-cli/releases/download/v1.0.121/\
    copilot-win32-x64.msi\n\
    Successfully installed";

/// The game's shots (GAME-1): played over a conversation, then its ground
/// outlined over four screens.
fn game_shots() -> Vec<(String, Shot)> {
    vec![
        (
            "game".to_owned(),
            Shot::Game(Box::new(Shot::Conversation(FlowId(1))), false),
        ),
        (
            "game-ground".to_owned(),
            Shot::Game(Box::new(Shot::Conversation(FlowId(1))), true),
        ),
        (
            "game-ground-flow".to_owned(),
            Shot::Game(Box::new(Shot::Flow(FlowId(1))), true),
        ),
        (
            "game-ground-todos".to_owned(),
            Shot::Game(Box::new(Shot::Todos), true),
        ),
        (
            "game-ground-settings".to_owned(),
            Shot::Game(Box::new(Shot::Settings), true),
        ),
        // Over a popup: only what it shows is ground.
        (
            "game-ground-row-menu".to_owned(),
            Shot::Game(Box::new(Shot::RowMenu(FlowId(1))), true),
        ),
        (
            "game-ground-picker".to_owned(),
            Shot::Game(Box::new(Shot::PickerOpen(FlowId(1), "session-model")), true),
        ),
        // Last: these leave the drawer open.
        (
            "game-ground-diff".to_owned(),
            Shot::Game(
                Box::new(Shot::Drawer(FlowId(1), "src/webhooks/retry.rs", false)),
                true,
            ),
        ),
        (
            "game-ground-issue".to_owned(),
            Shot::Game(
                Box::new(Shot::Detail(Box::new(Detail::Issue(Box::new(
                    repo::my_issues()[0].clone(),
                ))))),
                true,
            ),
        ),
        (
            "game-ground-pr".to_owned(),
            Shot::Game(
                Box::new(Shot::Detail(Box::new(Detail::PullRequest(Box::new(
                    repo::prs()[std::path::Path::new(repo::API)].clone(),
                ))))),
                true,
            ),
        ),
    ]
}

/// Each screenshot: its file name and the UI state it shows.
fn shots() -> Vec<(String, Shot)> {
    vec![
        ("empty".to_owned(), Shot::Empty),
        ("conversation".to_owned(), Shot::Conversation(FlowId(1))),
        // The README's conversation: you and the first reviewer.
        (
            "agent".to_owned(),
            Shot::Agent(FlowId(1), ConversationId(4)),
        ),
        ("question".to_owned(), Shot::Conversation(FlowId(2))),
        ("tool-calls".to_owned(), Shot::ToolCalls(FlowId(1))),
        ("right-closed".to_owned(), Shot::RightClosed(FlowId(1))),
        ("slash-list".to_owned(), Shot::Typed(FlowId(1), "/dep")),
        (
            "slash-arguments".to_owned(),
            Shot::Typed(FlowId(1), "/deploy staging"),
        ),
        (
            "picker".to_owned(),
            Shot::PickerOpen(FlowId(1), "session-model"),
        ),
        ("flow".to_owned(), Shot::Flow(FlowId(1))),
        ("new-in-flow".to_owned(), Shot::NewInFlow(FlowId(1))),
        ("new-conversation".to_owned(), Shot::NewFlow),
        (
            "new-conversation-agent".to_owned(),
            Shot::NewFlowWith("coder"),
        ),
        ("right-branch".to_owned(), Shot::Right(FlowId(1), "branch")),
        ("right-info".to_owned(), Shot::Right(FlowId(1), "info")),
        ("review".to_owned(), Shot::Review(FlowId(1))),
        ("my-prs".to_owned(), Shot::MyPullRequests),
        ("my-issues".to_owned(), Shot::MyIssues),
        ("settings".to_owned(), Shot::Settings),
        ("doctor".to_owned(), Shot::Doctor),
        ("todos".to_owned(), Shot::Todos),
        // Drags under way: a project, then the first flow's to-dos, down
        // past the next ones and a little to the right.
        (
            "drag-project".to_owned(),
            Shot::Drag(Box::new(Shot::Todos), down_and_right(110., 291., 12.)),
        ),
        (
            "drag-todos".to_owned(),
            Shot::Drag(Box::new(Shot::Todos), down_and_right(380., 83., 14.)),
        ),
        ("row-menu".to_owned(), Shot::RowMenu(FlowId(1))),
        ("rename".to_owned(), Shot::Rename(FlowId(1))),
        (
            "edit-todo".to_owned(),
            Shot::EditTodo(leon_domain::TodoId(2)),
        ),
        ("tools".to_owned(), Shot::Tools),
        (
            "tools-asking".to_owned(),
            Shot::ToolsAsking(vec![leon_domain::BackendKind::ClaudeCode]),
        ),
        // Last: these leave the details drawer open.
        (
            "issue-detail".to_owned(),
            Shot::Detail(Box::new(Detail::Issue(Box::new(
                repo::my_issues()[0].clone(),
            )))),
        ),
        (
            "pr-diff".to_owned(),
            Shot::PrDiff(
                Box::new(Detail::PullRequest(Box::new(
                    repo::prs()[std::path::Path::new(repo::API)].clone(),
                ))),
                Box::new(leon_core::PrDiff {
                    pr: leon_domain::GhRef::pull_request("acme/payments-api", 412),
                    files: Some(Ok(repo::git()[std::path::Path::new(repo::API)]
                        .branch_diff
                        .clone())),
                }),
            ),
        ),
        (
            "pr-detail".to_owned(),
            Shot::Detail(Box::new(Detail::PullRequest(Box::new(
                repo::prs()[std::path::Path::new(repo::API)].clone(),
            )))),
        ),
        (
            "drawer".to_owned(),
            Shot::Drawer(FlowId(1), "src/webhooks/retry.rs", false),
        ),
        (
            "drawer-split".to_owned(),
            Shot::Drawer(FlowId(1), "src/webhooks/retry.rs", true),
        ),
    ]
}
