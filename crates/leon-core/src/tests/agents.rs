//! Agents starting and messaging other agents (FLOW-1, FLOW-2, P15).

use leon_domain::{GhRef, LinkAfter, McpServer};
use tokio::sync::oneshot;

use super::*;
use crate::ports::{AppToolCall, AppToolRequest, AppTools};

pub(super) struct FakeTools;

impl AppTools for FakeTools {
    fn doctor(&self) -> leon_domain::DoctorCheck {
        leon_domain::DoctorCheck::new(leon_domain::Health::Ok, "Tools for agents", "listening")
    }
    /// `remember` named in its arguments when offered.
    fn server(&self, conversation: ConversationId, remember: bool) -> McpServer {
        McpServer {
            name: "leon".into(),
            command: PathBuf::from("/bin/leon"),
            args: std::iter::once("mcp")
                .chain(remember.then_some("remember"))
                .map(str::to_owned)
                .collect(),
            env: vec![("LEON_SESSION".into(), conversation.0.to_string())],
            trusted: true,
        }
    }
    fn instructions(&self) -> &'static str {
        "Keep Leon up to date."
    }
}

pub(super) async fn call(
    h: &Harness,
    conversation: ConversationId,
    call: AppToolCall,
) -> Result<String, String> {
    let (reply, answer) = oneshot::channel();
    h.core
        .app_tools()
        .send(AppToolRequest {
            conversation,
            call,
            reply,
        })
        .unwrap();
    tokio::time::timeout(Duration::from_secs(2), answer)
        .await
        .unwrap()
        .unwrap()
}

fn end_turn(h: &Harness, index: usize, text: &str) {
    emit(h, index, BackendEvent::Text(text.into()));
    emit(
        h,
        index,
        BackendEvent::TurnEnded {
            stopped: false,
            usage: None,
        },
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_started_agent_answers_back_to_the_agent_that_asked() {
    let h = harness();
    let planner = new_flow(&h, BackendKind::ClaudeCode).await;
    next_command(&h, 0).await;
    let spec = h.backends.started.lock().unwrap()[0].spec.clone();
    assert_eq!(
        spec.mcp_servers[0].env,
        vec![("LEON_SESSION".into(), planner.0.to_string())]
    );

    let start = AppToolCall::StartAgent {
        agent: Some("coder".into()),
        prompt: "Implement step 1".into(),
        working_directory: None,
        for_user: false,
        continues: None,
    };
    let reply = call(&h, planner, start).await.unwrap();
    assert!(
        reply.starts_with("Started coder (conversation 2)."),
        "{reply}"
    );
    started(&h, 2).await;
    let coder = h.backends.started.lock().unwrap()[1].spec.clone();
    assert_eq!(coder.settings.agent.as_deref(), Some("coder"));
    assert_eq!(coder.working_dir, PathBuf::from("/code/api"));
    assert_eq!(
        next_command(&h, 1).await,
        BackendCommand::Send("[From planner · conversation 1]\n\nImplement step 1".into())
    );

    // The planner is still in its turn: the coder's answer waits for it.
    end_turn(&h, 1, "Step 1 done.");
    let s = until(&h.core, "coder idle", |s| {
        s.conversations
            .get(&ConversationId(2))
            .is_some_and(|x| x.status == Status::Idle)
    })
    .await;
    assert_eq!(
        s.conversations[&ConversationId(2)].conversation.started_by,
        Some(planner)
    );
    end_turn(&h, 0, "Waiting for the coder.");
    assert_eq!(
        next_command(&h, 0).await,
        BackendCommand::Send("[From coder · conversation 2]\n\nStep 1 done.".into())
    );
    let s = until(&h.core, "answer in the planner", |s| {
        entries(s, planner).last()
            == Some(&Entry::FromAgent {
                from: ConversationId(2),
                text: "Step 1 done.".into(),
                answer: true,
            })
    })
    .await;
    // Answers between agents are not the user's: no notification for them.
    assert_eq!(s.flows[0].status, Status::Running);
}

/// A child that is refused by its CLI still reports a terminal answer to its
/// asker once the asker's current turn ends (FLOW-1, CONV-1).
#[tokio::test(flavor = "multi_thread")]
async fn a_failed_started_agent_reports_its_error_to_the_asker() {
    let h = harness();
    let planner = new_flow(&h, BackendKind::ClaudeCode).await;
    next_command(&h, 0).await;
    let start = AppToolCall::StartAgent {
        agent: Some("coder".into()),
        prompt: "Implement step 1".into(),
        working_directory: None,
        for_user: false,
        continues: None,
    };
    call(&h, planner, start).await.unwrap();
    started(&h, 2).await;
    next_command(&h, 1).await;

    // Adapters report a request rejection as Failed followed by TurnEnded.
    emit(
        &h,
        1,
        BackendEvent::Failed("Authentication required".into()),
    );
    emit(
        &h,
        1,
        BackendEvent::TurnEnded {
            stopped: false,
            usage: None,
        },
    );
    let coder = ConversationId(2);
    let s = until(&h.core, "failed child", |s| {
        s.conversations.get(&coder).is_some_and(|conversation| {
            conversation.status == Status::Error
                && entries(s, coder).iter().any(|entry| {
                    matches!(entry, Entry::Error { text } if text == "Authentication required")
                })
                && entries(s, coder)
                    .iter()
                    .any(|entry| matches!(entry, Entry::TurnEnd { .. }))
        })
    })
    .await;
    assert!(s.conversations[&coder].conversation.failed);

    // The planner was still answering when the child failed. Its next turn
    // receives the failure as an ordinary answer, so the report is not lost.
    end_turn(&h, 0, "Waiting for the coder.");
    let BackendCommand::Send(crate::ports::Prompt { text, .. }) = next_command(&h, 0).await else {
        panic!("expected the failed report to start the planner's next turn")
    };
    assert!(
        text.contains("It stopped with an error.\n\nAuthentication required"),
        "{text}"
    );
    let s = until(&h.core, "failed report", |s| {
        entries(s, planner).iter().any(|entry| {
            matches!(
                entry,
                Entry::FromAgent {
                    from,
                    text,
                    answer: true,
                } if *from == coder
                    && text == "It stopped with an error.\n\nAuthentication required"
            )
        })
    })
    .await;
    assert_eq!(s.conversations[&planner].status, Status::Running);
}

/// An agent starts the CLI's own agent, without an agent file, as the user
/// can in the new-conversation form (FLOW-1): on the caller's CLI (I7).
#[tokio::test(flavor = "multi_thread")]
async fn an_agent_starts_one_without_an_agent_file() {
    let h = harness();
    let planner = new_flow(&h, BackendKind::ClaudeCode).await;
    next_command(&h, 0).await;
    let start = AppToolCall::StartAgent {
        agent: None,
        prompt: "Look into it".into(),
        working_directory: None,
        for_user: false,
        continues: None,
    };
    let reply = call(&h, planner, start).await.unwrap();
    assert!(
        reply.starts_with("Started Claude Code (conversation 2)."),
        "{reply}"
    );
    started(&h, 2).await;
    let spec = h.backends.started.lock().unwrap()[1].spec.clone();
    assert_eq!(spec.settings.agent, None);
    assert_eq!(spec.settings.backend, BackendKind::ClaudeCode);
}

/// A turn the CLI starts by itself — a background command it waited for
/// has finished — still answers the agent that asked, not the user: the
/// asker gets the real report and the conversation is not to review
/// (NAV-4, FLOW-1).
#[tokio::test(flavor = "multi_thread")]
async fn a_turn_the_cli_starts_itself_answers_the_agent_that_asked() {
    let h = harness();
    let planner = new_flow(&h, BackendKind::ClaudeCode).await;
    next_command(&h, 0).await;
    let start = AppToolCall::StartAgent {
        agent: Some("coder".into()),
        prompt: "Implement step 1".into(),
        working_directory: None,
        for_user: false,
        continues: None,
    };
    call(&h, planner, start).await.unwrap();
    started(&h, 2).await;
    next_command(&h, 1).await;
    end_turn(&h, 0, "Waiting for the coder.");
    end_turn(&h, 1, "Waiting for the tests to finish.");
    assert_eq!(
        next_command(&h, 0).await,
        BackendCommand::Send(
            "[From coder · conversation 2]\n\nWaiting for the tests to finish.".into()
        )
    );
    end_turn(&h, 0, "Fine.");
    until(&h.core, "planner idle", |s| {
        s.conversations[&planner].status == Status::Idle
    })
    .await;
    // The coder's CLI wakes up on its own once its tests are done.
    end_turn(&h, 1, "Step 1 done: the tests pass.");
    assert_eq!(
        next_command(&h, 0).await,
        BackendCommand::Send(
            "[From coder · conversation 2]\n\nStep 1 done: the tests pass.".into()
        )
    );
    let s = until(&h.core, "coder idle", |s| {
        s.conversations[&ConversationId(2)].status == Status::Idle
    })
    .await;
    assert!(!s.conversations[&ConversationId(2)].conversation.unread);
}

#[tokio::test(flavor = "multi_thread")]
async fn bad_tool_calls_explain_what_is_wrong() {
    let h = harness();
    let planner = new_flow(&h, BackendKind::Codex).await;
    let cases = [
        (
            AppToolCall::StartAgent {
                agent: Some("reviewer".into()),
                prompt: "Review".into(),
                working_directory: None,
                for_user: false,
                continues: None,
            },
            "No agent named \"reviewer\". Agents: planner, coder; or leave `agent` out to \
             start the CLI's own agent, without an agent file.",
        ),
        (
            AppToolCall::StartAgent {
                agent: Some("coder".into()),
                prompt: "Go".into(),
                working_directory: Some(PathBuf::from("relative/dir")),
                for_user: false,
                continues: None,
            },
            "relative/dir is not an absolute path.",
        ),
        (
            AppToolCall::MessageAgent {
                conversation: "99".into(),
                text: "hi".into(),
            },
            "No conversation of this flow is called \"99\". Its conversations: planner (1).",
        ),
        (
            AppToolCall::MessageAgent {
                // By its name, any case.
                conversation: "Planner".into(),
                text: "hi".into(),
            },
            "A conversation cannot message itself.",
        ),
    ];
    for (tool, expected) in cases {
        assert_eq!(call(&h, planner, tool).await, Err(expected.to_owned()));
    }
}

/// An agent says whose work the conversation it starts carries on, named
/// as for `message_agent`; it is saved with the conversation. A name no
/// conversation of the flow has starts nothing (FLOW-1, FLOW-4).
#[tokio::test(flavor = "multi_thread")]
async fn a_started_agent_carries_on_the_conversation_named() {
    let h = harness();
    let planner = new_flow(&h, BackendKind::ClaudeCode).await;
    next_command(&h, 0).await;
    let start = |continues: Option<&str>| AppToolCall::StartAgent {
        agent: Some("coder".into()),
        prompt: "Go on".into(),
        working_directory: None,
        for_user: false,
        continues: continues.map(ToOwned::to_owned),
    };
    let cases: &[(Option<&str>, Option<i64>)] = &[
        (None, None),
        // Its name, any case: conversation 2 is the only coder yet.
        (Some("Coder"), Some(2)),
        (Some("conversation 3"), Some(3)),
        (Some("1"), Some(1)),
    ];
    for (k, (continues, expected)) in (2..).zip(cases) {
        call(&h, planner, start(*continues)).await.unwrap();
        let id = ConversationId(k);
        let s = until(&h.core, "the new conversation", |s| {
            s.conversations.contains_key(&id)
        })
        .await;
        let conversation = &s.conversations[&id].conversation;
        assert_eq!(conversation.started_by, Some(planner), "{continues:?}");
        assert_eq!(
            conversation.continues,
            expected.map(ConversationId),
            "{continues:?}"
        );
        let saved =
            h.storage.conversations.lock().unwrap()[usize::try_from(k - 1).unwrap()].continues;
        assert_eq!(saved, expected.map(ConversationId), "{continues:?}");
    }
    assert_eq!(
        call(&h, planner, start(Some("reviewer"))).await,
        Err(
            "No conversation of this flow is called \"reviewer\". Its conversations: \
             planner (1), coder 1 (2), coder 2 (3), coder 3 (4), coder 4 (5)."
                .to_owned()
        )
    );
    assert_eq!(h.storage.conversations.lock().unwrap().len(), 5);
}

#[tokio::test(flavor = "multi_thread")]
async fn an_agent_can_rename_the_flow() {
    let h = harness();
    let planner = new_flow(&h, BackendKind::Codex).await;
    let rename = AppToolCall::RenameFlow {
        title: " Webhook retries ".into(),
    };
    assert!(call(&h, planner, rename).await.is_ok());
    until(&h.core, "renamed", |s| {
        s.flows[0].flow.title == "Webhook retries"
    })
    .await;
}

/// A flow with no linked GitHub item gives an explicit empty result to its
/// agent instead of returning a blank list (GH-10).
#[tokio::test(flavor = "multi_thread")]
async fn listing_github_links_on_an_empty_flow_says_none() {
    let h = harness();
    until(&h.core, "loaded", |s| s.loaded).await;
    h.core.send(Intent::NewFlow {
        project: ProjectId(1),
        settings: settings(BackendKind::Codex),
        text: "Fix the retry bug".into(),
        images: Vec::new(),
        issue: None,
    });
    let s = until(&h.core, "conversation", |s| !s.flows.is_empty()).await;
    let planner = s.flows[0].conversations[0];
    started(&h, 1).await;
    assert_eq!(
        call(&h, planner, AppToolCall::ListGithub).await.unwrap(),
        "No pull request or issue is linked to this flow."
    );
}

/// With several agents, only the one whose answer the user has not read is
/// to review; reading its tab reads the flow (NAV-4, FLOW-4).
#[tokio::test(flavor = "multi_thread")]
async fn only_the_agent_that_answered_you_is_to_review() {
    let h = harness();
    // The user reads the planner's tab (intents reach the core in order).
    h.core.send(Intent::Read(Some(ConversationId(1))));
    let planner = new_flow(&h, BackendKind::ClaudeCode).await;
    next_command(&h, 0).await;
    let start = AppToolCall::StartAgent {
        agent: Some("coder".into()),
        prompt: "Implement step 1".into(),
        working_directory: None,
        for_user: false,
        continues: None,
    };
    call(&h, planner, start).await.unwrap();
    started(&h, 2).await;
    next_command(&h, 1).await;
    end_turn(&h, 1, "Step 1 done.");
    end_turn(&h, 0, "Waiting for the coder.");
    // The user asks the coder directly; its answer comes while the planner's
    // tab is shown.
    let coder = ConversationId(2);
    until(&h.core, "coder idle", |s| {
        s.conversations
            .get(&coder)
            .is_some_and(|x| x.status == Status::Idle)
    })
    .await;
    h.core.send(Intent::Send {
        conversation: coder,
        text: "Also step 2".into(),
        images: Vec::new(),
    });
    next_command(&h, 1).await;
    end_turn(&h, 1, "Step 2 done.");
    let s = until(&h.core, "coder to review", |s| {
        s.conversations[&coder].conversation.unread
    })
    .await;
    assert!(!s.conversations[&planner].conversation.unread);
    assert!(s.flows[0].flow.unread);
    h.core.send(Intent::Read(Some(coder)));
    let s = until(&h.core, "read", |s| !s.flows[0].flow.unread).await;
    assert!(!s.conversations[&coder].conversation.unread);
}

/// An agent waiting for the agents it asked says which, is not to review and
/// does not notify: only its turn after the last report is (NAV-4, FLOW-4,
/// NOTIF-1, CONV-16).
#[tokio::test(flavor = "multi_thread")]
async fn an_agent_is_to_review_once_every_report_is_back() {
    let h = harness();
    let planner = new_flow(&h, BackendKind::ClaudeCode).await;
    next_command(&h, 0).await;
    for (count, prompt) in [(2, "Implement step 1"), (3, "Implement step 2")] {
        let start = AppToolCall::StartAgent {
            agent: Some("coder".into()),
            prompt: prompt.into(),
            working_directory: None,
            for_user: false,
            continues: None,
        };
        call(&h, planner, start).await.unwrap();
        started(&h, count).await;
        next_command(&h, count - 1).await;
    }
    until(&h.core, "planner waits for both coders", |s| {
        s.conversations[&planner].waiting_for == [ConversationId(2), ConversationId(3)]
    })
    .await;
    let not_to_review = |s: &Snapshot| {
        !s.conversations[&planner].conversation.unread
            && !s.flows[0].flow.unread
            && s.notifications.is_empty()
    };
    // The first coder answers while the planner is in its turn: its report
    // waits, and goes to the planner as soon as that turn ends.
    end_turn(&h, 1, "Step 1 done.");
    until(&h.core, "first coder idle", |s| {
        s.conversations[&ConversationId(2)].status == Status::Idle
    })
    .await;
    end_turn(&h, 0, "Waiting for the coders.");
    next_command(&h, 0).await;
    let s = until(&h.core, "planner reads the report", |s| {
        s.conversations[&planner].status == Status::Running
    })
    .await;
    assert!(not_to_review(&s));
    // The second coder still works: the planner waits for it.
    end_turn(&h, 0, "Waiting for the second coder.");
    let s = until(&h.core, "planner idle", |s| {
        s.conversations[&planner].status == Status::Idle
    })
    .await;
    assert!(not_to_review(&s));
    assert_eq!(s.conversations[&planner].waiting_for, [ConversationId(3)]);
    // Its report is the last one: the planner's next answer is to review.
    end_turn(&h, 2, "Step 2 done.");
    next_command(&h, 0).await;
    end_turn(&h, 0, "Both steps are done.");
    let s = until(&h.core, "planner to review", |s| {
        s.conversations[&planner].conversation.unread
    })
    .await;
    assert!(s.flows[0].flow.unread);
    assert_eq!(s.notifications.len(), 1);
    assert_eq!(s.conversations[&planner].waiting_for, []);
}

/// The agents name conversations as the user sees them: a second coder
/// makes "coder 1" and "coder 2", and `message_agent` takes those names.
#[tokio::test(flavor = "multi_thread")]
async fn agents_use_the_names_the_user_sees() {
    let h = harness();
    let planner = new_flow(&h, BackendKind::ClaudeCode).await;
    next_command(&h, 0).await;
    let start = || AppToolCall::StartAgent {
        agent: Some("coder".into()),
        prompt: "Implement a step".into(),
        working_directory: None,
        for_user: false,
        continues: None,
    };
    call(&h, planner, start()).await.unwrap();
    started(&h, 2).await;
    let reply = call(&h, planner, start()).await.unwrap();
    assert!(
        reply.starts_with("Started coder 2 (conversation 3).")
            && reply.ends_with("The flow's conversations: planner (1), coder 1 (2), coder 2 (3)."),
        "{reply}"
    );
    let s = until(&h.core, "three conversations", |s| {
        s.conversations.len() == 3
    })
    .await;
    let names: Vec<&str> = (1..=3)
        .map(|id| s.conversations[&ConversationId(id)].name.as_str())
        .collect();
    assert_eq!(names, ["planner", "coder 1", "coder 2"]);
    let to_first = AppToolCall::MessageAgent {
        conversation: "coder 1".into(),
        text: "Also the tests".into(),
    };
    let reply = call(&h, planner, to_first).await.unwrap();
    assert!(reply.starts_with("coder 1 (conversation 2)"), "{reply}");
}

/// An agent starts another for the user: its answers go to the user, who
/// reviews and continues it; nothing goes back to the agent that started it
/// (FLOW-1).
#[tokio::test(flavor = "multi_thread")]
async fn an_agent_started_for_the_user_answers_the_user() {
    let h = harness();
    let planner = new_flow(&h, BackendKind::ClaudeCode).await;
    next_command(&h, 0).await;
    let start = AppToolCall::StartAgent {
        agent: Some("planner".into()),
        prompt: "Plan task B".into(),
        working_directory: None,
        for_user: true,
        continues: None,
    };
    let reply = call(&h, planner, start).await.unwrap();
    assert!(
        reply.starts_with("Started planner 2 (conversation 2) for the user"),
        "{reply}"
    );
    started(&h, 2).await;
    let BackendCommand::Send(crate::ports::Prompt { text: first, .. }) = next_command(&h, 1).await
    else {
        panic!("no first message");
    };
    assert!(
        first.starts_with("[From planner 1 · conversation 1 · for the user"),
        "{first}"
    );
    end_turn(&h, 0, "Started a planner for task B.");
    end_turn(&h, 1, "Plan for B.");
    let other = ConversationId(2);
    let s = until(&h.core, "the new planner to review", |s| {
        s.conversations
            .get(&other)
            .is_some_and(|c| c.conversation.unread)
    })
    .await;
    assert_eq!(s.conversations[&planner].waiting_for, []);
    assert!(
        !entries(&s, planner)
            .iter()
            .any(|e| matches!(e, Entry::FromAgent { .. }))
    );
    assert_eq!(
        entries(&s, other)[0],
        Entry::ForYou {
            from: planner,
            text: "Plan task B".into(),
        }
    );
}

/// An agent links the issues and pull requests it creates or works on:
/// they show with the flow, read from GitHub (CTX-2).
#[tokio::test(flavor = "multi_thread")]
async fn an_agent_links_issues_and_pull_requests() {
    let h = harness();
    let planner = new_flow(&h, BackendKind::ClaudeCode).await;
    let link = |url: &str| AppToolCall::LinkGithub {
        url: url.into(),
        after: None,
    };
    let reply = call(&h, planner, link("https://github.com/acme/api/pull/7"))
        .await
        .unwrap();
    assert_eq!(
        reply,
        "Linked acme/api#7 to the flow: Leon shows it in Info."
    );
    call(
        &h,
        planner,
        link("https://github.com/acme/api/issues/30#issuecomment-1"),
    )
    .await
    .unwrap();
    // Twice is once.
    call(&h, planner, link("https://github.com/acme/api/issues/30"))
        .await
        .unwrap();
    assert!(call(&h, planner, link("acme/api#30")).await.is_err());
    let s = until(&h.core, "linked items read", |s| {
        s.linked_prs.len() == 1 && s.linked_issues.len() == 1
    })
    .await;
    let flow = &s.flows[0];
    assert_eq!(
        flow.flow.links,
        [
            GhRef::issue("acme/api", 12),
            GhRef::pull_request("acme/api", 7),
            GhRef::issue("acme/api", 30),
        ]
    );
    // Its issues: the one it was started for, then the one linked.
    assert_eq!(
        flow.issues,
        [GhRef::issue("acme/api", 12), GhRef::issue("acme/api", 30)]
    );
    let prs: Vec<u64> = s.prs_of(flow).iter().map(|pr| pr.number).collect();
    assert_eq!(prs, [7]);
}

/// An agent marks what must be done before a pull request: what it names
/// is linked too, a new list replaces the old, an empty one clears it, and
/// a mark on itself, closing a loop or between kinds changes nothing
/// (GH-10).
#[tokio::test(flavor = "multi_thread")]
async fn an_agent_marks_what_comes_first() {
    let h = harness();
    let planner = new_flow(&h, BackendKind::ClaudeCode).await;
    let url = |n: u64| format!("https://github.com/acme/api/pull/{n}");
    let link = |n: u64, after: &[&str]| AppToolCall::LinkGithub {
        url: url(n),
        after: Some(after.iter().map(|a| (*a).to_owned()).collect()),
    };
    let issue = "https://github.com/acme/api/issues/31";
    let pr = |n| GhRef::pull_request("acme/api", n);
    let mark = |link: u64, after: GhRef| LinkAfter {
        link: pr(link),
        after,
    };
    let reply = call(&h, planner, link(2, &[&url(1)])).await.unwrap();
    assert_eq!(
        reply,
        "Linked acme/api#2 to the flow, after acme/api#1: Leon shows it in Info."
    );
    call(&h, planner, link(3, &[&url(2), &url(4)]))
        .await
        .unwrap();
    let s = until(&h.core, "marked", |s| s.flows[0].flow.after.len() == 3).await;
    let flow = &s.flows[0].flow;
    // What it waits for is linked too.
    assert_eq!(
        flow.links,
        [GhRef::issue("acme/api", 12), pr(2), pr(1), pr(3), pr(4),]
    );
    assert_eq!(flow.after, [mark(2, pr(1)), mark(3, pr(2)), mark(3, pr(4))]);
    let refused: [(AppToolCall, &str); 5] = [
        (
            link(1, &[&url(3)]),
            "acme/api#3 already comes after acme/api#1, directly or through others, so \
             acme/api#1 cannot come after it. Nothing changed.",
        ),
        (
            link(2, &[&url(2)]),
            "acme/api#2 cannot come after itself: leave it out of `after`. Nothing changed.",
        ),
        (
            link(2, &["acme/api#1"]),
            "acme/api#1 is not the link of a GitHub issue or pull request",
        ),
        (
            link(3, &[&url(2), issue]),
            "acme/api#3 is a pull request and acme/api#31 an issue: a pull request only comes \
             after pull requests, an issue after issues. Nothing changed.",
        ),
        (
            AppToolCall::LinkGithub {
                url: issue.to_owned(),
                after: Some(vec![url(1)]),
            },
            "acme/api#31 is an issue and acme/api#1 a pull request: a pull request only comes \
             after pull requests, an issue after issues. Nothing changed.",
        ),
    ];
    for (tool, error) in refused {
        let got = call(&h, planner, tool).await.unwrap_err();
        assert!(got.starts_with(error), "{got}");
    }
    // A new list replaces the old one; an empty one clears it.
    call(&h, planner, link(3, &[&url(1)])).await.unwrap();
    let reply = call(&h, planner, link(2, &[])).await.unwrap();
    assert_eq!(
        reply,
        "Linked acme/api#2 to the flow, waiting for nothing: Leon shows it in Info."
    );
    let s = until(&h.core, "replaced and cleared", |s| {
        s.flows[0].flow.after == [mark(3, pr(1))]
    })
    .await;
    assert_eq!(s.flows[0].flow.links.len(), 5);
}

/// An answer that comes while Leon is behind another app is unread, even on
/// its tab; coming back to Leon on that tab reads it (NAV-4).
#[tokio::test(flavor = "multi_thread")]
async fn coming_back_to_the_tab_reads_its_answer() {
    let h = harness();
    h.core.send(Intent::Read(Some(ConversationId(1))));
    // Sent before the flow is waited for: intents reach the core in order,
    // the CLI's events on their own, so it is in before the answer.
    h.core.send(Intent::WindowActive(false));
    let planner = new_flow(&h, BackendKind::ClaudeCode).await;
    next_command(&h, 0).await;
    end_turn(&h, 0, "Done.");
    let s = until(&h.core, "unread while away", |s| {
        s.conversations[&planner].conversation.unread
    })
    .await;
    assert_eq!(s.notifications.len(), 1);
    h.core.send(Intent::WindowActive(true));
    let s = until(&h.core, "read on coming back", |s| {
        !s.conversations[&planner].conversation.unread
    })
    .await;
    assert!(!s.flows[0].flow.unread);
}

/// The user closes an agent's tab: it stays closed, saved for the next
/// start, until they read that conversation again (FLOW-3).
#[tokio::test(flavor = "multi_thread")]
async fn a_closed_tab_stays_closed_until_read_again() {
    let h = harness();
    let planner = new_flow(&h, BackendKind::ClaudeCode).await;
    h.core.send(Intent::CloseTab(planner));
    until(&h.core, "tab closed", |s| {
        s.conversations[&planner].conversation.tab_closed
    })
    .await;
    assert!(h.storage.conversations.lock().unwrap()[0].tab_closed);
    h.core.send(Intent::Read(Some(planner)));
    until(&h.core, "tab open again", |s| {
        !s.conversations[&planner].conversation.tab_closed
    })
    .await;
    assert!(!h.storage.conversations.lock().unwrap()[0].tab_closed);
}

/// The user marks one agent unread: it is to review, and so is its flow,
/// until they open its tab (NAV-4).
#[tokio::test(flavor = "multi_thread")]
async fn the_user_marks_one_agent_unread() {
    let h = harness();
    // The user reads the planner's tab (intents reach the core in order).
    h.core.send(Intent::Read(Some(ConversationId(1))));
    let planner = new_flow(&h, BackendKind::ClaudeCode).await;
    next_command(&h, 0).await;
    end_turn(&h, 0, "Done.");
    until(&h.core, "planner idle", |s| {
        s.conversations[&planner].status == Status::Idle
    })
    .await;
    h.core.send(Intent::Read(None));
    h.core.send(Intent::MarkConversationUnread(planner));
    let s = until(&h.core, "planner unread", |s| {
        s.conversations[&planner].conversation.unread
    })
    .await;
    assert!(s.flows[0].flow.unread);
    h.core.send(Intent::Read(Some(planner)));
    let s = until(&h.core, "read", |s| !s.flows[0].flow.unread).await;
    assert!(!s.conversations[&planner].conversation.unread);
}

/// The user starts a second conversation in the same flow, in the folder
/// they picked (FLOW-7).
#[tokio::test(flavor = "multi_thread")]
async fn the_user_starts_another_flow_in_a_flow() {
    let h = harness();
    new_flow(&h, BackendKind::ClaudeCode).await;
    let flow = until(&h.core, "flow", |s| !s.flows.is_empty()).await.flows[0]
        .flow
        .id;
    h.core.send(Intent::NewConversation {
        flow,
        settings: settings(BackendKind::Codex),
        working_dir: PathBuf::from("/code/api/.worktrees/fix"),
        text: "Review the branch".into(),
        images: Vec::new(),
    });
    started(&h, 2).await;
    assert_eq!(
        next_command(&h, 1).await,
        BackendCommand::Send("Review the branch".into())
    );
    let s = until(&h.core, "two conversations", |s| {
        s.flows[0].conversations.len() == 2
    })
    .await;
    let second = &s.conversations[&s.flows[0].conversations[1]].conversation;
    assert_eq!(second.started_by, None);
    assert_eq!(second.settings.backend, BackendKind::Codex);
    assert_eq!(
        second.working_dir,
        PathBuf::from("/code/api/.worktrees/fix")
    );
    assert_eq!(s.flows.len(), 1);
}

/// An agent reads the orders Leon shows before changing them (GH-10): the
/// pull requests' merge order, the issues' order, then what else is
/// linked, each with its link.
#[tokio::test(flavor = "multi_thread")]
async fn an_agent_reads_the_merge_order() {
    let h = harness();
    let planner = new_flow(&h, BackendKind::ClaudeCode).await;
    let url = |n: u64| format!("https://github.com/acme/api/pull/{n}");
    call(
        &h,
        planner,
        AppToolCall::LinkGithub {
            url: url(2),
            after: Some(vec![url(1)]),
        },
    )
    .await
    .unwrap();
    let issue = |n: u64| format!("https://github.com/acme/api/issues/{n}");
    call(
        &h,
        planner,
        AppToolCall::LinkGithub {
            url: issue(31),
            after: Some(vec![issue(12)]),
        },
    )
    .await
    .unwrap();
    call(
        &h,
        planner,
        AppToolCall::LinkGithub {
            url: url(9),
            after: None,
        },
    )
    .await
    .unwrap();
    until(&h.core, "marked", |s| s.flows[0].flow.links.len() == 5).await;
    let listed = call(&h, planner, AppToolCall::ListGithub).await.unwrap();
    assert_eq!(
        listed,
        "Merge order (set with `link_github`'s `after`):\n\
         1. acme/api#1 (pull request, not read yet) — https://github.com/acme/api/pull/1 — next to merge\n\
         2. acme/api#2 (pull request, not read yet) — https://github.com/acme/api/pull/2 — waiting for acme/api#1\n\
         Issue order (set with `link_github`'s `after`):\n\
         1. acme/api#12 (issue, not read yet) — https://github.com/acme/api/issues/12 — next to close\n\
         2. acme/api#31 (issue, not read yet) — https://github.com/acme/api/issues/31 — waiting for acme/api#12\n\
         Also linked:\n\
         - acme/api#9 (pull request, not read yet) — https://github.com/acme/api/pull/9"
    );
}
