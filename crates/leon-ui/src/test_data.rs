//! What the view-model tests build their snapshots from.

use std::path::PathBuf;

use leon_core::{ConversationView, FlowView};
use leon_domain::{
    BackendKind, Conversation, ConversationId, ConversationSettings, Flow, FlowId, ProjectId,
    Status,
};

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
            right_open: false,
        },
        status: Status::Idle,
        conversations: Vec::new(),
        folders: Vec::new(),
        issues: Vec::new(),
    }
}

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
        },
        status: Status::Idle,
        subagents: leon_core::Subagents::default(),
        plan: Vec::new(),
        question: None,
        suggestions: Vec::new(),
        waiting_for: Vec::new(),
        name: format!("conversation {id}"),
        folder: None,
        asked: std::sync::Arc::default(),
        queued: Vec::new(),
    }
}
