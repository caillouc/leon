//! The order agents mark between a flow's pull requests, or between its
//! issues (GH-10): one must be done — a pull request merged, an issue
//! closed — before another, like a stack of pull requests. A pull request
//! only waits for pull requests, an issue only for issues. Info draws each
//! kind's items involved as a numbered rail, in order.

use crate::{GhKind, GhRef};

/// A mark: `link` is to be done after `after`, both of the same kind.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct LinkAfter {
    /// The item that waits.
    pub link: GhRef,
    /// What must be done before it.
    pub after: GhRef,
}

impl LinkAfter {
    /// Both ends are of `kind`: a mark between kinds (which [`set_after`]
    /// refuses) counts for no rail.
    fn within(&self, kind: GhKind) -> bool {
        self.link.kind == kind && self.after.kind == kind
    }
}

/// Where an item of the rail stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RailState {
    /// Merged, or closed for an issue.
    Done,
    /// Not done, and everything it waits for is: to merge or close now.
    Next,
    /// Not done, and something it waits for is not.
    Waiting,
}

/// One item of the rail.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RailStep {
    /// The pull request or issue.
    pub item: GhRef,
    /// Where it stands.
    pub state: RailState,
}

/// The pull requests, or the issues, of a flow that wait for another or
/// that another waits for, in order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rail {
    /// Its items, in order.
    pub steps: Vec<RailStep>,
}

impl Rail {
    /// The first item to merge or close now, in rail order.
    pub fn next(&self) -> Option<&GhRef> {
        self.steps
            .iter()
            .find(|s| s.state == RailState::Next)
            .map(|s| &s.item)
    }

    /// How many of its items are done.
    pub fn done(&self) -> usize {
        self.steps
            .iter()
            .filter(|s| s.state == RailState::Done)
            .count()
    }
}

/// Why a mark is refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refused {
    /// An item cannot wait for itself.
    Itself,
    /// This item is not of the marked item's kind: a pull request only
    /// waits for pull requests, an issue for issues.
    Mixed(GhRef),
    /// This item already waits, directly or through others, for the item
    /// being marked: the mark would close a loop.
    Cycle(GhRef),
}

/// The marks once `link` waits for `needs` and nothing else (an empty
/// `needs` clears its marks), or why that is refused. The other marks keep
/// their order; `link`'s go last, each once.
pub fn set_after(
    marks: &[LinkAfter],
    link: &GhRef,
    needs: &[GhRef],
) -> Result<Vec<LinkAfter>, Refused> {
    if needs.contains(link) {
        return Err(Refused::Itself);
    }
    if let Some(other) = needs.iter().find(|need| need.kind != link.kind) {
        return Err(Refused::Mixed(other.clone()));
    }
    let mut kept: Vec<LinkAfter> = marks.iter().filter(|m| &m.link != link).cloned().collect();
    if let Some(looped) = needs.iter().find(|need| waits_for(&kept, need, link)) {
        return Err(Refused::Cycle(looped.clone()));
    }
    for need in needs {
        let mark = LinkAfter {
            link: link.clone(),
            after: need.clone(),
        };
        if !kept.contains(&mark) {
            kept.push(mark);
        }
    }
    Ok(kept)
}

/// Whether `from` waits for `to`, directly or through others.
fn waits_for(marks: &[LinkAfter], from: &GhRef, to: &GhRef) -> bool {
    let mut seen: Vec<&GhRef> = Vec::new();
    let mut todo = vec![from];
    while let Some(item) = todo.pop() {
        if item == to {
            return true;
        }
        if seen.contains(&item) {
            continue;
        }
        seen.push(item);
        todo.extend(marks.iter().filter(|m| &m.link == item).map(|m| &m.after));
    }
    false
}

/// The rail of a flow's items of `kind`, the flow linked to `links` (in
/// the order they were linked) with `marks`; `done` says whether an item is
/// done (merged, closed). `None` when no mark is between items of `kind`.
pub fn merge_rail(
    kind: GhKind,
    links: &[GhRef],
    marks: &[LinkAfter],
    done: impl Fn(&GhRef) -> bool,
) -> Option<Rail> {
    let marks: Vec<&LinkAfter> = marks.iter().filter(|m| m.within(kind)).collect();
    let steps: Vec<RailStep> = in_order(links, &marks)
        .into_iter()
        .filter(|item| marks.iter().any(|m| m.link == *item || m.after == *item))
        .map(|item| {
            let state = if done(&item) {
                RailState::Done
            } else if marks
                .iter()
                .filter(|m| m.link == item)
                .all(|m| done(&m.after))
            {
                RailState::Next
            } else {
                RailState::Waiting
            };
            RailStep { item, state }
        })
        .collect();
    (!steps.is_empty()).then_some(Rail { steps })
}

/// Every linked or marked item, each after what it waits for; among the
/// items free to go, the one linked first. Items left in a loop (which
/// [`set_after`] refuses) go last, in link order.
fn in_order(links: &[GhRef], marks: &[&LinkAfter]) -> Vec<GhRef> {
    let mut items: Vec<&GhRef> = Vec::new();
    for item in links
        .iter()
        .chain(marks.iter().flat_map(|m| [&m.link, &m.after]))
    {
        if !items.contains(&item) {
            items.push(item);
        }
    }
    let mut placed: Vec<GhRef> = Vec::with_capacity(items.len());
    while placed.len() < items.len() {
        let left = items.iter().filter(|item| !placed.contains(item));
        let free = left.clone().find(|item| {
            marks
                .iter()
                .filter(|m| &m.link == **item)
                .all(|m| placed.contains(&m.after))
        });
        match free.or_else(|| left.clone().next()) {
            Some(item) => placed.push((*item).clone()),
            None => break,
        }
    }
    placed
}

#[cfg(test)]
mod tests {
    use super::{LinkAfter, RailState, Refused, merge_rail, set_after};
    use crate::{GhKind, GhRef};

    /// A name, the rail's kind, the links, the marks, what is done, the
    /// rail expected.
    type RailCase = (
        &'static str,
        GhKind,
        Vec<GhRef>,
        Vec<LinkAfter>,
        Vec<GhRef>,
        Vec<(u64, RailState)>,
    );
    /// A name, the item marked, what it needs, the marks expected.
    type MarkCase = (
        &'static str,
        GhRef,
        Vec<GhRef>,
        Result<Vec<LinkAfter>, Refused>,
    );

    fn pr(n: u64) -> GhRef {
        GhRef::pull_request("acme/api", n)
    }

    fn issue(n: u64) -> GhRef {
        GhRef::issue("acme/api", n)
    }

    fn mark(link: &GhRef, after: &GhRef) -> LinkAfter {
        LinkAfter {
            link: link.clone(),
            after: after.clone(),
        }
    }

    #[test]
    fn the_rail_follows_the_marks_then_the_link_order() {
        use GhKind::{Issue, PullRequest};
        use RailState::{Done, Next, Waiting};
        let cases: Vec<RailCase> = vec![
            (
                "no mark, no rail",
                PullRequest,
                vec![pr(1), pr(2)],
                vec![],
                vec![],
                vec![],
            ),
            (
                "a stack of three, the first merged",
                PullRequest,
                vec![pr(3), pr(2), pr(1)],
                vec![mark(&pr(2), &pr(1)), mark(&pr(3), &pr(2))],
                vec![pr(1)],
                vec![(1, Done), (2, Next), (3, Waiting)],
            ),
            (
                "two free ones keep their link order",
                PullRequest,
                vec![pr(5), pr(4), pr(6)],
                vec![mark(&pr(6), &pr(4)), mark(&pr(6), &pr(5))],
                vec![],
                vec![(5, Next), (4, Next), (6, Waiting)],
            ),
            (
                "a pull request not in any mark stays off the rail",
                PullRequest,
                vec![pr(1), pr(9), pr(2)],
                vec![mark(&pr(2), &pr(1))],
                vec![],
                vec![(1, Next), (2, Waiting)],
            ),
            (
                "merged out of order, it is still done",
                PullRequest,
                vec![pr(1), pr(2)],
                vec![mark(&pr(2), &pr(1))],
                vec![pr(2)],
                vec![(1, Next), (2, Done)],
            ),
            (
                "a mark between kinds, saved before, counts for nothing",
                PullRequest,
                vec![pr(1), issue(31), pr(2)],
                vec![mark(&pr(2), &pr(1)), mark(&pr(2), &issue(31))],
                vec![pr(1)],
                vec![(1, Done), (2, Next)],
            ),
            (
                "the same mark makes no issue rail",
                Issue,
                vec![pr(1), issue(31), pr(2)],
                vec![mark(&pr(2), &pr(1)), mark(&pr(2), &issue(31))],
                vec![],
                vec![],
            ),
            (
                "issues get their own rail, the first closed",
                Issue,
                vec![issue(3), pr(1), issue(2), issue(1)],
                vec![
                    mark(&issue(2), &issue(1)),
                    mark(&issue(3), &issue(2)),
                    mark(&pr(1), &pr(2)),
                ],
                vec![issue(1)],
                vec![(1, Done), (2, Next), (3, Waiting)],
            ),
            (
                "pull request marks make no issue rail",
                Issue,
                vec![pr(1), pr(2), issue(5)],
                vec![mark(&pr(2), &pr(1))],
                vec![],
                vec![],
            ),
        ];
        for (name, kind, links, marks, done, expected) in cases {
            let rail = merge_rail(kind, &links, &marks, |item| done.contains(item));
            let got: Vec<(u64, RailState)> = rail
                .iter()
                .flat_map(|r| &r.steps)
                .map(|s| (s.item.number, s.state))
                .collect();
            assert_eq!(got, expected, "{name}");
        }
    }

    #[test]
    fn next_names_the_first_to_do_and_done_counts() {
        let links = [pr(1), pr(2), pr(3)];
        let marks = [mark(&pr(2), &pr(1)), mark(&pr(3), &pr(2))];
        let rail = merge_rail(GhKind::PullRequest, &links, &marks, |item| *item == pr(1)).unwrap();
        assert_eq!(rail.next(), Some(&pr(2)));
        assert_eq!(rail.done(), 1);
        let all = merge_rail(GhKind::PullRequest, &links, &marks, |_| true).unwrap();
        assert_eq!(all.next(), None);
        assert_eq!(all.done(), 3);
    }

    #[test]
    fn marking_replaces_clears_and_refuses_loops_and_mixed_kinds() {
        let start = vec![mark(&pr(2), &pr(1)), mark(&pr(3), &pr(2))];
        let cases: Vec<MarkCase> = vec![
            (
                "replaces the item's list",
                pr(3),
                vec![pr(1), pr(5)],
                Ok(vec![
                    mark(&pr(2), &pr(1)),
                    mark(&pr(3), &pr(1)),
                    mark(&pr(3), &pr(5)),
                ]),
            ),
            (
                "an empty list clears it",
                pr(3),
                vec![],
                Ok(vec![mark(&pr(2), &pr(1))]),
            ),
            (
                "the same need twice is once",
                pr(4),
                vec![pr(3), pr(3)],
                Ok(vec![
                    mark(&pr(2), &pr(1)),
                    mark(&pr(3), &pr(2)),
                    mark(&pr(4), &pr(3)),
                ]),
            ),
            ("never itself", pr(4), vec![pr(4)], Err(Refused::Itself)),
            (
                "never a loop through others",
                pr(1),
                vec![pr(3)],
                Err(Refused::Cycle(pr(3))),
            ),
            (
                "never a direct loop",
                pr(2),
                vec![pr(3)],
                Err(Refused::Cycle(pr(3))),
            ),
            (
                "its own old marks do not count",
                pr(2),
                vec![pr(5)],
                Ok(vec![mark(&pr(3), &pr(2)), mark(&pr(2), &pr(5))]),
            ),
            (
                "a pull request never after an issue",
                pr(3),
                vec![pr(1), issue(31)],
                Err(Refused::Mixed(issue(31))),
            ),
            (
                "an issue never after a pull request",
                issue(7),
                vec![pr(1)],
                Err(Refused::Mixed(pr(1))),
            ),
            (
                "an issue after issues",
                issue(7),
                vec![issue(6)],
                Ok(vec![
                    mark(&pr(2), &pr(1)),
                    mark(&pr(3), &pr(2)),
                    mark(&issue(7), &issue(6)),
                ]),
            ),
        ];
        for (name, link, needs, expected) in cases {
            assert_eq!(set_after(&start, &link, &needs), expected, "{name}");
        }
    }

    #[test]
    fn a_saved_cycle_still_produces_a_stable_rail_order() {
        let links = [pr(1), pr(2)];
        let marks = [mark(&pr(1), &pr(2)), mark(&pr(2), &pr(1))];
        let rail = merge_rail(GhKind::PullRequest, &links, &marks, |_| false).unwrap();
        assert_eq!(
            rail.steps
                .iter()
                .map(|step| step.item.number)
                .collect::<Vec<_>>(),
            [1, 2]
        );
        assert!(
            rail.steps
                .iter()
                .all(|step| step.state == RailState::Waiting)
        );
    }
}
