//! A flow's figures: what the Flow tab's bar sums (FLOW-4), the one line
//! per flow that "Copy stats" and `leon stats` give (USE-2), and the same
//! figures month by month for a Project workspace's page (PW-15).

use std::fmt::Write as _;

use crate::{BackendKind, Day, Entry, TimedEntry, Usage};

/// What a flow's conversations did, added up (FLOW-4).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Figures {
    /// Its conversations.
    pub conversations: usize,
    /// Every message: the user's, the agents', other agents'.
    pub messages: usize,
    /// The user's own messages.
    pub yours: usize,
    /// Tool calls.
    pub tool_calls: usize,
    /// Tokens and cost; the cost is known only when every turn gave one.
    pub usage: Usage,
}

impl Default for Figures {
    fn default() -> Self {
        Self {
            conversations: 0,
            messages: 0,
            yours: 0,
            tool_calls: 0,
            usage: Usage::nothing(),
        }
    }
}

impl Figures {
    /// Adds one conversation and what its transcript holds.
    pub fn add(&mut self, entries: &[TimedEntry]) {
        self.conversations += 1;
        for e in entries {
            match &e.entry {
                Entry::Tool { .. } => self.tool_calls += 1,
                Entry::User { .. } => {
                    self.messages += 1;
                    self.yours += 1;
                }
                Entry::Agent { .. } | Entry::FromAgent { .. } | Entry::ForYou { .. } => {
                    self.messages += 1;
                }
                Entry::TurnEnd { usage: Some(u) } => self.usage = self.usage.plus(*u),
                Entry::TurnEnd { usage: None }
                | Entry::Notice { .. }
                | Entry::Stopped { .. }
                | Entry::Error { .. } => {}
            }
        }
    }

    /// Two flows' figures added up; the cost is known only when both are.
    #[must_use]
    pub fn plus(self, other: Self) -> Self {
        Self {
            conversations: self.conversations + other.conversations,
            messages: self.messages + other.messages,
            yours: self.yours + other.yours,
            tool_calls: self.tool_calls + other.tool_calls,
            usage: self.usage.plus(other.usage),
        }
    }
}

/// The header of the stats, one column per figure of [`FlowStats`].
pub const STATS_HEADER: &str = "flow\tstarted\tCLI\tmap\tconversations\tmembers visited\t\
    your messages\ttool calls\tinput tokens\toutput tokens\tcost\tnoted\tundone";

/// One flow's figures, to compare flows (USE-2).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct FlowStats {
    /// The flow's title.
    pub title: String,
    /// When its first message was sent, Unix milliseconds; `None` before.
    pub started: Option<i64>,
    /// The CLIs its conversations ran, in the order they first appear.
    pub clis: Vec<BackendKind>,
    /// Its agents were given a Project workspace's map (PW-9); `false`
    /// outside one.
    pub map: bool,
    /// The members its agents worked in (PW-12); 0 outside a Project
    /// workspace.
    pub members_visited: usize,
    /// What its conversations did.
    pub figures: Figures,
    /// What its agents noted (PW-14); 0 outside a Project workspace.
    pub noted: usize,
    /// How much of that the user undid (PW-14).
    pub undone: usize,
}

impl FlowStats {
    /// A flow titled `title`, with nothing counted yet.
    pub fn new(title: &str) -> Self {
        Self {
            title: title.to_owned(),
            ..Self::default()
        }
    }

    /// Adds one of its conversations, run by `cli`.
    pub fn add(&mut self, cli: BackendKind, entries: &[TimedEntry]) {
        self.figures.add(entries);
        if !self.clis.contains(&cli) {
            self.clis.push(cli);
        }
        if let Some(first) = entries.first() {
            self.started = Some(self.started.map_or(first.at, |at| at.min(first.at)));
        }
    }

    /// Its line, tab-separated in [`STATS_HEADER`]'s order: the start as a
    /// UTC day, tokens in full, the cost in dollars or empty when unknown.
    pub fn line(&self) -> String {
        // A tab or a line break in a title would shift the columns.
        let title = self.title.replace(['\t', '\n', '\r'], " ");
        let started = self.started.map_or_else(String::new, |ms| {
            let (y, m, d) = Day::from_unix_ms(ms).ymd();
            format!("{y:04}-{m:02}-{d:02}")
        });
        let clis = self
            .clis
            .iter()
            .map(|c| c.id())
            .collect::<Vec<_>>()
            .join(", ");
        let f = &self.figures;
        let cost = f
            .usage
            .cost_usd
            .map_or_else(String::new, |c| format!("{c:.2}"));
        format!(
            "{title}\t{started}\t{clis}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{cost}\t{}\t{}",
            if self.map { "yes" } else { "no" },
            f.conversations,
            self.members_visited,
            f.yours,
            f.tool_calls,
            f.usage.input_tokens,
            f.usage.output_tokens,
            self.noted,
            self.undone,
        )
    }
}

/// The header, then each flow's line, every line ending with a line break.
pub fn stats_text(flows: &[FlowStats]) -> String {
    let mut text = format!("{STATS_HEADER}\n");
    for flow in flows {
        let _ = writeln!(text, "{}", flow.line());
    }
    text
}

/// The figures of the flows started in one month, UTC (PW-15).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct MonthStats {
    /// The year and the month, 1 to 12.
    pub month: (i64, i64),
    /// How many flows started in it.
    pub flows: usize,
    /// How many of them were given a Project workspace's map (PW-9).
    pub map: usize,
    /// Their members visited, added up (PW-12).
    pub members_visited: usize,
    /// What their conversations did, added up.
    pub figures: Figures,
    /// What their agents noted, added up (PW-14).
    pub noted: usize,
    /// How much of that the user undid.
    pub undone: usize,
}

/// `flows`' figures added up by the month each started in, newest month
/// first; a flow never started is in none.
pub fn by_month(flows: &[FlowStats]) -> Vec<MonthStats> {
    let mut months: Vec<MonthStats> = Vec::new();
    for flow in flows {
        let Some(started) = flow.started else {
            continue;
        };
        let (year, month, _) = Day::from_unix_ms(started).ymd();
        let at = months
            .iter()
            .position(|m| m.month == (year, month))
            .unwrap_or_else(|| {
                months.push(MonthStats {
                    month: (year, month),
                    ..MonthStats::default()
                });
                months.len() - 1
            });
        let m = &mut months[at];
        m.flows += 1;
        m.map += usize::from(flow.map);
        m.members_visited += flow.members_visited;
        m.figures = m.figures.plus(flow.figures);
        m.noted += flow.noted;
        m.undone += flow.undone;
    }
    months.sort_by_key(|m| std::cmp::Reverse(m.month));
    months
}

#[cfg(test)]
mod tests {
    use super::{FlowStats, STATS_HEADER, stats_text};
    use crate::{BackendKind, ConversationId, Entry, TimedEntry, Usage};

    fn at(at: i64, entry: Entry) -> TimedEntry {
        TimedEntry { at, entry }
    }

    fn turn(input: u64, output: u64, cost: Option<f64>) -> Entry {
        Entry::TurnEnd {
            usage: Some(Usage {
                input_tokens: input,
                output_tokens: output,
                cost_usd: cost,
            }),
        }
    }

    fn user(text: &str) -> Entry {
        Entry::User { text: text.into() }
    }

    fn tool() -> Entry {
        Entry::Tool {
            id: "t".into(),
            name: "Ran".into(),
            detail: "ls".into(),
            purpose: None,
            output: None,
            failed: false,
        }
    }

    /// 2026-12-05T10:00:00Z.
    const DEC_5: i64 = 1_796_464_800_000;

    /// A flow's title, its conversations, its line.
    type Case<'a> = (&'a str, Vec<(BackendKind, &'a [TimedEntry])>, &'a str);

    #[test]
    fn a_flow_s_line() {
        let planner = vec![
            at(DEC_5 + 5, user("Fix the retry")),
            at(DEC_5 + 6, tool()),
            at(
                DEC_5 + 7,
                Entry::Agent {
                    text: "Done".into(),
                },
            ),
            at(DEC_5 + 8, turn(1_000, 200, Some(0.5))),
            at(DEC_5 + 9, user("Thanks")),
            at(DEC_5 + 10, Entry::TurnEnd { usage: None }),
        ];
        let coder = vec![
            at(
                DEC_5,
                Entry::FromAgent {
                    from: ConversationId(1),
                    text: "Write it".into(),
                    answer: false,
                },
            ),
            at(DEC_5 + 1, tool()),
            at(
                DEC_5 + 2,
                Entry::Notice {
                    text: "Stopped".into(),
                },
            ),
            at(DEC_5 + 3, turn(300, 40, Some(0.25))),
        ];
        let no_cost = vec![at(DEC_5, user("Go")), at(DEC_5 + 1, turn(10, 1, None))];
        let cases: [Case; 5] = [
            (
                "Empty",
                vec![],
                "Empty\t\t\tno\t0\t0\t0\t0\t0\t0\t0.00\t0\t0",
            ),
            (
                "Unsent",
                vec![(BackendKind::Codex, &[])],
                "Unsent\t\tcodex\tno\t1\t0\t0\t0\t0\t0\t0.00\t0\t0",
            ),
            // Two CLIs, each named once; started at the earliest message.
            (
                "Fix retry",
                vec![
                    (BackendKind::ClaudeCode, &planner),
                    (BackendKind::Codex, &coder),
                    (BackendKind::ClaudeCode, &[]),
                ],
                "Fix retry\t2026-12-05\tclaude, codex\tno\t3\t0\t2\t2\t1300\t240\t0.75\t0\t0",
            ),
            (
                "No cost",
                vec![(BackendKind::CopilotCli, &no_cost)],
                "No cost\t2026-12-05\tcopilot\tno\t1\t0\t1\t0\t10\t1\t\t0\t0",
            ),
            (
                "Tab\there\nbreak",
                vec![],
                "Tab here break\t\t\tno\t0\t0\t0\t0\t0\t0\t0.00\t0\t0",
            ),
        ];
        for (title, conversations, expected) in cases {
            let mut stats = FlowStats::new(title);
            for (cli, entries) in conversations {
                stats.add(cli, entries);
            }
            assert_eq!(stats.line(), expected, "{title}");
            assert_eq!(
                stats.line().split('\t').count(),
                STATS_HEADER.split('\t').count(),
                "{title}"
            );
        }
    }

    #[test]
    fn a_project_s_stats_start_with_the_header() {
        let flows = [FlowStats::new("One"), FlowStats::new("Two")];
        let text = stats_text(&flows);
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines, [STATS_HEADER, &flows[0].line(), &flows[1].line()]);
        assert!(text.ends_with('\n'));
        assert_eq!(stats_text(&[]), format!("{STATS_HEADER}\n"));
    }
}
