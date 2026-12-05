//! The merge rail in Info (GH-10): the pull requests, or the issues, an
//! agent marked as to be done before another, or that another waits for,
//! in order, each the usual row set in beside a numbered square on a line
//! (design.md, "Merge rail"). Without any mark of a kind, no rail: Info
//! lists those items as before.

use gpui::{AnyElement, Div, FontWeight, IntoElement, div, prelude::*};
use leon_domain::{Flow, GhKind, GhRef, Rail, RailState, merge_rail};

use crate::theme::{self, rem};
use crate::widgets::pill;

/// Room the rail takes left of its rows.
const INSET: f32 = 24.;
/// Where its line runs, from the rail's left.
const AXIS: f32 = 20.;
/// A step's square.
const DOT: f32 = 14.;

/// A flow's rail of `kind`, when an agent marked an order, and its `items`
/// off it, in the order given; `item_of` says which each is, `done`
/// whether one is merged or closed.
pub(crate) fn listed<T>(
    flow: &Flow,
    kind: GhKind,
    items: Vec<T>,
    item_of: impl Fn(&T) -> GhRef,
    done: impl Fn(&GhRef) -> bool,
) -> (Option<Rail>, Vec<T>) {
    let rail = merge_rail(kind, &flow.links, &flow.after, done);
    let rest = items
        .into_iter()
        .filter(|item| {
            rail.as_ref()
                .is_none_or(|rail| rail.steps.iter().all(|s| s.item != item_of(item)))
        })
        .collect();
    (rail, rest)
}

/// "Next: #412" and "1 of 3 merged" (`finished`: "merged", "closed"),
/// then the rail's rows; `row` draws an item's row and says whether it is
/// folded to one line.
pub(crate) fn rail_view(
    rail: &Rail,
    finished: &str,
    mut row: impl FnMut(&GhRef) -> (AnyElement, bool),
) -> AnyElement {
    let count = rail.steps.len();
    let head = div()
        .flex()
        .items_center()
        .gap_2()
        .px_3()
        .pt(rem(2.))
        .pb(rem(4.))
        .text_size(rem(12.))
        .text_color(theme::fg_muted())
        .children(
            rail.next()
                .map(|next| pill(format!("Next: {}", next.number_text()), theme::ok(), 1.)),
        )
        .child(format!("{} of {count} {finished}", rail.done()));
    div()
        .flex()
        .flex_col()
        .child(head)
        .children(rail.steps.iter().enumerate().map(|(at, step)| {
            let (row, folded) = row(&step.item);
            let square = dot(step.state, at + 1);
            rail_row(row, folded, square, (at > 0, at + 1 < count))
        }))
        .into_any_element()
}

/// One step: the line through its square (`above` and `below` it, unless
/// first or last), the square level with the row's icon, the row set in
/// beside them.
fn rail_row(
    row: AnyElement,
    folded: bool,
    square: Div,
    (above, below): (bool, bool),
) -> AnyElement {
    // The row's padding (5 folded, 10 open), the icon's 2 above, half its 16.
    let centre = if folded { 5. } else { 10. } + 2. + 8.;
    div()
        .relative()
        .pl(rem(INSET))
        .when(above, |d| d.child(segment().top_0().h(rem(centre))))
        .when(below, |d| d.child(segment().top(rem(centre)).bottom_0()))
        .child(row)
        .child(
            square
                .absolute()
                .left(rem(AXIS - DOT / 2.))
                .top(rem(centre - DOT / 2.)),
        )
        .into_any_element()
}

/// A piece of the rail's line.
fn segment() -> Div {
    div()
        .absolute()
        .left(rem(AXIS - 1.))
        .w(rem(2.))
        .bg(theme::border_strong())
}

/// A step's square: done (merged, or a closed issue, as GitHub shows a
/// completed one), filled in the merged colour with a check; next,
/// outlined green with its number; waiting, dashed and faint.
fn dot(state: RailState, number: usize) -> Div {
    let square = div()
        .size(rem(DOT))
        .flex()
        .items_center()
        .justify_center()
        .rounded(rem(3.))
        .border(rem(1.5))
        .text_size(rem(10.5))
        .font_weight(FontWeight::BOLD);
    match state {
        RailState::Done => square
            .bg(theme::merged())
            .border_color(theme::merged())
            .text_color(theme::window())
            .child("✓"),
        RailState::Next => square
            .bg(theme::panel())
            .border_color(theme::ok())
            .text_color(theme::ok())
            .child(number.to_string()),
        RailState::Waiting => square
            .bg(theme::panel())
            .border_dashed()
            .border_color(theme::fg_faint())
            .text_color(theme::fg_muted())
            .child(number.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use leon_domain::{Flow, FlowId, GhKind, GhRef, LinkAfter, PrState, ProjectId, PullRequest};

    use super::listed;

    fn pr(number: u64, state: PrState) -> PullRequest {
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

    fn mark(link: GhRef, after: GhRef) -> LinkAfter {
        LinkAfter { link, after }
    }

    /// Without a mark, every pull request is listed as before; with one,
    /// those on the rail leave the list (GH-10).
    #[test]
    fn the_rail_takes_its_pull_requests_out_of_the_list() {
        let prs = [
            pr(1, PrState::Merged),
            pr(2, PrState::Open),
            pr(3, PrState::Draft),
        ];
        let shown: Vec<&PullRequest> = prs.iter().collect();
        let merged = |item: &GhRef| item.number == 1;
        let list = |flow: &Flow| {
            listed(
                flow,
                GhKind::PullRequest,
                shown.clone(),
                |p: &&PullRequest| p.item(),
                merged,
            )
        };
        let mut view = crate::test_data::flow_view(FlowId(1), ProjectId(1));
        let pull = |n| GhRef::pull_request("acme/api", n);
        view.flow.links = vec![pull(1), pull(2), pull(3), GhRef::issue("acme/api", 31)];
        let (rail, rest) = list(&view.flow);
        assert!(rail.is_none());
        assert_eq!(rest, shown);

        view.flow.after = vec![mark(pull(2), pull(1))];
        let (rail, rest) = list(&view.flow);
        let rail = rail.unwrap();
        assert_eq!(rest.iter().map(|p| p.number).collect::<Vec<_>>(), [3]);
        assert_eq!((rail.next(), rail.done()), (Some(&pull(2)), 1));
    }

    /// Without an issue mark, every issue is listed as before, pull request
    /// marks or not; with one, the issues on the rail leave the list.
    #[test]
    fn the_issue_rail_takes_its_issues_out_of_the_list() {
        let issue = |n| GhRef::issue("acme/api", n);
        let issues = vec![issue(12), issue(30), issue(31)];
        let closed = |item: &GhRef| item.number == 12;
        let list = |flow: &Flow| listed(flow, GhKind::Issue, issues.clone(), Clone::clone, closed);
        let mut view = crate::test_data::flow_view(FlowId(1), ProjectId(1));
        let pull = |n| GhRef::pull_request("acme/api", n);
        view.flow.links = vec![issue(12), pull(1), pull(2), issue(30), issue(31)];
        view.flow.after = vec![mark(pull(2), pull(1))];
        let (rail, rest) = list(&view.flow);
        assert!(rail.is_none());
        assert_eq!(rest, issues);

        view.flow.after.push(mark(issue(31), issue(12)));
        let (rail, rest) = list(&view.flow);
        let rail = rail.unwrap();
        assert_eq!(rest, [issue(30)]);
        assert_eq!(
            rail.steps.iter().map(|s| s.item.number).collect::<Vec<_>>(),
            [12, 31]
        );
        assert_eq!((rail.next(), rail.done()), (Some(&issue(31)), 1));
    }
}
