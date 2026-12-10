//! What the view-model tests build their snapshots from.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

use leon_core::{ConversationView, FlowView, Snapshot, Subagents, TranscriptView};
use leon_domain::{
    BackendKind, Binding, Conversation, ConversationId, ConversationSettings, Entry, Flow, FlowId,
    Item, Member, PrState, Project, ProjectId, ProjectWorkspace, PullRequest, Status, TimedEntry,
    profile_file,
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
        asked: Vec::new(),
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
            map: false,
        },
        status: Status::Idle,
        conversations: Vec::new(),
        folders: Vec::new(),
        issues: Vec::new(),
    }
}

/// A member named `name`, nothing else said of it.
pub(crate) fn member(name: &str) -> Member {
    Member {
        name: name.into(),
        ..Member::default()
    }
}

/// League (1), a Project workspace in `/docs/league` listing `members`,
/// `profiles` written; api (2, `/src/api`) is bound as `atlas`; web (3,
/// `/src/web`) is not a member.
pub(crate) fn league(members: &[&str], profiles: &[&str]) -> Snapshot {
    let project = |id, name: &str, path: &str| Project {
        id: ProjectId(id),
        name: name.into(),
        path: path.into(),
        collapsed: false,
    };
    let league = ProjectWorkspace {
        members: members.iter().map(|m| member(m)).collect(),
        items: profiles
            .iter()
            .map(|p| {
                let text = format!("---\nkind: profile\n---\nWhat {p} is.\n");
                Item::parse(&profile_file(p), &text).unwrap()
            })
            .collect(),
        ..ProjectWorkspace::default()
    };
    let bindings = vec![Binding {
        workspace: ProjectId(1),
        member: "atlas".into(),
        folder: "/src/api".into(),
    }];
    // As the core counts it when it reads the Project workspace.
    let budget = leon_core::budget("league", &league, (&bindings, ProjectId(1)));
    Snapshot {
        projects: Arc::new(vec![
            project(1, "league", "/docs/league"),
            project(2, "api", "/src/api"),
            project(3, "web", "/src/web"),
        ]),
        workspaces: Arc::new(HashMap::from([(ProjectId(1), league)])),
        bindings: Arc::new(bindings),
        budgets: Arc::new(HashMap::from([(ProjectId(1), budget)])),
        ..Snapshot::default()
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
        approved_by: vec![],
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
