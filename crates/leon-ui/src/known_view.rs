//! "What is known" on a Project workspace's page (PW-15): how many
//! lessons, decisions, feature notes and records it keeps, how much every
//! conversation started in its folder is made to read, what its flows
//! learned with "Undo" (`learned_info`, PW-14) and "Tidy what is known",
//! and what the budgets left out (PW-11).

use gpui::{AnyElement, Context, IntoElement, div, prelude::*};
use leon_core::{Baseline, MAP_LINES, Snapshot};
use leon_domain::{ItemKind, ProjectId};

use crate::learned_info::workspace_learned;
use crate::theme::{self, rem};
use crate::widgets::{empty, text_action};
use crate::workspace::Workspace;
use crate::workspace_page::{card, note_row, row};

/// What the card says besides what was learned.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Known {
    /// How many of each kind are kept.
    pub kept: String,
    /// What every conversation started in its folder reads: the map Leon
    /// gives, and the folder's own `AGENTS.md` and `CLAUDE.md`.
    pub reading: String,
    /// What the budgets left out (PW-11).
    pub left_out: Option<String>,
}

/// What Project workspace `id` knows; `None` when it is none. What its
/// conversations are given is the count the core kept when it read the
/// Project workspace, never worked out again here.
pub(crate) fn known(snapshot: &Snapshot, id: ProjectId) -> Option<Known> {
    let w = snapshot.workspaces.get(&id)?;
    let budget = snapshot.budgets.get(&id)?;
    let kinds = [
        (ItemKind::Lesson, "lesson"),
        (ItemKind::Decision, "decision"),
        (ItemKind::Feature, "feature note"),
        (ItemKind::Record, "record"),
    ];
    // Kept, as the map counts lessons: no later step marked it otherwise.
    let kept = kinds.map(|(kind, word)| {
        let n = w
            .items
            .iter()
            .filter(|i| i.kind == kind && i.is_kept())
            .count();
        format!("{n} {word}{}", if n == 1 { "" } else { "s" })
    });
    let mut read = vec![format!(
        "the map Leon gives, {} of {MAP_LINES} lines",
        budget.map_lines
    )];
    read.extend(w.guides.iter().map(|(file, lines)| {
        format!("{file}, {lines} line{}", if *lines == 1 { "" } else { "s" })
    }));
    if w.guides.is_empty() {
        read.push("no AGENTS.md or CLAUDE.md".to_owned());
    }
    Some(Known {
        kept: format!("Kept: {}", kept.join(" · ")),
        reading: format!("Every conversation started here reads {}", read.join(" · ")),
        left_out: budget.left_out.clone(),
    })
}

impl Workspace {
    /// The page's "What is known": what is kept and read, what its flows
    /// learned, newest first, then what the budgets left out; "Tidy what
    /// is known" on its head. `None` outside a Project workspace.
    pub(crate) fn known_card(&self, id: ProjectId, cx: &mut Context<Self>) -> Option<AnyElement> {
        let known = known(&self.snapshot, id)?;
        let tidy = text_action(
            "workspace-tidy",
            "Tidy what is known",
            cx.listener(move |this, _, _, cx| {
                this.members.baseline = Some((id, Baseline::Tidy));
                cx.notify();
            }),
        );
        let learned = workspace_learned(&self.snapshot, id);
        let mut rows = vec![note_row(known.kept), note_row(known.reading)];
        if learned.is_empty() {
            rows.push(
                row()
                    .child(empty("Nothing learned yet."))
                    .into_any_element(),
            );
        }
        rows.extend(learned.into_iter().map(|r| {
            let line = row()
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
                        .child(div().text_size(rem(13.5)).child(r.line.clone()))
                        .child(
                            div()
                                .text_size(rem(12.5))
                                .text_color(theme::fg_muted())
                                .child(format!("{} · {} · {}", r.kind, r.file, r.flow)),
                        ),
                )
                .child(Self::undo(r.id, cx));
            Self::opens_learned(line, &r, cx).into_any_element()
        }));
        rows.extend(known.left_out.map(note_row));
        Some(card("What is known", Some(tidy.into_any_element()), rows))
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::sync::Arc;

    use leon_core::{Budget, Snapshot};
    use leon_domain::{Item, ProjectId};

    use super::known;
    use crate::test_data::league;

    /// League with `items` (`(file, header)`) and `guides`.
    fn with(items: &[(&str, &str)], guides: &[(&str, usize)]) -> Snapshot {
        let mut snapshot = league(&["atlas"], &[]);
        let mut workspaces = HashMap::clone(&snapshot.workspaces);
        let w = workspaces.get_mut(&ProjectId(1)).unwrap();
        w.items = items
            .iter()
            .map(|(file, header)| Item::parse(file, &format!("---\n{header}\n---\nA line.\n")))
            .collect::<Result<_, _>>()
            .unwrap();
        w.guides = guides.iter().map(|(f, n)| ((*f).to_owned(), *n)).collect();
        snapshot.workspaces = Arc::new(workspaces);
        snapshot
    }

    /// Each kind counted, a retired one left out, a profile not counted.
    #[test]
    fn what_is_kept_is_counted_by_kind() {
        let items = [
            ("lessons/a.md", "kind: lesson\nstatus: kept"),
            ("lessons/b.md", "kind: lesson"),
            ("lessons/c.md", "kind: lesson\nstatus: retired"),
            ("decisions/d.md", "kind: decision"),
            ("records/e.md", "kind: record\nstatus: kept"),
            ("projects/atlas.md", "kind: profile"),
        ];
        let known = known(&with(&items, &[]), ProjectId(1)).unwrap();
        assert_eq!(
            known.kept,
            "Kept: 2 lessons · 1 decision · 0 feature notes · 1 record"
        );
    }

    /// The map's lines as the core counted them, then the folder's own
    /// guides, or that it has none.
    #[test]
    fn what_every_conversation_reads() {
        let counted = |mut snapshot: Snapshot| {
            snapshot.budgets = Arc::new(HashMap::from([(
                ProjectId(1),
                Budget {
                    map_lines: 42,
                    left_out: None,
                },
            )]));
            snapshot
        };
        let cases = [
            (
                counted(with(&[], &[])),
                "Every conversation started here reads the map Leon gives, 42 of 75 lines \
                 · no AGENTS.md or CLAUDE.md",
            ),
            (
                counted(with(&[], &[("AGENTS.md", 120), ("CLAUDE.md", 1)])),
                "Every conversation started here reads the map Leon gives, 42 of 75 lines \
                 · AGENTS.md, 120 lines · CLAUDE.md, 1 line",
            ),
        ];
        for (snapshot, reading) in cases {
            assert_eq!(known(&snapshot, ProjectId(1)).unwrap().reading, reading);
        }
    }

    /// Past the map's budget the card says what was left out (PW-11).
    #[test]
    fn the_card_says_what_the_budget_left_out() {
        let small = known(&league(&["atlas", "stats"], &["atlas"]), ProjectId(1)).unwrap();
        assert_eq!(small.left_out, None);
        let names: Vec<String> = (0..71).map(|n| format!("m{n}")).collect();
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        let crowd = known(&league(&names, &[]), ProjectId(1)).unwrap();
        assert_eq!(
            crowd.left_out.as_deref(),
            Some(
                "Left out to stay within the budget: the map: each member's own line: \
                 they are given by group."
            )
        );
    }
}
