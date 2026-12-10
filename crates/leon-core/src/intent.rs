//! What the UI asks the core to do.

use std::path::PathBuf;

use leon_domain::{ConversationId, ConversationSettings, FlowId, ProjectId};

/// A request from the UI. The core applies it and publishes a new snapshot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Intent {
    /// Register a folder as a project.
    AddProject(PathBuf),
    /// Create a Project workspace in a folder, picked or created, and
    /// register it as a project (PW-4).
    CreateWorkspace(PathBuf),
    /// Change the members of a Project workspace, or their folders here.
    Member(ProjectId, MemberChange),
    /// Start a Project workspace's baseline: a flow in its folder (PW-7,
    /// PW-8).
    Baseline(ProjectId, crate::Baseline),
    /// Remove a project from Leon with its flows; the folder stays.
    RemoveProject(ProjectId),
    /// Put the stats of every flow of a project on the clipboard (USE-2).
    CopyStats(ProjectId),
    /// Read the figures of every flow of a project (USE-2), month by month
    /// on its Project workspace's page, and how far each went in its
    /// members (PW-12, PW-15).
    ReadNumbers(ProjectId),
    /// Fold (`true`) or unfold a group — a GitHub list's group, Info's Now
    /// or Where — kept across restarts.
    FoldGroup(String, bool),
    /// The game's streak of flags reached this many (GAME-1): kept as the
    /// best when past it, across restarts.
    GameBest(u32),
    /// The flow shown in the main pane (`None`: none): loads its
    /// transcripts and git state.
    View(Option<FlowId>),
    /// The conversation whose messages are on screen — its tab, not the
    /// flow's Flow tab (`None`: none). Marks its answer read, and its
    /// flow once no other conversation's answer waits; an answer that
    /// arrives while it is read stays read (NAV-4, FLOW-4).
    Read(Option<ConversationId>),
    /// Leon's window became active (`true`) or went behind another app: an
    /// answer counts as seen only in the active window (NAV-4, NOTIF-1).
    WindowActive(bool),
    /// Start a flow with an agent and send the first message (CONV-2).
    NewFlow {
        /// Project it belongs to.
        project: ProjectId,
        /// Backend, agent, model, effort, permission.
        settings: ConversationSettings,
        /// First message.
        text: String,
        /// Images put in it, in order (CONV-18).
        images: Vec<crate::ports::Image>,
        /// The issue it is started for (GH-2), if any.
        issue: Option<leon_domain::GhRef>,
    },
    /// Start another conversation in an existing flow, as the user, and
    /// send its first message (FLOW-7).
    NewConversation {
        /// The flow.
        flow: FlowId,
        /// Backend, agent, model, effort, permission.
        settings: ConversationSettings,
        /// Where its CLI runs: one of the flow's folders.
        working_dir: std::path::PathBuf,
        /// First message.
        text: String,
        /// Images put in it, in order (CONV-18).
        images: Vec<crate::ports::Image>,
    },
    /// Send a message to an conversation (CONV-1).
    Send {
        /// Target conversation.
        conversation: ConversationId,
        /// Message text.
        text: String,
        /// Images put in it, in order (CONV-18).
        images: Vec<crate::ports::Image>,
    },
    /// Go back to before a message of the user and send `text` instead
    /// (CONV-7, CONV-8): later entries are dropped, the CLI starts a new
    /// conversation carrying the flow up to that point.
    Rewind {
        /// The conversation.
        conversation: ConversationId,
        /// Index of the user's message in the transcript.
        entry: usize,
        /// What to send instead.
        text: String,
        /// Images put in it, in order (CONV-18).
        images: Vec<crate::ports::Image>,
    },
    /// Open a worktree in the user's editor, and a file of it when given
    /// (GIT-7).
    OpenInEditor {
        /// The worktree.
        folder: std::path::PathBuf,
        /// A file in it, by its full path.
        file: Option<std::path::PathBuf>,
    },
    /// Drop one of the messages waiting for the answer to end, by its
    /// place (CONV-19).
    Unqueue(ConversationId, usize),
    /// A queued message the user edited goes back to its place `at` among
    /// those waiting; sent at once if the answer ended meanwhile (CONV-19).
    Requeue {
        /// Where it goes.
        conversation: ConversationId,
        /// Its place among the waiting messages.
        at: usize,
        /// The edited text.
        text: String,
        /// Its images.
        images: Vec<crate::ports::Image>,
    },
    /// Stop the running answer (CONV-6).
    Stop(ConversationId),
    /// Answer a question card (CONV-9).
    Answer {
        /// Conversation that asked.
        conversation: ConversationId,
        /// Question id.
        question: String,
        /// Chosen option or free text.
        answer: String,
    },
    /// Send the answers given on the answer sheet as one message; the
    /// questions answered leave it (CONV-25).
    AnswerQuestions {
        /// Conversation whose agent asked.
        conversation: ConversationId,
        /// The answers given.
        answers: Vec<leon_domain::QuestionAnswer>,
    },
    /// Close the answer sheet: its questions no longer wait (CONV-25).
    SkipQuestions(ConversationId),
    /// Change backend, model, effort or permission (CONV-5).
    ChangeSettings {
        /// Conversation to change.
        conversation: ConversationId,
        /// New settings.
        settings: ConversationSettings,
    },
    /// Fold or unfold a project's flows in the left pane (NAV-2).
    CollapseProject(ProjectId, bool),
    /// Put the projects in this order, the user's, kept across restarts
    /// (NAV-2).
    OrderProjects(Vec<ProjectId>),
    /// Put the To do page's flow groups in this order, the user's, kept
    /// across restarts (TODO-3).
    OrderTodoFlows(Vec<FlowId>),
    /// Add a to-do to a flow, the user's (TODO-1).
    AddTodo {
        /// Its flow.
        flow: FlowId,
        /// What it waits for; may be empty.
        when: String,
        /// What to do then.
        what: String,
    },
    /// Mark a to-do done, or open again (TODO-1).
    SetTodoDone(leon_domain::TodoId, bool),
    /// Remove a to-do for good (TODO-1).
    RemoveTodo(leon_domain::TodoId),
    /// Put a to-do back as it was before the user ticked or removed it: an
    /// undo (TODO-1).
    RestoreTodo(leon_domain::Todo),
    /// Undo what a flow noted: its file or line is removed (PW-14).
    UndoNoted(leon_domain::NotedId),
    /// Save the user's text in place of what a flow noted (PW-14).
    EditNoted(leon_domain::NotedId, String),
    /// Read a file of what a Project workspace knows whole, for the item
    /// dialog (PW-20).
    OpenKnown(ProjectId, String),
    /// Save `text` whole in a file of what a Project workspace knows, only
    /// while it is still `opened` and Leon can read `text` (PW-20).
    SaveKnown {
        /// The Project workspace.
        workspace: ProjectId,
        /// The file, from its folder.
        file: String,
        /// Its text when the user opened it.
        opened: String,
        /// The user's text.
        text: String,
    },
    /// Retire an item of a Project workspace, as listed: its status
    /// becomes `retired` (PW-20).
    RetireKnown(ProjectId, leon_domain::Item),
    /// Delete a file of what a Project workspace knows, as listed: its
    /// item, or the file Leon cannot read (PW-20).
    DeleteKnown(
        ProjectId,
        Result<leon_domain::Item, leon_domain::Unreadable>,
    ),
    /// Mark a file of a diff reviewed, or take its mark away (GIT-8).
    SetReviewed(leon_domain::Reviewed, bool),
    /// Change a to-do's when and what (TODO-1).
    EditTodo {
        /// The to-do.
        id: leon_domain::TodoId,
        /// What it waits for; may be empty.
        when: String,
        /// What to do then; not empty.
        what: String,
    },
    /// Rename a flow (NAV-8).
    Rename(FlowId, String),
    /// Pin or unpin (NAV-3).
    Pin(FlowId, bool),
    /// Archive or unarchive (NAV-8).
    Archive(FlowId, bool),
    /// Mark as unread (NAV-4).
    MarkUnread(FlowId),
    /// Mark one conversation as unread, and so its flow (NAV-4).
    MarkConversationUnread(ConversationId),
    /// Close a conversation's tab; it stays in its flow, and its tab comes
    /// back when it is read again (FLOW-3).
    CloseTab(ConversationId),
    /// Delete a flow (NAV-8).
    Delete(FlowId),
    /// Re-read a flow's git state now, its bases fetched if they were not in
    /// the last five minutes (I22).
    RefreshGit(FlowId),
    /// Re-read my issues and pull requests (GH-2, GH-3).
    RefreshGitHub,
    /// Read again the repositories the user is a member of (HOST-2).
    RefreshRepositories,
    /// Log a host's CLI in to `server` with its own login in the browser
    /// (I51), in place of one running.
    LogIn {
        /// The host whose CLI logs in.
        host: leon_domain::Host,
        /// As the user typed it.
        server: String,
    },
    /// End the login running, or forget the one that failed.
    CancelLogIn,
    /// Read again who each host's CLI is logged in as (I51): a login made
    /// in a terminal shows by itself.
    ReadAccounts,
    /// Add these repositories (as Leon writes them) as projects, each
    /// cloned first into `parent` when it is not there yet (HOST-2,
    /// HOST-3).
    AddRepositories {
        /// The repositories picked.
        repos: Vec<String>,
        /// The folder to clone into.
        parent: std::path::PathBuf,
    },
    /// Run the doctor's checks again, and look for a newer Leon (DOCTOR-3).
    RunDoctor,
    /// Download, check and put in place the newer Leon found (DOCTOR-3).
    InstallUpdate,
    /// Install, update or manage a coding CLI (DOCTOR-4).
    CliAction(leon_domain::BackendKind, leon_domain::CliAction),
    /// Quit and start the Leon just installed (DOCTOR-3).
    RestartLeon,
    /// Ask each CLI for its own MCP servers and plugins (TOOLS-1).
    RefreshTools,
    /// Add a server to Leon's shared MCP list, or replace one (TOOLS-1).
    AddTool(leon_domain::McpServer),
    /// Remove a server from Leon's shared MCP list (TOOLS-1).
    RemoveTool(String),
    /// Save the user's settings to the config file and use them (SETTINGS-1).
    SaveSettings(leon_domain::Settings),
    /// Ask Copilot to review a pull request (GH-5).
    RequestCopilotReview(leon_domain::GhRef),
    /// Approve a merge request (GL-2).
    Approve(leon_domain::GhRef),
    /// Comment on a pull request or an issue (GH-6).
    Comment(leon_domain::GhRef, String),
    /// Mark a pull request as a draft (`true`) or ready for review (GH-7).
    SetDraft(leon_domain::GhRef, bool),
    /// Answer a review thread of a pull request, and resolve it after when
    /// `resolve` (GH-8).
    ReplyToThread {
        /// The pull request.
        pr: leon_domain::GhRef,
        /// The thread's node id.
        thread: String,
        /// The answer.
        body: String,
        /// Resolve the thread once answered.
        resolve: bool,
    },
    /// Resolve a review thread of a pull request as fixed: answer "Fixed",
    /// then resolve it (GH-8).
    ResolveThread {
        /// The pull request.
        pr: leon_domain::GhRef,
        /// The thread's node id.
        thread: String,
    },
    /// Show an issue's or a pull request's details (`None`: close them);
    /// they are read from GitHub in the background.
    ShowDetail(Option<leon_domain::GhRef>),
    /// Read a pull request's changes from GitHub for the diff drawer (`None`:
    /// close them) (GH-3).
    ShowPrDiff(Option<leon_domain::GhRef>),
}

/// A change to the members of a Project workspace (PW-3, PW-4).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MemberChange {
    /// Add a folder as a member, named after it.
    Add(PathBuf),
    /// Change member `name` (its name before) into `member`: its name,
    /// role or group.
    Edit {
        /// The member's name before.
        name: String,
        /// The member as it becomes.
        member: leon_domain::Member,
    },
    /// Take a member out, by name.
    Remove(String),
    /// Bind a member, by name, to a folder of this machine.
    Bind(String, PathBuf),
}
