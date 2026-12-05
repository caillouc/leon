use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::{BackendKind, ProjectId};

/// Identifier of a flow in Leon's store.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct FlowId(pub i64);

/// Identifier of an conversation in Leon's store.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct ConversationId(pub i64);

/// Where a flow or an conversation stands (NAV-5).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Status {
    /// No turn running.
    #[default]
    Idle,
    /// A turn is running.
    Running,
    /// Waiting for the user: a question or a permission request.
    NeedsInput,
    /// The last turn failed or the CLI stopped.
    Error,
}

/// What a flow asks of the user, as the left pane shows it (NAV-5),
/// from least to most pressing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Attention {
    /// Nothing: done and seen.
    Nothing,
    /// An agent is working.
    Working,
    /// Done, not looked at yet: the user reviews what came back.
    Review,
    /// An agent waits for the user's answer or decision.
    NeedsYou,
    /// It stopped with an error.
    Failed,
}

impl Attention {
    /// From the flow's status and whether it is unread.
    pub fn of(status: Status, unread: bool) -> Self {
        match status {
            Status::NeedsInput => Self::NeedsYou,
            Status::Error => Self::Failed,
            Status::Running => Self::Working,
            Status::Idle if unread => Self::Review,
            Status::Idle => Self::Nothing,
        }
    }
}

impl Status {
    /// Status of a flow from the status of its conversations:
    /// needs input, then running, then error, then idle.
    pub fn of_flow(conversations: impl IntoIterator<Item = Self>) -> Self {
        conversations.into_iter().fold(
            Self::Idle,
            |acc, s| if s.rank() > acc.rank() { s } else { acc },
        )
    }

    fn rank(self) -> u8 {
        match self {
            Self::Idle => 0,
            Self::Error => 1,
            Self::Running => 2,
            Self::NeedsInput => 3,
        }
    }
}

/// One left-pane item: the conversation the user started plus every agent
/// conversation started from it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Flow {
    /// Store id.
    pub id: FlowId,
    /// Project it belongs to (NAV-2).
    pub project: ProjectId,
    /// Title shown in the left pane (NAV-9).
    pub title: String,
    /// Pinned to the top of the left pane (NAV-3).
    pub pinned: bool,
    /// When it was moved to the archive (NAV-8), Unix milliseconds; `None`
    /// while it is not there.
    pub archived: Option<i64>,
    /// Has something the user has not seen (NAV-4).
    pub unread: bool,
    /// Last activity, Unix milliseconds.
    pub updated_at: i64,
    /// The folders its agents work in — worktrees, other repositories — in
    /// the order Leon saw them (D3, CTX-2); empty: the first conversation's
    /// folder.
    pub folders: Vec<PathBuf>,
    /// The issues and pull requests linked to it, in the order they were:
    /// the issue it was started for (GH-2), then those its agents linked
    /// (CTX-2).
    pub links: Vec<crate::GhRef>,
    /// Which of its links must be done before which, as its agents marked
    /// them (GH-10), each item's in the order given.
    pub after: Vec<crate::LinkAfter>,
    /// Its group's place on the To do page, which the user changes by
    /// dragging (TODO-3).
    pub todo_position: i64,
}

/// How long a flow stays in the archive before Leon deletes it: a month
/// (NAV-8).
pub const ARCHIVE_KEPT_DAYS: i64 = 30;
const DAY_MS: i64 = 24 * 60 * 60 * 1000;
/// [`ARCHIVE_KEPT_DAYS`], in milliseconds.
pub const ARCHIVE_KEPT_MS: i64 = ARCHIVE_KEPT_DAYS * DAY_MS;

impl Flow {
    /// Whether it has been in the archive longer than [`ARCHIVE_KEPT_MS`] at
    /// `now`: time to delete it.
    pub fn archive_expired(&self, now: i64) -> bool {
        self.archived
            .is_some_and(|at| now.saturating_sub(at) > ARCHIVE_KEPT_MS)
    }

    /// The days, a part of one counted whole, left at `now` before Leon
    /// deletes it from the archive: 0 once due; `None` when not archived.
    pub fn archive_days_left(&self, now: i64) -> Option<i64> {
        self.archived.map(|at| {
            let left = at
                .saturating_add(ARCHIVE_KEPT_MS)
                .saturating_sub(now)
                .max(0);
            ((left + DAY_MS - 1) / DAY_MS).min(ARCHIVE_KEPT_DAYS)
        })
    }
}

/// Choices that shape an conversation (CONV-2..4).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConversationSettings {
    /// CLI that runs the conversation.
    pub backend: BackendKind,
    /// Agent name; `None` is the CLI's own agent.
    pub agent: Option<String>,
    /// Model id; `None` lets the CLI choose.
    pub model: Option<String>,
    /// Effort level; `None` lets the CLI choose.
    pub effort: Option<String>,
    /// Permission mode, in the CLI's own words.
    pub permission: String,
}

/// One agent's own CLI flow inside a flow.
#[derive(Debug, Clone, PartialEq, Eq)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "independent marks, one saved column each"
)]
pub struct Conversation {
    /// Store id.
    pub id: ConversationId,
    /// Flow it belongs to.
    pub flow: FlowId,
    /// Conversation that started it; `None` when the user did.
    pub started_by: Option<ConversationId>,
    /// Conversation whose work it carries on, as the agent that started it
    /// said (FLOW-1, FLOW-4).
    pub continues: Option<ConversationId>,
    /// Backend, agent, model, effort, permission.
    pub settings: ConversationSettings,
    /// Where the CLI runs.
    pub working_dir: PathBuf,
    /// The CLI's own session id, once known; used to resume.
    pub cli_session: Option<String>,
    /// Its last answer to the user is not read yet (NAV-4, FLOW-4).
    pub unread: bool,
    /// The folder of its flow it last worked in: changed a file in, said it
    /// moved to, or was started in (CTX-2, I20).
    pub folder: Option<PathBuf>,
    /// The user closed its tab: none in its flow until they open it again
    /// (FLOW-3).
    pub tab_closed: bool,
    /// Its last turn failed: it shows its error until the next message, also
    /// after a restart.
    pub failed: bool,
    /// The user stopped its turn: what waits for it stays held until the
    /// user writes to it again, also after a restart (CONV-6).
    pub stopped: bool,
}

#[cfg(test)]
mod tests {
    use super::Status;
    use super::Status::{Error, Idle, NeedsInput, Running};

    #[test]
    fn a_flow_leaves_the_archive_after_a_month() {
        use super::{ARCHIVE_KEPT_MS, Flow, FlowId};
        use crate::ProjectId;
        let flow = |archived| Flow {
            id: FlowId(1),
            project: ProjectId(1),
            title: String::new(),
            pinned: false,
            archived,
            unread: false,
            updated_at: 0,
            folders: Vec::new(),
            links: Vec::new(),
            after: Vec::new(),
            todo_position: 0,
        };
        let now = 100 * ARCHIVE_KEPT_MS;
        let cases = [
            (None, false),
            (Some(now), false),
            (Some(now - ARCHIVE_KEPT_MS), false),
            (Some(now - ARCHIVE_KEPT_MS - 1), true),
            // A time ahead of the clock (a clock set back): kept.
            (Some(now + 1_000), false),
        ];
        for (archived, expired) in cases {
            assert_eq!(flow(archived).archive_expired(now), expired, "{archived:?}");
        }
    }

    #[test]
    fn an_archived_flow_counts_the_days_before_it_is_deleted() {
        use super::{ARCHIVE_KEPT_MS, DAY_MS, Flow, FlowId};
        use crate::ProjectId;
        let flow = |archived| Flow {
            id: FlowId(1),
            project: ProjectId(1),
            title: String::new(),
            pinned: false,
            archived,
            unread: false,
            updated_at: 0,
            folders: Vec::new(),
            links: Vec::new(),
            after: Vec::new(),
            todo_position: 0,
        };
        let now = 100 * ARCHIVE_KEPT_MS;
        let cases = [
            (None, None),
            (Some(now), Some(30)),
            (Some(now - 3 * DAY_MS), Some(27)),
            (Some(now - 3 * DAY_MS - 2 * 60 * 60 * 1000), Some(27)),
            (Some(now - ARCHIVE_KEPT_MS + 1), Some(1)),
            (Some(now - ARCHIVE_KEPT_MS), Some(0)),
            (Some(now - ARCHIVE_KEPT_MS - DAY_MS), Some(0)),
            // A time ahead of the clock (a clock set back): the whole month.
            (Some(now + 1_000), Some(30)),
        ];
        for (archived, left) in cases {
            assert_eq!(flow(archived).archive_days_left(now), left, "{archived:?}");
        }
    }

    #[test]
    fn what_a_flow_asks_of_the_user() {
        use super::Attention;
        let cases = [
            (Idle, false, Attention::Nothing),
            (Idle, true, Attention::Review),
            (Running, true, Attention::Working),
            (NeedsInput, false, Attention::NeedsYou),
            (Error, true, Attention::Failed),
        ];
        for (status, unread, expected) in cases {
            assert_eq!(
                Attention::of(status, unread),
                expected,
                "{status:?} {unread}"
            );
        }
        // A folded project shows its most pressing one.
        let most = [Attention::Working, Attention::Review, Attention::NeedsYou]
            .into_iter()
            .max();
        assert_eq!(most, Some(Attention::NeedsYou));
    }

    #[test]
    fn flow_status_follows_priority() {
        let cases = [
            (vec![], Idle),
            (vec![Idle, Idle], Idle),
            (vec![Idle, Error], Error),
            (vec![Error, Running], Running),
            (vec![Running, NeedsInput, Error], NeedsInput),
        ];
        for (conversations, expected) in cases {
            assert_eq!(
                Status::of_flow(conversations.clone()),
                expected,
                "{conversations:?}"
            );
        }
    }
}
