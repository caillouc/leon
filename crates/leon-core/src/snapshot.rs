//! What the UI reads: immutable, cheap to clone (everything big is behind an
//! `Arc`).

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

use leon_domain::{
    BackendKind, Conversation, ConversationId, FileDiff, Flow, FlowId, FoldPattern, GhRef, Issue,
    Project, ProjectId, PullRequest, Settings, Status, TimedEntry,
};

use crate::ports::{AgentDefinition, BackendOptions};

/// The application state as the UI sees it.
#[derive(Debug, Clone, Default)]
pub struct Snapshot {
    /// `false` until the store has been read.
    pub loaded: bool,
    /// The user's settings.
    pub settings: Settings,
    /// Projects, sorted by name (NAV-2).
    pub projects: Arc<Vec<Project>>,
    /// Flows, most recent activity first.
    pub flows: Arc<Vec<FlowView>>,
    /// Every conversation, by id.
    pub conversations: Arc<HashMap<ConversationId, ConversationView>>,
    /// Transcripts loaded so far (those of flows the user opened).
    pub transcripts: HashMap<ConversationId, Arc<TranscriptView>>,
    /// Agents available per project (CONV-2).
    pub agents: Arc<HashMap<ProjectId, Vec<AgentDefinition>>>,
    /// Skills and commands per project, for the `/` list (CONV-11).
    pub commands: Arc<HashMap<ProjectId, Vec<crate::ports::SlashCommand>>>,
    /// The user-level folders of agents and skills, with what each holds
    /// (SETTINGS-1).
    pub folders: Arc<Vec<crate::ports::AgentFolder>>,
    /// The GitHub lists' folded groups, by key (GH-2, GH-3).
    pub folded_groups: Arc<std::collections::HashSet<String>>,
    /// The game's best streak of flags, kept across restarts (GAME-1).
    pub game_best: u32,
    /// The folder repositories were last cloned into, offered again
    /// (HOST-3).
    pub clone_parent: Option<std::path::PathBuf>,
    /// Every flow's to-dos, in the order added (TODO-1).
    pub todos: Arc<Vec<leon_domain::Todo>>,
    /// What every flow noted, in the order noted, undone or not (PW-14).
    pub noted: Arc<Vec<leon_domain::Noted>>,
    /// The files marked reviewed in a diff, each with its diff's
    /// fingerprint then (GIT-8).
    pub reviewed: Arc<Vec<leon_domain::Reviewed>>,
    /// What each backend's pickers offer (CONV-4).
    pub options: Arc<HashMap<BackendKind, BackendOptions>>,
    /// Git state of each folder of a flow (GIT-*, CONV-24, CTX-2).
    pub git: Arc<HashMap<PathBuf, GitView>>,
    /// Pull request of each folder's branch (NAV-6, GH-1, CTX-2).
    pub prs: Arc<HashMap<PathBuf, PullRequest>>,
    /// The latest pipeline's jobs or checks of each folder's branch that
    /// has no request (HOST-5).
    pub branch_checks: Arc<HashMap<PathBuf, Vec<leon_domain::Check>>>,
    /// Issues linked to flows, as GitHub last gave them (CTX-2).
    pub linked_issues: Arc<HashMap<GhRef, Issue>>,
    /// Pull requests linked to flows, as GitHub last gave them (CTX-2).
    pub linked_prs: Arc<HashMap<GhRef, PullRequest>>,
    /// My open issues (GH-2).
    pub my_issues: Arc<Vec<Issue>>,
    /// My open pull requests (GH-3).
    pub my_prs: Arc<Vec<PullRequest>>,
    /// Why the GitHub lists could not be read, if they could not.
    pub github_error: Option<String>,
    /// The GitHub lists are being read again: Refresh says so (GH-2, GH-3).
    pub github_loading: bool,
    /// The repositories the user is a member of on each host whose CLI is
    /// logged in, `None` until read (HOST-2).
    pub repositories: Option<Arc<Vec<leon_domain::Repository>>>,
    /// Why a host some project is on could not list its repositories.
    pub repositories_error: Option<String>,
    /// The GitLab hosts `glab` is logged in to: an item on another opens
    /// in the browser (HOST-1).
    pub gitlab_hosts: Arc<Vec<String>>,
    /// The merge requests the user approved from Leon this run: shown
    /// approved at once (GL-2).
    pub approved: Arc<std::collections::HashSet<GhRef>>,
    /// The repositories being cloned, or whose clone failed, by repository
    /// as Leon writes it (HOST-3); one cloned is gone from here, a project.
    pub cloning: Arc<HashMap<String, Cloning>>,
    /// What each host's CLI said of its logins, last read with Doctor or
    /// the Repositories page; a host not read yet is absent (HOST-1).
    pub accounts: Arc<Vec<(leon_domain::Host, leon_domain::Logins)>>,
    /// A host CLI's login in the browser started from Leon, while it runs
    /// or once it failed (I51).
    pub login: Option<Login>,
    /// The issue or pull request whose details are shown (GH-2, GH-3).
    pub detail: Option<Detail>,
    /// A pull request's changes as GitHub shows them, for the diff drawer
    /// (GH-3).
    pub pr_diff: Option<PrDiff>,
    /// `diff.fold` patterns (GIT-4).
    pub fold: Arc<Vec<FoldPattern>>,
    /// The latest short message to show the user (an action's result), with
    /// a unique id.
    pub flash: Option<(u64, String)>,
    /// Latest form or attachment submission. Its sequence advances on failure
    /// too, so the single pending draft can be retried even across skipped frames.
    pub submission: (u64, Option<ConversationId>),
    /// Text a background job made for the clipboard ("Copy stats",
    /// USE-2), with the id of the flash message saying so: the UI copies
    /// each once.
    pub copy: Option<(u64, Arc<str>)>,
    /// The user's latest save from the item dialog, of what a flow noted
    /// (PW-14) or of a file of what a Project workspace knows (PW-20): its
    /// sequence, advancing on each, and why it was not saved, when it was
    /// not.
    pub item_saved: (u64, Option<String>),
    /// The latest file of what a Project workspace knows the user opened,
    /// read whole (PW-20): its sequence, advancing on each, and the file.
    pub known_text: (u64, Option<Arc<KnownText>>),
    /// The last doctor report (sections) and when it was made.
    pub doctor: Option<(i64, Arc<Vec<leon_domain::DoctorSection>>)>,
    /// The doctor's checks are running.
    pub doctor_running: bool,
    /// Leon itself: its version and its update (DOCTOR-3).
    pub leon: Leon,
    /// Leon's shared MCP list (TOOLS-1).
    pub shared_tools: Arc<Vec<leon_domain::McpServer>>,
    /// Where that list is saved.
    pub shared_tools_path: std::path::PathBuf,
    /// The config file the Settings view writes (P9).
    pub settings_path: Option<std::path::PathBuf>,
    /// Why that list could not be read, if it could not.
    pub shared_tools_error: Option<String>,
    /// What each CLI that answered has as MCP servers and plugins, in
    /// `BackendKind::ALL` order, and when the last answer came.
    pub tools: Option<(i64, Arc<Vec<leon_domain::CliConnectors>>)>,
    /// The CLIs still being asked: their columns show that they are loading.
    pub tools_pending: Vec<leon_domain::BackendKind>,
    /// GitHub actions under way.
    pub acting: Arc<std::collections::HashSet<Acting>>,
    /// How much of each CLI's plan limits is used, as it last said, in
    /// `BackendKind::ALL` order; a CLI that said nothing yet is absent
    /// (DOCTOR-2).
    pub usage: Arc<Vec<leon_domain::PlanUsage>>,
    /// The editors installed, where files and worktrees open (GIT-7).
    pub editors: Arc<Vec<leon_domain::Editor>>,
    /// The repository of each project on its host, from its `origin`: an
    /// issue starts a flow in its repository's project (HOST-1).
    pub project_repos: Arc<HashMap<ProjectId, String>>,
    /// The Project workspaces, by project: the projects whose folder holds
    /// a shared file Leon reads (PW-1, PW-2).
    pub workspaces: Arc<HashMap<ProjectId, leon_domain::ProjectWorkspace>>,
    /// Which folder each member of a Project workspace is on this machine
    /// (PW-3); a member without one is not on this machine.
    pub bindings: Arc<Vec<leon_domain::Binding>>,
    /// The checkout holding each bound member's folder, by that folder, as
    /// git said when it was bound; none for a folder in no checkout or one
    /// without `origin` (HOST-2, HOST-4).
    pub checkouts: Arc<HashMap<PathBuf, Checkout>>,
    /// How many commits each member got since its profile was written, by
    /// Project workspace and member (PW-15): none without git, a profile,
    /// its date or the member's folder here.
    pub profile_ages: Arc<HashMap<(ProjectId, String), u32>>,
    /// Each Project workspace flow's members, in the shared file's order,
    /// with how far the flow went in them, once read (PW-12).
    pub touched: Arc<HashMap<leon_domain::FlowId, Vec<(String, crate::Touch)>>>,
    /// The figures of each flow of a project whose Project workspace's page
    /// asked for them, oldest first, as "Copy stats" reads them, or why
    /// they could not be read (USE-2, PW-15).
    pub numbers: Arc<HashMap<ProjectId, Result<Vec<leon_domain::FlowStats>, String>>>,
    /// What each Project workspace's conversations are given: the map's
    /// lines and what the budgets left out (PW-11, PW-15).
    pub budgets: Arc<HashMap<ProjectId, crate::Budget>>,
    /// Desktop notifications to show (NOTIF-1), oldest first. Each has a
    /// unique id so the UI shows it once.
    pub notifications: Arc<Vec<Notification>>,
}

/// A file of what a Project workspace knows, read whole, header included,
/// for the user to edit (PW-20).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KnownText {
    /// The Project workspace.
    pub workspace: ProjectId,
    /// The file, from its folder (`lessons/….md`).
    pub file: String,
    /// Its text, byte for byte; `None` when it could not be read (a flash
    /// says why).
    pub text: Option<String>,
}

/// The working tree holding a folder, and its repository address from its
/// `origin` (HOST-4).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Checkout {
    /// The working tree's root.
    pub root: PathBuf,
    /// Its `origin`'s repository address (`leon_domain::repo_address`).
    pub address: String,
}

impl ConversationView {
    /// Its status as shown: [`Subagents::shown`], needing the user while
    /// its agent's questions wait (CONV-25).
    pub fn shown_status(&self) -> Status {
        shown_status(self.status, &self.subagents, self.asked.len())
    }
}

/// A conversation's status as shown, from its own, its subagents' and how
/// many of its agent's questions wait.
pub(crate) fn shown_status(status: Status, subagents: &Subagents, asked: usize) -> Status {
    match subagents.shown(status) {
        Status::Idle if asked > 0 => Status::NeedsInput,
        shown => shown,
    }
}

impl Snapshot {
    /// A flow by id.
    pub fn flow(&self, id: FlowId) -> Option<&FlowView> {
        self.flows.iter().find(|c| c.flow.id == id)
    }

    /// A flow's conversations, in the order they started.
    pub fn conversations_of(&self, flow: &FlowView) -> Vec<&ConversationView> {
        flow.conversations
            .iter()
            .filter_map(|c| self.conversations.get(c))
            .collect()
    }

    /// A flow's pull requests, each once, the most active first: open, draft,
    /// merged, closed (CTX-1); within a state, its folders' in folder order (a
    /// worktree its agents left keeps its pull request here), then those
    /// linked to it (CTX-2).
    pub fn prs_of(&self, c: &FlowView) -> Vec<&PullRequest> {
        let mut prs: Vec<&PullRequest> = Vec::new();
        let linked = c.flow.links.iter().filter_map(|l| self.linked_prs.get(l));
        let folders = c.folders.iter().chain(&c.flow.folders);
        for pr in folders.filter_map(|f| self.prs.get(f)).chain(linked) {
            if !prs
                .iter()
                .any(|p| p.repo == pr.repo && p.number == pr.number)
            {
                prs.push(pr);
            }
        }
        prs.sort_by_key(|p| p.state);
        prs
    }

    /// A flow's folders whose branch has no request, with that branch's
    /// latest pipeline or checks (HOST-5), each folder once, in folder
    /// order.
    pub fn branch_checks_of(&self, c: &FlowView) -> Vec<(&PathBuf, &[leon_domain::Check])> {
        let mut found: Vec<(&PathBuf, &[leon_domain::Check])> = Vec::new();
        for folder in c.folders.iter().chain(&c.flow.folders) {
            if let Some((folder, checks)) = self.branch_checks.get_key_value(folder)
                && !found.iter().any(|(f, _)| *f == folder)
            {
                found.push((folder, checks));
            }
        }
        found
    }
}

/// A host CLI's login in the browser, started from Leon (I51).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Login {
    /// The host whose CLI logs in.
    pub host: leon_domain::Host,
    /// The server logged in to.
    pub server: String,
    /// The one-time code to give the page, once the CLI said it.
    pub code: Option<String>,
    /// The page to log in on, once the CLI said it: the UI opens it.
    pub page: Option<String>,
    /// Why it failed; `None` while it runs.
    pub failed: Option<String>,
}

/// A repository's clone (HOST-3).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Cloning {
    /// Running.
    Running,
    /// Failed, with why.
    Failed(String),
}

/// A GitHub action under way, from its click to its result (GH-5..8): its
/// button shows it working at once, the notice says how it went.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Acting {
    /// Asking Copilot to review a pull request.
    CopilotReview(GhRef),
    /// Approving a merge request (GL-2).
    Approve(GhRef),
    /// Marking a pull request a draft, or ready.
    Draft(GhRef),
    /// Posting a comment on a pull request or an issue.
    Comment(GhRef),
    /// Answering a review thread, by its id (resolving it after or not).
    Reply(String),
    /// Resolving a review thread, by its id.
    Resolve(String),
}

/// A flow with what the left pane shows about it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FlowView {
    /// The stored flow.
    pub flow: Flow,
    /// Status of its conversations combined (NAV-5).
    pub status: Status,
    /// Its conversations, the one the user started first.
    pub conversations: Vec<ConversationId>,
    /// The worktrees its agents work in now, in the order Leon saw them
    /// (CTX-2).
    pub folders: Vec<PathBuf>,
    /// The issues it is linked to, the one it was started for first
    /// (CTX-2).
    pub issues: Vec<GhRef>,
}

/// The subagents a CLI runs inside a conversation (CONV-13).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Subagents {
    /// Started so far.
    pub started: u32,
    /// Still running, in the background too once the answer has ended.
    pub running: u32,
    /// What each running one does, as the CLI last said: `Investigate
    /// text selection bugs: Read list layout_items`.
    pub doing: Vec<String>,
    /// The shell commands it runs in the background, what each is for, as
    /// the CLI says: `Wait for the CI to finish`.
    pub commands: Vec<String>,
}

impl Subagents {
    /// Whether something it started still runs: a subagent or a
    /// background command.
    pub fn busy(&self) -> bool {
        self.running > 0 || !self.commands.is_empty()
    }

    /// A conversation's status as shown: working while a subagent or a
    /// command it started still runs in the background, its own answer
    /// ended.
    pub fn shown(&self, status: Status) -> Status {
        if status == Status::Idle && self.busy() {
            Status::Running
        } else {
            status
        }
    }
}

/// An conversation with its live state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConversationView {
    /// The stored conversation.
    pub conversation: Conversation,
    /// Live status.
    pub status: Status,
    /// Subagents run by the CLI (CONV-13).
    pub subagents: Subagents,
    /// The agent's plan: its steps and where each stands (CONV-14).
    pub plan: Vec<leon_domain::PlanStep>,
    /// A question or permission request waiting for the user (CONV-9).
    pub question: Option<Question>,
    /// Replies the CLI suggests after its answer (CONV-10).
    pub suggestions: Vec<String>,
    /// The conversations that owe it an answer: working on its request, or
    /// with the request queued (FLOW-1, CONV-16).
    pub waiting_for: Vec<ConversationId>,
    /// Its name, the same for the user and the agents: "coder 2".
    pub name: String,
    /// The folder of its flow it works in (CTX-2), if known.
    pub folder: Option<PathBuf>,
    /// The user's messages waiting for the answer to end, each with its
    /// images (CONV-19).
    pub queued: Vec<(String, Vec<crate::ports::Image>)>,
    /// The questions its agent asked the user, waiting for answers
    /// (CONV-25).
    pub asked: Vec<leon_domain::AskedQuestion>,
}

/// A question from the CLI, shown as a card (CONV-9).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Question {
    /// Id to answer with.
    pub id: String,
    /// The question.
    pub title: String,
    /// A command or a path it is about.
    pub detail: String,
    /// Possible answers, first one recommended.
    pub options: Vec<String>,
    /// An answer the user types reaches the agent as it is; else the card
    /// is declined and the typed answer sent as the next message.
    pub typed: bool,
}

/// A transcript: saved entries plus the agent's message being written.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct TranscriptView {
    /// Entries, oldest first.
    pub entries: Arc<Vec<TimedEntry>>,
    /// The agent's message still streaming, if any.
    pub partial: Option<String>,
}

/// A desktop notification (NOTIF-1).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Notification {
    /// Unique id.
    pub id: u64,
    /// Flow it is about.
    pub flow: FlowId,
    /// First line.
    pub title: String,
    /// Second line.
    pub body: String,
}

/// Git state of a folder.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct GitView {
    /// Its repository on its host, from `origin` (CTX-2, HOST-1):
    /// `owner/name` on GitHub, `<host>/<path>` on GitLab.
    pub repo: Option<String>,
    /// Current branch (CONV-24).
    pub branch: Option<String>,
    /// The repository's own checkout, not a worktree of it: the right pane
    /// names it "main · <branch>" (CTX-2).
    pub main: bool,
    /// Branch the branch diff compares with.
    pub base: Option<String>,
    /// Uncommitted changes (GIT-1, GIT-2).
    pub changes: Arc<Vec<FileDiff>>,
    /// Everything the branch changed since its base (GIT-3).
    pub branch_diff: Arc<Vec<FileDiff>>,
    /// Why git could not be read (not a repository…).
    pub error: Option<String>,
}

/// A pull request's changes as GitHub's "Files changed" shows them (GH-3).
#[derive(Debug, Clone, PartialEq)]
pub struct PrDiff {
    /// The pull request.
    pub pr: GhRef,
    /// Its files; `None` while GitHub is read; why not, when it failed.
    pub files: Option<Result<Arc<Vec<FileDiff>>, String>>,
}

/// An issue's or a pull request's details, as read from GitHub.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Detail {
    /// Being read.
    Loading(GhRef),
    /// An issue, with its body and comments.
    Issue(Box<Issue>),
    /// A pull request, with its checks, reviewers and comments.
    PullRequest(Box<PullRequest>),
    /// Could not be read, and why.
    Failed(GhRef, String),
}

impl Detail {
    /// Which item it is about.
    pub fn item(&self) -> GhRef {
        match self {
            Self::Loading(item) | Self::Failed(item, _) => item.clone(),
            Self::Issue(issue) => GhRef::issue(&issue.repo, issue.number),
            Self::PullRequest(pr) => pr.item(),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::sync::Arc;

    use leon_domain::{Flow, FlowId, PrState, ProjectId, PullRequest, Status};

    use super::{FlowView, Snapshot, Subagents};

    fn pr(number: u64, state: PrState) -> PullRequest {
        PullRequest {
            repo: "acme/api".into(),
            number,
            title: String::new(),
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

    /// A flow's pull requests come the most active first: open, draft,
    /// merged, closed (CTX-1).
    #[test]
    fn open_pull_requests_come_first() {
        let folders: Vec<PathBuf> = ["/a", "/b", "/c", "/d"].map(PathBuf::from).into();
        let states = [
            PrState::Merged,
            PrState::Closed,
            PrState::Draft,
            PrState::Open,
        ];
        let snapshot = Snapshot {
            prs: Arc::new(
                folders
                    .iter()
                    .zip(states)
                    .enumerate()
                    .map(|(n, (f, state))| (f.clone(), pr(n as u64 + 1, state)))
                    .collect(),
            ),
            ..Snapshot::default()
        };
        let view = FlowView {
            flow: Flow {
                id: FlowId(1),
                project: ProjectId(1),
                title: String::new(),
                pinned: false,
                archived: None,
                unread: false,
                updated_at: 0,
                folders: folders.clone(),
                links: vec![],
                after: Vec::new(),
                todo_position: 0,
                map: false,
            },
            status: Status::Idle,
            conversations: vec![],
            folders,
            issues: vec![],
        };
        let order: Vec<PrState> = snapshot.prs_of(&view).iter().map(|p| p.state).collect();
        assert_eq!(
            order,
            [
                PrState::Open,
                PrState::Draft,
                PrState::Merged,
                PrState::Closed
            ]
        );
    }

    /// Its answer ended, a subagent or a shell command it started still
    /// works in the background: the conversation shows as working (CONV-13),
    /// and its CLI is not stopped as idle (`Subagents::busy`).
    #[test]
    fn a_background_subagent_keeps_it_working() {
        let busy = Subagents {
            started: 1,
            running: 1,
            doing: vec!["review: Read a.rs".into()],
            commands: Vec::new(),
        };
        let command = Subagents {
            commands: vec!["Wait for the CI".into()],
            ..Subagents::default()
        };
        let none = Subagents::default();
        let cases = [
            (&busy, Status::Idle, Status::Running),
            (&command, Status::Idle, Status::Running),
            (&busy, Status::NeedsInput, Status::NeedsInput),
            (&busy, Status::Error, Status::Error),
            (&none, Status::Idle, Status::Idle),
            (&none, Status::Running, Status::Running),
        ];
        for (subagents, status, shown) in cases {
            assert_eq!(subagents.shown(status), shown, "{status:?}");
        }
    }
}

/// Leon itself: the version running and where its update stands (DOCTOR-3).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Leon {
    /// The version running.
    pub version: String,
    /// It can put a newer release in its own place: on macOS, from its
    /// app bundle.
    pub can_update: bool,
    /// Where its update stands; `Restarting`: the UI quits.
    pub update: leon_domain::Update,
}
