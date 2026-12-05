//! What the view-model tests build their snapshots from.

use std::path::PathBuf;
use std::sync::Arc;

use leon_core::{ConversationView, FlowView, Subagents, TranscriptView};
use leon_domain::{
    BackendKind, Conversation, ConversationId, ConversationSettings, Entry, Flow, FlowId, PrState,
    ProjectId, PullRequest, Status, TimedEntry,
};

/// A conversation view for view-model tests. Its id and starter are the only
/// fields that vary between the flow diagram fixtures.
pub(crate) fn conversation(id: i64, started_by: Option<i64>) -> ConversationView {
    ConversationView {
        conversation: Conversation {
            id: ConversationId(id),
            flow: FlowId(1),
            started_by: started_by.map(ConversationId),
            continues: None,
            settings: ConversationSettings {
                backend: BackendKind::Codex,
                agent: None,
                model: None,
                effort: None,
                permission: "auto".into(),
            },
            working_dir: PathBuf::from("/code"),
            cli_session: None,
            unread: false,
            folder: None,
            tab_closed: false,
            failed: false,
            stopped: false,
        },
        status: Status::Idle,
        subagents: Subagents::default(),
        plan: Vec::new(),
        question: None,
        suggestions: Vec::new(),
        waiting_for: Vec::new(),
        name: format!("conversation {id}"),
        folder: None,
        queued: Vec::new(),
    }
}

/// Each entry is one tick later than the previous one.
pub(crate) fn transcript(entries: Vec<Entry>) -> Arc<TranscriptView> {
    Arc::new(TranscriptView {
        entries: Arc::new(
            (0..)
                .zip(entries)
                .map(|(at, entry)| TimedEntry { at, entry })
                .collect(),
        ),
        partial: None,
    })
}

/// An idle flow in `project`, without conversations, pin or archive.
pub(crate) fn flow_view(id: FlowId, project: ProjectId) -> FlowView {
    FlowView {
        flow: Flow {
            id,
            project,
            title: "Flow".into(),
            pinned: false,
            archived: None,
            unread: false,
            updated_at: 0,
            folders: Vec::new(),
            links: Vec::new(),
            after: Vec::new(),
            todo_position: 0,
        },
        status: Status::Idle,
        conversations: Vec::new(),
        folders: Vec::new(),
        issues: Vec::new(),
    }
}

/// An unblocked pull request without checks.
pub(crate) fn pr(number: u64, state: PrState) -> PullRequest {
    PullRequest {
        repo: "acme/api".into(),
        number,
        title: format!("PR {number}"),
        url: String::new(),
        state,
        branch: String::new(),
        base: "main".into(),
        labels: vec![],
        checks: vec![],
        rollup: None,
        reviewers: vec![],
        comments: vec![],
        body: String::new(),
        threads: vec![],
        author: String::new(),
        closes: vec![],
        lines: None,
        conflicts: false,
    }
}

#[cfg(feature = "preview")]
pub(crate) fn todo(id: i64) -> leon_domain::Todo {
    leon_domain::Todo {
        id: leon_domain::TodoId(id),
        flow: FlowId(1),
        when: "the build is green".into(),
        what: "publish the release".into(),
        done: false,
        by: Some(leon_domain::ConversationId(3)),
        added_at: 0,
    }
}
