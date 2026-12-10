//! What the user does while a turn runs: Stop holds what waits for the
//! conversation (CONV-6, CONV-19, FLOW-1); another CLI chosen takes over
//! once the turn ends (CONV-5).

use super::agents::call;
use super::*;
use crate::ports::AppToolCall;

fn end_turn(h: &Harness, index: usize, stopped: bool) {
    emit(
        h,
        index,
        BackendEvent::TurnEnded {
            stopped,
            usage: None,
        },
    );
}

fn send(h: &Harness, conversation: ConversationId, text: &str) {
    h.core.send(Intent::Send {
        conversation,
        text: text.into(),
        images: Vec::new(),
    });
}

/// Nothing more reaches the CLI for now.
async fn nothing_sent(h: &Harness, index: usize) {
    tokio::time::sleep(Duration::from_millis(100)).await;
    let next = h.backends.started.lock().unwrap()[index]
        .commands
        .try_recv();
    assert!(next.is_err(), "{next:?}");
}

/// Stopped, a conversation keeps its queued message until the user writes
/// to it again; from then on, the usual rule: it goes when that turn ends.
#[tokio::test(flavor = "multi_thread")]
async fn a_stop_holds_the_queued_messages_until_the_user_writes_again() {
    let h = harness();
    let id = new_flow(&h, BackendKind::Codex).await;
    next_command(&h, 0).await;
    send(&h, id, "Then update the docs");
    until(&h.core, "queued", |s| {
        s.conversations[&id].queued.len() == 1
    })
    .await;
    h.core.send(Intent::Stop(id));
    assert_eq!(next_command(&h, 0).await, BackendCommand::Interrupt);
    end_turn(&h, 0, true);
    let s = until(&h.core, "stopped", |s| s.flows[0].status == Status::Idle).await;
    assert_eq!(
        entries(&s, id).iter().rev().nth(1),
        Some(&Entry::Stopped {
            working: Vec::new()
        })
    );
    nothing_sent(&h, 0).await;
    let s = until(&h.core, "kept", |s| s.conversations[&id].queued.len() == 1).await;
    assert_eq!(s.conversations[&id].queued[0].0, "Then update the docs");

    send(&h, id, "Only fix the test");
    assert_eq!(
        next_command(&h, 0).await,
        BackendCommand::Send("Only fix the test".into())
    );
    end_turn(&h, 0, false);
    assert_eq!(
        next_command(&h, 0).await,
        BackendCommand::Send("Then update the docs".into())
    );
}

/// The stop is saved: after a restart the queued message still waits for
/// the user, then goes after the user's next message (CONV-6, I30).
#[tokio::test(flavor = "multi_thread")]
async fn a_stop_holds_the_queued_messages_after_a_restart() {
    let h = harness();
    let id = new_flow(&h, BackendKind::Codex).await;
    next_command(&h, 0).await;
    send(&h, id, "Then update the docs");
    until(&h.core, "queued", |s| {
        s.conversations[&id].queued.len() == 1
    })
    .await;
    h.core.send(Intent::Stop(id));
    assert_eq!(next_command(&h, 0).await, BackendCommand::Interrupt);
    end_turn(&h, 0, true);
    until(&h.core, "stopped", |s| s.flows[0].status == Status::Idle).await;

    let backends = Arc::new(FakeBackends::default());
    let h = Harness {
        core: start(
            &tokio::runtime::Handle::current(),
            ports(h.storage.clone(), backends.clone()),
            Settings::default(),
        ),
        storage: h.storage,
        backends,
        git: h.git,
    };
    until(&h.core, "held", |s| {
        s.loaded
            && s.conversations
                .get(&id)
                .is_some_and(|c| c.queued.len() == 1)
    })
    .await;
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert!(h.backends.started.lock().unwrap().is_empty());

    send(&h, id, "Only fix the test");
    started(&h, 1).await;
    assert_eq!(
        next_command(&h, 0).await,
        BackendCommand::Send("Only fix the test".into())
    );
    end_turn(&h, 0, false);
    assert_eq!(
        next_command(&h, 0).await,
        BackendCommand::Send("Then update the docs".into())
    );
}

/// The answer of an agent a stopped conversation started waits too, and the
/// stop says so; the agent itself goes on (FLOW-1).
#[tokio::test(flavor = "multi_thread")]
async fn a_stop_holds_the_answers_of_the_agents_it_started() {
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

    h.core.send(Intent::Stop(planner));
    assert_eq!(next_command(&h, 0).await, BackendCommand::Interrupt);
    end_turn(&h, 0, true);
    let s = until(&h.core, "stopped", |s| {
        s.conversations[&planner].status == Status::Idle
    })
    .await;
    assert!(entries(&s, planner).contains(&Entry::Stopped {
        working: vec![ConversationId(2)]
    }));
    assert_eq!(s.conversations[&ConversationId(2)].status, Status::Running);

    emit(&h, 1, BackendEvent::Text("Step 1 done.".into()));
    end_turn(&h, 1, false);
    until(&h.core, "coder idle", |s| {
        s.conversations[&ConversationId(2)].status == Status::Idle
    })
    .await;
    nothing_sent(&h, 0).await;

    send(&h, planner, "Carry on");
    assert_eq!(
        next_command(&h, 0).await,
        BackendCommand::Send("Carry on".into())
    );
    end_turn(&h, 0, false);
    assert_eq!(
        next_command(&h, 0).await,
        BackendCommand::Send("[From coder · conversation 2]\n\nStep 1 done.".into())
    );
}

/// Another CLI chosen in a turn: the turn ends on the first, then the next
/// message starts the other with the conversation so far, never resuming a
/// session the first told meanwhile (CONV-5).
#[tokio::test(flavor = "multi_thread")]
async fn another_cli_chosen_in_a_turn_takes_over_when_it_ends() {
    let h = harness();
    let id = new_flow(&h, BackendKind::Codex).await;
    next_command(&h, 0).await;
    emit(&h, 0, BackendEvent::Text("Plan: raise the limit.".into()));
    h.core.send(Intent::ChangeSettings {
        conversation: id,
        settings: settings(BackendKind::ClaudeCode),
    });
    // The CLI tells its session only after the change: it must not resume.
    until(&h.core, "changed", |s| {
        s.conversations[&id].conversation.settings.backend == BackendKind::ClaudeCode
    })
    .await;
    emit(
        &h,
        0,
        BackendEvent::Ready {
            cli_session: "thread-1".into(),
        },
    );
    send(&h, id, "Go ahead");
    let s = until(&h.core, "queued", |s| {
        !s.conversations[&id].queued.is_empty()
    })
    .await;
    assert_eq!(s.flows[0].status, Status::Running);
    end_turn(&h, 0, false);
    started(&h, 2).await;
    let spec = h.backends.started.lock().unwrap()[1].spec.clone();
    assert_eq!(spec.settings.backend, BackendKind::ClaudeCode);
    assert_eq!(spec.resume, None);
    let BackendCommand::Send(crate::ports::Prompt { text: message, .. }) =
        next_command(&h, 1).await
    else {
        panic!("expected a message")
    };
    assert!(
        message.contains("Assistant: Plan: raise the limit."),
        "{message}"
    );
    assert!(message.ends_with("Go ahead"), "{message}");
}

/// A message sent again (a rewind) is the user writing to it: what waited
/// goes once that turn ends (CONV-6, CONV-7).
#[tokio::test(flavor = "multi_thread")]
async fn a_rewind_after_a_stop_lets_what_waits_go() {
    let h = harness();
    let id = new_flow(&h, BackendKind::Codex).await;
    next_command(&h, 0).await;
    emit(
        &h,
        0,
        BackendEvent::Ready {
            cli_session: "thread-1".into(),
        },
    );
    send(&h, id, "Then update the docs");
    until(&h.core, "queued", |s| {
        s.conversations[&id].queued.len() == 1
    })
    .await;
    h.core.send(Intent::Stop(id));
    assert_eq!(next_command(&h, 0).await, BackendCommand::Interrupt);
    end_turn(&h, 0, true);
    until(&h.core, "stopped", |s| s.flows[0].status == Status::Idle).await;
    h.core.send(Intent::Rewind {
        conversation: id,
        entry: 0,
        text: "Fix it another way".into(),
        images: Vec::new(),
    });
    let BackendCommand::Send(_) = next_command(&h, 0).await else {
        panic!("expected the edited message")
    };
    end_turn(&h, 0, false);
    assert_eq!(
        next_command(&h, 0).await,
        BackendCommand::Send("Then update the docs".into())
    );
}

/// A Stop arriving once the turn had already ended on its own stops
/// nothing: the CLI says so, and what waits goes as usual (CONV-6).
#[tokio::test(flavor = "multi_thread")]
async fn a_stop_too_late_holds_nothing() {
    let h = harness();
    let id = new_flow(&h, BackendKind::Codex).await;
    next_command(&h, 0).await;
    send(&h, id, "Then update the docs");
    until(&h.core, "queued", |s| {
        s.conversations[&id].queued.len() == 1
    })
    .await;
    h.core.send(Intent::Stop(id));
    assert_eq!(next_command(&h, 0).await, BackendCommand::Interrupt);
    end_turn(&h, 0, false);
    assert_eq!(
        next_command(&h, 0).await,
        BackendCommand::Send("Then update the docs".into())
    );
}

/// A Stop arriving when no turn runs (the UI showed one a moment longer)
/// reaches no CLI: nothing is marked stopped (CONV-6).
#[tokio::test(flavor = "multi_thread")]
async fn a_stop_with_no_turn_running_does_nothing() {
    let h = harness();
    let id = new_flow(&h, BackendKind::ClaudeCode).await;
    next_command(&h, 0).await;
    end_turn(&h, 0, false);
    until(&h.core, "idle", |s| s.flows[0].status == Status::Idle).await;
    h.core.send(Intent::Stop(id));
    nothing_sent(&h, 0).await;
}

/// An agent messaging a conversation the user stopped is told its message
/// waits for the user, and does not wait for its answer (FLOW-1).
#[tokio::test(flavor = "multi_thread")]
async fn a_message_to_a_stopped_conversation_is_not_waited_for() {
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
    let coder = ConversationId(2);
    h.core.send(Intent::Stop(coder));
    assert_eq!(next_command(&h, 1).await, BackendCommand::Interrupt);
    end_turn(&h, 1, true);
    until(&h.core, "coder stopped", |s| {
        s.conversations[&coder].status == Status::Idle
    })
    .await;
    let message = AppToolCall::MessageAgent {
        conversation: "coder".into(),
        text: "Also step 2".into(),
    };
    let reply = call(&h, planner, message).await.unwrap();
    assert!(reply.contains("was stopped by the user"), "{reply}");
    // The planner's turn ends: the coder's earlier answer reaches it.
    end_turn(&h, 0, false);
    let s = until(&h.core, "answer in", |s| {
        entries(s, planner)
            .iter()
            .any(|e| matches!(e, Entry::FromAgent { from, answer: true, .. } if *from == coder))
    })
    .await;
    assert_eq!(s.conversations[&planner].waiting_for, []);
    nothing_sent(&h, 1).await;
}

/// An agent the user stopped answers its asker with what it wrote so far,
/// saying first that the user stopped it (CONV-6, FLOW-1).
#[tokio::test(flavor = "multi_thread")]
async fn a_stopped_agent_answers_that_the_user_stopped_it() {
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
    end_turn(&h, 0, false);
    let coder = ConversationId(2);
    emit(&h, 1, BackendEvent::Text("Half of step 1.".into()));
    h.core.send(Intent::Stop(coder));
    assert_eq!(next_command(&h, 1).await, BackendCommand::Interrupt);
    end_turn(&h, 1, true);
    assert_eq!(
        next_command(&h, 0).await,
        BackendCommand::Send(
            "[From coder · conversation 2]\n\nThe user stopped it before it finished.\n\n\
             Half of step 1."
                .into()
        )
    );
}

/// A queued message edited in a stopped conversation goes back to its
/// place, and all go as one message (CONV-6, CONV-19).
#[tokio::test(flavor = "multi_thread")]
async fn an_edited_message_of_a_stopped_conversation_goes_with_the_others() {
    let h = harness();
    let id = new_flow(&h, BackendKind::Codex).await;
    next_command(&h, 0).await;
    send(&h, id, "first");
    send(&h, id, "second");
    until(&h.core, "queued", |s| {
        s.conversations[&id].queued.len() == 2
    })
    .await;
    h.core.send(Intent::Stop(id));
    assert_eq!(next_command(&h, 0).await, BackendCommand::Interrupt);
    end_turn(&h, 0, true);
    until(&h.core, "stopped", |s| s.flows[0].status == Status::Idle).await;
    h.core.send(Intent::Unqueue(id, 1));
    until(&h.core, "out to edit", |s| {
        s.conversations[&id].queued.len() == 1
    })
    .await;
    h.core.send(Intent::Requeue {
        conversation: id,
        at: 1,
        text: "second, edited".into(),
        images: Vec::new(),
    });
    assert_eq!(
        next_command(&h, 0).await,
        BackendCommand::Send("first\n\nsecond, edited".into())
    );
}
