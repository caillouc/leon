//! "The numbers" on a Project workspace's page (PW-15): USE-2's figures,
//! month by month, read in a job from the same stats as "Copy stats"
//! (`Snapshot::numbers`).

use gpui::{AnyElement, FontWeight, IntoElement, div, prelude::*};
use leon_core::Snapshot;
use leon_domain::{MonthStats, ProjectId, by_month};

use crate::theme::{self, rem};
use crate::widgets::{empty, problem};
use crate::workspace_page::{card, row};

/// What "The numbers" shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Numbers {
    /// The figures are being read.
    Reading,
    /// Why they could not be read.
    Failed(String),
    /// Each month a flow started in, newest first: `(month, figures)`.
    Months(Vec<(String, String)>),
}

/// "1 flow", "2 flows".
fn counted(n: usize, word: &str) -> String {
    format!("{n} {word}{}", if n == 1 { "" } else { "s" })
}

/// A month's figures on one line, in the stats' order.
fn figures(m: &MonthStats) -> String {
    let f = &m.figures;
    [
        format!("{}, {} given the map", counted(m.flows, "flow"), m.map),
        counted(f.conversations, "conversation"),
        format!("{} visited", counted(m.members_visited, "member")),
        format!("{} of yours", counted(f.yours, "message")),
        counted(f.tool_calls, "tool call"),
        crate::transcript::usage_text(f.usage),
        format!("{} noted, {} undone", m.noted, m.undone),
    ]
    .join(" · ")
}

/// The numbers of Project workspace `id`'s flows.
pub(crate) fn numbers(snapshot: &Snapshot, id: ProjectId) -> Numbers {
    match snapshot.numbers.get(&id) {
        None => Numbers::Reading,
        Some(Err(why)) => Numbers::Failed(why.clone()),
        Some(Ok(flows)) => Numbers::Months(
            by_month(flows)
                .iter()
                .map(|m| {
                    let (year, month) = m.month;
                    (format!("{year:04}-{month:02}"), figures(m))
                })
                .collect(),
        ),
    }
}

/// The page's "The numbers": a row a month, its figures under it.
pub(crate) fn numbers_card(snapshot: &Snapshot, id: ProjectId) -> AnyElement {
    let rows = match numbers(snapshot, id) {
        Numbers::Reading => vec![row().child(empty("Reading the numbers…"))],
        Numbers::Failed(why) => {
            vec![row().child(problem(format!("Could not read the numbers: {why}")))]
        }
        Numbers::Months(months) if months.is_empty() => {
            vec![row().child(empty("No flow started yet."))]
        }
        Numbers::Months(months) => months
            .into_iter()
            .map(|(month, figures)| {
                row()
                    .flex()
                    .flex_col()
                    .gap(rem(3.))
                    .child(
                        div()
                            .text_size(rem(13.5))
                            .font_weight(FontWeight::MEDIUM)
                            .child(month),
                    )
                    .child(
                        div()
                            .text_size(rem(12.5))
                            .text_color(theme::fg_muted())
                            .child(figures),
                    )
            })
            .collect(),
    };
    card(
        "The numbers",
        None,
        rows.into_iter()
            .map(IntoElement::into_any_element)
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::sync::Arc;

    use leon_domain::{BackendKind, Entry, FlowStats, ProjectId, TimedEntry, Usage};

    use super::{Numbers, numbers};
    use crate::test_data::league;

    /// 2025-12-31T23:00:00Z, then 2026-01-01T01:00:00Z.
    const NEW_YEARS_EVE: i64 = 1_767_222_000_000;
    const NEW_YEAR: i64 = 1_767_229_200_000;

    /// A flow started at `at` with one message of yours, a tool call and a
    /// turn of 1000 tokens in and 100 out, at $0.50.
    fn flow(title: &str, at: i64, map: bool) -> FlowStats {
        let mut stats = FlowStats::new(title);
        let entries = [
            Entry::User { text: "Go".into() },
            Entry::Tool {
                id: "t".into(),
                name: "Ran".into(),
                detail: "ls".into(),
                purpose: None,
                output: None,
                failed: false,
            },
            Entry::TurnEnd {
                usage: Some(Usage {
                    input_tokens: 1_000,
                    output_tokens: 100,
                    cost_usd: Some(0.5),
                }),
            },
        ]
        .map(|entry| TimedEntry { at, entry });
        stats.add(BackendKind::ClaudeCode, &entries);
        stats.map = map;
        stats.members_visited = 2;
        stats.noted = 1;
        stats
    }

    fn with(read: Result<Vec<FlowStats>, String>) -> Numbers {
        let mut snapshot = league(&["atlas"], &[]);
        snapshot.numbers = Arc::new(HashMap::from([(ProjectId(1), read)]));
        numbers(&snapshot, ProjectId(1))
    }

    /// Added up by the month each flow started in, UTC, newest first,
    /// across a year boundary; a flow never started is in none.
    #[test]
    fn the_numbers_month_by_month() {
        let flows = vec![
            flow("Eve", NEW_YEARS_EVE, false),
            flow("Day", NEW_YEAR, true),
            flow("Again", NEW_YEAR + 1, true),
            FlowStats::new("Never started"),
        ];
        assert_eq!(
            with(Ok(flows)),
            Numbers::Months(vec![
                (
                    "2026-01".to_owned(),
                    "2 flows, 2 given the map · 2 conversations · 4 members visited · \
                     2 messages of yours · 2 tool calls · 2.0k in · 200 out · $1.00 · \
                     2 noted, 0 undone"
                        .to_owned()
                ),
                (
                    "2025-12".to_owned(),
                    "1 flow, 0 given the map · 1 conversation · 2 members visited · \
                     1 message of yours · 1 tool call · 1.0k in · 100 out · $0.50 · \
                     1 noted, 0 undone"
                        .to_owned()
                ),
            ])
        );
    }

    /// No flow: no month; before the job lands, reading; a failure says why.
    #[test]
    fn no_flow_reading_or_failed() {
        assert_eq!(with(Ok(Vec::new())), Numbers::Months(Vec::new()));
        assert_eq!(
            with(Ok(vec![FlowStats::new("Never started")])),
            Numbers::Months(Vec::new())
        );
        assert_eq!(
            numbers(&league(&["atlas"], &[]), ProjectId(1)),
            Numbers::Reading
        );
        assert_eq!(
            with(Err("database locked".into())),
            Numbers::Failed("database locked".into())
        );
    }
}
