//! The core actor: applies intents and CLI events to the state, persists
//! them, and publishes snapshots. The only writer of application state.

use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::Arc;
use std::time::Instant;

use leon_domain::{
    BackendKind, ConversationId, ConversationSettings, Entry, FlowId, REPLACES, Rewind, Settings,
    Status, TimedEntry,
};
use tokio::runtime::Handle;
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};
use tokio::sync::watch;

use crate::intent::Intent;
use crate::ports::{
    AppToolRequest, AppToolSender, AppTools, BackendCommand, BackendEvent, Backends, Catalog, Git,
    GitHub, NewConversation, SessionSpec, Storage,
};
use crate::repo::Internal;
use crate::snapshot::Snapshot;
use crate::state::{ConversationState, State, title_from};

/// Everything the core talks to.
pub struct Ports {
    /// Leon's own data.
    pub storage: Arc<dyn Storage>,
    /// The coding CLIs.
    pub backends: Arc<dyn Backends>,
    /// The user's agent files.
    pub catalog: Arc<dyn Catalog>,
    /// Git state of working directories.
    pub git: Arc<dyn Git>,
    /// GitHub, with the user's login.
    pub github: Arc<dyn GitHub>,
    /// The app's MCP server given to every conversation (P10); `None`: no
    /// app tools.
    pub app_tools: Option<Arc<dyn AppTools>>,
    /// Leon's shared MCP list (I14).
    pub shared_tools: Arc<dyn crate::ports::SharedTools>,
    /// The user's config file, written by Settings.
    pub config: Arc<dyn crate::ports::ConfigFile>,
    /// Current time, Unix milliseconds.
    pub clock: fn() -> i64,
    /// Leon's own facts for the doctor.
    pub about: crate::doctor::About,
    /// Leon updating itself (DOCTOR-3).
    pub updater: Arc<dyn crate::ports::Updater>,
    /// The user's editors (GIT-7).
    pub editors: Arc<dyn crate::ports::Editors>,
}

/// The UI's handle on the core.
#[derive(Debug, Clone)]
pub struct CoreHandle {
    snapshots: watch::Receiver<Arc<Snapshot>>,
    /// Each intent with when it was sent: the debug log says how long it
    /// waited (SETTINGS-6).
    intents: UnboundedSender<(Instant, Intent)>,
    tools: AppToolSender,
}

impl CoreHandle {
    /// The latest snapshot.
    pub fn snapshot(&self) -> Arc<Snapshot> {
        Arc::clone(&self.snapshots.borrow())
    }

    /// A receiver woken each time a snapshot is published. Runtime-agnostic
    /// (P8): the UI awaits it on its own executor.
    pub fn subscribe(&self) -> watch::Receiver<Arc<Snapshot>> {
        self.snapshots.clone()
    }

    /// Asks the core to do something. Ignored once the core has stopped.
    pub fn send(&self, intent: Intent) {
        let _ = self.intents.send((Instant::now(), intent));
    }

    /// Where the app's MCP server sends agents' tool calls (P10).
    pub fn app_tools(&self) -> AppToolSender {
        self.tools.clone()
    }
}

/// Starts the core on `runtime` (multi-threaded) and returns the UI's handle.
pub fn start(runtime: &Handle, ports: Ports, settings: Settings) -> CoreHandle {
    let state = State {
        settings,
        settings_path: ports.config.path().map(Path::to_path_buf),
        leon: crate::snapshot::Leon {
            version: ports.updater.version().to_owned(),
            can_update: ports.updater.can_install(),
            update: leon_domain::Update::Unchecked,
        },
        ..State::default()
    };
    let (publish, snapshots) = watch::channel(Arc::new(state.snapshot()));
    let (intents, intent_rx) = unbounded_channel();
    let (event_tx, event_rx) = unbounded_channel();
    let (internal_tx, internal_rx) = unbounded_channel();
    let (tools, tool_rx) = unbounded_channel();
    let ticker = internal_tx.clone();
    runtime.spawn(async move {
        // Every 30 s the flow looked at, while its checks run; every
        // 2 min everything.
        let mut every = tokio::time::interval(std::time::Duration::from_secs(30));
        every.tick().await;
        for n in 1_u64.. {
            every.tick().await;
            let tick = if n % 4 == 0 {
                Internal::Tick
            } else {
                Internal::QuickTick
            };
            if ticker.send(tick).is_err() {
                return;
            }
        }
    });
    let core = Core {
        ports,
        state,
        publish,
        live: HashMap::new(),
        idle_since: HashMap::new(),
        viewing: None,
        reading: None,
        window_active: true,
        archive_checked: None,
        update_checked: None,
        event_tx,
        internal_tx,
        git_in_flight: HashSet::new(),
        git_dirty: HashSet::new(),
        fetched: HashMap::new(),
        working_trees: HashMap::new(),
        lookups: 0,
        latest_lookup: HashMap::new(),
        next_flash: 0,
    };
    runtime.spawn(core.run(intent_rx, event_rx, internal_rx, tool_rx));
    CoreHandle {
        snapshots,
        intents,
        tools,
    }
}

/// The other end of a [`CoreHandle`] made by [`detached`].
#[derive(Debug)]
pub struct Detached {
    /// Publishes snapshots to the handle.
    pub publish: watch::Sender<Arc<Snapshot>>,
    /// Intents sent through the handle, each with when.
    pub intents: UnboundedReceiver<(Instant, Intent)>,
}

/// A handle with no core behind it: the caller publishes snapshots and reads
/// intents. For UI previews and tests.
pub fn detached(snapshot: Snapshot) -> (CoreHandle, Detached) {
    let (publish, snapshots) = watch::channel(Arc::new(snapshot));
    let (intents, intent_rx) = unbounded_channel();
    let (tools, _) = unbounded_channel();
    (
        CoreHandle {
            snapshots,
            intents,
            tools,
        },
        Detached {
            publish,
            intents: intent_rx,
        },
    )
}

type ConversationEvent = (ConversationId, Option<BackendEvent>);

pub(crate) struct Core {
    pub(crate) ports: Ports,
    pub(crate) state: State,
    publish: watch::Sender<Arc<Snapshot>>,
    pub(crate) live: HashMap<ConversationId, UnboundedSender<BackendCommand>>,
    /// When each live CLI finished its last turn.
    pub(crate) idle_since: HashMap<ConversationId, i64>,
    /// The flow the user looks at.
    pub(crate) viewing: Option<FlowId>,
    /// The conversation whose messages are on screen.
    reading: Option<ConversationId>,
    /// Leon's window is the active one.
    window_active: bool,
    /// When the archive was last looked through for flows to delete.
    archive_checked: Option<i64>,
    /// When GitHub was last asked for Leon's latest release (DOCTOR-3).
    pub(crate) update_checked: Option<i64>,
    event_tx: UnboundedSender<ConversationEvent>,
    pub(crate) internal_tx: UnboundedSender<Internal>,
    pub(crate) git_in_flight: HashSet<std::path::PathBuf>,
    pub(crate) git_dirty: HashSet<std::path::PathBuf>,
    /// When each folder's base branch was last fetched, in ms (I22).
    pub(crate) fetched: HashMap<(std::path::PathBuf, String), i64>,
    /// The working tree holding each folder agents changed files in (CTX-2).
    pub(crate) working_trees: HashMap<std::path::PathBuf, std::path::PathBuf>,
    /// Folder lookups started, and each conversation's latest: a lookup
    /// that ends after a later one does not move its conversation back.
    pub(crate) lookups: u64,
    pub(crate) latest_lookup: HashMap<ConversationId, u64>,
    next_flash: u64,
}

/// Runs a blocking store call without stalling the async workers.
#[track_caller]
pub(crate) fn blocking<T>(f: impl FnOnce() -> T) -> T {
    let at = std::panic::Location::caller();
    let started = Instant::now();
    let out = tokio::task::block_in_place(f);
    crate::perf::slow(
        &format!("blocking call at {at}"),
        started.elapsed(),
        crate::perf::SLOW,
    );
    out
}

impl Core {
    async fn run(
        mut self,
        mut intents: UnboundedReceiver<(Instant, Intent)>,
        mut events: UnboundedReceiver<ConversationEvent>,
        mut internal: UnboundedReceiver<Internal>,
        mut tools: UnboundedReceiver<AppToolRequest>,
    ) {
        self.load();
        self.reattach();
        self.send_waiting();
        self.publish();
        self.refresh_all_git();
        self.refresh_links();
        self.refresh_lists();
        // The doctor's first run waits for the binary: Leon's tools must
        // listen first, or it reports them down at every start.
        loop {
            // Each step timed for the debug log (SETTINGS-6), named only
            // when it is on.
            let started;
            let step = tokio::select! {
                intent = intents.recv() => match intent {
                    Some((sent, intent)) => {
                        started = Instant::now();
                        let step = crate::perf::on().then(|| crate::perf::name(&intent));
                        if let Some(step) = &step {
                            crate::perf::slow(&format!("{step} waited"), started - sent, crate::perf::SLOW);
                        }
                        self.apply(intent);
                        step
                    }
                    None => break,
                },
                Some((conversation, event)) = events.recv() => {
                    started = Instant::now();
                    self.on_event(conversation, event);
                    Some("agent event".to_owned())
                }
                Some(message) = internal.recv() => {
                    started = Instant::now();
                    let step = crate::perf::on().then(|| crate::perf::name(&message));
                    self.on_internal(message);
                    step
                }
                Some(request) = tools.recv() => {
                    started = Instant::now();
                    self.on_tool(request);
                    Some("agent tool call".to_owned())
                }
            };
            let published = Instant::now();
            self.publish();
            if crate::perf::on() {
                let slow = |what: &str, took| crate::perf::slow(what, took, crate::perf::SLOW);
                slow("publishing the state", published.elapsed());
                slow(
                    &format!("core step {}", step.unwrap_or_default()),
                    started.elapsed(),
                );
            }
        }
    }

    /// Shows a short message to the user.
    pub(crate) fn flash(&mut self, message: String) {
        self.next_flash += 1;
        self.state.flash = Some((self.next_flash, message));
    }

    fn publish(&self) {
        self.publish.send_replace(Arc::new(self.state.snapshot()));
    }

    fn now(&self) -> i64 {
        (self.ports.clock)()
    }

    pub(crate) fn now_ms(&self) -> i64 {
        self.now()
    }

    pub(crate) fn report<T>(result: Result<T, crate::ports::PortError>) -> Option<T> {
        result
            .map_err(|error| tracing::error!(%error, "store"))
            .ok()
    }

    fn load(&mut self) {
        let storage = Arc::clone(&self.ports.storage);
        let (projects, flows, conversations) = blocking(|| {
            (
                storage.list_projects(),
                storage.list_flows(),
                storage.list_conversations(),
            )
        });
        self.state.projects = Arc::new(Self::report(projects).unwrap_or_default());
        let folded = blocking(|| storage.folded_groups());
        self.state.folded_groups = Arc::new(
            Self::report(folded)
                .unwrap_or_default()
                .into_iter()
                .collect(),
        );
        self.state.flows = Self::report(flows).unwrap_or_default();
        self.state.game_best = Self::report(blocking(|| storage.game_best())).unwrap_or_default();
        self.load_todos();
        self.load_reviewed();
        self.load_plan_usage();
        self.load_editors();
        for conversation in Self::report(conversations).unwrap_or_default() {
            self.state
                .conversations
                .insert(conversation.id, ConversationState::new(conversation));
        }
        self.load_waiting();
        self.load_asked();
        let options = BackendKind::ALL
            .into_iter()
            .map(|b| (b, self.ports.backends.options(b)))
            .collect();
        self.state.options = Arc::new(options);
        self.ask_models();
        self.refresh_agents();
        self.apply_fold();
        self.purge_archive();
        self.state.loaded = true;
    }

    /// Deletes the flows in the archive for more than a month (NAV-8): at
    /// launch, then at most once a day, enough for a month's rule.
    pub(crate) fn purge_archive(&mut self) {
        const EVERY_MS: i64 = 24 * 60 * 60 * 1000;
        let now = self.now();
        if self
            .archive_checked
            .is_some_and(|at| now.saturating_sub(at) < EVERY_MS)
        {
            return;
        }
        self.archive_checked = Some(now);
        let expired: Vec<FlowId> = self
            .state
            .flows
            .iter()
            .filter(|f| f.archive_expired(now))
            .map(|f| f.id)
            .collect();
        for id in expired {
            tracing::info!(flow = id.0, "deleting a flow archived over a month ago");
            self.delete(id);
        }
    }

    fn refresh_agents(&mut self) {
        let catalog = Arc::clone(&self.ports.catalog);
        let projects = Arc::clone(&self.state.projects);
        let (agents, commands) = blocking(|| {
            projects
                .iter()
                .map(|p| {
                    (
                        (p.id, catalog.agents(&p.path)),
                        (p.id, catalog.commands(&p.path)),
                    )
                })
                .unzip()
        });
        self.state.agents = Arc::new(agents);
        self.state.commands = Arc::new(commands);
        let catalog = Arc::clone(&self.ports.catalog);
        self.state.sources = Arc::new(blocking(|| catalog.sources()));
        let catalog = Arc::clone(&self.ports.catalog);
        self.state.folders = Arc::new(blocking(|| catalog.folders()));
        self.load_shared();
        let (git, projects) = (
            Arc::clone(&self.ports.git),
            Arc::clone(&self.state.projects),
        );
        let repos = blocking(|| {
            projects
                .iter()
                .filter_map(|p| Some((p.id, git.github_repo(&p.path)?)))
                .collect()
        });
        self.state.project_repos = Arc::new(repos);
    }

    fn apply(&mut self, intent: Intent) {
        match intent {
            Intent::AddProject(path) => self.add_project(&path),
            Intent::View(id) => self.view(id),
            Intent::NewFlow {
                project,
                settings,
                text,
                images,
                issue,
            } => self.new_flow(project, settings, (&text, &images), issue),
            Intent::NewConversation {
                flow,
                settings,
                working_dir,
                text,
                images,
            } => self.new_conversation(flow, settings, working_dir, (&text, &images)),
            Intent::Send {
                conversation,
                text,
                images,
            } => self.send(conversation, &text, &images),
            Intent::Rewind {
                conversation,
                entry,
                text,
                images,
            } => self.rewind(conversation, entry, (&text, &images)),
            Intent::Unqueue(conversation, ix) => self.unqueue(conversation, ix),
            Intent::Requeue {
                conversation,
                at,
                text,
                images,
            } => _ = Self::report(self.send_at(conversation, &text, &images, Some(at))),
            Intent::OpenInEditor { folder, file } => self.open_in_editor(folder, file),
            Intent::Stop(conversation) => {
                if let Some(commands) = self.live.get(&conversation) {
                    let _ = commands.send(BackendCommand::Interrupt);
                }
            }
            Intent::AnswerQuestions(id, answers) => self.answer_questions(id, &answers),
            Intent::SkipQuestions(id, shown) => self.skip_questions(id, &shown),
            Intent::Answer {
                conversation,
                question,
                answer,
            } => self.answer(conversation, question, &answer),
            Intent::ChangeSettings {
                conversation,
                settings,
            } => self.change_settings(conversation, &settings),
            Intent::CollapseProject(id, collapsed) => self.collapse_project(id, collapsed),
            Intent::OrderProjects(order) => self.order_projects(&order),
            Intent::OrderTodoFlows(order) => self.order_todo_flows(&order),
            Intent::AddTodo { flow, when, what } => self.user_adds_todo(flow, (&when, &what)),
            // Whether it was is for an agent; the user sees it.
            Intent::SetTodoDone(id, done) => _ = self.set_todo_done(id, done),
            Intent::RemoveTodo(id) => _ = self.remove_todo(id),
            Intent::RestoreTodo(todo) => self.restore_todo(todo),
            Intent::EditTodo { id, when, what } => self.edit_todo(id, (&when, &what)),
            Intent::SetReviewed(file, reviewed) => self.set_reviewed(file, reviewed),
            Intent::RemoveProject(id) => self.remove_project(id),
            Intent::FoldGroup(key, folded) => self.fold_group(key, folded),
            Intent::GameBest(streak) => self.game_best(streak),
            Intent::Rename(id, title) => self.edit(id, |c| title.trim().clone_into(&mut c.title)),
            Intent::Pin(id, pinned) => self.edit(id, |c| c.pinned = pinned),
            Intent::Archive(id, archived) => self.archive(id, archived),
            Intent::OpenRight(id, open) => self.edit(id, |c| c.right_open = open),
            Intent::MarkUnread(id) => self.edit(id, |c| c.unread = true),
            Intent::MarkConversationUnread(id) => self.mark_unread(id),
            Intent::CloseTab(id) => self.close_tab(id, true),
            Intent::WindowActive(active) => self.window_active(active),
            Intent::Read(id) => self.read(id),
            Intent::Delete(id) => self.delete(id),
            Intent::RefreshGit(id) => {
                self.refresh_git(id);
                self.fetch_bases(id);
            }
            Intent::RefreshGitHub => self.refresh_lists(),
            Intent::RunDoctor => self.run_doctor(),
            Intent::InstallUpdate => self.install_update(),
            Intent::RestartLeon => self.restart(),
            Intent::RefreshTools => self.refresh_tools(),
            Intent::AddTool(server) => self.add_tool(server),
            Intent::RemoveTool(name) => self.remove_tool(&name),
            Intent::SaveSettings(settings) => self.save_settings(settings),
            Intent::RequestCopilotReview(item) => self.request_review(item),
            Intent::Comment(item, body) => self.comment(item, body),
            Intent::SetDraft(item, draft) => self.set_draft(item, draft),
            Intent::ReplyToThread {
                pr,
                thread,
                body,
                resolve,
            } => self.reply_to_thread(pr, thread, body, resolve),
            Intent::ResolveThread { pr, thread } => self.resolve_thread(pr, thread),
            Intent::ShowDetail(item) => self.show_detail(item),
            Intent::ShowPrDiff(item) => self.show_pr_diff(item),
        }
    }

    fn add_project(&mut self, path: &Path) {
        let name = path.file_name().map_or_else(
            || path.to_string_lossy().into_owned(),
            |n| n.to_string_lossy().into_owned(),
        );
        let storage = Arc::clone(&self.ports.storage);
        let now = self.now();
        if Self::report(blocking(|| storage.add_project(&name, path, now))).is_some() {
            self.state.projects =
                Arc::new(Self::report(blocking(|| storage.list_projects())).unwrap_or_default());
            self.refresh_agents();
        }
    }

    /// Puts the projects in `order` and keeps it (NAV-2).
    fn order_projects(&mut self, order: &[leon_domain::ProjectId]) {
        let storage = Arc::clone(&self.ports.storage);
        if Self::report(blocking(|| storage.set_project_order(order))).is_some() {
            Arc::make_mut(&mut self.state.projects)
                .sort_by_key(|p| order.iter().position(|id| *id == p.id));
        }
    }

    fn collapse_project(&mut self, id: leon_domain::ProjectId, collapsed: bool) {
        let storage = Arc::clone(&self.ports.storage);
        if Self::report(blocking(|| storage.set_project_collapsed(id, collapsed))).is_some() {
            for p in Arc::make_mut(&mut self.state.projects)
                .iter_mut()
                .filter(|p| p.id == id)
            {
                p.collapsed = collapsed;
            }
        }
    }

    /// The user reads conversation `id`'s messages: its tab is open.
    fn read(&mut self, id: Option<ConversationId>) {
        self.reading = id;
        if let Some(id) = id {
            self.mark_read(id);
            self.close_tab(id, false);
        }
    }

    /// The user archives flow `id` (`true`) or takes it out (NAV-8).
    fn archive(&mut self, id: FlowId, archived: bool) {
        let now = self.now();
        self.edit(id, |c| c.archived = archived.then_some(now));
    }

    /// The user closed conversation `id`'s tab (`true`), or opened it again
    /// (FLOW-3); kept across restarts.
    fn close_tab(&mut self, id: ConversationId, closed: bool) {
        let Some(s) = self.state.conversations.get_mut(&id) else {
            return;
        };
        if s.conversation.tab_closed != closed {
            s.conversation.tab_closed = closed;
            self.save_conversation(id);
        }
    }

    /// The user marks conversation `id` unread: it is to review, and so is
    /// its flow, until they open its tab (NAV-4).
    fn mark_unread(&mut self, id: ConversationId) {
        let Some(s) = self.state.conversations.get_mut(&id) else {
            return;
        };
        let flow = s.conversation.flow;
        s.conversation.unread = true;
        self.save_conversation(id);
        self.edit(flow, |c| c.unread = true);
    }

    /// The user saw conversation `id`'s answer: it is read, and so is its
    /// flow once no other conversation's answer waits (NAV-4, FLOW-4).
    fn mark_read(&mut self, id: ConversationId) {
        let Some(s) = self.state.conversations.get_mut(&id) else {
            return;
        };
        let flow = s.conversation.flow;
        if std::mem::take(&mut s.conversation.unread) {
            self.save_conversation(id);
        }
        let waiting = self
            .state
            .conversations
            .values()
            .any(|s| s.conversation.flow == flow && s.conversation.unread);
        if self
            .state
            .flows
            .iter()
            .any(|c| c.id == flow && c.unread != waiting)
        {
            self.edit(flow, |c| c.unread = waiting);
        }
    }

    fn view(&mut self, id: Option<FlowId>) {
        self.viewing = id;
        let Some(id) = id else { return };
        self.refresh_git(id);
        self.fetch_bases(id);
        self.refresh_flow_github(id);
        for conversation in self.state.conversations_of(id) {
            self.load_transcript(conversation);
        }
    }

    pub(crate) fn load_transcript(&mut self, id: ConversationId) {
        if self
            .state
            .conversations
            .get(&id)
            .is_none_or(|s| s.transcript.is_some())
        {
            return;
        }
        let storage = Arc::clone(&self.ports.storage);
        let mut entries = Self::report(blocking(|| storage.entries(id))).unwrap_or_default();
        // Saved by an earlier Leon, which left them running.
        leon_domain::end_unfinished(&mut entries);
        if let Some(s) = self.state.conversations.get_mut(&id) {
            s.transcript = Some(crate::snapshot::TranscriptView {
                entries: Arc::new(entries),
                partial: None,
            });
        }
    }

    pub(crate) fn edit(&mut self, id: FlowId, change: impl FnOnce(&mut leon_domain::Flow)) {
        let Some(c) = self.state.flow_mut(id) else {
            return;
        };
        change(c);
        let saved = c.clone();
        let storage = Arc::clone(&self.ports.storage);
        Self::report(blocking(|| storage.update_flow(&saved)));
    }

    /// Whether the user sees conversation `id`'s messages: its tab, in the
    /// active window.
    fn on_screen(&self, id: ConversationId) -> bool {
        self.window_active && self.reading == Some(id)
    }

    fn touch(&mut self, id: FlowId, unread: bool) {
        let now = self.now();
        self.edit(id, |c| {
            c.updated_at = now;
            c.unread |= unread;
        });
    }

    fn new_flow(
        &mut self,
        project: leon_domain::ProjectId,
        settings: ConversationSettings,
        (text, images): (&str, &[crate::ports::Image]),
        issue: Option<leon_domain::GhRef>,
    ) {
        let Some(dir) = self.state.project(project).map(|p| p.path.clone()) else {
            return;
        };
        let settings = self.explicit(settings);
        let storage = Arc::clone(&self.ports.storage);
        let now = self.now();
        let title = title_from(text);
        let backend = settings.backend;
        let Some(mut flow) = Self::report(blocking(|| storage.create_flow(project, &title, now)))
        else {
            return;
        };
        if let Some(issue) = issue {
            flow.links.push(issue);
            Self::report(blocking(|| storage.update_flow(&flow)));
        }
        let new = NewConversation {
            flow: flow.id,
            started_by: None,
            continues: None,
            settings,
            working_dir: dir,
        };
        let Some(id) = Self::report(self.add_conversation(&new)) else {
            return;
        };
        self.state.flows.push(flow.clone());
        self.viewing = Some(flow.id);
        self.send(id, text, images);
        self.write_title(flow.id, &flow.title, backend, text);
    }

    /// The user starts another conversation in flow `conversation`
    /// (FLOW-7).
    fn new_conversation(
        &mut self,
        flow: FlowId,
        settings: ConversationSettings,
        working_dir: std::path::PathBuf,
        (text, images): (&str, &[crate::ports::Image]),
    ) {
        if !self.state.flows.iter().any(|c| c.id == flow) {
            return;
        }
        let new = NewConversation {
            flow,
            started_by: None,
            continues: None,
            settings: self.explicit(settings),
            working_dir,
        };
        if let Some(id) = Self::report(self.add_conversation(&new)) {
            self.send(id, text, images);
        }
    }

    /// Saves a new agent session and keeps it, its transcript empty.
    pub(crate) fn add_conversation(
        &mut self,
        new: &NewConversation,
    ) -> Result<ConversationId, crate::ports::PortError> {
        let storage = Arc::clone(&self.ports.storage);
        let conversation = blocking(|| storage.create_conversation(new))?;
        let id = conversation.id;
        let mut state = ConversationState::new(conversation);
        state.transcript = Some(crate::snapshot::TranscriptView::default());
        self.state.conversations.insert(id, state);
        Ok(id)
    }

    /// Asks the CLI for a title in the background (NAV-9).
    fn write_title(&self, id: FlowId, old: &str, backend: BackendKind, text: &str) {
        let backends = Arc::clone(&self.ports.backends);
        let tx = self.internal_tx.clone();
        let (old, text) = (old.to_owned(), text.to_owned());
        crate::jobs::spawn(move || match backends.title(backend, &text) {
            Ok(title) => {
                let _ = tx.send(Internal::Title(id, old, title));
            }
            Err(error) => tracing::debug!(%error, "no title from the CLI"),
        });
    }

    fn record(&mut self, id: ConversationId, entry: Entry) -> Option<usize> {
        let at = self.now();
        let timed = TimedEntry { at, entry };
        if !matches!(timed.entry, Entry::Tool { output: None, .. }) {
            let storage = Arc::clone(&self.ports.storage);
            Self::report(blocking(|| storage.append_entry(id, &timed)));
        }
        Some(self.state.conversations.get_mut(&id)?.push(timed))
    }

    /// Sends the user's message (CONV-1), with its images (CONV-18); while
    /// the agent answers, it waits for the end, joined to any already
    /// waiting (CONV-19).
    pub(crate) fn send(&mut self, id: ConversationId, text: &str, images: &[crate::ports::Image]) {
        Self::report(self.send_at(id, text, images, None));
    }

    /// Sends the user's message, or, while the agent answers, queues it at
    /// place `at`, else after those waiting (CONV-19).
    pub(crate) fn send_at(
        &mut self,
        id: ConversationId,
        text: &str,
        images: &[crate::ports::Image],
        at: Option<usize>,
    ) -> Result<bool, crate::ports::PortError> {
        // Replying means its answer was read, and brings its flow back from
        // the archive (NAV-8).
        self.mark_read(id);
        let flow = self
            .state
            .conversations
            .get(&id)
            .map(|s| s.conversation.flow);
        if let Some(flow) = flow.filter(|f| {
            let archived = |c: &leon_domain::Flow| c.id == *f && c.archived.is_some();
            self.state.flows.iter().any(archived)
        }) {
            self.edit(flow, |c| c.archived = None);
        }
        if self
            .state
            .conversations
            .get(&id)
            .is_some_and(|s| !crate::agents::ready(s.status))
        {
            self.queue(id, at, text, images)?;
            return Ok(true);
        }
        let entry = Entry::User {
            text: text.to_owned(),
        };
        Ok(self.deliver_with(id, entry, text, images))
    }

    /// Leon's window became active or not. Back in Leon on a
    /// conversation's tab: its answer is seen (NAV-4).
    fn window_active(&mut self, active: bool) {
        self.window_active = active;
        if let Some(id) = self.reading.filter(|_| active) {
            self.mark_read(id);
        }
    }

    /// Drops message `ix` of those waiting for the answer to end (CONV-19).
    fn unqueue(&mut self, id: ConversationId, ix: usize) {
        if let Some(s) = self.state.conversations.get_mut(&id)
            && ix < s.queued.len()
        {
            s.queued.remove(ix);
            self.save_waiting(id);
        }
    }

    /// Records `entry` in a conversation's transcript and sends `message` to its
    /// CLI, starting it if needed. `false` when nothing was sent: the conversation
    /// is busy, the message empty, or the CLI could not start.
    pub(crate) fn deliver(&mut self, id: ConversationId, entry: Entry, message: &str) -> bool {
        self.deliver_with(id, entry, message, &[])
    }

    /// [`Self::deliver`], with the images put in the message: saved with the
    /// conversation's files, then sent (CONV-18, I27).
    fn deliver_with(
        &mut self,
        id: ConversationId,
        entry: Entry,
        message: &str,
        images: &[crate::ports::Image],
    ) -> bool {
        let Some(s) = self.state.conversations.get(&id) else {
            return false;
        };
        if s.status == Status::Running || message.trim().is_empty() {
            return false;
        }
        let flow = s.conversation.flow;
        let message = if s.carry_context {
            with_context(s, message)
        } else {
            message.to_owned()
        };
        self.load_transcript(id);
        self.record(id, entry);
        if !self.ensure_live(id) {
            return false;
        }
        let backends = Arc::clone(&self.ports.backends);
        let images = images
            .iter()
            .filter_map(|image| Self::report(blocking(|| backends.save_image(id, image))))
            .collect();
        let command = BackendCommand::Send(crate::ports::Prompt {
            text: message,
            images,
        });
        if self
            .live
            .get(&id)
            .is_none_or(|tx| tx.send(command).is_err())
        {
            self.delivery_failed(id, "The CLI closed before receiving the message.".into());
            return false;
        }
        if let Some(s) = self.state.conversations.get_mut(&id) {
            s.carry_context = false;
            s.status = Status::Running;
            s.questions.clear();
            s.suggestions.clear();
        }
        self.set_failed(id, false);
        self.idle_since.remove(&id);
        self.touch(flow, false);
        true
    }

    /// Starts the CLI for a conversation if it is not running. Returns `false`
    /// (and records the error) when it cannot start.
    fn ensure_live(&mut self, id: ConversationId) -> bool {
        if self.live.get(&id).is_some_and(|c| !c.is_closed()) {
            return true;
        }
        let Some(spec) = self.session_spec(id) else {
            return false;
        };
        let starting = Instant::now();
        let started = self.ports.backends.start(spec);
        crate::perf::slow(
            "starting an agent's CLI",
            starting.elapsed(),
            crate::perf::SLOW,
        );
        match started {
            Ok(channel) => {
                self.pump(id, channel);
                true
            }
            Err(error) => {
                self.delivery_failed(id, error.to_string());
                false
            }
        }
    }

    fn delivery_failed(&mut self, id: ConversationId, text: String) {
        self.record(id, Entry::Error { text });
        if let Some(s) = self.state.conversations.get_mut(&id) {
            s.status = Status::Error;
        }
        self.set_failed(id, true);
    }

    /// What conversation `id`'s CLI is started with.
    pub(crate) fn session_spec(&self, id: ConversationId) -> Option<SessionSpec> {
        let conversation = &self.state.conversations.get(&id)?.conversation;
        let project = self
            .state
            .flows
            .iter()
            .find(|c| c.id == conversation.flow)
            .and_then(|c| self.state.project(c.project));
        let agent = conversation.settings.agent.as_ref().and_then(|name| {
            self.state
                .agents
                .get(&project?.id)?
                .iter()
                .find(|a| &a.name == name)
                .cloned()
        });
        // Read at each start: a skill file added since shows up (EXT-5).
        let catalog = Arc::clone(&self.ports.catalog);
        let project_dir = project.map(|p| p.path.clone());
        let (skills, instructions) = blocking(|| {
            (
                project_dir.map_or_default(|dir| catalog.skills(&dir)),
                catalog.instructions(),
            )
        });
        Some(SessionSpec {
            conversation: id,
            settings: conversation.settings.clone(),
            agent,
            working_dir: conversation.working_dir.clone(),
            resume: conversation.cli_session.clone(),
            mcp_servers: self
                .conversation_servers(self.ports.app_tools.as_ref().map(|t| t.server(id))),
            sources: self.state.sources.to_vec(),
            skills,
            instructions,
            app_instructions: self.ports.app_tools.as_ref().map(|t| t.instructions()),
        })
    }

    /// Conversation `id`'s CLI is live on `channel`: its events reach the
    /// core.
    pub(crate) fn pump(&mut self, id: ConversationId, channel: crate::ports::BackendChannel) {
        self.live.insert(id, channel.commands);
        let tx = self.event_tx.clone();
        let mut events = channel.events;
        tokio::spawn(async move {
            while let Some(event) = events.recv().await {
                if tx.send((id, Some(event))).is_err() {
                    return;
                }
            }
            let _ = tx.send((id, None));
        });
    }

    /// Goes back to before entry `entry`, a message of the user, and sends
    /// `text` (CONV-7, CONV-8). The user's last message keeps the CLI
    /// session, which is told the new text replaces it, so the agent loses
    /// nothing; an earlier one starts a new session carrying the flow so
    /// far as text, on every CLI.
    fn rewind(
        &mut self,
        id: ConversationId,
        entry: usize,
        (text, images): (&str, &[crate::ports::Image]),
    ) {
        self.load_transcript(id);
        let Some(s) = self.state.conversations.get_mut(&id) else {
            return;
        };
        let Some(transcript) = s.transcript.as_mut() else {
            return;
        };
        let is_user = matches!(
            transcript.entries.get(entry).map(|e| &e.entry),
            Some(Entry::User { .. })
        );
        if s.status == Status::Running || !is_user || text.trim().is_empty() {
            return;
        }
        let rewind = Rewind::of(
            &transcript.entries,
            entry,
            s.conversation.cli_session.is_some(),
        );
        let dropped = leon_domain::dropped(&transcript.entries, entry);
        let entries = Arc::make_mut(&mut transcript.entries);
        entries.truncate(entry);
        let kept = entries.clone();
        s.suggestions.clear();
        let notice = match rewind {
            Rewind::KeepsSession => format!(
                "Replaced your last message; removed after it: {dropped}. The agent kept its session and still remembers them. Files it changed stay as they are."
            ),
            Rewind::NewSession => {
                s.conversation.cli_session = None;
                s.carry_context = true;
                format!(
                    "Went back: removed your message and, after it, {dropped}. The agent restarted in a new session with a text summary of the conversation before it. Files it changed stay as they are."
                )
            }
        };
        if rewind == Rewind::NewSession {
            self.drop_cli(id);
        }
        let storage = Arc::clone(&self.ports.storage);
        Self::report(blocking(|| storage.replace_entries(id, &kept)));
        self.save_conversation(id);
        self.record(id, Entry::Notice { text: notice });
        match rewind {
            Rewind::KeepsSession => {
                self.mark_read(id);
                let entry = Entry::User {
                    text: text.to_owned(),
                };
                self.deliver_with(id, entry, &format!("{REPLACES}\n\n{text}"), images);
            }
            Rewind::NewSession => self.send(id, text, images),
        }
    }

    /// Answers a card with one of its options or with what the user typed
    /// (CONV-9); a typed answer the CLI cannot take declines the card and
    /// goes to the agent as the next message.
    fn answer(&mut self, id: ConversationId, question: String, answer: &str) {
        let mut follow = false;
        if let Some(s) = self.state.conversations.get_mut(&id) {
            follow = s
                .questions
                .iter()
                .any(|q| q.id == question && !q.typed && !q.options.iter().any(|o| o == answer));
            s.questions.retain(|q| q.id != question);
            // The next question shows; with none left, the turn goes on.
            if s.questions.is_empty() {
                s.status = Status::Running;
            }
        }
        if let Some(commands) = self.live.get(&id) {
            let _ = commands.send(BackendCommand::Answer {
                id: question,
                answer: answer.to_owned(),
            });
        }
        self.record(
            id,
            Entry::Notice {
                text: format!("You answered: {answer}"),
            },
        );
        if follow {
            Self::report(self.queue(id, None, answer, &[]));
        }
    }

    /// Settings with the backend's default model and effort filled in.
    fn explicit(&self, mut settings: ConversationSettings) -> ConversationSettings {
        if let Some(options) = self.state.options.get(&settings.backend) {
            options.complete(&mut settings);
        }
        settings
    }

    fn change_settings(&mut self, id: ConversationId, settings: &ConversationSettings) {
        let settings = &self.explicit(settings.clone());
        let Some(s) = self.state.conversations.get_mut(&id) else {
            return;
        };
        if &s.conversation.settings == settings {
            return;
        }
        let old = std::mem::replace(&mut s.conversation.settings, settings.clone());
        if old.backend != settings.backend {
            s.conversation.cli_session = None;
            s.carry_context = true;
        }
        let saved = s.conversation.clone();
        // The CLI reads these choices at start: the next message restarts it.
        self.drop_cli(id);
        let storage = Arc::clone(&self.ports.storage);
        Self::report(blocking(|| storage.update_conversation(&saved)));
        self.record(
            id,
            Entry::Notice {
                text: describe_change(&old, settings),
            },
        );
    }

    /// Deletes a flow for good (NAV-8): from Leon, then, in the background,
    /// what its conversations leave (their CLIs, Leon's logs of them, their
    /// sessions where a CLI keeps them in files alone).
    fn delete(&mut self, id: FlowId) {
        let gone: Vec<(ConversationId, Option<crate::ports::CliSession>)> = self
            .state
            .conversations_of(id)
            .into_iter()
            .filter_map(|c| self.state.conversations.get(&c))
            .map(|s| {
                let c = &s.conversation;
                let session = c.cli_session.clone().map(|cs| (c.settings.backend, cs));
                (c.id, session)
            })
            .collect();
        self.forget(id);
        let storage = Arc::clone(&self.ports.storage);
        if Self::report(blocking(|| storage.delete_flow(id))).is_some() {
            self.discard(gone);
        }
    }

    /// Removes, in the background, what these conversations leave.
    pub(crate) fn discard(&self, gone: Vec<(ConversationId, Option<crate::ports::CliSession>)>) {
        if gone.is_empty() {
            return;
        }
        let backends = Arc::clone(&self.ports.backends);
        crate::jobs::spawn(move || {
            for (id, session) in gone {
                backends.discard(id, session);
            }
        });
    }

    /// Drops a flow, its conversations and its to-dos from memory, stopping
    /// their CLIs.
    fn forget(&mut self, id: FlowId) {
        for conversation in self.state.conversations_of(id) {
            self.drop_cli(conversation);
            self.state.conversations.remove(&conversation);
        }
        self.state.flows.retain(|c| c.id != id);
        if self.state.todos.iter().any(|t| t.flow == id) {
            Arc::make_mut(&mut self.state.todos).retain(|t| t.flow != id);
        }
    }

    /// Keeps `streak` as the game's best when past it.
    fn game_best(&mut self, streak: u32) {
        if streak <= self.state.game_best {
            return;
        }
        let storage = Arc::clone(&self.ports.storage);
        if Self::report(blocking(|| storage.save_game_best(streak))).is_some() {
            self.state.game_best = streak;
        }
    }

    fn fold_group(&mut self, key: String, folded: bool) {
        let storage = Arc::clone(&self.ports.storage);
        if Self::report(blocking(|| storage.set_folded_group(&key, folded))).is_some() {
            let groups = Arc::make_mut(&mut self.state.folded_groups);
            if folded {
                groups.insert(key);
            } else {
                groups.remove(&key);
            }
        }
    }

    fn remove_project(&mut self, id: leon_domain::ProjectId) {
        let storage = Arc::clone(&self.ports.storage);
        if Self::report(blocking(|| storage.remove_project(id))).is_none() {
            return;
        }
        let flows: Vec<FlowId> = self
            .state
            .flows
            .iter()
            .filter(|c| c.project == id)
            .map(|c| c.id)
            .collect();
        for flow in flows {
            self.forget(flow);
        }
        Arc::make_mut(&mut self.state.projects).retain(|p| p.id != id);
        Arc::make_mut(&mut self.state.agents).remove(&id);
        Arc::make_mut(&mut self.state.commands).remove(&id);
        Arc::make_mut(&mut self.state.project_repos).remove(&id);
    }

    fn on_event(&mut self, id: ConversationId, event: Option<BackendEvent>) {
        let Some(event) = event else {
            self.drop_cli(id);
            if self
                .state
                .conversations
                .get(&id)
                .is_some_and(|s| s.status == Status::Running)
            {
                self.finish_turn(
                    id,
                    None,
                    Some("The CLI stopped before finishing.".to_owned()),
                );
            }
            return;
        };
        crate::events::apply(self, id, event);
    }

    /// Stops conversation `id`'s CLI, if one runs; `true` if one did.
    /// What it ran inside, its subagents included, ends with it (CONV-13).
    pub(crate) fn drop_cli(&mut self, id: ConversationId) -> bool {
        let ran = self.live.remove(&id).is_some();
        if let Some(s) = self.state.conversations.get_mut(&id) {
            s.subagents.running = 0;
            s.subagents.doing.clear();
            s.subagents.commands.clear();
        }
        ran
    }

    pub(crate) fn finish_turn(
        &mut self,
        id: ConversationId,
        usage: Option<leon_domain::Usage>,
        error: Option<String>,
    ) {
        let Some(s) = self.state.conversations.get_mut(&id) else {
            return;
        };
        let partial = s.transcript.as_mut().and_then(|t| t.partial.take());
        let pending: Vec<usize> = s.pending_tools.drain().map(|(_, i)| i).collect();
        let flow = s.conversation.flow;
        let failed = error.is_some() || s.status == Status::Error;
        s.status = if failed { Status::Error } else { Status::Idle };
        // Nothing waits for a card's answer once the turn is over (CONV-9).
        s.questions.clear();
        let storage = Arc::clone(&self.ports.storage);
        // A tool still without a result no longer runs (stopped, or the
        // CLI never said): saved ended.
        let entries: Vec<TimedEntry> = s.transcript.as_mut().map_or_default(|t| {
            let all = Arc::make_mut(&mut t.entries);
            pending
                .iter()
                .filter_map(|&i| {
                    let timed = all.get_mut(i)?;
                    timed.entry.end_tool();
                    Some(timed.clone())
                })
                .collect()
        });
        for entry in &entries {
            Self::report(blocking(|| storage.append_entry(id, entry)));
        }
        if let Some(text) = partial.filter(|t| !t.trim().is_empty()) {
            self.record(id, Entry::Agent { text });
        }
        if let Some(text) = error {
            self.record(id, Entry::Error { text });
        }
        self.record(id, Entry::TurnEnd { usage });
        let failed = self
            .state
            .conversations
            .get(&id)
            .is_some_and(|s| s.status == Status::Error);
        self.set_failed(id, failed);
        let now = self.now();
        self.idle_since.insert(id, now);
        self.refresh_git(flow);
        // Not its answer yet: subagents or commands it started still run in
        // the background, and its CLI answers again once they are done
        // (NAV-4, NOTIF-1). Its next message still goes.
        let background = !failed
            && self
                .state
                .conversations
                .get(&id)
                .is_some_and(|s| s.subagents.busy());
        if background {
            self.send_next(id);
            self.touch(flow, false);
        // Not an answer for the user: one for another agent, or a turn its
        // agent's work goes on after (NAV-4).
        } else if self.after_turn(id, failed) || (!failed && self.goes_on(id)) {
            self.touch(flow, false);
        } else {
            self.answered(id, flow, failed);
        }
    }

    /// The agent finished or needs the user: mark unread and notify when the
    /// flow is not on screen (NAV-4, NOTIF-1).
    pub(crate) fn answered(&mut self, id: ConversationId, flow: FlowId, failed: bool) {
        let unread = !self.on_screen(id);
        if let Some(s) = self.state.conversations.get_mut(&id).filter(|_| unread) {
            s.conversation.unread = true;
            self.save_conversation(id);
        }
        self.touch(flow, unread);
        if !unread {
            return;
        }
        let agent = self
            .state
            .conversations
            .get(&id)
            .and_then(|s| s.conversation.settings.agent.clone())
            .unwrap_or_else(|| "The agent".to_owned());
        let title = self
            .state
            .flows
            .iter()
            .find(|c| c.id == flow)
            .map_or_default(|c| c.title.clone());
        let asked = self
            .state
            .conversations
            .get(&id)
            .map_or(0, |s| s.asked.len());
        let headline = match (failed, asked) {
            (true, _) => format!("{agent} stopped with an error"),
            (false, 0) => format!("{agent} answered"),
            (false, 1) => format!("{agent} needs your answer"),
            (false, _) => format!("{agent} needs your answers"),
        };
        self.state.notify(flow, headline, title);
    }

    pub(crate) fn state_mut(&mut self) -> &mut State {
        &mut self.state
    }

    pub(crate) fn record_entry(&mut self, id: ConversationId, entry: Entry) -> Option<usize> {
        self.record(id, entry)
    }

    /// Whether conversation `id`'s last turn failed; saved when it changes,
    /// so its error still shows after a restart.
    pub(crate) fn set_failed(&mut self, id: ConversationId, failed: bool) {
        let changed = self.state.conversations.get_mut(&id).is_some_and(|s| {
            let changed = s.conversation.failed != failed;
            s.conversation.failed = failed;
            changed
        });
        if changed {
            self.save_conversation(id);
        }
    }

    pub(crate) fn save_conversation(&mut self, id: ConversationId) {
        let Some(saved) = self
            .state
            .conversations
            .get(&id)
            .map(|s| s.conversation.clone())
        else {
            return;
        };
        let storage = Arc::clone(&self.ports.storage);
        Self::report(blocking(|| storage.update_conversation(&saved)));
    }

    pub(crate) fn save_entry(&mut self, id: ConversationId, entry: &TimedEntry) {
        let storage = Arc::clone(&self.ports.storage);
        Self::report(blocking(|| storage.append_entry(id, entry)));
    }
}

/// The message for a new CLI session that must know the flow so far.
fn with_context(s: &ConversationState, text: &str) -> String {
    let mut lines = Vec::new();
    for e in s
        .transcript
        .as_ref()
        .map_or_default(|t| t.entries.as_slice())
    {
        match &e.entry {
            Entry::User { text } => lines.push(format!("User: {text}")),
            Entry::FromAgent { from, text, .. } | Entry::ForYou { from, text } => {
                lines.push(format!("Conversation {}: {text}", from.0));
            }
            Entry::Agent { text } => lines.push(format!("Assistant: {text}")),
            _ => {}
        }
    }
    let mut context = lines.join("\n\n");
    if context.len() > 24_000 {
        let start = context.len() - 24_000;
        let start = (start..context.len())
            .find(|&i| context.is_char_boundary(i))
            .unwrap_or(0);
        context = context[start..].to_owned();
    }
    format!(
        "Context: this conversation started with another assistant. Here it is so far:\n\n{context}\n\n---\n\n{text}"
    )
}

fn describe_change(old: &ConversationSettings, new: &ConversationSettings) -> String {
    if old.backend != new.backend {
        return format!(
            "Switched from {} to {}. Your next message starts a new {} session with this conversation's context.",
            old.backend.display_name(),
            new.backend.display_name(),
            new.backend.display_name()
        );
    }
    let mut parts = Vec::new();
    if old.model != new.model {
        parts.push(format!(
            "model {}",
            new.model.as_deref().unwrap_or("default")
        ));
    }
    if old.effort != new.effort {
        parts.push(format!(
            "effort {}",
            new.effort.as_deref().unwrap_or("default")
        ));
    }
    if old.permission != new.permission {
        parts.push(format!("permission {}", new.permission));
    }
    format!("From your next message: {}.", parts.join(", "))
}
