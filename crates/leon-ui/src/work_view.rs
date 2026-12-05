//! "Work in progress" on a Project workspace's page (PW-15): its flows not
//! archived, by state as the left pane says it (NAV-5), each with its open
//! to-dos (TODO-2), what its members got from it, the commits made there
//! ("Projects touched", PW-12), and its pull requests or merge requests and
//! its branches' pipelines or checks (CTX-1, HOST-5), as Info shows them.

use std::cmp::Reverse;

use gpui::{AnyElement, Context, FontWeight, IntoElement, div, prelude::*};
use leon_core::{FlowView, Snapshot, Touch};
use leon_domain::{Attention, Check, FlowId, ProjectId, PullRequest, Todo};

use crate::flow_row::attention_icon;
use crate::gh_rows::{Fold, branch_row, flow_link, pr_row};
use crate::theme::{self, rem};
use crate::widgets::{empty, label};
use crate::workspace::Workspace;
use crate::workspace_page::{card, row};

/// Where the page's to-dos are edited in place: drawn as in Info.
const PLACE: &str = "workspace";

/// A flow as "Work in progress" shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct WorkFlow {
    pub id: FlowId,
    pub title: String,
    /// What it asks of the user (NAV-5).
    pub attention: Attention,
    /// What its members got from it, in the shared file's order:
    /// "atlas: 2 commits".
    pub got: Vec<String>,
    /// Its open to-dos.
    pub todos: Vec<Todo>,
    /// Its requests' label in their hosts' words, when it has a request or
    /// a branch's pipeline (I49).
    pub requests_label: Option<String>,
    /// Its pull requests and merge requests, the most active first.
    pub requests: Vec<PullRequest>,
    /// Its folders' branches with no request: repository, branch, latest
    /// pipeline or checks (HOST-5).
    pub branches: Vec<(Option<String>, String, Vec<Check>)>,
}

/// What "Work in progress" shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Work {
    /// How many flows are in each state, the most pressing first; empty
    /// without a flow.
    pub states: String,
    /// The flows, the most pressing state first, then the latest active.
    pub flows: Vec<WorkFlow>,
}

/// A state's word, as the left pane and the Flow say it.
fn state_word(attention: Attention) -> &'static str {
    match attention {
        Attention::Failed => "Error",
        Attention::NeedsYou => "Needs you",
        Attention::Review => "To review",
        Attention::Working => "Working",
        Attention::Nothing => "Idle",
    }
}

/// The work in progress of Project workspace `id`.
pub(crate) fn work(snapshot: &Snapshot, id: ProjectId) -> Work {
    let mut views: Vec<_> = snapshot
        .flows
        .iter()
        .filter(|f| f.flow.project == id && f.flow.archived.is_none())
        .map(|f| (Attention::of(f.status, f.flow.unread), f))
        .collect();
    views.sort_by_key(|(attention, f)| (Reverse(*attention), Reverse(f.flow.updated_at)));
    let mut states: Vec<(Attention, usize)> = Vec::new();
    for (attention, _) in &views {
        match states.last_mut() {
            Some((last, n)) if last == attention => *n += 1,
            _ => states.push((*attention, 1)),
        }
    }
    let states = states
        .iter()
        .map(|(attention, n)| format!("{}: {n}", state_word(*attention)))
        .collect::<Vec<_>>()
        .join(" · ");
    let flows = views
        .into_iter()
        .map(|(attention, view)| work_flow(snapshot, attention, view))
        .collect();
    Work { states, flows }
}

/// Flow `view` as "Work in progress" shows it.
fn work_flow(snapshot: &Snapshot, attention: Attention, view: &FlowView) -> WorkFlow {
    let got = snapshot
        .touched
        .get(&view.flow.id)
        .into_iter()
        .flatten()
        .filter_map(|(member, touch)| match touch {
            Touch::Changed { commits: 0 } => Some(format!("{member}: changes not committed")),
            Touch::Changed { commits: 1 } => Some(format!("{member}: 1 commit")),
            Touch::Changed { commits } => Some(format!("{member}: {commits} commits")),
            Touch::Checked | Touch::NotVisited => None,
        })
        .collect();
    let requests: Vec<PullRequest> = snapshot.prs_of(view).into_iter().cloned().collect();
    let branches: Vec<_> = snapshot
        .branch_checks_of(view)
        .into_iter()
        .filter_map(|(folder, checks)| {
            let git = snapshot.git.get(folder)?;
            Some((git.repo.clone(), git.branch.clone()?, checks.to_vec()))
        })
        .collect();
    let requests_label = (!requests.is_empty() || !branches.is_empty()).then(|| {
        let repos = requests
            .iter()
            .map(|pr| pr.repo.as_str())
            .chain(branches.iter().filter_map(|b| b.0.as_deref()));
        crate::host_words::requests_label(&crate::host_words::hosts(repos))
    });
    WorkFlow {
        id: view.flow.id,
        title: view.flow.title.clone(),
        attention,
        got,
        todos: snapshot
            .todos
            .iter()
            .filter(|t| t.flow == view.flow.id && !t.done)
            .cloned()
            .collect(),
        requests_label,
        requests,
        branches,
    }
}

impl Workspace {
    /// The page's "Work in progress", how many flows in each state on its
    /// head; each flow a row: its state's icon, its title and "Open flow",
    /// what its members got, its open to-dos, its requests and branches.
    pub(crate) fn work_card(&self, id: ProjectId, cx: &mut Context<Self>) -> AnyElement {
        let work = work(&self.snapshot, id);
        let states = (!work.states.is_empty()).then(|| {
            div()
                .text_size(rem(12.))
                .text_color(theme::fg_muted())
                .child(work.states)
                .into_any_element()
        });
        let rows = if work.flows.is_empty() {
            vec![row().child(empty("No flow yet.")).into_any_element()]
        } else {
            work.flows.iter().map(|f| self.work_row(f, cx)).collect()
        };
        card("Work in progress", states, rows)
    }

    fn work_row(&self, f: &WorkFlow, cx: &mut Context<Self>) -> AnyElement {
        let requests = f.requests_label.clone().map(|word| {
            div()
                .flex()
                .flex_col()
                .child(label(word))
                .children(f.requests.iter().map(|pr| pr_row(pr, Fold::Done, None)))
                .children(
                    f.branches
                        .iter()
                        .map(|(repo, branch, checks)| branch_row(repo.as_deref(), branch, checks)),
                )
        });
        row()
            .flex()
            .items_start()
            .gap_3()
            .child(
                div()
                    .flex_none()
                    .pt(rem(3.))
                    .child(attention_icon(f.attention)),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(rem(3.))
                    .child(
                        div()
                            .flex()
                            .items_baseline()
                            .gap_3()
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .text_size(rem(13.5))
                                    .font_weight(FontWeight::MEDIUM)
                                    .child(f.title.clone()),
                            )
                            .child(div().flex_none().text_size(rem(12.)).child(flow_link(
                                &format!("work-{}", f.id.0),
                                f.id,
                                cx,
                            ))),
                    )
                    .when(!f.got.is_empty(), |d| {
                        d.child(
                            div()
                                .text_size(rem(12.5))
                                .text_color(theme::fg_muted())
                                .child(f.got.join(" · ")),
                        )
                    })
                    .children(f.todos.iter().map(|t| self.todo_row(t, PLACE, cx)))
                    .children(requests),
            )
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::path::PathBuf;
    use std::sync::Arc;

    use leon_core::{FlowView, GitView, Snapshot, Touch};
    use leon_domain::{
        Attention, Check, CheckState, FlowId, PrState, ProjectId, PullRequest, Status, Todo, TodoId,
    };

    use super::work;
    use crate::test_data::{flow_view, league};

    fn flow(id: i64, status: Status, unread: bool, updated_at: i64) -> FlowView {
        let mut view = flow_view(FlowId(id), ProjectId(1));
        view.flow.title = format!("Flow {id}");
        view.status = status;
        view.flow.unread = unread;
        view.flow.updated_at = updated_at;
        view.folders = vec![PathBuf::from(format!("/wt/{id}"))];
        view
    }

    fn todo(id: i64, flow: i64, done: bool) -> Todo {
        Todo {
            id: TodoId(id),
            flow: FlowId(flow),
            when: String::new(),
            what: format!("To do {id}"),
            done,
            by: None,
            added_at: 0,
        }
    }

    fn request(repo: &str, number: u64) -> PullRequest {
        PullRequest {
            repo: repo.into(),
            number,
            title: format!("Request {number}"),
            url: String::new(),
            state: PrState::Open,
            branch: String::new(),
            base: String::new(),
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

    /// League's flows: one in each state, one archived, one of another
    /// project; flow 1 changed atlas with 2 commits and stats without one,
    /// and has a pull request on GitHub, flow 2 a merge request on GitLab,
    /// flow 3 a branch whose pipeline runs.
    fn snapshot() -> Snapshot {
        let mut archived = flow(6, Status::Idle, false, 60);
        archived.flow.archived = Some(1);
        let mut elsewhere = flow(7, Status::Running, false, 70);
        elsewhere.flow.project = ProjectId(2);
        let git = |branch: &str, repo: &str| GitView {
            branch: Some(branch.into()),
            repo: Some(repo.into()),
            ..GitView::default()
        };
        Snapshot {
            flows: Arc::new(vec![
                flow(1, Status::NeedsInput, false, 10),
                flow(2, Status::Running, false, 20),
                flow(3, Status::Idle, true, 30),
                flow(4, Status::Error, false, 40),
                flow(5, Status::Idle, false, 50),
                archived,
                elsewhere,
            ]),
            todos: Arc::new(vec![todo(1, 1, false), todo(2, 1, true), todo(3, 2, false)]),
            touched: Arc::new(HashMap::from([(
                FlowId(1),
                vec![
                    ("atlas".to_owned(), Touch::Changed { commits: 2 }),
                    ("hermes".to_owned(), Touch::Checked),
                    ("stats".to_owned(), Touch::Changed { commits: 0 }),
                ],
            )])),
            prs: Arc::new(HashMap::from([
                ("/wt/1".into(), request("acme/api", 12)),
                ("/wt/2".into(), request("gitlab.com/acme/web", 3)),
            ])),
            git: Arc::new(HashMap::from([(
                "/wt/3".into(),
                git("fix-retry", "gitlab.com/acme/worker"),
            )])),
            branch_checks: Arc::new(HashMap::from([(
                "/wt/3".into(),
                vec![Check {
                    name: "test".into(),
                    state: CheckState::Pending,
                    url: None,
                }],
            )])),
            ..league(&["atlas", "hermes", "stats"], &[])
        }
    }

    /// The flows not archived, by state, what each got, its open to-dos,
    /// its requests under their hosts' words, its branch's pipeline.
    #[test]
    fn work_in_progress_by_state() {
        let work = work(&snapshot(), ProjectId(1));
        assert_eq!(
            work.states,
            "Error: 1 · Needs you: 1 · To review: 1 · Working: 1 · Idle: 1"
        );
        let shown: Vec<(i64, Attention)> =
            work.flows.iter().map(|f| (f.id.0, f.attention)).collect();
        assert_eq!(
            shown,
            [
                (4, Attention::Failed),
                (1, Attention::NeedsYou),
                (3, Attention::Review),
                (2, Attention::Working),
                (5, Attention::Nothing),
            ]
        );
        let [failed, needs_you, review, working, idle] = &work.flows[..] else {
            panic!("five flows");
        };
        assert_eq!(
            needs_you.got,
            ["atlas: 2 commits", "stats: changes not committed"]
        );
        assert_eq!(
            needs_you.todos.iter().map(|t| t.id.0).collect::<Vec<_>>(),
            [1]
        );
        assert_eq!(needs_you.requests_label.as_deref(), Some("Pull requests"));
        assert_eq!(needs_you.requests[0].item().number_text(), "#12");
        assert_eq!(working.requests_label.as_deref(), Some("Merge requests"));
        assert_eq!(working.requests[0].item().number_text(), "!3");
        assert_eq!(working.todos.len(), 1);
        assert_eq!(review.requests_label.as_deref(), Some("Merge requests"));
        assert_eq!(
            review.branches,
            [(
                Some("gitlab.com/acme/worker".to_owned()),
                "fix-retry".to_owned(),
                snapshot().branch_checks[&PathBuf::from("/wt/3")].clone()
            )]
        );
        for f in [failed, idle] {
            assert!(f.got.is_empty() && f.todos.is_empty(), "{}", f.title);
            assert_eq!(f.requests_label, None, "{}", f.title);
        }
    }

    /// A Project workspace with no flow has nothing in progress.
    #[test]
    fn an_empty_project_workspace_has_no_work() {
        let work = work(&league(&["atlas"], &[]), ProjectId(1));
        assert_eq!((work.states.as_str(), work.flows.len()), ("", 0));
    }
}
