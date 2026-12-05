//! The Info tab (CTX-1, CTX-2): the whole flow's pull requests and issues,
//! whatever their repository or worktree, as every list shows them
//! (design.md, "PR and issue row"): pull requests by state, a merged or
//! closed one folded to one line, then a folder's branch without one with
//! its latest pipeline or checks (HOST-5); then the issues. When agents marked an
//! order between pull requests, or between issues, those come first in
//! their group, on its rail (GH-10, `info_rail`).

use gpui::{AnyElement, Context, IntoElement, div, prelude::*};
use leon_core::FlowView;
use leon_domain::{GhKind, GhRef, PrState};

use crate::gh_rows::{Fold, branch_row, pr_row, ref_row};
use crate::info_rail::{listed, rail_view};
use crate::widgets::label;
use crate::workspace::Workspace;

impl Workspace {
    /// The flow's pull requests, their rail first when it has one, then the
    /// others by state (open, draft, merged, closed); then its issues, their
    /// rail first, each group under its label; `None` without any.
    pub(crate) fn info_refs(&self, view: &FlowView, cx: &mut Context<Self>) -> Option<AnyElement> {
        let all = self.snapshot.prs_of(view);
        let merged = |item: &GhRef| {
            all.iter()
                .any(|pr| pr.state == PrState::Merged && pr.item() == *item)
        };
        let (pr_rail, prs) = listed(
            &view.flow,
            GhKind::PullRequest,
            all.clone(),
            |pr| pr.item(),
            merged,
        );
        let closed = |item: &GhRef| self.known_issue(item).is_some_and(|issue| issue.closed);
        let (issue_rail, issues) = listed(
            &view.flow,
            GhKind::Issue,
            view.issues.iter().collect(),
            |item| (*item).clone(),
            closed,
        );
        // A folder's branch with no request: its pipeline (HOST-5).
        let branches: Vec<AnyElement> = self
            .snapshot
            .branch_checks_of(view)
            .into_iter()
            .filter_map(|(folder, checks)| {
                let git = self.snapshot.git.get(folder)?;
                let branch = git.branch.as_deref()?;
                Some(branch_row(git.repo.as_deref(), branch, checks))
            })
            .collect();
        if pr_rail.is_none()
            && prs.is_empty()
            && branches.is_empty()
            && issue_rail.is_none()
            && issues.is_empty()
        {
            return None;
        }
        let hosts = crate::host_words::hosts(
            all.iter().map(|pr| pr.repo.as_str()).chain(
                self.snapshot
                    .branch_checks_of(view)
                    .into_iter()
                    .filter_map(|(f, _)| self.snapshot.git.get(f)?.repo.as_deref()),
            ),
        );
        let pr_rail = pr_rail.map(|rail| {
            rail_view(&rail, "merged", |item| {
                match all.iter().find(|pr| pr.item() == *item) {
                    Some(pr) => (
                        pr_row(pr, Fold::Done, None),
                        matches!(pr.state, PrState::Merged | PrState::Closed),
                    ),
                    None => (ref_row(item), true),
                }
            })
        });
        let issue_rail =
            issue_rail.map(|rail| rail_view(&rail, "closed", |item| self.issue_or_ref(item, cx)));
        let issues: Vec<AnyElement> = issues
            .into_iter()
            .map(|item| self.issue_or_ref(item, cx).0)
            .collect();
        Some(
            div()
                .px_1()
                .flex()
                .flex_col()
                .when(
                    pr_rail.is_some() || !prs.is_empty() || !branches.is_empty(),
                    |d| {
                        d.child(label(crate::host_words::requests_label(&hosts)))
                            .children(pr_rail)
                            .children(prs.into_iter().map(|pr| pr_row(pr, Fold::Done, None)))
                            .children(branches)
                    },
                )
                .when(issue_rail.is_some() || !issues.is_empty(), |d| {
                    d.child(label("Issues"))
                        .children(issue_rail)
                        .children(issues)
                })
                .into_any_element(),
        )
    }

    /// An issue's row, or its number while Leon has not read it, and
    /// whether that row is one line.
    fn issue_or_ref(&self, item: &GhRef, cx: &mut Context<Self>) -> (AnyElement, bool) {
        match self.known_issue(item) {
            Some(issue) => (self.issue_row(issue, false, cx), false),
            None => (ref_row(item), true),
        }
    }
}
