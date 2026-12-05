//! "Learned" (PW-14): what a Project workspace flow's agents noted with
//! `remember`, newest first, each with "Undo": in the flow's Info under its
//! to-dos, and on the Project workspace's page with "Tidy what is known".

use gpui::{AnyElement, Context, IntoElement, SharedString, div, prelude::*};
use leon_core::{Baseline, Intent, Snapshot};
use leon_domain::{FlowId, Noted, NotedId, ProjectId};

use crate::theme::{self, rem};
use crate::widgets::{empty, label, text_action};
use crate::workspace::Workspace;
use crate::workspace_page::{card, row};

/// One thing noted, as "Learned" shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct LearnedRow {
    pub id: NotedId,
    /// Its one line.
    pub line: String,
    /// "lesson", "decision", "fact", "feature" or "record".
    pub kind: &'static str,
    /// Where it is kept, from the folder.
    pub file: String,
    /// The flow that noted it.
    pub flow: String,
}

/// What `flows` noted and was not undone, newest first.
fn rows(snapshot: &Snapshot, flows: impl Fn(FlowId) -> bool) -> Vec<LearnedRow> {
    let mut noted: Vec<&Noted> = snapshot
        .noted
        .iter()
        .filter(|n| !n.undone && flows(n.flow))
        .collect();
    noted.sort_by_key(|n| std::cmp::Reverse((n.at, n.id)));
    noted
        .into_iter()
        .map(|n| LearnedRow {
            id: n.id,
            line: n.line.clone(),
            kind: n.kind.word(),
            file: n.file.clone(),
            flow: snapshot
                .flow(n.flow)
                .map_or_default(|f| f.flow.title.clone()),
        })
        .collect()
}

/// What flow `id` noted, for its Info.
pub(crate) fn flow_learned(snapshot: &Snapshot, id: FlowId) -> Vec<LearnedRow> {
    rows(snapshot, |flow| flow == id)
}

/// What the flows of Project workspace `id` noted, for its page.
pub(crate) fn workspace_learned(snapshot: &Snapshot, id: ProjectId) -> Vec<LearnedRow> {
    rows(snapshot, |flow| {
        snapshot.flow(flow).is_some_and(|f| f.flow.project == id)
    })
}

impl Workspace {
    /// "Undo" on what was noted: its file or line goes.
    fn undo(id: NotedId, cx: &mut Context<Self>) -> AnyElement {
        text_action(
            SharedString::from(format!("undo-noted-{}", id.0)),
            "Undo",
            cx.listener(move |this, _, _, _| this.core.send(Intent::UndoNoted(id))),
        )
        .into_any_element()
    }

    /// The "Learned" section of flow `id`'s Info, when it noted something.
    pub(crate) fn learned_section(&self, id: FlowId, cx: &mut Context<Self>) -> Option<AnyElement> {
        let rows = flow_learned(&self.snapshot, id);
        if rows.is_empty() {
            return None;
        }
        Some(
            div()
                .px_1()
                .flex()
                .flex_col()
                .child(label("Learned"))
                .children(rows.into_iter().map(|row| {
                    div()
                        .px_3()
                        .py(rem(6.))
                        .flex()
                        .items_center()
                        .gap_3()
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .overflow_hidden()
                                .whitespace_nowrap()
                                .text_ellipsis()
                                .text_size(rem(13.))
                                .child(row.line),
                        )
                        .child(
                            div()
                                .flex_none()
                                .text_size(rem(12.))
                                .text_color(theme::fg_muted())
                                .child(row.kind),
                        )
                        .child(Self::undo(row.id, cx))
                }))
                .into_any_element(),
        )
    }

    /// The page's "What is known": what its flows learned, newest first,
    /// then what the budgets left out; "Tidy what is known" on its head.
    pub(crate) fn known_card(
        &self,
        id: ProjectId,
        left_out: Option<String>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let tidy = text_action(
            "workspace-tidy",
            "Tidy what is known",
            cx.listener(move |this, _, _, cx| {
                this.members.baseline = Some((id, Baseline::Tidy));
                cx.notify();
            }),
        );
        let learned = workspace_learned(&self.snapshot, id);
        let mut rows: Vec<AnyElement> = if learned.is_empty() {
            vec![
                row()
                    .child(empty("Nothing learned yet."))
                    .into_any_element(),
            ]
        } else {
            learned
                .into_iter()
                .map(|r| {
                    row()
                        .flex()
                        .items_start()
                        .gap_3()
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .flex()
                                .flex_col()
                                .gap(rem(3.))
                                .child(div().text_size(rem(13.5)).child(r.line))
                                .child(
                                    div()
                                        .text_size(rem(12.5))
                                        .text_color(theme::fg_muted())
                                        .child(format!("{} · {} · {}", r.kind, r.file, r.flow)),
                                ),
                        )
                        .child(Self::undo(r.id, cx))
                        .into_any_element()
                })
                .collect()
        };
        rows.extend(left_out.map(|said| {
            row()
                .text_size(rem(12.5))
                .text_color(theme::fg_muted())
                .child(said)
                .into_any_element()
        }));
        card("What is known", Some(tidy.into_any_element()), rows)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use leon_core::{FlowView, Snapshot};
    use leon_domain::{FlowId, NoteKind, Noted, NotedId, ProjectId};

    use super::{LearnedRow, flow_learned, workspace_learned};
    use crate::test_data::flow_view;

    fn flow(id: i64, project: i64, title: &str) -> FlowView {
        let mut view = flow_view(FlowId(id), ProjectId(project));
        view.flow.title = title.into();
        view
    }

    fn noted(id: i64, flow: i64, kind: NoteKind, at: i64, undone: bool) -> Noted {
        Noted {
            id: NotedId(id),
            flow: FlowId(flow),
            kind,
            line: format!("Line {id}."),
            file: format!("{}s/{id}.md", kind.word()),
            written: None,
            at,
            undone,
        }
    }

    /// League (1) has flows 1 and 2; api (2) flow 3.
    fn snapshot() -> Snapshot {
        Snapshot {
            flows: Arc::new(vec![
                flow(1, 1, "Retry"),
                flow(2, 1, "Results"),
                flow(3, 2, "Elsewhere"),
            ]),
            noted: Arc::new(vec![
                noted(1, 1, NoteKind::Lesson, 10, false),
                noted(2, 1, NoteKind::Fact, 30, false),
                noted(3, 1, NoteKind::Record, 20, true),
                noted(4, 2, NoteKind::Decision, 40, false),
                noted(5, 3, NoteKind::Lesson, 50, false),
            ]),
            ..Snapshot::default()
        }
    }

    fn row(id: i64, kind: NoteKind, flow: &str) -> LearnedRow {
        LearnedRow {
            id: NotedId(id),
            line: format!("Line {id}."),
            kind: kind.word(),
            file: format!("{}s/{id}.md", kind.word()),
            flow: flow.into(),
        }
    }

    /// A flow's Info: what it noted, newest first, what was undone gone.
    #[test]
    fn info_shows_what_the_flow_learned_newest_first() {
        assert_eq!(
            flow_learned(&snapshot(), FlowId(1)),
            [
                row(2, NoteKind::Fact, "Retry"),
                row(1, NoteKind::Lesson, "Retry")
            ]
        );
        assert_eq!(flow_learned(&snapshot(), FlowId(9)), []);
    }

    /// The page: what every flow of the Project workspace noted, newest
    /// first, and nothing of another project's.
    #[test]
    fn the_page_shows_what_its_flows_learned_newest_first() {
        assert_eq!(
            workspace_learned(&snapshot(), ProjectId(1)),
            [
                row(4, NoteKind::Decision, "Results"),
                row(2, NoteKind::Fact, "Retry"),
                row(1, NoteKind::Lesson, "Retry"),
            ]
        );
    }
}
