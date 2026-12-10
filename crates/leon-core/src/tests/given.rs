//! What each conversation is given with Leon's rules (PW-9, PW-10), the
//! same in every CLI; whether a flow's stats say the map was given (USE-2);
//! and "Projects touched" (PW-12).

use super::workspaces::FakeFiles;
use super::*;
use crate::Touch;
use crate::given::{map, member_view};
use crate::ports::{Git, WorkspaceFiles};

const RULES: &str = "Keep Leon up to date.";

/// api, then League in `/docs/league`, whose atlas is bound to api by its
/// `origin`; League's id, and its files.
pub(super) async fn league() -> (Harness, ProjectId, Arc<FakeFiles>) {
    let storage = Arc::new(FakeStorage::default());
    storage
        .add_project("api", Path::new("/code/api"), 0)
        .unwrap();
    let docs = storage
        .add_project("league", Path::new("/docs/league"), 0)
        .unwrap();
    let files = Arc::new(FakeFiles::default());
    files.put("/docs/league", crate::given::tests::league());
    let h = league_core(storage, &files, Arc::new(repo::FakeGit::on_gitlab()));
    until(&h.core, "atlas bound", |s| {
        s.loaded && s.bindings.len() == 1
    })
    .await;
    (h, docs.id, files)
}

/// A core started on `storage`, League's `files` and `git`, with CLIs of
/// its own.
fn league_core(
    storage: Arc<FakeStorage>,
    files: &Arc<FakeFiles>,
    git: Arc<repo::FakeGit>,
) -> Harness {
    let backends = Arc::new(FakeBackends::default());
    let core = start(
        &tokio::runtime::Handle::current(),
        Ports {
            workspace_files: Arc::clone(files) as Arc<dyn WorkspaceFiles>,
            git: Arc::clone(&git) as Arc<dyn Git>,
            ..ports(
                Arc::clone(&storage) as Arc<dyn Storage>,
                Arc::clone(&backends) as Arc<dyn Backends>,
            )
        },
        Settings::default(),
    );
    Harness {
        core,
        storage,
        backends,
        git,
    }
}

/// Starts a flow of `project` on `backend`, then waits for its CLI, the
/// `count`th started.
pub(super) async fn flow_in(
    h: &Harness,
    project: ProjectId,
    backend: BackendKind,
    count: usize,
) -> FlowId {
    h.core.send(Intent::NewFlow {
        project,
        settings: settings(backend),
        text: "Add the field".into(),
        images: Vec::new(),
        issue: None,
    });
    started(h, count).await;
    let conversation = h.backends.started.lock().unwrap()[count - 1]
        .spec
        .conversation;
    let s = until(&h.core, "its conversation", |s| {
        s.conversations.contains_key(&conversation)
    })
    .await;
    s.conversations[&conversation].conversation.flow
}

/// Starts a conversation of `flow` in `dir`, the `count`th CLI started.
async fn conversation_in(h: &Harness, flow: FlowId, dir: &str, count: usize) {
    h.core.send(Intent::NewConversation {
        flow,
        settings: settings(BackendKind::ClaudeCode),
        working_dir: dir.into(),
        text: "Look".into(),
        images: Vec::new(),
    });
    started(h, count).await;
}

/// What the `index`th CLI started is told by Leon.
pub(super) fn told(h: &Harness, index: usize) -> Option<String> {
    h.backends.started.lock().unwrap()[index]
        .spec
        .app_instructions
        .clone()
}

/// In League's folder the map, in every CLI alike; in atlas's folder or
/// a worktree of it, atlas's view; elsewhere and in an ordinary project,
/// Leon's rules alone, as before.
#[tokio::test(flavor = "multi_thread")]
async fn each_conversation_is_given_what_fits_where_it_was_started() {
    let (h, league, _files) = league().await;
    let backends = [
        BackendKind::ClaudeCode,
        BackendKind::Codex,
        BackendKind::CopilotCli,
    ];
    let mut flow = None;
    for (n, backend) in backends.into_iter().enumerate() {
        flow = Some(flow_in(&h, league, backend, n + 1).await);
    }
    let flow = flow.unwrap();
    let s = until(&h.core, "the map given", |s| {
        s.flows.iter().filter(|f| f.flow.map).count() == 3
    })
    .await;
    let w = &s.workspaces[&league];
    let the_map = format!(
        "{RULES}\n\n{}",
        map("League", w, (&s.bindings, league)).text
    );
    assert!(the_map.contains("atlas  /code/api  Match results API."));
    for index in 0..3 {
        assert_eq!(
            told(&h, index).as_deref(),
            Some(the_map.as_str()),
            "{index}"
        );
    }
    conversation_in(&h, flow, "/code/api/services", 4).await;
    conversation_in(&h, flow, "/elsewhere/.worktrees/api-fix/services", 5).await;
    conversation_in(&h, flow, "/elsewhere", 6).await;
    let atlas = member_view("League", w, &w.members[0], Path::new("/docs/league"));
    let atlas = format!("{RULES}\n\n{}", atlas.text);
    assert_eq!(told(&h, 3).as_deref(), Some(atlas.as_str()), "in atlas");
    assert_eq!(
        told(&h, 4).as_deref(),
        Some(atlas.as_str()),
        "in its worktree"
    );
    assert_eq!(told(&h, 5).as_deref(), Some(RULES), "elsewhere");
    let ordinary = flow_in(&h, ProjectId(1), BackendKind::Codex, 7).await;
    assert_eq!(told(&h, 6).as_deref(), Some(RULES), "an ordinary project");
    let s = until(&h.core, "the ordinary flow", |s| s.flow(ordinary).is_some()).await;
    assert!(!s.flow(ordinary).unwrap().flow.map);
    // An ordinary flow's conversation in League's folder: the map, without
    // the reminder of a tool it does not have (PW-13).
    conversation_in(&h, ordinary, "/docs/league", 8).await;
    let without = the_map.strip_suffix(crate::given::NOTE).unwrap().trim_end();
    assert_eq!(told(&h, 7).as_deref(), Some(without), "an ordinary flow");
}

/// atlas checked by one flow, changed in its worktree by another; hermes
/// and stats never visited; the stats count the map and the members
/// visited (USE-2). Both still run: the page's numbers leave what they
/// touched as read up to now (PW-12).
#[tokio::test(flavor = "multi_thread")]
async fn projects_touched_and_the_stats_read_them() {
    let (h, league, files) = league().await;
    let checked = flow_in(&h, league, BackendKind::ClaudeCode, 1).await;
    conversation_in(&h, checked, "/code/api/services", 2).await;
    let changed = flow_in(&h, league, BackendKind::Codex, 3).await;
    conversation_in(&h, changed, "/elsewhere/.worktrees/api-fix", 4).await;
    let ordinary = flow_in(&h, ProjectId(1), BackendKind::Codex, 5).await;
    for flow in [checked, changed, ordinary] {
        h.core.send(Intent::View(Some(flow)));
    }
    let s = until(&h.core, "touched", |s| s.touched.len() == 2).await;
    let members = |atlas| {
        vec![
            ("atlas".to_owned(), atlas),
            ("hermes".to_owned(), Touch::NotVisited),
            ("stats".to_owned(), Touch::NotVisited),
        ]
    };
    assert_eq!(s.touched[&checked], members(Touch::Checked));
    // With the commits its worktree got, up to now.
    assert_eq!(s.touched[&changed], members(Touch::Changed { commits: 2 }));
    h.core.send(Intent::ReadNumbers(league));
    let s = until(&h.core, "numbers", |s| s.numbers.contains_key(&league)).await;
    assert_eq!(s.touched[&changed], members(Touch::Changed { commits: 2 }));
    let stats = crate::project_stats(&*h.storage, &*files, &*h.git, league).unwrap();
    let columns: Vec<Vec<&str>> = stats
        .lines()
        .skip(1)
        .map(|l| l.split('\t').collect())
        .collect();
    // map, conversations, members visited.
    for line in &columns {
        assert_eq!(line[3..6], ["yes", "2", "1"], "{line:?}");
    }
    assert_eq!(columns.len(), 2);
}

/// A message waiting since before a restart starts its CLI once the
/// Project workspaces are read, so it is given the map and `remember`
/// (PW-9, PW-13, I30).
#[tokio::test(flavor = "multi_thread")]
async fn a_message_waiting_at_start_goes_with_the_map() {
    let (h, league, files) = league().await;
    flow_in(&h, league, BackendKind::ClaudeCode, 1).await;
    let id = h.backends.started.lock().unwrap()[0].spec.conversation;
    h.core.send(Intent::Send {
        conversation: id,
        text: "Then update the docs".into(),
        images: Vec::new(),
    });
    until(&h.core, "queued", |s| {
        s.conversations[&id].queued.len() == 1
    })
    .await;

    let h = league_core(h.storage, &files, h.git);
    started(&h, 1).await;
    let spec = h.backends.started.lock().unwrap()[0].spec.clone();
    assert_eq!(spec.conversation, id);
    let told = spec.app_instructions.unwrap_or_default();
    assert!(told.contains("Project workspace League"), "{told}");
    let leon = spec.mcp_servers.iter().find(|s| s.name == "leon").unwrap();
    assert_eq!(leon.args, ["mcp", "remember"]);
}
