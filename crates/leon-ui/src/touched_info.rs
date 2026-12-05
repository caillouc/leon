//! "Projects touched" in the Info of a Project workspace flow (PW-12),
//! rows as the to-dos' (TODO-2): each member, the to-do's box (changed:
//! green checked; checked or not visited: muted square), its name, and how
//! far the flow went in it.

use gpui::{AnyElement, div, prelude::*};
use leon_core::{Snapshot, Touch};
use leon_domain::FlowId;

use crate::icons::{Icon, icon};
use crate::theme::{self, rem};
use crate::widgets::label;
use crate::workspace::Workspace;

/// A member as "Projects touched" shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct TouchedRow {
    pub member: String,
    /// "changed", "checked" or "not visited".
    pub state: &'static str,
    /// Changed: its box is checked.
    pub changed: bool,
}

/// Flow `id`'s members, once read; `None` outside a Project workspace.
pub(crate) fn touched_rows(snapshot: &Snapshot, id: FlowId) -> Option<Vec<TouchedRow>> {
    let rows = snapshot.touched.get(&id)?;
    Some(
        rows.iter()
            .map(|(member, touch)| TouchedRow {
                member: member.clone(),
                state: match touch {
                    Touch::Changed { .. } => "changed",
                    Touch::Checked => "checked",
                    Touch::NotVisited => "not visited",
                },
                changed: matches!(touch, Touch::Changed { .. }),
            })
            .collect(),
    )
}

impl Workspace {
    /// The "Projects touched" section of flow `id`'s Info, when it has one.
    pub(crate) fn touched_section(&self, id: FlowId) -> Option<AnyElement> {
        let rows = touched_rows(&self.snapshot, id)?;
        Some(
            div()
                .px_1()
                .flex()
                .flex_col()
                .child(label("Projects touched"))
                .children(rows.into_iter().map(|row| {
                    let (glyph, color) = if row.changed {
                        (Icon::Passed, theme::ok())
                    } else {
                        (Icon::Pending, theme::fg_muted())
                    };
                    div()
                        .px_3()
                        .py(rem(6.))
                        .flex()
                        .items_center()
                        .gap_3()
                        .child(div().flex_none().child(icon(glyph, color, 16.)))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .overflow_hidden()
                                .whitespace_nowrap()
                                .text_ellipsis()
                                .text_size(rem(13.))
                                .child(row.member),
                        )
                        .child(
                            div()
                                .flex_none()
                                .text_size(rem(12.))
                                .text_color(theme::fg_muted())
                                .child(row.state),
                        )
                }))
                .into_any_element(),
        )
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::sync::Arc;

    use leon_core::{Snapshot, Touch};
    use leon_domain::FlowId;

    use super::{TouchedRow, touched_rows};

    #[test]
    fn each_member_shows_how_far_the_flow_went() {
        let snapshot = Snapshot {
            touched: Arc::new(HashMap::from([(
                FlowId(1),
                vec![
                    ("atlas".to_owned(), Touch::Changed { commits: 1 }),
                    ("hermes".to_owned(), Touch::Checked),
                    ("stats".to_owned(), Touch::NotVisited),
                ],
            )])),
            ..Snapshot::default()
        };
        let row = |member: &str, state, changed| TouchedRow {
            member: member.into(),
            state,
            changed,
        };
        assert_eq!(
            touched_rows(&snapshot, FlowId(1)),
            Some(vec![
                row("atlas", "changed", true),
                row("hermes", "checked", false),
                row("stats", "not visited", false),
            ])
        );
        // An ordinary project's flow has no such section.
        assert_eq!(touched_rows(&snapshot, FlowId(2)), None);
    }
}
