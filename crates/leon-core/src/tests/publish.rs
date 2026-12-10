//! What each snapshot shares with the one before: the parts a Project
//! workspace's page is made of stay the same `Arc` while a conversation
//! streams, so the page is kept (PW-15); a change to one is a new one.

use super::*;

/// Whether `a` and `b` hold the same parts the Project workspace's page is
/// made of, by identity, as `leon_ui::page_model::same_page` compares them.
fn same_page_parts(a: &Snapshot, b: &Snapshot) -> bool {
    Arc::ptr_eq(&a.projects, &b.projects)
        && Arc::ptr_eq(&a.workspaces, &b.workspaces)
        && Arc::ptr_eq(&a.bindings, &b.bindings)
        && Arc::ptr_eq(&a.profile_ages, &b.profile_ages)
        && Arc::ptr_eq(&a.budgets, &b.budgets)
        && Arc::ptr_eq(&a.noted, &b.noted)
        && Arc::ptr_eq(&a.flows, &b.flows)
        && Arc::ptr_eq(&a.todos, &b.todos)
        && Arc::ptr_eq(&a.prs, &b.prs)
        && Arc::ptr_eq(&a.linked_prs, &b.linked_prs)
        && Arc::ptr_eq(&a.git, &b.git)
        && Arc::ptr_eq(&a.branch_checks, &b.branch_checks)
        && Arc::ptr_eq(&a.touched, &b.touched)
        && Arc::ptr_eq(&a.numbers, &b.numbers)
}

#[tokio::test(flavor = "multi_thread")]
async fn a_streaming_conversation_keeps_the_page_s_parts_and_a_change_does_not() {
    let h = harness();
    let id = new_flow(&h, BackendKind::Codex).await;
    emit(
        &h,
        0,
        BackendEvent::Ready {
            cli_session: "thread-1".into(),
        },
    );
    emit(&h, 0, BackendEvent::TextDelta("Look".into()));
    let first = until(&h.core, "partial text", |s| {
        s.transcripts[&id].partial.as_deref() == Some("Look")
    })
    .await;
    emit(&h, 0, BackendEvent::TextDelta(" closer".into()));
    let second = until(&h.core, "more text", |s| {
        s.transcripts[&id].partial.as_deref() == Some("Look closer")
    })
    .await;
    assert!(same_page_parts(&first, &second));

    let flow = second.flows[0].flow.id;
    h.core.send(Intent::Rename(flow, "Retry".into()));
    let renamed = until(&h.core, "renamed", |s| s.flows[0].flow.title == "Retry").await;
    assert!(!Arc::ptr_eq(&second.flows, &renamed.flows));
}
