//! What the view-model tests build their snapshots from.

use std::collections::HashMap;
use std::sync::Arc;

use leon_core::{FlowView, Snapshot};
use leon_domain::{
    Binding, Flow, FlowId, Item, Member, Project, ProjectId, ProjectWorkspace, Status, profile_file,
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
