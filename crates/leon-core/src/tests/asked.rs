//! Questions an agent asks the user with `ask_questions` (CONV-25): kept and
//! saved, shown as needing the user, answered in one message or skipped.

use leon_domain::{AskedQuestion, NOT_SURE, QuestionAnswer};

use super::agents::call;
use super::*;
use crate::ports::{AppToolCall, NewConversation};

fn question(number: u32, title: &str) -> AskedQuestion {
    AskedQuestion {
        number,
        title: title.into(),
        context: None,
        choices: vec!["Yes".into(), "No".into()],
    }
}

fn three() -> Vec<AskedQuestion> {
    vec![
        question(1, "Keep the old endpoint?"),
        question(2, "Which database?"),
        question(3, "Ship today?"),
    ]
}

fn answer(number: u32, choice: Option<&str>, words: &str) -> QuestionAnswer {
    QuestionAnswer {
        number,
        title: three()
            .into_iter()
            .find(|q| q.number == number)
            .map_or_default(|q| q.title),
        choice: choice.map(str::to_owned),
        words: words.into(),
    }
}

fn end_turn(h: &Harness) {
    emit(h, 0, BackendEvent::Text("A few questions first.".into()));
    emit(
        h,
        0,
        BackendEvent::TurnEnded {
            stopped: false,
            usage: None,
        },
    );
}

/// A conversation whose agent asked three questions and ended its turn,
/// off screen.
async fn asked(h: &Harness) -> ConversationId {
    let id = new_flow(h, BackendKind::ClaudeCode).await;
    h.core.send(Intent::View(None));
    next_command(h, 0).await;
    let said = call(h, id, AppToolCall::AskQuestions(three()))
        .await
        .unwrap();
    assert!(said.contains("End your turn now"), "{said}");
    end_turn(h);
    until(&h.core, "turn ended", |s| {
        s.conversations[&id].status == Status::Idle
    })
    .await;
    id
}

/// The tool returns at once with the questions saved; the turn's end shows
/// the flow needing the user and notifies that the agent needs answers.
#[tokio::test(flavor = "multi_thread")]
async fn asked_questions_are_kept_and_need_the_user() {
    let h = harness();
    let id = new_flow(&h, BackendKind::ClaudeCode).await;
    h.core.send(Intent::View(None));
    next_command(&h, 0).await;
    call(&h, id, AppToolCall::AskQuestions(three()))
        .await
        .unwrap();
    assert_eq!(h.storage.asked.lock().unwrap()[&id], three());
    let s = until(&h.core, "asked", |s| !s.conversations[&id].asked.is_empty()).await;
    let pending = Arc::clone(&s.conversations[&id].asked);
    // Still in its turn: working until it ends.
    assert_eq!(s.flows[0].status, Status::Running);
    end_turn(&h);
    let s = until(&h.core, "notified", |s| !s.notifications.is_empty()).await;
    assert_eq!(s.notifications[0].title, "planner needs your answers");
    assert!(Arc::ptr_eq(&pending, &s.conversations[&id].asked));
    assert_eq!(s.flows[0].status, Status::NeedsInput);
    assert_eq!(s.conversations[&id].shown_status(), Status::NeedsInput);
    assert_eq!(s.conversations[&id].asked.as_ref(), three());
    let empty = call(&h, id, AppToolCall::AskQuestions(Vec::new())).await;
    assert!(empty.is_err());
}

/// Answering some sends one message naming each answer and the ones left;
/// those stay, and answering while the agent works queues (CONV-19).
#[tokio::test(flavor = "multi_thread")]
async fn answers_go_as_one_message_and_the_rest_wait() {
    let h = harness();
    let id = asked(&h).await;
    h.core.send(Intent::AnswerQuestions(
        id,
        vec![
            answer(1, Some("Yes"), "for a month"),
            answer(2, None, " "),
            answer(3, Some(NOT_SURE), ""),
        ],
    ));
    assert_eq!(
        next_command(&h, 0).await,
        BackendCommand::Send(
            "Answers to your questions:\n- Q1. Keep the old endpoint? → Yes. for a month\n- Q2. Unanswered\n- Q3. Ship today? → Not sure"
                .into()
        )
    );
    let s = until(&h.core, "sent", |s| s.conversations[&id].asked.len() == 1).await;
    assert_eq!(
        s.conversations[&id].asked.as_ref(),
        [question(2, "Which database?")]
    );
    assert_eq!(
        h.storage.asked.lock().unwrap()[&id],
        [question(2, "Which database?")]
    );
    // Sent again before the sheet followed: nothing more goes.
    h.core.send(Intent::AnswerQuestions(
        id,
        vec![answer(1, Some("Yes"), "for a month")],
    ));
    // Working on the answers: the last ones wait for the turn's end, after
    // what the user typed before them.
    h.core.send(Intent::Send {
        conversation: id,
        text: "Also keep the logs".into(),
        images: Vec::new(),
    });
    h.core.send(Intent::AnswerQuestions(
        id,
        vec![answer(2, None, "Postgres")],
    ));
    let s = until(&h.core, "queued", |s| {
        s.conversations[&id].queued.len() == 2
    })
    .await;
    let queued: Vec<&str> = s.conversations[&id]
        .queued
        .iter()
        .map(|(text, _)| text.as_str())
        .collect();
    assert_eq!(
        queued,
        [
            "Also keep the logs",
            "Answers to your questions:\n- Q2. Which database? → Postgres"
        ]
    );
    assert_eq!(s.conversations[&id].asked.as_ref(), &[]);
    assert!(h.storage.asked.lock().unwrap().is_empty());
}

/// A question asked again under the same number is another one: an answer
/// written to the old one, sent across the replacement, goes nowhere.
#[tokio::test(flavor = "multi_thread")]
async fn an_answer_to_a_replaced_question_goes_nowhere() {
    let h = harness();
    let id = asked(&h).await;
    let replaced = vec![
        question(1, "Rename the endpoint?"),
        question(2, "Which database?"),
    ];
    call(&h, id, AppToolCall::AskQuestions(replaced.clone()))
        .await
        .unwrap();
    h.core.send(Intent::AnswerQuestions(
        id,
        vec![answer(1, Some("Yes"), "")],
    ));
    h.core.send(Intent::AnswerQuestions(
        id,
        vec![answer(2, None, "Postgres")],
    ));
    // Only the second: the first answered a question no longer asked.
    assert_eq!(
        next_command(&h, 0).await,
        BackendCommand::Send(
            "Answers to your questions:\n- Q1. Unanswered\n- Q2. Which database? → Postgres".into()
        )
    );
    let s = until(&h.core, "sent", |s| s.conversations[&id].asked.len() == 1).await;
    assert_eq!(s.conversations[&id].asked.as_ref(), &replaced[..1]);
}

/// Answers sent whose questions the store could not then drop: nothing is
/// lost, the questions stay (a re-send may repeat an answer), and the flash
/// says whose they are and why; a skip not saved leaves them too.
#[tokio::test(flavor = "multi_thread")]
async fn answers_not_saved_stay_on_the_sheet() {
    let h = harness();
    let id = asked(&h).await;
    h.storage
        .fail_asked
        .store(true, std::sync::atomic::Ordering::Relaxed);
    h.core.send(Intent::AnswerQuestions(
        id,
        vec![answer(1, Some("Yes"), "")],
    ));
    assert_eq!(
        next_command(&h, 0).await,
        BackendCommand::Send(
            "Answers to your questions:\n- Q1. Keep the old endpoint? → Yes\n- Q2. Unanswered\n- Q3. Unanswered"
                .into()
        )
    );
    let s = until(&h.core, "flash", |s| s.flash.is_some()).await;
    let first = says_whose_and_why(&s);
    assert!(
        s.flash
            .as_ref()
            .unwrap()
            .1
            .contains("already sent or queued")
    );
    assert_eq!(s.conversations[&id].asked.as_ref(), three());
    h.core.send(Intent::SkipQuestions(id, three()));
    let s = until(&h.core, "skip flash", |s| {
        s.flash.as_ref().is_some_and(|(n, _)| *n > first)
    })
    .await;
    says_whose_and_why(&s);
    assert_eq!(s.conversations[&id].asked.as_ref(), three());
}

/// Answers that could not be queued while the agent works stay on the
/// sheet, the flash saying whose and why.
#[tokio::test(flavor = "multi_thread")]
async fn answers_not_queued_stay_on_the_sheet() {
    let h = harness();
    let id = asked(&h).await;
    h.core.send(Intent::Send {
        conversation: id,
        text: "Also keep the logs".into(),
        images: Vec::new(),
    });
    next_command(&h, 0).await;
    h.storage
        .fail_waiting
        .store(true, std::sync::atomic::Ordering::Relaxed);
    h.core.send(Intent::AnswerQuestions(
        id,
        vec![answer(1, Some("Yes"), "")],
    ));
    let s = until(&h.core, "flash", |s| s.flash.is_some()).await;
    says_whose_and_why(&s);
    assert_eq!(s.conversations[&id].asked.as_ref(), three());
    assert_eq!(s.conversations[&id].queued, []);
    assert_eq!(h.storage.asked.lock().unwrap()[&id], three());
}

/// The flash names the conversation and the store's error; its number.
fn says_whose_and_why(s: &Snapshot) -> u64 {
    let (n, said) = s.flash.clone().unwrap();
    assert!(
        said.contains("planner") && said.contains("write failed"),
        "{said}"
    );
    n
}

/// Answers to a conversation whose CLI cannot start stay on the sheet; the
/// transcript says why.
#[tokio::test(flavor = "multi_thread")]
async fn answers_a_cli_cannot_take_stay_on_the_sheet() {
    for closed in [false, true] {
        let backends = Arc::new(FakeBackends::default());
        let failure = if closed {
            &backends.close_at_start
        } else {
            &backends.fail_start
        };
        failure.store(true, std::sync::atomic::Ordering::Relaxed);
        let (core, storage, id) = restarted(backends).await;
        core.send(Intent::AnswerQuestions(
            id,
            vec![answer(1, Some("Yes"), "")],
        ));
        let s = until(&core, "failed", |s| {
            s.conversations[&id].status != Status::Idle
        })
        .await;
        assert_eq!(s.conversations[&id].asked.as_ref(), three());
        assert_eq!(storage.asked.lock().unwrap()[&id], three());
        assert_eq!(s.conversations[&id].status, Status::Error);
    }
}

/// The planner asking the user while an agent it started works: the turn's
/// end still tells the user it needs their answers.
#[tokio::test(flavor = "multi_thread")]
async fn questions_beside_a_started_agent_notify() {
    let h = harness();
    let planner = new_flow(&h, BackendKind::ClaudeCode).await;
    h.core.send(Intent::View(None));
    next_command(&h, 0).await;
    call(&h, planner, start_coder()).await.unwrap();
    until(&h.core, "coder", |s| s.conversations.len() == 2).await;
    next_command(&h, 1).await;
    call(&h, planner, AppToolCall::AskQuestions(three()))
        .await
        .unwrap();
    end_turn(&h);
    let s = until(&h.core, "notified", |s| !s.notifications.is_empty()).await;
    assert_eq!(s.notifications[0].title, "planner needs your answers");
    assert_eq!(s.conversations[&planner].shown_status(), Status::NeedsInput);
}

fn start_coder() -> AppToolCall {
    AppToolCall::StartAgent {
        agent: Some("coder".into()),
        prompt: "Implement step 1".into(),
        working_directory: None,
        for_user: false,
        continues: None,
    }
}

/// An agent working on another's request answers to it (FLOW-1): it may
/// ask the user only once the user wrote to it.
#[tokio::test(flavor = "multi_thread")]
async fn an_agent_working_for_another_asks_only_once_the_user_writes() {
    let h = harness();
    let planner = new_flow(&h, BackendKind::ClaudeCode).await;
    next_command(&h, 0).await;
    call(&h, planner, start_coder()).await.unwrap();
    let coder = ConversationId(2);
    until(&h.core, "coder", |s| s.conversations.contains_key(&coder)).await;
    next_command(&h, 1).await;
    let refused = call(&h, coder, AppToolCall::AskQuestions(three())).await;
    let Err(why) = refused else {
        panic!("asked while working for the planner: {refused:?}")
    };
    assert!(why.contains("your answer to it"), "{why}");
    assert!(h.storage.asked.lock().unwrap().is_empty());
    emit(&h, 1, BackendEvent::Text("Step 1 done.".into()));
    emit(
        &h,
        1,
        BackendEvent::TurnEnded {
            stopped: false,
            usage: None,
        },
    );
    until(&h.core, "coder idle", |s| {
        s.conversations[&coder].status == Status::Idle
    })
    .await;
    h.core.send(Intent::Send {
        conversation: coder,
        text: "Ask me instead".into(),
        images: Vec::new(),
    });
    next_command(&h, 1).await;
    call(&h, coder, AppToolCall::AskQuestions(three()))
        .await
        .unwrap();
}

/// "Skip the rest" clears the questions: nothing waits for the user.
#[tokio::test(flavor = "multi_thread")]
async fn skipping_clears_the_questions() {
    let h = harness();
    let id = asked(&h).await;
    h.core.send(Intent::SkipQuestions(id, three()));
    let s = until(&h.core, "skipped", |s| {
        s.conversations[&id].asked.is_empty()
    })
    .await;
    assert_eq!(s.flows[0].status, Status::Idle);
    assert!(h.storage.asked.lock().unwrap().is_empty());
}

/// Leon started again over a conversation whose agent asked three
/// questions, its CLI not running.
async fn restarted(backends: Arc<FakeBackends>) -> (CoreHandle, Arc<FakeStorage>, ConversationId) {
    let storage = Arc::new(FakeStorage::default());
    storage
        .add_project("api", Path::new("/code/api"), 0)
        .unwrap();
    let flow = storage.create_flow(ProjectId(1), "Fix", 0).unwrap();
    let id = storage
        .create_conversation(&NewConversation {
            flow: flow.id,
            started_by: None,
            continues: None,
            settings: settings(BackendKind::Codex),
            working_dir: PathBuf::from("/code/api"),
        })
        .unwrap()
        .id;
    storage.save_asked(id, &three()).unwrap();
    let core = start(
        &tokio::runtime::Handle::current(),
        ports(
            Arc::clone(&storage) as Arc<dyn Storage>,
            backends as Arc<dyn Backends>,
        ),
        Settings::default(),
    );
    until(&core, "loaded", |s| s.loaded).await;
    (core, storage, id)
}

/// Questions saved before Leon quit wait again after it starts.
#[tokio::test(flavor = "multi_thread")]
async fn questions_survive_a_restart() {
    let (core, _, id) = restarted(Arc::new(FakeBackends::default())).await;
    let s = until(&core, "loaded", |s| s.loaded).await;
    assert_eq!(s.conversations[&id].asked.as_ref(), three());
    assert_eq!(s.flows[0].status, Status::NeedsInput);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_delayed_skip_does_not_discard_replacement_questions() {
    let h = harness();
    let id = asked(&h).await;
    let replacement = vec![question(1, "New name?")];
    call(&h, id, AppToolCall::AskQuestions(replacement.clone()))
        .await
        .unwrap();
    h.core.send(Intent::SkipQuestions(id, three()));
    h.core.send(Intent::Send {
        conversation: id,
        text: "One more thing".into(),
        images: vec![],
    });
    next_command(&h, 0).await;
    assert_eq!(h.storage.asked.lock().unwrap().get(&id), Some(&replacement));
}

#[tokio::test(flavor = "multi_thread")]
async fn sheet_answers_wait_for_a_native_permission_card() {
    let h = harness();
    let id = new_flow(&h, BackendKind::ClaudeCode).await;
    next_command(&h, 0).await;
    call(&h, id, AppToolCall::AskQuestions(three()))
        .await
        .unwrap();
    emit(&h, 0, super::questions::question("permission"));
    until(&h.core, "permission", |s| {
        s.conversations[&id].question.is_some()
    })
    .await;
    h.core.send(Intent::AnswerQuestions(
        id,
        vec![answer(1, Some("Yes"), "")],
    ));
    let s = until(&h.core, "queued", |s| s.conversations[&id].asked.len() == 2).await;
    assert_eq!(s.conversations[&id].queued.len(), 1);
    assert_eq!(
        s.conversations[&id].question.as_ref().unwrap().id,
        "permission"
    );
    h.core.send(Intent::Answer {
        conversation: id,
        question: "permission".into(),
        answer: "Deny".into(),
    });
    assert!(matches!(
        next_command(&h, 0).await,
        BackendCommand::Answer { .. }
    ));
    end_turn(&h);
    assert!(
        matches!(next_command(&h, 0).await, BackendCommand::Send(prompt) if prompt.text.contains("Keep the old endpoint?"))
    );
}
