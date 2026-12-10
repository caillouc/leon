//! The archive and deletion (NAV-8): a flow archived over a month ago is
//! deleted; a deleted flow leaves nothing behind.

use super::*;

/// At launch, a flow in the archive for more than a month is deleted, its
/// to-dos with it; a newer one stays. Archiving notes when, from the clock.
#[tokio::test(flavor = "multi_thread")]
async fn a_flow_archived_over_a_month_ago_is_deleted() {
    let storage = Arc::new(FakeStorage::default());
    storage
        .add_project("api", Path::new("/code/api"), 0)
        .unwrap();
    // The test clock reads 1 000.
    let day = 24 * 60 * 60 * 1000;
    let [old, recent, live] =
        ["Old", "Recent", "Live"].map(|title| storage.create_flow(ProjectId(1), title, 0).unwrap());
    for (mut flow, archived) in [
        (old.clone(), Some(1_000 - 31 * day)),
        (recent, Some(1_000 - 29 * day)),
    ] {
        flow.archived = archived;
        storage.update_flow(&flow).unwrap();
    }
    storage
        .add_todo(old.id, ("Monday", "Merge"), None, 0)
        .unwrap();
    let core = start(
        &tokio::runtime::Handle::current(),
        ports(
            Arc::clone(&storage) as Arc<dyn Storage>,
            Arc::new(FakeBackends::default()) as Arc<dyn Backends>,
        ),
        Settings::default(),
    );
    let s = until(&core, "loaded", |s| s.loaded).await;
    let mut titles: Vec<&str> = s.flows.iter().map(|f| f.flow.title.as_str()).collect();
    titles.sort_unstable();
    assert_eq!(titles, ["Live", "Recent"]);
    assert!(s.todos.is_empty());
    assert_eq!(storage.list_flows().unwrap().len(), 2);
    let archived_of = |s: &Snapshot| s.flow(live.id).and_then(|f| f.flow.archived);
    core.send(Intent::Archive(live.id, true));
    until(&core, "archived now", |s| archived_of(s) == Some(1_000)).await;
    core.send(Intent::Archive(live.id, false));
    until(&core, "back", |s| {
        s.flow(live.id).is_some_and(|f| f.flow.archived.is_none())
    })
    .await;
}

/// Deleting a flow removes what its conversation leaves (its CLI, Leon's
/// log, its CLI session); at launch, the run folder of a conversation
/// deleted meanwhile goes too.
#[tokio::test(flavor = "multi_thread")]
async fn a_deleted_flow_leaves_nothing_behind() {
    let h = harness();
    let id = new_flow(&h, BackendKind::ClaudeCode).await;
    emit(
        &h,
        0,
        BackendEvent::Ready {
            cli_session: "session-1".into(),
        },
    );
    let s = until(&h.core, "its session", |s| {
        s.conversations[&id].conversation.cli_session.is_some()
    })
    .await;
    h.core.send(Intent::Delete(s.flows[0].flow.id));
    let discarded = || h.backends.discarded.lock().unwrap().clone();
    for _ in 0..200 {
        if !discarded().is_empty() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    assert_eq!(
        discarded(),
        [(id, Some((BackendKind::ClaudeCode, "session-1".to_owned())))]
    );

    let backends = Arc::new(FakeBackends::default());
    backends
        .held
        .lock()
        .unwrap()
        .push((ConversationId(99), false));
    let core = start(
        &tokio::runtime::Handle::current(),
        ports(
            Arc::new(FakeStorage::default()) as Arc<dyn Storage>,
            Arc::clone(&backends) as Arc<dyn Backends>,
        ),
        Settings::default(),
    );
    until(&core, "loaded", |s| s.loaded).await;
    for _ in 0..200 {
        if !backends.discarded.lock().unwrap().is_empty() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    assert_eq!(
        *backends.discarded.lock().unwrap(),
        [(ConversationId(99), None)]
    );
}

/// A message the user sends in an archived flow brings it back from the
/// archive (NAV-8).
#[tokio::test(flavor = "multi_thread")]
async fn a_message_sent_in_an_archived_flow_takes_it_out() {
    let h = harness();
    let id = new_flow(&h, BackendKind::ClaudeCode).await;
    emit(
        &h,
        0,
        BackendEvent::TurnEnded {
            stopped: false,
            usage: None,
        },
    );
    let s = until(&h.core, "idle", |s| {
        s.conversations[&id].status == Status::Idle
    })
    .await;
    let flow = s.flows[0].flow.id;
    h.core.send(Intent::Archive(flow, true));
    until(&h.core, "archived", |s| {
        s.flow(flow).is_some_and(|f| f.flow.archived.is_some())
    })
    .await;
    h.core.send(Intent::Send {
        conversation: id,
        text: "Go on".into(),
        images: Vec::new(),
    });
    until(&h.core, "back", |s| {
        s.flow(flow).is_some_and(|f| f.flow.archived.is_none())
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_failed_delete_keeps_the_flow_in_memory() {
    let h = harness();
    let id = new_flow(&h, BackendKind::Codex).await;
    *h.storage.fail_delete.lock().unwrap() = true;
    let flow = h.storage.flows.lock().unwrap()[0].id;
    h.core.send(Intent::Delete(flow));
    h.core
        .send(Intent::FoldGroup("after failed delete".into(), true));
    let snapshot = until(&h.core, "after failed delete", |s| {
        s.folded_groups.contains("after failed delete")
    })
    .await;
    assert!(
        snapshot
            .flash
            .as_ref()
            .is_some_and(|(_, text)| text.contains("Could not delete the flow"))
    );
    assert!(snapshot.flow(flow).is_some());
    assert!(snapshot.conversations.contains_key(&id));
    assert_eq!(h.storage.list_flows().unwrap().len(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_failed_edit_keeps_the_previous_flow_state() {
    let h = harness();
    new_flow(&h, BackendKind::Codex).await;
    *h.storage.fail_update_flow.lock().unwrap() = true;
    let flow = h.storage.flows.lock().unwrap()[0].id;
    h.core.send(Intent::Rename(flow, "new title".into()));
    h.core
        .send(Intent::FoldGroup("after failed edit".into(), true));
    let snapshot = until(&h.core, "after failed edit", |s| {
        s.folded_groups.contains("after failed edit")
    })
    .await;
    assert!(
        snapshot
            .flash
            .as_ref()
            .is_some_and(|(_, text)| text.contains("Could not save the flow"))
    );
    assert_eq!(snapshot.flow(flow).unwrap().flow.title, "Fix the retry bug");
    assert_eq!(
        h.storage.list_flows().unwrap()[0].title,
        "Fix the retry bug"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn removing_a_project_cleans_leon_files_without_provider_session() {
    let h = harness();
    let id = new_flow(&h, BackendKind::ClaudeCode).await;
    emit(
        &h,
        0,
        BackendEvent::Ready {
            cli_session: "session-1".into(),
        },
    );
    until(&h.core, "its session", |s| {
        s.conversations[&id].conversation.cli_session.is_some()
    })
    .await;
    h.core.send(Intent::RemoveProject(ProjectId(1)));
    until(&h.core, "project removed", |s| s.projects.is_empty()).await;
    for _ in 0..200 {
        if !h.backends.discarded.lock().unwrap().is_empty() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    assert_eq!(*h.backends.discarded.lock().unwrap(), [(id, None)]);
}
