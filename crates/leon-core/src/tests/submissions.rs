use super::*;
use crate::ports::Image;

#[tokio::test(flavor = "multi_thread")]
async fn a_failed_first_conversation_leaves_no_empty_flow() {
    let h = harness();
    until(&h.core, "loaded", |s| s.loaded).await;
    h.storage
        .fail_conversation
        .store(true, std::sync::atomic::Ordering::Relaxed);
    h.core.send(Intent::NewFlow {
        project: ProjectId(1),
        settings: settings(BackendKind::Codex),
        text: "First".into(),
        images: Vec::new(),
        issue: Some(leon_domain::GhRef::issue("org/project", 1)),
    });
    let s = after_submission(&h).await;
    assert_eq!(h.storage.list_flows().unwrap(), []);
    assert!(s.flows.is_empty());
    assert!(s.flash.is_some());
}

async fn after_submission(h: &Harness) -> Arc<Snapshot> {
    h.core.send(Intent::FoldGroup("after".into(), true));
    until(&h.core, "submitted", |s| s.folded_groups.contains("after")).await
}

#[tokio::test(flavor = "multi_thread")]
async fn a_failed_attachment_rolls_back_only_the_new_conversation() {
    let h = harness();
    let id = new_flow(&h, BackendKind::Codex).await;
    let flow = h.core.snapshot().conversations[&id].conversation.flow;
    h.core.send(Intent::NewConversation {
        flow,
        working_dir: "/code/api".into(),
        settings: settings(BackendKind::Codex),
        text: "Read [Image #1]".into(),
        images: vec![Image::File("broken".into())],
    });
    let s = after_submission(&h).await;
    assert_eq!(s.submission, (2, None));
    assert_eq!(s.flows[0].conversations, [id]);
    assert_eq!(h.storage.list_conversations().unwrap().len(), 1);
    assert_eq!(h.backends.started.lock().unwrap().len(), 1);
}

/// A broken image holds back only the user's queued message: another
/// agent's message waiting for the same conversation still goes (FLOW-1).
#[tokio::test(flavor = "multi_thread")]
async fn restart_keeps_a_message_queued_if_an_image_is_missing() {
    let h = harness();
    let id = new_flow(&h, BackendKind::Codex).await;
    let conversation = h.core.snapshot().conversations[&id].conversation.clone();
    let asker = h
        .storage
        .create_conversation(&crate::ports::NewConversation {
            flow: conversation.flow,
            started_by: None,
            continues: None,
            settings: settings(BackendKind::Codex),
            working_dir: conversation.working_dir,
        })
        .unwrap()
        .id;
    let queued = vec![("See [Image #1]".to_owned(), vec!["broken".into()])];
    let waiting = crate::ports::WaitingFor {
        queued: queued.clone(),
        inbox: vec![crate::ports::Waiting {
            from: asker,
            text: "Review the diff".into(),
            sent: crate::ports::Sent::Request,
        }],
    };
    h.storage.save_waiting(id, &waiting).unwrap();
    let backends = Arc::new(FakeBackends::default());
    let core = start(
        &tokio::runtime::Handle::current(),
        ports(h.storage.clone(), backends.clone()),
        Settings::default(),
    );
    let s = until(&core, "request sent", |s| {
        s.conversations
            .get(&id)
            .is_some_and(|c| c.status == Status::Running)
    })
    .await;
    let kept = crate::ports::WaitingFor {
        queued,
        inbox: Vec::new(),
    };
    assert_eq!(h.storage.waiting().unwrap(), [(id, kept)]);
    assert_eq!(s.conversations[&id].queued.len(), 1);
    assert_eq!(backends.started.lock().unwrap().len(), 1);
    assert!(
        s.flash
            .as_ref()
            .is_some_and(|(_, text)| text.contains("Image #1"))
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_missing_image_never_shifts_the_following_images() {
    for running in [false, true] {
        let h = harness();
        let id = new_flow(&h, BackendKind::ClaudeCode).await;
        next_command(&h, 0).await;
        if !running {
            emit(
                &h,
                0,
                BackendEvent::TurnEnded {
                    stopped: false,
                    usage: None,
                },
            );
            until(&h.core, "idle", |s| {
                s.conversations[&id].status == Status::Idle
            })
            .await;
        }
        h.core.send(Intent::Send {
            conversation: id,
            text: "Compare [Image #1] to [Image #2]".into(),
            images: vec![
                Image::File("broken".into()),
                Image::File("other.png".into()),
            ],
        });
        let s = after_submission(&h).await;
        assert_eq!(s.conversations[&id].queued, []);
        assert!(
            h.backends.started.lock().unwrap()[0]
                .commands
                .try_recv()
                .is_err()
        );
        assert!(
            s.flash
                .as_ref()
                .is_some_and(|(_, text)| text.contains("Image #1"))
        );
    }
}
