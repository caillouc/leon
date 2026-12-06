//! The core's mutable state and how it becomes a [`Snapshot`].

use std::collections::{BTreeMap, HashMap, VecDeque};
use std::path::PathBuf;
use std::sync::Arc;

use leon_domain::{
    BackendKind, Conversation, ConversationId, Flow, FlowId, GhRef, Project, ProjectId, Settings,
    Status, TimedEntry,
};

use crate::ports::{AgentDefinition, BackendOptions};
pub(crate) use crate::ports::{Sent, Waiting};
use crate::snapshot::{
    ConversationView, FlowView, Notification, Question, Snapshot, TranscriptView,
};

/// Live state of one conversation.
#[derive(Debug)]
pub(crate) struct ConversationState {
    pub conversation: Conversation,
    pub status: Status,
    pub subagents: crate::Subagents,
    /// The agent's plan (CONV-14); kept while Leon runs.
    pub plan: Vec<leon_domain::PlanStep>,
    /// Questions waiting for the user, oldest first: a CLI can ask several
    /// at once (tools run side by side); the first is shown (CONV-9).
    pub questions: Vec<Question>,
    /// Replies the CLI suggests after its answer (CONV-10).
    pub suggestions: Vec<String>,
    /// `None` until the transcript is loaded from the store.
    pub transcript: Option<TranscriptView>,
    /// Tool calls without a result yet: id → index in the transcript.
    pub pending_tools: HashMap<String, usize>,
    /// The next message must carry the flow so far (backend changed,
    /// CONV-5).
    pub carry_context: bool,
    /// The conversation whose request this conversation is answering (P15); its
    /// answer goes there instead of to the user.
    pub reply_to: Option<ConversationId>,
    /// Messages from other conversations waiting for this one to finish its turn.
    pub inbox: VecDeque<Waiting>,
    /// The user's messages written while it answered, each with its
    /// images: sent as one when the answer ends, before the inbox (CONV-19).
    pub queued: Vec<(String, Vec<PathBuf>)>,
    /// The questions its agent asked the user with `ask_questions`, waiting for
    /// answers, saved at each change (CONV-23).
    pub asked: Vec<leon_domain::AskedQuestion>,
    /// Its settings changed in a turn: its CLI restarts when the turn ends,
    /// so the next message runs on them.
    pub restart: bool,
}

impl ConversationState {
    pub(crate) fn new(conversation: Conversation) -> Self {
        // Its last turn failed: its error shows until the next message.
        let status = if conversation.failed {
            Status::Error
        } else {
            Status::Idle
        };
        Self {
            conversation,
            status,
            subagents: crate::Subagents::default(),
            plan: Vec::new(),
            questions: Vec::new(),
            suggestions: Vec::new(),
            transcript: None,
            pending_tools: HashMap::new(),
            carry_context: false,
            reply_to: None,
            inbox: VecDeque::new(),
            queued: Vec::new(),
            asked: Vec::new(),
            restart: false,
        }
    }

    /// Appends an entry to the loaded transcript; returns its index.
    pub(crate) fn push(&mut self, entry: TimedEntry) -> usize {
        let transcript = self.transcript.get_or_insert_with(TranscriptView::default);
        let entries = Arc::make_mut(&mut transcript.entries);
        entries.push(entry);
        entries.len() - 1
    }
}

#[derive(Debug, Default)]
pub(crate) struct State {
    pub loaded: bool,
    pub settings: Settings,
    pub projects: Arc<Vec<Project>>,
    pub flows: Vec<Flow>,
    pub conversations: BTreeMap<ConversationId, ConversationState>,
    pub agents: Arc<HashMap<ProjectId, Vec<AgentDefinition>>>,
    pub commands: Arc<HashMap<ProjectId, Vec<crate::ports::SlashCommand>>>,
    /// The user's source folders (EXT-2), given to every conversation.
    pub sources: Arc<Vec<crate::ports::Source>>,
    /// The user-level folders of agents and skills (SETTINGS-1).
    pub folders: Arc<Vec<crate::ports::AgentFolder>>,
    /// The GitHub lists' folded groups (GH-2, GH-3).
    pub folded_groups: Arc<std::collections::HashSet<String>>,
    /// The game's best streak of flags (GAME-1).
    pub game_best: u32,
    /// The folder repositories were last cloned into (HOST-3).
    pub clone_parent: Option<std::path::PathBuf>,
    /// Every flow's to-dos (TODO-1).
    pub todos: Arc<Vec<leon_domain::Todo>>,
    /// What every flow noted, in the order noted (PW-14).
    pub noted: Arc<Vec<leon_domain::Noted>>,
    /// The files marked reviewed in a diff (GIT-8).
    pub reviewed: Arc<Vec<leon_domain::Reviewed>>,
    pub options: Arc<HashMap<BackendKind, BackendOptions>>,
    pub notifications: Arc<Vec<Notification>>,
    pub next_notification: u64,
    pub git: crate::repo::GitMap,
    /// The pull request of each folder's branch (NAV-6, CTX-2).
    pub prs: Arc<HashMap<PathBuf, leon_domain::PullRequest>>,
    /// The latest checks of each folder's branch without a request (HOST-5).
    pub branch_checks: Arc<HashMap<PathBuf, Vec<leon_domain::Check>>>,
    /// The issues and pull requests linked to flows, as GitHub last gave
    /// them (CTX-2).
    pub linked_issues: Arc<HashMap<GhRef, leon_domain::Issue>>,
    pub linked_prs: Arc<HashMap<GhRef, leon_domain::PullRequest>>,
    pub my_issues: Arc<Vec<leon_domain::Issue>>,
    pub my_prs: Arc<Vec<leon_domain::PullRequest>>,
    pub github_error: Option<String>,
    /// The repositories the user is a member of, `None` until read
    /// (HOST-2), and why a host in use could not give its own.
    pub repositories: Option<Arc<Vec<leon_domain::Repository>>>,
    pub repositories_error: Option<String>,
    /// The GitLab hosts `glab` is logged in to (HOST-1).
    pub gitlab_hosts: Arc<Vec<String>>,
    /// The merge requests the user approved from Leon (GL-2).
    pub approved: Arc<std::collections::HashSet<GhRef>>,
    /// The repositories being cloned, or whose clone failed (HOST-3).
    pub cloning: Arc<HashMap<String, crate::snapshot::Cloning>>,
    /// Each host CLI's logins (HOST-1) and the login running (I51).
    pub accounts: Arc<Vec<(leon_domain::Host, leon_domain::Logins)>>,
    pub login: Option<crate::snapshot::Login>,
    /// The issue or pull request whose details are shown.
    pub detail: Option<crate::Detail>,
    pub pr_diff: Option<crate::PrDiff>,
    pub fold: Arc<Vec<leon_domain::FoldPattern>>,
    pub flash: Option<(u64, String)>,
    /// Text for the clipboard, with its flash message's id (USE-2).
    pub copy: Option<(u64, Arc<str>)>,
    pub submission: (u64, Option<ConversationId>),
    /// The user's latest edit of what a flow noted: its sequence, and why
    /// it was not saved (PW-14).
    pub noted_edit: (u64, Option<String>),
    /// The last doctor report and when it was made.
    pub doctor: Option<(i64, Arc<Vec<leon_domain::DoctorSection>>)>,
    pub doctor_running: bool,
    /// Leon's version and its update (DOCTOR-3).
    pub leon: crate::snapshot::Leon,
    /// Leon's shared MCP list (I14), and why it could not be read.
    pub shared: Arc<Vec<leon_domain::McpServer>>,
    pub shared_path: std::path::PathBuf,
    /// The config file Settings writes.
    pub settings_path: Option<std::path::PathBuf>,
    pub shared_error: Option<String>,
    /// What each CLI has as MCP servers and plugins, and when it was read.
    pub tools: Option<(i64, Arc<Vec<leon_domain::CliConnectors>>)>,
    /// The CLIs still being asked for their connectors.
    pub tools_pending: Vec<leon_domain::BackendKind>,
    /// GitHub actions under way (GH-5..8).
    pub acting: Arc<std::collections::HashSet<crate::snapshot::Acting>>,
    /// How much of each CLI's plan limits is used, as it last said (DOCTOR-2).
    pub usage: Arc<Vec<leon_domain::PlanUsage>>,
    /// The editors installed (GIT-7).
    pub editors: Arc<Vec<leon_domain::Editor>>,
    /// Each project's repository on its host, from its `origin` (HOST-1).
    pub project_repos: Arc<HashMap<ProjectId, String>>,
    /// Each project's repository address, from the same reading of its
    /// `origin` (HOST-4).
    pub addresses: HashMap<ProjectId, String>,
    /// The Project workspaces, by project (PW-1).
    pub workspaces: Arc<HashMap<ProjectId, leon_domain::ProjectWorkspace>>,
    /// Which folder each member is on this machine (PW-3).
    pub bindings: Arc<Vec<leon_domain::Binding>>,
    /// How many commits each member got since its profile was written, by
    /// Project workspace and member (PW-15).
    pub profile_ages: Arc<HashMap<(ProjectId, String), u32>>,
    /// The last reading of the profiles' ages asked: an older one landing
    /// after it is dropped.
    pub ages_asked: u64,
    /// What the last reading of the profiles' ages was for: read again only
    /// when a profile's date or a member's folder changed.
    pub ages_for: Vec<((ProjectId, String), std::path::PathBuf, leon_domain::Day)>,
    /// The last reading of each project's shared file asked: an older one
    /// landing after it is dropped.
    pub workspaces_asked: HashMap<ProjectId, u64>,
    /// What each Project workspace's conversations are given, counted once
    /// per reading for its page (PW-11, PW-15).
    pub budgets: Arc<HashMap<ProjectId, crate::Budget>>,
    /// Each Project workspace flow's "Projects touched", once read (PW-12).
    pub touched: Arc<HashMap<FlowId, Vec<(String, crate::Touch)>>>,
    /// The last reading of each flow's "Projects touched" asked: an older
    /// one landing after it is dropped.
    pub touched_asked: HashMap<FlowId, u64>,
    /// The figures of each flow of a project whose Project workspace's page
    /// asked for them, oldest first, or why they could not be read (PW-15).
    pub numbers: Arc<HashMap<ProjectId, Result<Vec<leon_domain::FlowStats>, String>>>,
}

impl State {
    /// A conversation's name, the same for the user and the agents: its
    /// agent (else its CLI), numbered in start order when its flow has
    /// several of that agent: "coder 2".
    pub(crate) fn conversation_name(&self, id: ConversationId) -> String {
        let Some(s) = self.conversations.get(&id) else {
            return format!("conversation {}", id.0);
        };
        let label = |c: &ConversationState| {
            c.conversation
                .settings
                .agent
                .clone()
                .unwrap_or_else(|| c.conversation.settings.backend.display_name().to_owned())
        };
        let name = label(s);
        let same: Vec<ConversationId> = self
            .conversations
            .values()
            .filter(|o| o.conversation.flow == s.conversation.flow && label(o) == name)
            .map(|o| o.conversation.id)
            .collect();
        match same.iter().position(|o| *o == id) {
            Some(ix) if same.len() > 1 => format!("{name} {}", ix + 1),
            _ => name,
        }
    }

    /// The conversation of flow `flow` that `to` names: its name as the user
    /// sees it ("coder 2", any case), its id, or "conversation <id>".
    pub(crate) fn find_conversation(&self, flow: FlowId, to: &str) -> Option<ConversationId> {
        let to = to.trim();
        let id = to
            .strip_prefix("conversation ")
            .unwrap_or(to)
            .trim()
            .parse::<i64>()
            .ok()
            .map(ConversationId);
        self.conversations_of(flow)
            .into_iter()
            .find(|c| Some(*c) == id || self.conversation_name(*c).eq_ignore_ascii_case(to))
    }

    /// A flow's worktrees: the folders its agents worked in, and before
    /// any, the folder it started in unless that is a repository's own
    /// checkout, which shows only once an agent works there (CTX-2).
    fn worktrees(&self, flow: FlowId) -> Vec<PathBuf> {
        let joined = self.flows.iter().find(|c| c.id == flow).map(|c| &c.folders);
        self.folders_of(flow)
            .into_iter()
            .filter(|f| {
                joined.is_some_and(|j| j.contains(f)) || self.git.get(f).is_some_and(|g| !g.main)
            })
            .collect()
    }

    /// The folders of a flow the user sees: its worktrees one of its agents
    /// works in now, in the order Leon saw them (CTX-2).
    fn shown_folders(&self, flow: FlowId) -> Vec<PathBuf> {
        let busy: Vec<PathBuf> = self
            .conversations
            .values()
            .filter(|s| s.conversation.flow == flow)
            .filter_map(|s| self.folder_of(s))
            .collect();
        self.worktrees(flow)
            .into_iter()
            .filter(|f| busy.contains(f))
            .collect()
    }

    /// The worktree of its flow a conversation works in: the one it last
    /// worked in, else the one holding its working directory.
    fn folder_of(&self, s: &ConversationState) -> Option<PathBuf> {
        let folders = self.worktrees(s.conversation.flow);
        s.conversation
            .folder
            .clone()
            .filter(|f| folders.contains(f))
            .or_else(|| {
                folders
                    .into_iter()
                    .filter(|f| s.conversation.working_dir.starts_with(f))
                    .max_by_key(|f| f.as_os_str().len())
            })
    }

    /// Every conversation of a flow, by name and id: "planner (1), coder 1 (2)".
    pub(crate) fn roll_call(&self, flow: FlowId) -> String {
        self.conversations_of(flow)
            .into_iter()
            .map(|c| format!("{} ({})", self.conversation_name(c), c.0))
            .collect::<Vec<_>>()
            .join(", ")
    }

    /// The conversations that owe conversation `id` an answer: working on
    /// its request, or with the request queued until they finish (FLOW-1).
    /// One the user stopped owes nothing until the user writes to it.
    pub(crate) fn waiting_for(&self, id: ConversationId) -> Vec<ConversationId> {
        self.conversations
            .values()
            .filter(|s| {
                s.reply_to == Some(id)
                    || (!s.conversation.stopped
                        && s.inbox
                            .iter()
                            .any(|w| w.from == id && w.sent == Sent::Request))
            })
            .map(|s| s.conversation.id)
            .collect()
    }

    pub(crate) fn flow_mut(&mut self, id: FlowId) -> Option<&mut Flow> {
        self.flows.iter_mut().find(|c| c.id == id)
    }

    pub(crate) fn project(&self, id: ProjectId) -> Option<&Project> {
        self.projects.iter().find(|p| p.id == id)
    }

    /// The folders a flow works in (CTX-2): those its agents
    /// worked in, else the folder of the conversation the user started.
    pub(crate) fn folders_of(&self, id: FlowId) -> Vec<PathBuf> {
        match self.flows.iter().find(|c| c.id == id) {
            Some(c) if !c.folders.is_empty() => c.folders.clone(),
            Some(_) => self
                .conversations
                .values()
                .find(|s| s.conversation.flow == id && s.conversation.started_by.is_none())
                .map_or_default(|s| vec![s.conversation.working_dir.clone()]),
            None => Vec::new(),
        }
    }

    /// The issues a flow is linked to (CTX-2): the one it was
    /// started for, then those its folders' pull requests close.
    fn issues_of(&self, c: &Flow, folders: &[PathBuf]) -> Vec<GhRef> {
        let mut issues: Vec<GhRef> = c
            .links
            .iter()
            .filter(|l| l.kind == leon_domain::GhKind::Issue)
            .cloned()
            .collect();
        let closed = folders
            .iter()
            .filter_map(|f| self.prs.get(f))
            .flat_map(|pr| &pr.closes);
        for issue in closed {
            if !issues.contains(issue) {
                issues.push(issue.clone());
            }
        }
        issues
    }

    pub(crate) fn conversations_of(&self, flow: FlowId) -> Vec<ConversationId> {
        self.conversations
            .values()
            .filter(|s| s.conversation.flow == flow)
            .map(|s| s.conversation.id)
            .collect()
    }

    pub(crate) fn notify(&mut self, flow: FlowId, title: String, body: String) {
        self.next_notification += 1;
        let list = Arc::make_mut(&mut self.notifications);
        list.push(Notification {
            id: self.next_notification,
            flow,
            title,
            body,
        });
        if list.len() > 20 {
            list.remove(0);
        }
    }

    fn flow_views(&self) -> Vec<FlowView> {
        let mut flows: Vec<FlowView> = self
            .flows
            .iter()
            .map(|c| {
                let conversations = self.conversations_of(c.id);
                let status = Status::of_flow(
                    conversations
                        .iter()
                        .filter_map(|id| self.conversations.get(id))
                        // Working while a subagent runs in the background;
                        // needing the user while its questions wait.
                        .map(|s| {
                            crate::snapshot::shown_status(s.status, &s.subagents, s.asked.len())
                        }),
                );
                FlowView {
                    flow: c.clone(),
                    status,
                    conversations,
                    issues: self.issues_of(c, &self.worktrees(c.id)),
                    folders: self.shown_folders(c.id),
                }
            })
            .collect();
        flows.sort_by_key(|c| std::cmp::Reverse(c.flow.updated_at));
        flows
    }

    pub(crate) fn snapshot(&self) -> Snapshot {
        let conversations = self.conversation_views();
        let transcripts = self
            .conversations
            .values()
            .filter_map(|s| {
                s.transcript
                    .as_ref()
                    .map(|t| (s.conversation.id, Arc::new(t.clone())))
            })
            .collect();
        Snapshot {
            loaded: self.loaded,
            settings: self.settings.clone(),
            projects: Arc::clone(&self.projects),
            flows: Arc::new(self.flow_views()),
            conversations: Arc::new(conversations),
            transcripts,
            agents: Arc::clone(&self.agents),
            commands: Arc::clone(&self.commands),
            folders: Arc::clone(&self.folders),
            folded_groups: Arc::clone(&self.folded_groups),
            game_best: self.game_best,
            clone_parent: self.clone_parent.clone(),
            todos: Arc::clone(&self.todos),
            noted: Arc::clone(&self.noted),
            reviewed: Arc::clone(&self.reviewed),
            options: Arc::clone(&self.options),
            notifications: Arc::clone(&self.notifications),
            git: Arc::clone(&self.git),
            prs: Arc::clone(&self.prs),
            branch_checks: Arc::clone(&self.branch_checks),
            linked_issues: Arc::clone(&self.linked_issues),
            linked_prs: Arc::clone(&self.linked_prs),
            my_issues: Arc::clone(&self.my_issues),
            my_prs: Arc::clone(&self.my_prs),
            github_error: self.github_error.clone(),
            repositories: self.repositories.clone(),
            repositories_error: self.repositories_error.clone(),
            gitlab_hosts: Arc::clone(&self.gitlab_hosts),
            approved: Arc::clone(&self.approved),
            cloning: Arc::clone(&self.cloning),
            accounts: Arc::clone(&self.accounts),
            login: self.login.clone(),
            detail: self.detail.clone(),
            pr_diff: self.pr_diff.clone(),
            fold: Arc::clone(&self.fold),
            flash: self.flash.clone(),
            copy: self.copy.clone(),
            submission: self.submission,
            noted_edit: self.noted_edit.clone(),
            doctor: self.doctor.clone(),
            doctor_running: self.doctor_running,
            leon: self.leon.clone(),
            shared_tools: Arc::clone(&self.shared),
            shared_tools_path: self.shared_path.clone(),
            settings_path: self.settings_path.clone(),
            shared_tools_error: self.shared_error.clone(),
            tools: self.tools.clone(),
            tools_pending: self.tools_pending.clone(),
            acting: Arc::clone(&self.acting),
            usage: Arc::clone(&self.usage),
            editors: Arc::clone(&self.editors),
            project_repos: Arc::clone(&self.project_repos),
            workspaces: Arc::clone(&self.workspaces),
            bindings: Arc::clone(&self.bindings),
            profile_ages: Arc::clone(&self.profile_ages),
            touched: Arc::clone(&self.touched),
            numbers: Arc::clone(&self.numbers),
            budgets: Arc::clone(&self.budgets),
        }
    }

    /// Each conversation as the UI shows it.
    fn conversation_views(&self) -> HashMap<ConversationId, ConversationView> {
        self.conversations
            .values()
            .map(|s| {
                let view = ConversationView {
                    conversation: s.conversation.clone(),
                    status: s.status,
                    subagents: s.subagents.clone(),
                    plan: s.plan.clone(),
                    question: s.questions.first().cloned(),
                    suggestions: s.suggestions.clone(),
                    waiting_for: self.waiting_for(s.conversation.id),
                    name: self.conversation_name(s.conversation.id),
                    folder: self.folder_of(s),
                    queued: s
                        .queued
                        .iter()
                        .map(|(text, files)| {
                            (
                                text.clone(),
                                files
                                    .iter()
                                    .cloned()
                                    .map(crate::ports::Image::File)
                                    .collect(),
                            )
                        })
                        .collect(),
                    asked: s.asked.clone(),
                };
                (s.conversation.id, view)
            })
            .collect()
    }
}

/// A title from the first message (NAV-9): its first line, cut at a word
/// boundary around 60 characters.
pub(crate) fn title_from(text: &str) -> String {
    let line = text
        .lines()
        .find(|l| !l.trim().is_empty())
        .unwrap_or("New flow")
        .trim();
    if line.chars().count() <= 60 {
        return line.to_owned();
    }
    let cut: String = line.chars().take(60).collect();
    let cut = cut.rsplit_once(' ').map_or(cut.as_str(), |(head, _)| head);
    format!("{}…", cut.trim_end())
}

#[cfg(test)]
mod tests {
    use super::title_from;

    #[test]
    fn titles_come_from_the_first_line() {
        assert_eq!(
            title_from("\n  Fix the login bug\nmore"),
            "Fix the login bug"
        );
        assert_eq!(title_from(""), "New flow");
        let long = "Implement the export of every invoice as CSV with the filters the user applied in the table";
        assert_eq!(
            title_from(long),
            "Implement the export of every invoice as CSV with the…"
        );
    }
}
