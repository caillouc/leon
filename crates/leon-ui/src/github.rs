//! My issues and my open pull requests (GH-2, GH-3, GL-3), from GitHub and
//! GitLab, under each host's words: two rows at the top of the left pane,
//! each opening its list in the main pane. GitHub's issues are grouped by
//! board column (each column foldable), sorted by priority, and can be
//! filtered by sprint; GitLab's by repository. A row opens the item's details in the drawer; an
//! issue starts a flow in the project whose repository it belongs
//! to, or opens the one already started for it.

use gpui::{
    AnyElement, Context, Div, Entity, FontWeight, IntoElement, Rgba, SharedString, Stateful,
    Window, div, prelude::*,
};
use gpui_component::input::TextareaState;
use leon_core::Intent;
use leon_domain::{
    BoardOption, FlowId, GhRef, Host, Issue, PrState, ProjectId, PullRequest, by_repo,
    issues_by_status,
};

use crate::gh_rows::{flow_link, pr_row};
use crate::host_words;
use crate::icons::{Icon, icon};
use crate::pr_view::pr_state;
use crate::sprints::{SprintFilter, in_sprint, today};
use crate::theme;
use crate::widgets::{button, empty, label, pane_header};
use crate::workspace::{Screen, Workspace};

/// Which GitHub list the main pane shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum GhList {
    Issues,
    PullRequests,
}

impl GhList {
    /// Its id in the window.
    fn key(self) -> &'static str {
        match self {
            Self::Issues => "My issues",
            Self::PullRequests => "My open pull requests",
        }
    }

    /// Its title, in the words of the hosts it shows.
    fn title(self, hosts: &[Host]) -> String {
        match self {
            Self::Issues => "My issues".to_owned(),
            Self::PullRequests => format!("My open {}", host_words::requests(hosts)),
        }
    }

    fn subtitle(self, hosts: &[Host]) -> &'static str {
        match (self, hosts) {
            (Self::Issues, [Host::GitHub]) => "Open, assigned to you, by board column and priority",
            (Self::Issues, [Host::GitLab]) => "Open, assigned to you, by repository",
            (Self::Issues, _) => {
                "Open, assigned to you: GitHub's by board column and priority, GitLab's by \
                 repository"
            }
            (Self::PullRequests, _) => "Open, written by you",
        }
    }
}

/// What the GitHub lists remember while the window is open.
pub(crate) struct GhState {
    /// The sprint shown.
    pub sprint: SprintFilter,
    /// The comment box of the details drawer.
    pub comment: Entity<TextareaState>,
    /// The host its placeholder names.
    comment_host: Host,
}

impl GhState {
    pub(crate) fn new(window: &mut Window, cx: &mut Context<Workspace>) -> Self {
        Self {
            sprint: SprintFilter::Current,
            comment: cx.new(|cx| {
                TextareaState::new(window, cx)
                    .auto_grow(2, 8)
                    .placeholder(host_words::comment_on(Host::GitHub))
            }),
            comment_host: Host::GitHub,
        }
    }
}

impl Workspace {
    /// The comment box names the host of the item shown in the details:
    /// "Comment on GitLab" on a merge request. Set only when it changes:
    /// setting it redraws the box.
    pub(crate) fn name_comment_host(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(host) = self.snapshot.detail.as_ref().map(|d| d.item().host()) else {
            return;
        };
        if self.gh.comment_host != host {
            self.gh.comment_host = host;
            self.gh.comment.update(cx, |state, cx| {
                state.set_placeholder(host_words::comment_on(host), window, cx);
            });
        }
    }

    /// The GitHub section of the left pane.
    pub(crate) fn render_github_rows(&self, cx: &mut Context<Self>) -> AnyElement {
        let hosts = self.list_hosts();
        let row = |list: GhList, glyph: Icon, count: usize, cx: &mut Context<Self>| {
            let selected = self.screen == Screen::GitHub(list);
            div()
                .id(SharedString::from(list.key()))
                .mx_1()
                .px_2()
                .py(crate::theme::rem(5.))
                .rounded_md()
                .flex()
                .items_center()
                .gap_2()
                .cursor_pointer()
                .when(selected, |s| s.bg(theme::accent_soft()))
                .when(!selected, |s| s.hover(|s| s.bg(theme::surface_2())))
                .child(icon(glyph, theme::fg_muted(), 14.))
                .child(div().flex_1().child(list.title(&hosts)))
                .child(div().text_color(theme::fg_faint()).child(count.to_string()))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.screen = Screen::GitHub(list);
                    this.core.send(Intent::View(None));
                    this.core.send(Intent::RefreshGitHub);
                    cx.notify();
                }))
        };
        div()
            .child(label(host_words::names(&hosts)))
            .child(row(
                GhList::Issues,
                Icon::Issue,
                self.snapshot.my_issues.len(),
                cx,
            ))
            .child(row(
                GhList::PullRequests,
                Icon::PullRequest,
                self.snapshot.my_prs.len(),
                cx,
            ))
            // Why the lists could not be read shows on their page, and
            // Doctor's red dot says what is missing (`gh`, its login): the
            // left pane stays quiet (DOCTOR-1).
            .into_any_element()
    }

    /// A GitHub list in the main pane.
    pub(crate) fn render_github_list(&self, list: GhList, cx: &mut Context<Self>) -> AnyElement {
        let today = today();
        let shown = self.shown_sprint(today);
        let issues: Vec<Issue> = self
            .snapshot
            .my_issues
            .iter()
            .filter(|i| in_sprint(i, shown.as_ref()))
            .cloned()
            .collect();
        let count = match list {
            GhList::Issues => issues.len(),
            GhList::PullRequests => self.snapshot.my_prs.len(),
        };
        let hosts = self.list_hosts();
        let sections: Vec<AnyElement> = match list {
            // GitHub's by board column, then GitLab's by repository (GL-3).
            GhList::Issues => {
                let (github, gitlab): (Vec<Issue>, Vec<Issue>) = issues
                    .into_iter()
                    .partition(|i| Host::of(&i.repo) == Host::GitHub);
                let mut sections: Vec<AnyElement> = issues_by_status(&github)
                    .into_iter()
                    .map(|(status, issues)| self.issue_group(status, &issues, cx))
                    .collect();
                sections.extend(
                    by_repo(&gitlab, |i| &i.repo)
                        .into_iter()
                        .map(|(repo, issues)| self.issue_repo_group(repo, &issues, cx)),
                );
                sections
            }
            GhList::PullRequests => leon_domain::prs_by_repo(&self.snapshot.my_prs)
                .into_iter()
                .map(|(repo, prs)| self.repo_group(repo, &prs, cx))
                .collect(),
        };
        let empty_text = match (&self.snapshot.github_error, list) {
            (Some(_), _) => None,
            (None, _) if count > 0 => None,
            (None, GhList::Issues) if shown.is_some() => {
                Some("No open issue of yours in this sprint.".to_owned())
            }
            (None, GhList::Issues) => Some("No open issues assigned to you.".to_owned()),
            (None, GhList::PullRequests) => {
                Some(format!("No open {} by you.", host_words::requests(&hosts)))
            }
        };
        let filter = (list == GhList::Issues)
            .then(|| self.sprint_filter(shown.as_ref(), today, cx))
            .flatten();
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(header(
                list,
                &hosts,
                count,
                filter,
                self.snapshot.github_loading,
                cx,
            ))
            .child(
                div()
                    .id("gh-list")
                    .flex_1()
                    .overflow_y_scroll()
                    .child(crate::widgets::centered(
                        880.,
                        div()
                            .px_6()
                            .py_5()
                            .flex()
                            .flex_col()
                            .gap_5()
                            .children(
                                self.snapshot
                                    .github_error
                                    .clone()
                                    .map(crate::widgets::problem),
                            )
                            .children(empty_text.map(empty))
                            .children(sections),
                    )),
            )
            .into_any_element()
    }

    /// One board column: a foldable header, then its issues.
    fn issue_group(
        &self,
        status: Option<&BoardOption>,
        issues: &[&Issue],
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let color = self.issue_color(status);
        let name = status.map_or("No status", |s| s.name.as_str()).to_owned();
        let title = div()
            .text_size(crate::theme::rem(13.5))
            .font_weight(FontWeight::SEMIBOLD)
            .child(name.clone());
        let rows = issues.iter().map(|i| self.issue_row(i, true, cx)).collect();
        self.group(name, color, title.into_any_element(), issues.len(), rows)
    }

    /// One GitLab repository of my issues: a foldable header, then its
    /// issues (GL-3).
    fn issue_repo_group(
        &self,
        repo: &str,
        issues: &[&Issue],
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let rows = issues.iter().map(|i| self.issue_row(i, true, cx)).collect();
        self.group(
            format!("issues-repo:{repo}"),
            theme::name_color(repo),
            repo_title(repo),
            issues.len(),
            rows,
        )
    }

    /// The hosts my lists and projects are on, for their words; GitHub
    /// alone when none is known.
    fn list_hosts(&self) -> Vec<Host> {
        let s = &self.snapshot;
        host_words::hosts(
            s.project_repos
                .values()
                .map(String::as_str)
                .chain(s.my_prs.iter().map(|p| p.repo.as_str()))
                .chain(s.my_issues.iter().map(|i| i.repo.as_str())),
        )
    }

    /// One repository of my pull requests: a foldable header, then its pull
    /// requests (GH-3).
    fn repo_group(&self, repo: &str, prs: &[&PullRequest], cx: &mut Context<Self>) -> AnyElement {
        let title = repo_title(repo);
        let color = theme::name_color(repo);
        let rows = prs
            .iter()
            .map(|pr| {
                let item = pr.item();
                let link = self.flow_for_pr(pr).map(|f| flow_link(&item.text(), f, cx));
                pr_row(pr, crate::gh_rows::Fold::Never, link)
            })
            .collect();
        self.group(format!("repo:{repo}"), color, title, prs.len(), rows)
    }

    /// A foldable group of rows: chevron, a dot in `color`, `title`, how
    /// many (`count`); `key` keeps it folded across restarts.
    pub(crate) fn group(
        &self,
        key: String,
        color: Rgba,
        title: AnyElement,
        count: usize,
        rows: Vec<AnyElement>,
    ) -> AnyElement {
        self.group_with(key, color, title, Some(count), rows, |header| header)
    }

    /// [`Self::group`], its header made by `header` from the usual one
    /// (e.g. to drag the group by it); without `count`, no count pill.
    pub(crate) fn group_with(
        &self,
        key: String,
        color: Rgba,
        title: AnyElement,
        count: Option<usize>,
        rows: Vec<AnyElement>,
        header: impl FnOnce(Stateful<Div>) -> Stateful<Div>,
    ) -> AnyElement {
        let folded = self.snapshot.folded_groups.contains(&key);
        div()
            .flex()
            .flex_col()
            .gap_1()
            .child(header(
                crate::widgets::fold_toggle(key, folded)
                    .px_2()
                    .py_1()
                    .rounded_md()
                    .hover(|s| s.bg(theme::surface()))
                    .child(crate::widgets::mark(color, 10.))
                    .child(title)
                    .children(count.map(|count| {
                        div()
                            .px(crate::theme::rem(7.))
                            .rounded_full()
                            .bg(theme::surface_2())
                            .text_size(crate::theme::rem(11.5))
                            .text_color(theme::fg_muted())
                            .child(count.to_string())
                    })),
            ))
            .when(!folded, |d| d.children(rows))
            .into_any_element()
    }

    /// What the drawer offers for an issue: "Open flow" when one was
    /// started for it, and always "Start flow" (GH-2).
    pub(crate) fn issue_actions(&self, issue: &Issue, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let item = GhRef::issue(&issue.repo, issue.number);
        let open = self.flow_for_issue(&item).map(|flow| {
            open_flow(
                SharedString::from(format!("gh-open-{}", item.text())),
                flow,
                cx,
            )
        });
        open.into_iter()
            .chain([self.start_flow_button(issue, cx)])
            .collect()
    }

    /// "Start flow" for an issue, in the project whose repository it
    /// belongs to; another one when a flow was already started for it.
    pub(crate) fn start_flow_button(&self, issue: &Issue, cx: &mut Context<Self>) -> AnyElement {
        let item = GhRef::issue(&issue.repo, issue.number);
        let project = self.project_for_repo(&issue.repo);
        button(
            SharedString::from(format!("gh-start-{}", item.text())),
            "Start flow",
            cx.listener(move |this, _, window, cx| {
                cx.stop_propagation();
                this.core.send(Intent::ShowDetail(None));
                this.open_new_flow(project, Some(item.clone()), window, cx);
            }),
        )
        .into_any_element()
    }

    /// The project whose `origin` is `repo` on its host.
    fn project_for_repo(&self, repo: &str) -> Option<ProjectId> {
        self.snapshot
            .project_repos
            .iter()
            .find(|(_, r)| r.eq_ignore_ascii_case(repo))
            .map(|(id, _)| *id)
    }

    pub(crate) fn flow_for_issue(&self, item: &GhRef) -> Option<FlowId> {
        self.snapshot
            .flows
            .iter()
            .find(|c| c.issues.contains(item))
            .map(|c| c.flow.id)
    }

    fn flow_for_pr(&self, pr: &PullRequest) -> Option<FlowId> {
        self.snapshot
            .flows
            .iter()
            .find(|c| {
                self.snapshot
                    .prs_of(c)
                    .iter()
                    .any(|p| p.repo == pr.repo && p.number == pr.number)
            })
            .map(|c| c.flow.id)
    }
}

#[cfg(all(test, feature = "preview"))]
mod workspace_tests {
    use gpui::TestAppContext;
    use leon_domain::{FlowId, GhRef, ProjectId};

    use crate::workspace_tests::{one_flow, workspace};

    #[gpui::test]
    fn github_links_resolve_to_the_matching_project_and_flow(cx: &mut TestAppContext) {
        let mut snapshot = one_flow();
        let issue = GhRef::issue("acme/api", 17);
        std::sync::Arc::make_mut(&mut snapshot.flows)[0]
            .issues
            .push(issue.clone());
        std::sync::Arc::make_mut(&mut snapshot.project_repos)
            .insert(ProjectId(2), "Acme/API".into());
        let (view, _, cx) = workspace(cx, snapshot);
        cx.update(|_, cx| {
            view.update(cx, |w, _| {
                assert_eq!(w.flow_for_issue(&issue), Some(FlowId(1)));
                assert_eq!(w.project_for_repo("acme/api"), Some(ProjectId(2)));
                assert_eq!(w.project_for_repo("other/repo"), None);
            });
        });
    }
}

fn open_flow(id: SharedString, flow: FlowId, cx: &mut Context<Workspace>) -> AnyElement {
    button(
        id,
        "Open flow",
        cx.listener(move |this, _, _, cx| {
            cx.stop_propagation();
            this.core.send(Intent::ShowDetail(None));
            this.select(flow, cx);
        }),
    )
    .into_any_element()
}

/// A pull request state's icon.
pub(crate) fn pr_glyph(state: PrState) -> Icon {
    match state {
        PrState::Open => Icon::PullRequest,
        PrState::Draft => Icon::PullRequestDraft,
        PrState::Merged => Icon::Merged,
        PrState::Closed => Icon::PullRequestClosed,
    }
}

/// A pull request's icon in its state's colour.
pub(crate) fn pr_icon(state: PrState, size: f32) -> gpui::Svg {
    icon(pr_glyph(state), pr_state(state).0, size)
}

/// A repository's group title: its name, in mono.
fn repo_title(repo: &str) -> AnyElement {
    div()
        .font_family(theme::MONO)
        .text_size(crate::theme::rem(13.))
        .font_weight(FontWeight::SEMIBOLD)
        .child(leon_domain::repo_name(repo).to_owned())
        .into_any_element()
}

/// The list's title, its size and what it holds, the filter and Refresh,
/// "Refreshing…" and dimmed while the lists are read again.
fn header(
    list: GhList,
    hosts: &[Host],
    count: usize,
    filter: Option<AnyElement>,
    loading: bool,
    cx: &mut Context<Workspace>,
) -> Div {
    pane_header(
        list.title(hosts),
        Some(format!("{count} · {}", list.subtitle(hosts))),
    )
    .children(filter)
    .child(
        button(
            "gh-refresh",
            if loading { "Refreshing…" } else { "Refresh" },
            cx.listener(|this, _, _, _| this.core.send(Intent::RefreshGitHub)),
        )
        .when(loading, |b| b.opacity(0.6)),
    )
}
