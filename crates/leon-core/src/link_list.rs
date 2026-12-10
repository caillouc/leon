//! An agent's `list_github` (GH-10): the flow's linked pull requests and
//! issues as Leon knows them, with the orders agents set through
//! `link_github`'s `after` (the pull requests' merge order, the issues'
//! order), so an agent can read them before changing them.

use leon_domain::{FlowId, GhKind, GhRef, PrState, RailState, merge_rail};

use crate::app::Core;

impl Core {
    /// Flow `id`'s links: the pull requests' merge order and the issues'
    /// order first when agents set them, then the other pull requests and
    /// issues, each with its link and state.
    pub(crate) fn list_github(&self, id: FlowId) -> String {
        let Some(flow) = self.state.flows.iter().find(|f| f.id == id) else {
            return "No such flow.".to_owned();
        };
        if flow.links.is_empty() {
            return "No pull request or issue is linked to this flow.".to_owned();
        }
        let done = |item: &GhRef| match item.kind {
            GhKind::PullRequest => self
                .state
                .linked_prs
                .get(item)
                .is_some_and(|pr| pr.state == PrState::Merged),
            GhKind::Issue => self
                .state
                .linked_issues
                .get(item)
                .is_some_and(|issue| issue.closed),
        };
        let mut lines: Vec<String> = Vec::new();
        let mut on_rails: Vec<&GhRef> = Vec::new();
        let orders = [
            (
                GhKind::PullRequest,
                "Merge order",
                "merged",
                "next to merge",
            ),
            (GhKind::Issue, "Issue order", "closed", "next to close"),
        ];
        for (kind, title, finished, next) in orders {
            let Some(rail) = merge_rail(kind, &flow.links, &flow.after, done) else {
                continue;
            };
            lines.push(format!("{title} (set with `link_github`'s `after`):"));
            for (n, step) in rail.steps.iter().enumerate() {
                let state = match step.state {
                    RailState::Done => finished.to_owned(),
                    RailState::Next => next.to_owned(),
                    RailState::Waiting => {
                        let needs: Vec<String> = flow
                            .after
                            .iter()
                            .filter(|m| m.link == step.item && m.after.kind == kind)
                            .filter(|m| !done(&m.after))
                            .map(|m| m.after.text())
                            .collect();
                        format!("waiting for {}", needs.join(", "))
                    }
                };
                lines.push(format!(
                    "{}. {} — {state}",
                    n + 1,
                    self.described(&step.item)
                ));
            }
            on_rails.extend(
                flow.links
                    .iter()
                    .filter(|l| rail.steps.iter().any(|s| &s.item == *l)),
            );
        }
        let others: Vec<&GhRef> = flow
            .links
            .iter()
            .filter(|l| !on_rails.contains(l))
            .collect();
        if !others.is_empty() {
            lines.push(if on_rails.is_empty() {
                "Linked (no order set):".to_owned()
            } else {
                "Also linked:".to_owned()
            });
            lines.extend(
                others
                    .into_iter()
                    .map(|item| format!("- {}", self.described(item))),
            );
        }
        lines.join("\n")
    }

    /// "acme/api#412 (pull request, open): Fix the retry — <url>", with what
    /// Leon has read of it.
    fn described(&self, item: &GhRef) -> String {
        let kind = match item.kind {
            GhKind::PullRequest => item.host().request(),
            GhKind::Issue => "issue",
        };
        let url = item.url();
        let read = match item.kind {
            GhKind::PullRequest => self.state.linked_prs.get(item).map(|pr| {
                let state = match pr.state {
                    PrState::Open => "open",
                    PrState::Draft => "draft",
                    PrState::Merged => "merged",
                    PrState::Closed => "closed",
                };
                (state, pr.title.clone())
            }),
            GhKind::Issue => self.state.linked_issues.get(item).map(|issue| {
                (
                    if issue.closed { "closed" } else { "open" },
                    issue.title.clone(),
                )
            }),
        };
        match read {
            Some((state, title)) => format!("{} ({kind}, {state}): {title} — {url}", item.text()),
            None => format!("{} ({kind}, not read yet) — {url}", item.text()),
        }
    }
}
