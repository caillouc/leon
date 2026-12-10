//! The window's root view: owns the UI-only state (what is selected, which
//! picker is open) and renders the three panes from the core's snapshot.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::Instant;

use gpui::{
    AnyElement, App, Context, Entity, Focusable, FollowMode, IntoElement, ListAlignment, ListState,
    Render, SharedString, Subscription, Task, Window, div, prelude::*, px,
};
use gpui_component::input::{InputEvent, InputState, TextareaState};
use leon_core::{CoreHandle, Intent, Snapshot};
use leon_domain::{BackendKind, ConversationId, ConversationSettings, FlowId, ProjectId};

use crate::flow::FlowState;
use crate::github::GhList;
use crate::panes::Side;
use crate::right::RightState;
use crate::theme;

/// What the main pane shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Screen {
    Nothing,
    Flow(FlowId),
    NewFlow,
    /// My issues or my pull requests (GH-2, GH-3).
    GitHub(GhList),
    /// What works and what needs setting up.
    Doctor,
    /// What each CLI is connected to (TOOLS-1).
    Tools,
    /// The user's settings (SETTINGS-1).
    Settings,
    /// Every flow's to-dos (TODO-3).
    Todos,
    /// The repositories the user is a member of (HOST-2).
    Repositories,
    /// A Project workspace's page (PW-15).
    ProjectWorkspace(ProjectId),
    /// Everything a Project workspace knows, file by file (PW-20).
    Known(ProjectId),
}

/// The tab shown for a flow (FLOW-3): its diagram, one of its conversations,
/// or the form starting another.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Tab {
    Flow,
    Conversation(ConversationId),
    /// The form starting another conversation in the flow (FLOW-7).
    New,
}

/// Choices in the new-flow form.
#[derive(Debug, Clone)]
pub(crate) struct NewForm {
    pub project: Option<ProjectId>,
    pub settings: ConversationSettings,
    /// The issue the flow is started for (GH-2).
    pub issue: Option<leon_domain::GhRef>,
    /// In a flow: the folder picked for the new conversation (FLOW-7).
    pub folder: Option<std::path::PathBuf>,
    /// The user changed the agent, a setting or the folder since the last
    /// Start: they stay with the message being written (CONV-1).
    pub changed: bool,
}

/// Root view of the window.
pub struct Workspace {
    pub(crate) core: CoreHandle,
    pub(crate) snapshot: Arc<Snapshot>,
    pub(crate) screen: Screen,
    pub(crate) tabs: HashMap<FlowId, Tab>,
    pub(crate) composer: Entity<TextareaState>,
    /// The workspace's own focus, so shortcuts work with no text box focused.
    pub(crate) focus: gpui::FocusHandle,
    /// What the message box shows while empty: the suggestion, if any.
    pub(crate) composer_placeholder: SharedString,
    pub(crate) form_text: Entity<TextareaState>,
    pub(crate) search: Entity<InputState>,
    /// A question card's own answer, typed in the card (CONV-9).
    pub(crate) own_answer: Entity<InputState>,
    /// The to-dos' box and list (TODO-1..TODO-3).
    pub(crate) todos: crate::todos_view::TodoState,
    /// The flow being renamed in the left pane, its input, and the
    /// subscription that saves on Enter.
    pub(crate) rename: Option<(FlowId, Entity<InputState>, Subscription)>,
    /// The left-pane row whose right-click menu is open, and where.
    pub(crate) row_menu: Option<(crate::row_menu::MenuFor, gpui::Point<gpui::Pixels>)>,
    /// The menu over text selected with the mouse (CONV-22).
    pub(crate) quote_menu: Option<crate::quote_menu::QuoteMenu>,
    /// A project being dragged, and the place it would take: the left pane
    /// shows the projects in that order while the drag lasts (NAV-2).
    pub(crate) project_drag: Option<(leon_domain::ProjectId, usize)>,
    pub(crate) form: NewForm,
    pub(crate) open_picker: Option<SharedString>,
    pub(crate) show_archived: bool,
    /// Tool calls and long messages the user unfolded.
    pub(crate) expanded: HashSet<(ConversationId, usize)>,
    /// Answers whose tool calls the user unfolded, by their first entry
    /// (CONV-20).
    pub(crate) open_runs: HashSet<(ConversationId, usize)>,
    /// Long pastes waiting in the message box (CONV-12).
    pub(crate) put: crate::attach::Put,
    /// What was being written in the conversations not shown (CONV-1).
    pub(crate) drafts: crate::drafts::Drafts,
    /// The answers being written on each conversation's sheet (CONV-25).
    pub(crate) sheets: crate::answer_sheet::Sheets,
    /// The queued message being edited in each conversation's message box
    /// (CONV-19).
    pub(crate) queued_edit: HashMap<ConversationId, crate::queued::QueuedEdit>,
    /// The `/` list drawn last, by message box and the text it was drawn
    /// for; and the one Esc closed (QUAL-4).
    pub(crate) slash_open: Option<(gpui::EntityId, String)>,
    pub(crate) slash_closed: Option<(gpui::EntityId, String)>,
    /// The user's message being edited: sending goes back to before it
    /// (CONV-7, CONV-8).
    pub(crate) rewind: Option<(ConversationId, usize)>,
    pub(crate) lists: HashMap<ConversationId, (ListState, usize)>,
    pub(crate) right: RightState,
    pub(crate) flow: FlowState,
    pub(crate) panes: crate::panes::Panes,
    /// GitHub's folded sections the user opened.
    pub(crate) open_details: crate::markdown::OpenDetails,
    pub(crate) gh: crate::github::GhState,
    pub(crate) tools_form: crate::tools_view::ToolsForm,
    /// The Repositories page's search and picks (HOST-2).
    pub(crate) repos: crate::repositories_page::RepoState,
    /// The server typed for a GitLab login, and the page of the login
    /// running that was opened (I51).
    pub(crate) login_server: Entity<InputState>,
    pub(crate) login_page: Option<String>,
    pub(crate) settings_form: crate::settings_fold::SettingsForm,
    pub(crate) flash: crate::flash::Flash,
    /// The "Learned" item opened in full, to be read and edited (PW-14).
    pub(crate) learned_edit: Option<crate::learned_edit::LearnedEdit>,
    /// The form or attachment submission awaiting confirmation from the core.
    pub(crate) pending: Option<crate::drafts::Pending>,
    /// The Project workspace pages' own state (PW-15).
    pub(crate) members: crate::workspace_page::PageState,
    /// The flow last said to be read (an agent's tab on screen).
    pub(crate) reading: Option<ConversationId>,
    /// A conversation opened with an answer not read yet: its transcript
    /// shows the user's last message first, once loaded (CONV-15).
    pub(crate) open_at_mine: Option<ConversationId>,
    /// The flows and tabs visited, for back and forward (NAV-12).
    pub(crate) history: crate::history::History<crate::history::Place>,
    /// Each flow's agent tabs opened and closed (FLOW-3).
    pub(crate) flow_tabs: HashMap<FlowId, crate::flow_tabs::FlowTabs>,
    /// The tab row's scroll, back to its start when another tab opens.
    pub(crate) tab_scroll: gpui::ScrollHandle,
    pub(crate) shown_notifications: u64,
    /// The user's keys last bound (QUAL-6).
    pub(crate) applied_shortcuts: crate::keys::Applied,
    /// The action whose key Settings waits for, after a click on it.
    pub(crate) recording: Option<leon_domain::Shortcut>,
    /// Where the button went down, while a click may still be a click.
    press: crate::click_slop::Press,
    /// The left button in a transcript, which holds it still.
    pub(crate) grip: crate::steady::Grip,
    /// Whether the user is back on Leon since it went behind (NAV-4).
    pub(crate) present: crate::presence::Present,
    /// The game over the interface, while open (GAME-1), drawn by the
    /// window's root beside the workspace (`shell`); and what it tells:
    /// it ended, where the square stands.
    pub(crate) game: Option<Entity<crate::game::Game>>,
    pub(crate) game_watch: Vec<gpui::Subscription>,
    /// What is kept between games, in memory only, never saved: the best
    /// score since Leon started, what the views tell the game of what they
    /// draw (the flow diagram's area and boxes, as last drawn), where its
    /// card was dropped (GAME-1).
    pub(crate) game_kept: crate::game::Kept,
    started: Option<Instant>,
    _updates: Task<()>,
    _subscriptions: Vec<Subscription>,
}

impl Workspace {
    /// Builds the view and follows the core's snapshots.
    pub fn new(
        core: &CoreHandle,
        started: Instant,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        cx.set_global(crate::markdown::Core(core.clone()));
        crate::notify::on_click(cx.entity().downgrade(), window.window_handle(), cx);
        let mut snapshots = core.subscribe();
        let updates = cx.spawn_in(window, async move |this, cx| {
            while snapshots.changed().await.is_ok() {
                let next = Arc::clone(&snapshots.borrow_and_update());
                if !matches!(
                    cx.update(|window, cx| this.update(cx, |view, cx| {
                        // How long applying an update takes (SETTINGS-6).
                        let started = std::time::Instant::now();
                        view.on_snapshot(next, window, cx);
                        leon_core::perf::slow(
                            "applying an update",
                            started.elapsed(),
                            leon_core::perf::SLOW,
                        );
                    })),
                    Ok(Ok(()))
                ) {
                    break;
                }
            }
        });
        let composer = cx.new(|cx| {
            TextareaState::new(window, cx)
                .auto_grow(1, 10)
                .submit_on_enter(true)
                .placeholder(crate::suggestion::PLACEHOLDER)
        });
        let form_text = cx.new(|cx| {
            TextareaState::new(window, cx)
                .auto_grow(3, 12)
                .submit_on_enter(true)
                .placeholder("What should the agent do?")
        });
        let search = cx.new(|cx| InputState::new(window, cx).placeholder("Search flows"));
        let own_answer =
            cx.new(|cx| InputState::new(window, cx).placeholder("Or type your own answer…"));
        let (right, right_subscriptions) = RightState::new(window, cx);
        let (todos, todo_subscriptions) = crate::todos_view::TodoState::new(window, cx);
        let tools_form = crate::tools_view::ToolsForm::new(window, cx);
        let repos = crate::repositories_page::RepoState::new(window, cx);
        let login_server = Self::new_login_server(window, cx);
        let settings_form = crate::settings_fold::SettingsForm::new(window, cx);
        let mut subscriptions = vec![
            cx.subscribe_in(
                &composer,
                window,
                |this, _, event: &InputEvent, window, cx| match event {
                    InputEvent::PressEnter { shift: false, .. } => this.send_composer(window, cx),
                    // Queue shows only with something written (CONV-19).
                    InputEvent::Change => cx.notify(),
                    _ => {}
                },
            ),
            cx.subscribe_in(&form_text, window, |this, _, event: &InputEvent, _, cx| {
                if let InputEvent::PressEnter { shift: false, .. } = event {
                    this.submit_form(cx);
                }
            }),
            cx.subscribe_in(
                &own_answer,
                window,
                |this, _, event: &InputEvent, window, cx| {
                    if let InputEvent::PressEnter { .. } = event {
                        this.send_own_answer(window, cx);
                    }
                },
            ),
            cx.subscribe(&search, |_, _, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    cx.notify();
                }
            }),
        ];
        // Markdown styled as it is typed, the caret's line as typed (CONV-23).
        for input in [&composer, &form_text] {
            subscriptions.push(cx.observe_in(input, window, |_, input, window, cx| {
                crate::draft_markdown::restyle(&input, window, cx);
            }));
        }
        subscriptions.extend(right_subscriptions);
        subscriptions.extend(todo_subscriptions);
        subscriptions.push(Self::intercept_keys(cx));
        // An answer counts as seen only while this window is the active one,
        // and once the user is back on it (`presence`).
        subscriptions.push(cx.observe_window_activation(window, |this, window, _| {
            if !window.is_window_active() {
                crate::presence::leave(&this.present, &this.core);
                return;
            }
            // Back in front: a login made in a terminal shows (I51).
            let on_their_page = matches!(this.screen, Screen::Doctor | Screen::Repositories);
            if crate::host_login::reads_on_focus(on_their_page, this.snapshot.login.as_ref()) {
                this.core.send(Intent::ReadAccounts);
            }
        }));
        let snapshot = core.snapshot();
        let settings = snapshot.settings.defaults.settings();
        let gh = crate::github::GhState::new(window, cx);
        Self {
            core: core.clone(),
            snapshot,
            screen: Screen::Nothing,
            tabs: HashMap::new(),
            composer,
            focus: cx.focus_handle(),
            composer_placeholder: crate::suggestion::PLACEHOLDER.into(),
            form_text,
            search,
            own_answer,
            todos,
            rename: None,
            row_menu: None,
            quote_menu: None,
            project_drag: None,
            form: NewForm {
                project: None,
                settings,
                issue: None,
                folder: None,
                changed: false,
            },
            open_picker: None,
            show_archived: false,
            expanded: HashSet::new(),
            open_runs: HashSet::new(),
            put: crate::attach::Put::default(),
            drafts: crate::drafts::Drafts::default(),
            queued_edit: HashMap::new(),
            sheets: crate::answer_sheet::Sheets::default(),
            slash_open: None,
            slash_closed: None,
            rewind: None,
            lists: HashMap::new(),
            right,
            flow: FlowState::default(),
            panes: crate::panes::Panes::default(),
            open_details: crate::markdown::OpenDetails::default(),
            gh,
            tools_form,
            repos,
            login_server,
            login_page: None,
            settings_form,
            flash: crate::flash::Flash::default(),
            learned_edit: None,
            pending: None,
            members: crate::workspace_page::PageState::default(),
            reading: None,
            open_at_mine: None,
            history: crate::history::History::default(),
            flow_tabs: HashMap::new(),
            tab_scroll: gpui::ScrollHandle::new(),
            shown_notifications: 0,
            applied_shortcuts: None,
            recording: None,
            press: crate::click_slop::Press::default(),
            grip: crate::steady::Grip::default(),
            present: std::rc::Rc::new(std::cell::Cell::new(true)),
            game: None,
            game_watch: Vec::new(),
            game_kept: crate::game::Kept::default(),
            started: Some(started),
            _updates: updates,
            _subscriptions: subscriptions,
        }
    }

    fn on_snapshot(&mut self, next: Arc<Snapshot>, window: &mut Window, cx: &mut Context<Self>) {
        let first_load = !self.snapshot.loaded && next.loaded;
        let submitted = self.snapshot.submission.0 != next.submission.0;
        self.snapshot = next;
        let best = &self.game_kept.best;
        best.set(best.get().max(self.snapshot.game_best));
        // The updated Leon starts once this one has ended (DOCTOR-3).
        if matches!(
            self.snapshot.leon.update,
            leon_domain::Update::Restarting(_)
        ) {
            cx.quit();
        }
        if submitted {
            self.submission_finished(window, cx);
        }
        self.learned_saved();
        self.known_opened(window, cx);
        self.show_notifications(first_load, cx);
        self.apply_shortcuts(cx);
        // Leon alone takes the powers chosen at once (GAME-2).
        if let Some(game) = self.game.clone() {
            let powers = crate::game::powers_of(&self.snapshot.settings.companion_powers);
            game.update(cx, |game, cx| game.set_alone_powers(powers, cx));
        }
        self.show_flash(cx);
        self.open_login_page(cx);
        // A Project workspace just created opens on its page (PW-4).
        if let Some(created) = self.members.creating.as_ref()
            && let Some(p) = self
                .snapshot
                .projects
                .iter()
                .find(|p| &p.path == created && self.snapshot.workspaces.contains_key(&p.id))
        {
            let id = p.id;
            self.members.creating = None;
            self.screen = Screen::ProjectWorkspace(id);
            self.core.send(Intent::View(None));
            self.core.send(Intent::ReadNumbers(id));
        }
        let gone = match self.screen {
            Screen::Flow(id) => self.snapshot.flow(id).is_none(),
            Screen::ProjectWorkspace(id) | Screen::Known(id) => {
                !self.snapshot.workspaces.contains_key(&id)
            }
            Screen::Nothing
            | Screen::NewFlow
            | Screen::GitHub(_)
            | Screen::Doctor
            | Screen::Tools
            | Screen::Settings
            | Screen::Todos
            | Screen::Repositories => false,
        };
        if gone {
            self.screen = Screen::Nothing;
        }
        cx.notify();
    }

    /// Shows a flow on its Flow tab (NAV-7, FLOW-4).
    pub(crate) fn select(&mut self, id: FlowId, cx: &mut Context<Self>) {
        // A flow's own diff stays with it; a pull request's, opened from
        // its drawer, keeps its own rule.
        if self
            .right
            .drawer
            .as_ref()
            .is_some_and(|d| d.flow.is_some_and(|f| f != id))
        {
            self.right.drawer = None;
        }
        self.screen = Screen::Flow(id);
        // On its Flow tab, or on the conversation the user started it with
        // (SETTINGS-3, FLOW-4); its other tabs stay.
        let first = self
            .snapshot
            .flow(id)
            .and_then(|f| opening_conversation(&f.conversations, self.snapshot.settings.open_on));
        match first {
            Some(c) => self.tabs.insert(id, Tab::Conversation(c)),
            None => self.tabs.remove(&id),
        };
        self.close_detail();
        self.open_picker = None;
        self.rename = None;
        self.row_menu = None;
        self.core.send(Intent::View(Some(id)));
        cx.notify();
    }

    /// The conversation shown for the selected flow; `None` when
    /// the Flow tab shows, which is where a flow opens (FLOW-4).
    pub(crate) fn current_conversation(&self) -> Option<ConversationId> {
        let Screen::Flow(id) = self.screen else {
            return None;
        };
        let flow = self.snapshot.flow(id)?;
        match self.tabs.get(&id) {
            Some(Tab::Conversation(s)) if flow.conversations.contains(s) => Some(*s),
            _ => None,
        }
    }

    /// Closes the issue or pull request drawer, if open.
    pub(crate) fn close_detail(&self) {
        if self.snapshot.detail.is_some() {
            self.core.send(Intent::ShowDetail(None));
        }
    }

    /// Shows the new-flow form, on `project` when given (CONV-2).
    pub(crate) fn show_new_flow(&mut self, project: Option<ProjectId>, cx: &mut Context<Self>) {
        self.close_detail();
        self.screen = Screen::NewFlow;
        self.open_picker = None;
        self.prepare_form(project);
        self.core.send(Intent::View(None));
        cx.notify();
    }

    /// Opens the new-flow form on `project` (when known). For an
    /// issue, the flow is linked to it and the message starts with
    /// `owner/name#12` and a blank line, the caret on it.
    pub(crate) fn open_new_flow(
        &mut self,
        project: Option<ProjectId>,
        issue: Option<leon_domain::GhRef>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.show_new_flow(project, cx);
        if let Some(issue) = issue {
            let message = format!("{}\n\n", issue.text());
            crate::message_input::write_in(&self.form_text, message, window, cx);
            self.form.issue = Some(issue);
        }
        self.form_text.focus_handle(cx).focus(window, cx);
    }

    pub(crate) fn add_project(cx: &mut Context<Self>) {
        Self::pick_folder(
            "Add project",
            |this, path| this.core.send(Intent::AddProject(path)),
            cx,
        );
    }

    /// Creates a Project workspace in a folder the user picks or creates,
    /// then opens its page (PW-4).
    pub(crate) fn create_project_workspace(cx: &mut Context<Self>) {
        Self::pick_folder(
            "Create Project workspace",
            |this, path| {
                this.members.creating = Some(path.clone());
                this.core.send(Intent::CreateWorkspace(path));
            },
            cx,
        );
    }

    /// Asks for a folder with the system's picker, which can also create
    /// one; `on_pick` gets it.
    pub(crate) fn pick_folder(
        prompt: &'static str,
        on_pick: impl Fn(&mut Self, std::path::PathBuf) + 'static,
        cx: &mut Context<Self>,
    ) {
        let paths = cx.prompt_for_paths(gpui::PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some(prompt.into()),
        });
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(paths))) = paths.await {
                for path in paths {
                    // The window gone, nothing waits for the folder.
                    let _ = this.update(cx, |this, cx| {
                        on_pick(this, path);
                        cx.notify();
                    });
                }
            }
        })
        .detach();
    }

    /// The transcript list of a conversation, kept in sync with its item count.
    pub(crate) fn list_for(
        &mut self,
        conversation: ConversationId,
        count: usize,
        streaming: bool,
    ) -> ListState {
        let entry = self.lists.entry(conversation).or_insert_with(|| {
            let state = ListState::new(0, ListAlignment::Bottom, px(400.));
            state.set_follow_mode(FollowMode::Tail);
            (state, 0)
        });
        let (state, known) = entry;
        if count > *known {
            state.splice(*known..*known, count - *known);
        } else if count < *known {
            state.reset(count);
        }
        if streaming && count > 0 {
            state.remeasure_items(count - 1..count);
        }
        *known = count;
        state.clone()
    }

    pub(crate) fn backend_options(&self, backend: BackendKind) -> leon_core::ports::BackendOptions {
        self.snapshot
            .options
            .get(&backend)
            .cloned()
            .unwrap_or_default()
    }
}

impl Render for Workspace {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // How long building the drawing takes (SETTINGS-6).
        let started = std::time::Instant::now();
        let drawn = self.draw(window, cx);
        leon_core::perf::slow(
            "building a redraw",
            started.elapsed(),
            leon_core::perf::SLOW,
        );
        drawn
    }
}

impl Workspace {
    /// The whole window's drawing.
    fn draw(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        // Drawn again: the views shown say again what is solid (GAME-1).
        *self.game_kept.objects.borrow_mut() = crate::game::Shapes::default();
        self.flow.shown = None;
        self.slash_open = None;
        if let Some(started) = self.started.take() {
            window.on_next_frame(move |_window, _cx| {
                tracing::info!(startup_ms = started.elapsed().as_millis(), "first frame");
            });
        }
        // An answer is read on its agent's tab, not on the Flow (NAV-4).
        let reading = self.current_conversation();
        if let Some(place) = crate::history::Place::of(self.screen, reading) {
            self.history.visit(place);
        }
        if reading != self.reading {
            // What was being written stays with its conversation.
            self.switch_draft(self.reading, reading, window, cx);
            self.reading = reading;
            self.core.send(Intent::Read(reading));
            // An answer not read yet is read from its start: the tab opens
            // at the user's last message (CONV-15).
            self.open_at_mine = reading.filter(|c| {
                self.snapshot
                    .conversations
                    .get(c)
                    .is_some_and(|s| s.conversation.unread)
            });
            // The tab opened goes first after Flow, in view.
            if let (Screen::Flow(id), Some(c)) = (self.screen, reading) {
                self.flow_tabs.entry(id).or_default().open(c);
                self.tab_scroll.set_offset(gpui::point(px(0.), px(0.)));
            }
        }
        let main: AnyElement = match self.screen {
            Screen::Nothing => crate::widgets::empty("Select a flow, or start a new one."),
            Screen::Flow(id) => self.render_flow_pane(id, window, cx),
            Screen::NewFlow => self.render_new_flow(None, window, cx),
            Screen::GitHub(list) => self.render_github_list(list, cx),
            Screen::Doctor => self.render_doctor(cx),
            Screen::Tools => self.render_tools(cx),
            Screen::Settings => self.render_settings(cx),
            Screen::Todos => self.render_todos(cx),
            Screen::Repositories => self.render_repositories(cx),
            Screen::ProjectWorkspace(id) => self.render_project_workspace(id, cx),
            Screen::Known(id) => self.render_known(id, cx),
        };
        let root = self.shortcut_handlers(div(), cx);
        root.size_full()
            .relative()
            .flex()
            .flex_row()
            .bg(theme::window())
            .text_color(theme::fg())
            .text_size(crate::theme::rem(13.))
            // First to hear the mouse: a click's small moves are not a drag.
            .child(crate::click_slop::guard(&self.press))
            .child(Self::watch_selection(cx))
            .on_mouse_move(cx.listener(|this, e, window, cx| this.resize_panes(e, window, cx)))
            // Leon alone (GAME-2): a click out of a text box takes the
            // keyboard back for Leon; one in a text box gives it the
            // keyboard after this, as usual.
            .capture_any_mouse_down(cx.listener(|this, _, window, cx| {
                if this.game.as_ref().is_some_and(|g| g.read(cx).is_alone()) {
                    this.focus.focus(window, cx);
                }
            }))
            .on_mouse_up(
                gpui::MouseButton::Left,
                cx.listener(|this, _, window, cx| {
                    this.panes.resizing = None;
                    this.finish_selection(window, cx);
                    // While a game runs, a click gives no text box the
                    // keyboard: it stays with the game (GAME-1); Leon alone
                    // lets text boxes have it (GAME-2).
                    if this.game.as_ref().is_some_and(|g| !g.read(cx).is_alone()) {
                        this.focus.focus(window, cx);
                    }
                }),
            )
            .child(self.render_left(window, cx))
            .child(Self::pane_handle(Side::Left, cx))
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .flex()
                    .flex_col()
                    // The user back on the main view reads it (NAV-4).
                    .child(crate::presence::watch(&self.present, &self.core))
                    // Leon alone in it scrolls its view (GAME-2).
                    .child(crate::widgets::probe(self.game_kept.main.clone()))
                    .child(main)
                    // Every flow's to-dos, at its top right (TODO-3).
                    .child(self.todos_corner(cx)),
            )
            // Only a flow has something there: other screens leave it
            // out, and a flow shows it again as it was.
            .when(self.right_shown(), |d| {
                d.child(Self::pane_handle(Side::Right, cx))
                    .child(self.render_right(window, cx))
            })
            .children({
                self.name_comment_host(window, cx);
                self.render_detail(cx)
            })
            .children(self.render_member_folders(cx))
            .children(self.render_learned_edit(cx))
            // Over the details: a pull request's changes open from its view.
            .children(self.render_drawer(window, cx))
            .children(self.render_row_menu(cx))
            .children(self.render_quote_menu(cx))
            .children(self.render_flash())
            .children(self.render_todo_undo(cx))
            .children(crate::clipboard::render_copied(cx))
    }
}

/// The conversation a flow opens on: the first, the user's, when the
/// settings say so or when it is the only one (no diagram for one agent);
/// `None`: its Flow tab.
fn opening_conversation(
    conversations: &[ConversationId],
    open_on: leon_domain::OpenOn,
) -> Option<ConversationId> {
    let first = conversations.first().copied();
    match open_on {
        leon_domain::OpenOn::Conversation => first,
        leon_domain::OpenOn::Flow => first.filter(|_| conversations.len() == 1),
    }
}

/// Text of a one-line input.
pub(crate) fn value_of(input: &Entity<InputState>, cx: &App) -> String {
    input.read(cx).value().to_string()
}

/// Text of a multi-line input.
pub(crate) fn text_of(input: &Entity<TextareaState>, cx: &App) -> String {
    input.read(cx).value().to_string()
}

#[cfg(test)]
mod tests {
    use leon_domain::{ConversationId, OpenOn};

    use super::opening_conversation;

    #[test]
    fn a_flow_of_one_agent_opens_on_it() {
        let (one, two) = (ConversationId(1), ConversationId(2));
        let cases: [(&[ConversationId], OpenOn, Option<ConversationId>); 6] = [
            (&[one], OpenOn::Flow, Some(one)),
            (&[one, two], OpenOn::Flow, None),
            (&[], OpenOn::Flow, None),
            (&[one], OpenOn::Conversation, Some(one)),
            (&[one, two], OpenOn::Conversation, Some(one)),
            (&[], OpenOn::Conversation, None),
        ];
        for (conversations, open_on, expected) in cases {
            assert_eq!(
                opening_conversation(conversations, open_on),
                expected,
                "{conversations:?} {open_on:?}"
            );
        }
    }
}
