//! Core behaviour with fake storage, CLIs, git and GitHub.

mod agents;
mod archive;
mod asked;
mod baseline;
mod cli_update;
mod editor;
mod folders;
mod given;
mod held;
mod hosts;
mod known;
mod login;
mod mid_turn;
mod noted_edit;
mod publish;
mod questions;
mod remember;
mod repo;
mod reviewed;
mod rewind;
mod stats;
mod submissions;
mod todos;
mod tools;
mod turns;
mod update;
mod workspaces;

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use leon_domain::{
    BackendKind, Conversation, ConversationId, ConversationSettings, Entry, Flow, FlowId, Project,
    ProjectId, Settings, Status, TimedEntry,
};
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};

use crate::ports::{
    AgentDefinition, BackendChannel, BackendCommand, BackendEvent, BackendOptions, Backends,
    Catalog, NewConversation, PortError, SessionSpec, Storage,
};
use crate::{CoreHandle, Intent, Ports, Snapshot, start};

#[derive(Default)]
struct FakeStorage {
    fail_conversation: std::sync::atomic::AtomicBool,
    fail_list: bool,
    fail_delete: Mutex<bool>,
    fail_update_flow: Mutex<bool>,
    projects: Mutex<Vec<Project>>,
    flows: Mutex<Vec<Flow>>,
    conversations: Mutex<Vec<Conversation>>,
    entries: Mutex<HashMap<ConversationId, Vec<TimedEntry>>>,
    folded: Mutex<std::collections::BTreeSet<String>>,
    game_best: Mutex<u32>,
    clone_parent: Mutex<Option<PathBuf>>,
    todos: Mutex<Vec<leon_domain::Todo>>,
    noted: Mutex<Vec<leon_domain::Noted>>,
    plan_usage: Mutex<Vec<leon_domain::PlanUsage>>,
    reviewed: Mutex<Vec<leon_domain::Reviewed>>,
    waiting: Mutex<std::collections::BTreeMap<ConversationId, crate::ports::WaitingFor>>,
    fail_waiting: std::sync::atomic::AtomicBool,
    fail_asked: std::sync::atomic::AtomicBool,
    fail_update_noted: std::sync::atomic::AtomicBool,
    fail_set_undone: std::sync::atomic::AtomicBool,
    asked: Mutex<std::collections::BTreeMap<ConversationId, Vec<leon_domain::AskedQuestion>>>,
    bindings: Mutex<Vec<leon_domain::Binding>>,
}

impl Storage for FakeStorage {
    fn list_projects(&self) -> Result<Vec<Project>, PortError> {
        Ok(self.projects.lock().unwrap().clone())
    }
    fn add_project(&self, name: &str, path: &Path, _now: i64) -> Result<Project, PortError> {
        let mut projects = self.projects.lock().unwrap();
        let id = ProjectId(i64::try_from(projects.len()).unwrap() + 1);
        let project = Project {
            id,
            name: name.into(),
            path: path.into(),
            collapsed: false,
        };
        projects.push(project.clone());
        Ok(project)
    }
    fn set_project_order(&self, order: &[ProjectId]) -> Result<(), PortError> {
        self.projects
            .lock()
            .unwrap()
            .sort_by_key(|p| order.iter().position(|id| *id == p.id));
        Ok(())
    }
    fn set_todo_order(&self, order: &[FlowId]) -> Result<(), PortError> {
        for f in self.flows.lock().unwrap().iter_mut() {
            if let Some(at) = order.iter().position(|id| *id == f.id) {
                f.todo_position = i64::try_from(at).unwrap();
            }
        }
        Ok(())
    }
    fn set_project_collapsed(&self, id: ProjectId, collapsed: bool) -> Result<(), PortError> {
        for p in self
            .projects
            .lock()
            .unwrap()
            .iter_mut()
            .filter(|p| p.id == id)
        {
            p.collapsed = collapsed;
        }
        Ok(())
    }
    fn todos(&self) -> Result<Vec<leon_domain::Todo>, PortError> {
        Ok(self.todos.lock().unwrap().clone())
    }
    fn plan_usage(&self) -> Result<Vec<leon_domain::PlanUsage>, PortError> {
        Ok(self.plan_usage.lock().unwrap().clone())
    }
    fn save_plan_usage(&self, usage: &leon_domain::PlanUsage) -> Result<(), PortError> {
        let mut all = self.plan_usage.lock().unwrap();
        all.retain(|u| u.backend != usage.backend);
        all.push(usage.clone());
        Ok(())
    }
    fn waiting(&self) -> Result<Vec<(ConversationId, crate::ports::WaitingFor)>, PortError> {
        Ok(self.waiting.lock().unwrap().clone().into_iter().collect())
    }
    fn save_waiting(
        &self,
        id: ConversationId,
        waiting: &crate::ports::WaitingFor,
    ) -> Result<(), PortError> {
        if self.fail_waiting.load(std::sync::atomic::Ordering::Relaxed) {
            return Err(PortError::new(
                "saving the waiting messages",
                "write failed",
            ));
        }
        let mut all = self.waiting.lock().unwrap();
        if waiting == &crate::ports::WaitingFor::default() {
            all.remove(&id);
        } else {
            all.insert(id, waiting.clone());
        }
        Ok(())
    }
    fn asked(&self) -> Result<Vec<(ConversationId, Vec<leon_domain::AskedQuestion>)>, PortError> {
        Ok(self.asked.lock().unwrap().clone().into_iter().collect())
    }
    fn save_asked(
        &self,
        id: ConversationId,
        asked: &[leon_domain::AskedQuestion],
    ) -> Result<(), PortError> {
        if self.fail_asked.load(std::sync::atomic::Ordering::Relaxed) {
            return Err(PortError::new("saving the questions asked", "write failed"));
        }
        let mut all = self.asked.lock().unwrap();
        if asked.is_empty() {
            all.remove(&id);
        } else {
            all.insert(id, asked.to_vec());
        }
        Ok(())
    }
    fn reviewed_files(&self) -> Result<Vec<leon_domain::Reviewed>, PortError> {
        Ok(self.reviewed.lock().unwrap().clone())
    }
    fn set_reviewed(&self, file: &leon_domain::Reviewed, reviewed: bool) -> Result<(), PortError> {
        let mut all = self.reviewed.lock().unwrap();
        all.retain(|r| (&r.folder, r.tab, &r.path) != (&file.folder, file.tab, &file.path));
        if reviewed {
            all.push(file.clone());
        }
        Ok(())
    }
    fn add_todo(
        &self,
        flow: FlowId,
        (when, what): (&str, &str),
        by: Option<ConversationId>,
        now: i64,
    ) -> Result<leon_domain::Todo, PortError> {
        let mut todos = self.todos.lock().unwrap();
        let todo = leon_domain::Todo {
            id: leon_domain::TodoId(i64::try_from(todos.len()).unwrap() + 1),
            flow,
            when: when.into(),
            what: what.into(),
            done: false,
            by,
            added_at: now,
        };
        todos.push(todo.clone());
        Ok(todo)
    }
    fn edit_todo(
        &self,
        id: leon_domain::TodoId,
        (when, what): (&str, &str),
    ) -> Result<(), PortError> {
        for todo in self.todos.lock().unwrap().iter_mut().filter(|t| t.id == id) {
            (todo.when, todo.what) = (when.into(), what.into());
        }
        Ok(())
    }
    fn remove_todo(&self, id: leon_domain::TodoId) -> Result<(), PortError> {
        self.todos.lock().unwrap().retain(|t| t.id != id);
        Ok(())
    }
    fn restore_todo(&self, todo: &leon_domain::Todo) -> Result<(), PortError> {
        crate::todos::put_back(&mut self.todos.lock().unwrap(), todo.clone());
        Ok(())
    }
    fn noted(&self) -> Result<Vec<leon_domain::Noted>, PortError> {
        Ok(self.noted.lock().unwrap().clone())
    }
    fn add_noted(&self, noted: leon_domain::Noted) -> Result<leon_domain::Noted, PortError> {
        let mut all = self.noted.lock().unwrap();
        let noted = leon_domain::Noted {
            id: leon_domain::NotedId(i64::try_from(all.len()).unwrap() + 1),
            ..noted
        };
        all.push(noted.clone());
        Ok(noted)
    }
    fn set_undone(&self, id: leon_domain::NotedId) -> Result<(), PortError> {
        if self
            .fail_set_undone
            .load(std::sync::atomic::Ordering::Relaxed)
        {
            return Err(PortError::new("marking a note undone", "write failed"));
        }
        for n in self.noted.lock().unwrap().iter_mut().filter(|n| n.id == id) {
            n.undone = true;
        }
        Ok(())
    }
    fn update_noted(&self, noted: &leon_domain::Noted) -> Result<(), PortError> {
        if self
            .fail_update_noted
            .load(std::sync::atomic::Ordering::Relaxed)
        {
            return Err(PortError::new("updating what a flow noted", "write failed"));
        }
        for n in self
            .noted
            .lock()
            .unwrap()
            .iter_mut()
            .filter(|n| n.id == noted.id)
        {
            n.clone_from(noted);
        }
        Ok(())
    }
    fn set_todo_done(&self, id: leon_domain::TodoId, done: bool) -> Result<(), PortError> {
        for todo in self.todos.lock().unwrap().iter_mut().filter(|t| t.id == id) {
            todo.done = done;
        }
        Ok(())
    }
    fn folded_groups(&self) -> Result<Vec<String>, PortError> {
        Ok(self.folded.lock().unwrap().iter().cloned().collect())
    }
    fn game_best(&self) -> Result<u32, PortError> {
        Ok(*self.game_best.lock().unwrap())
    }
    fn clone_parent(&self) -> Result<Option<PathBuf>, PortError> {
        Ok(self.clone_parent.lock().unwrap().clone())
    }
    fn save_clone_parent(&self, parent: &Path) -> Result<(), PortError> {
        *self.clone_parent.lock().unwrap() = Some(parent.to_owned());
        Ok(())
    }
    fn save_game_best(&self, best: u32) -> Result<(), PortError> {
        *self.game_best.lock().unwrap() = best;
        Ok(())
    }
    fn set_folded_group(&self, key: &str, folded: bool) -> Result<(), PortError> {
        let mut set = self.folded.lock().unwrap();
        if folded {
            set.insert(key.to_owned());
        } else {
            set.remove(key);
        }
        Ok(())
    }
    fn remove_project(&self, id: ProjectId) -> Result<(), PortError> {
        let mut projects = self.projects.lock().unwrap();
        if let Some(gone) = projects.iter().find(|p| p.id == id) {
            self.bindings
                .lock()
                .unwrap()
                .retain(|b| b.workspace != id && !b.folder.starts_with(&gone.path));
        }
        projects.retain(|p| p.id != id);
        self.flows.lock().unwrap().retain(|c| c.project != id);
        Ok(())
    }
    fn bindings(&self) -> Result<Vec<leon_domain::Binding>, PortError> {
        Ok(self.bindings.lock().unwrap().clone())
    }
    fn bind(&self, binding: &leon_domain::Binding) -> Result<(), PortError> {
        let mut all = self.bindings.lock().unwrap();
        all.retain(|b| (b.workspace, &b.member) != (binding.workspace, &binding.member));
        all.push(binding.clone());
        Ok(())
    }
    fn unbind(&self, workspace: ProjectId, member: &str) -> Result<(), PortError> {
        self.bindings
            .lock()
            .unwrap()
            .retain(|b| b.workspace != workspace || b.member != member);
        Ok(())
    }
    fn list_flows(&self) -> Result<Vec<Flow>, PortError> {
        Ok(self.flows.lock().unwrap().clone())
    }
    fn list_conversations(&self) -> Result<Vec<Conversation>, PortError> {
        if self.fail_list {
            return Err(PortError::new("listing conversations", "read failed"));
        }
        Ok(self.conversations.lock().unwrap().clone())
    }
    fn create_flow(&self, project: ProjectId, title: &str, now: i64) -> Result<Flow, PortError> {
        let mut list = self.flows.lock().unwrap();
        let c = Flow {
            id: FlowId(i64::try_from(list.len()).unwrap() + 1),
            project,
            title: title.into(),
            pinned: false,
            archived: None,
            unread: false,
            updated_at: now,
            folders: Vec::new(),
            links: Vec::new(),
            after: Vec::new(),
            todo_position: 0,
            map: false,
        };
        list.push(c.clone());
        Ok(c)
    }
    fn update_flow(&self, c: &Flow) -> Result<(), PortError> {
        if *self.fail_update_flow.lock().unwrap() {
            return Err(PortError::new("saving a flow", "write failed"));
        }
        let mut list = self.flows.lock().unwrap();
        if let Some(slot) = list.iter_mut().find(|x| x.id == c.id) {
            *slot = c.clone();
        }
        Ok(())
    }
    fn delete_flow(&self, id: FlowId) -> Result<(), PortError> {
        if *self.fail_delete.lock().unwrap() {
            return Err(PortError::new("deleting a flow", "write failed"));
        }
        self.flows.lock().unwrap().retain(|c| c.id != id);
        Ok(())
    }
    fn create_conversation(&self, new: &NewConversation) -> Result<Conversation, PortError> {
        if self
            .fail_conversation
            .load(std::sync::atomic::Ordering::Relaxed)
        {
            return Err(PortError::new("creating a conversation", "write failed"));
        }
        let mut list = self.conversations.lock().unwrap();
        let s = Conversation {
            id: ConversationId(i64::try_from(list.len()).unwrap() + 1),
            flow: new.flow,
            started_by: new.started_by,
            continues: new.continues,
            settings: new.settings.clone(),
            working_dir: new.working_dir.clone(),
            cli_session: None,
            unread: false,
            folder: None,
            tab_closed: false,
            failed: false,
            stopped: false,
        };
        list.push(s.clone());
        Ok(s)
    }
    fn delete_conversation(&self, id: ConversationId) -> Result<(), PortError> {
        self.conversations.lock().unwrap().retain(|c| c.id != id);
        Ok(())
    }
    fn update_conversation(&self, s: &Conversation) -> Result<(), PortError> {
        let mut list = self.conversations.lock().unwrap();
        if let Some(slot) = list.iter_mut().find(|x| x.id == s.id) {
            *slot = s.clone();
        }
        Ok(())
    }
    fn append_entry(
        &self,
        conversation: ConversationId,
        entry: &TimedEntry,
    ) -> Result<(), PortError> {
        self.entries
            .lock()
            .unwrap()
            .entry(conversation)
            .or_default()
            .push(entry.clone());
        Ok(())
    }
    fn replace_entries(
        &self,
        conversation: ConversationId,
        entries: &[TimedEntry],
    ) -> Result<(), PortError> {
        self.entries
            .lock()
            .unwrap()
            .insert(conversation, entries.to_vec());
        Ok(())
    }
    fn entries(&self, conversation: ConversationId) -> Result<Vec<TimedEntry>, PortError> {
        Ok(self
            .entries
            .lock()
            .unwrap()
            .get(&conversation)
            .cloned()
            .unwrap_or_default())
    }
}

/// One started CLI: what it was started with, the commands it got, and a
/// sender to play its events.
struct Started {
    spec: SessionSpec,
    commands: UnboundedReceiver<BackendCommand>,
    events: UnboundedSender<BackendEvent>,
}

#[derive(Default)]
struct FakeBackends {
    started: Mutex<Vec<Started>>,
    /// CLIs still running from before Leon started (I24), and whether each
    /// was in a turn.
    held: Mutex<Vec<(ConversationId, bool)>>,
    /// What `title` answers; `None`: it fails.
    title: Mutex<Option<String>>,
    /// Copilot CLI's connectors wait for this, to test a slow CLI.
    copilot_answers: std::sync::atomic::AtomicBool,
    /// The conversations whose leftovers were removed, and their sessions.
    discarded: Mutex<Vec<(ConversationId, Option<crate::ports::CliSession>)>>,
    /// What Claude Code lists as its models (I31); `None`: it cannot tell.
    claude_models: Mutex<Option<Vec<crate::ports::ModelOption>>>,
    /// The Codex installed (DOCTOR-4); `None`: not installed. Its installer
    /// and its update install 0.174.0, which offers `gpt-6.2-sol`.
    codex_version: Mutex<Option<String>>,
    /// How many times Codex's installer ran.
    installs: std::sync::atomic::AtomicUsize,
    /// When set, Codex's installer runs until it receives.
    install_gate: Mutex<Option<std::sync::mpsc::Receiver<()>>>,
    /// Codex's installer fails, as a failed download does.
    install_fails: std::sync::atomic::AtomicBool,
    /// Codex's installer succeeds into a folder not on `PATH`.
    install_lost: std::sync::atomic::AtomicBool,
    /// Codex's update succeeds but changes nothing: another install comes
    /// first on `PATH`.
    update_stuck: std::sync::atomic::AtomicBool,
    /// Codex is found, but its `--version` fails.
    version_fails: std::sync::atomic::AtomicBool,
    /// When set, Codex's `--version` answers what it read once it
    /// receives, as a slow one does.
    version_gate: Mutex<Option<std::sync::mpsc::Receiver<()>>>,
    /// The gated `--version` answered.
    version_late: std::sync::atomic::AtomicBool,
    /// How many times the doctor's checks ran.
    doctor_runs: std::sync::atomic::AtomicUsize,
    /// When set, the doctor's checks run until it receives.
    doctor_gate: Mutex<Option<std::sync::mpsc::Receiver<()>>>,
    /// A CLI that cannot start.
    fail_start: std::sync::atomic::AtomicBool,
}

impl Backends for FakeBackends {
    fn start(&self, spec: SessionSpec) -> Result<BackendChannel, PortError> {
        if self.fail_start.load(std::sync::atomic::Ordering::Relaxed) {
            return Err(PortError::new("starting the CLI", "not installed"));
        }
        let (commands, command_rx) = unbounded_channel();
        let (event_tx, events) = unbounded_channel();
        self.started.lock().unwrap().push(Started {
            spec,
            commands: command_rx,
            events: event_tx,
        });
        Ok(BackendChannel { commands, events })
    }
    fn models(&self, backend: BackendKind) -> Option<Vec<crate::ports::ModelOption>> {
        match backend {
            BackendKind::ClaudeCode => self.claude_models.lock().unwrap().clone(),
            BackendKind::Codex => {
                (self.codex_version.lock().unwrap().as_deref() == Some("0.174.0")).then(|| {
                    vec![crate::ports::ModelOption {
                        id: "gpt-6.2-sol".into(),
                        label: "GPT-6.2-Sol".into(),
                        aliases: Vec::new(),
                        efforts: Vec::new(),
                    }]
                })
            }
            BackendKind::CopilotCli => None,
        }
    }
    fn version(&self, backend: BackendKind) -> Result<Option<String>, PortError> {
        if backend != BackendKind::Codex {
            return Ok(None);
        }
        if self.version_fails.load(std::sync::atomic::Ordering::SeqCst) {
            return Err(PortError::new("reading a CLI's version", "timed out"));
        }
        let version = self.codex_version.lock().unwrap().clone();
        let gate = self.version_gate.lock().unwrap().take();
        if let Some(gate) = gate {
            gate.recv().unwrap();
            self.version_late
                .store(true, std::sync::atomic::Ordering::SeqCst);
        }
        Ok(version)
    }
    fn install(&self, backend: BackendKind) -> Result<String, PortError> {
        assert_eq!(backend, BackendKind::Codex);
        self.installs
            .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        let gate = self.install_gate.lock().unwrap().take();
        if let Some(gate) = gate {
            gate.recv().unwrap();
        }
        if self.install_fails.load(std::sync::atomic::Ordering::SeqCst) {
            return Err(PortError::new(
                "installing a CLI",
                "curl: (6) Could not resolve host: chatgpt.com",
            ));
        }
        if !self.install_lost.load(std::sync::atomic::Ordering::SeqCst) {
            *self.codex_version.lock().unwrap() = Some("0.174.0".into());
        }
        Ok("Installed 0.174.0".into())
    }
    fn update(&self, backend: BackendKind) -> Result<String, PortError> {
        assert_eq!(backend, BackendKind::Codex);
        if !self.update_stuck.load(std::sync::atomic::Ordering::SeqCst) {
            *self.codex_version.lock().unwrap() = Some("0.174.0".into());
        }
        Ok("Updated to 0.174.0".into())
    }
    fn discard(&self, id: ConversationId, session: Option<crate::ports::CliSession>) {
        self.discarded.lock().unwrap().push((id, session));
    }
    /// Codex tells its plan without a turn: no window, 900 credits.
    fn plan_usage(&self, backend: BackendKind) -> Option<crate::ports::PlanSaid> {
        (backend == BackendKind::Codex).then(|| (Vec::new(), Some("900".to_owned())))
    }
    /// A pasted image is saved under its conversation; a dropped file named
    /// `broken` cannot be read.
    fn save_image(
        &self,
        id: ConversationId,
        image: &crate::ports::Image,
    ) -> Result<PathBuf, PortError> {
        match image {
            crate::ports::Image::Pasted { ext, .. } => {
                Ok(PathBuf::from(format!("/data/images/{}/1.{ext}", id.0)))
            }
            crate::ports::Image::File(path) if path.ends_with("broken") => {
                Err(PortError::new("saving an image", "no such file"))
            }
            crate::ports::Image::File(path) => {
                Ok(PathBuf::from(format!("/data/images/{}", id.0)).join(path.file_name().unwrap()))
            }
        }
    }
    fn held(&self) -> Vec<ConversationId> {
        self.held
            .lock()
            .unwrap()
            .iter()
            .map(|(id, _)| *id)
            .collect()
    }
    fn attach(&self, spec: SessionSpec) -> Option<crate::ports::Attached> {
        let busy = self
            .held
            .lock()
            .unwrap()
            .iter()
            .find(|(id, _)| *id == spec.conversation)?
            .1;
        let channel = self.start(spec).ok()?;
        Some(crate::ports::Attached { channel, busy })
    }
    fn options(&self, _backend: BackendKind) -> BackendOptions {
        BackendOptions::default()
    }
    fn title(&self, _backend: BackendKind, _message: &str) -> Result<String, PortError> {
        self.title
            .lock()
            .unwrap()
            .clone()
            .ok_or_else(|| PortError::new("writing a title", "no title in this test"))
    }
    fn connectors(&self, backend: BackendKind) -> leon_domain::CliConnectors {
        if backend == BackendKind::CopilotCli {
            for _ in 0..400 {
                if self
                    .copilot_answers
                    .load(std::sync::atomic::Ordering::SeqCst)
                {
                    break;
                }
                std::thread::sleep(Duration::from_millis(5));
            }
        }
        leon_domain::CliConnectors {
            backend,
            connectors: vec![leon_domain::Connector {
                name: format!("{}_server", backend.id()),
                kind: leon_domain::ConnectorKind::Server,
                state: leon_domain::ConnectorState::On,
                detail: "node".into(),
            }],
            problem: None,
        }
    }
    fn doctor(&self) -> Vec<leon_domain::DoctorSection> {
        self.doctor_runs
            .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        let gate = self.doctor_gate.lock().unwrap().take();
        if let Some(gate) = gate {
            gate.recv().unwrap();
        }
        vec![leon_domain::DoctorSection {
            title: "Codex".into(),
            checks: vec![leon_domain::DoctorCheck::new(
                leon_domain::Health::Problem,
                "Logged in",
                "no",
            )],
        }]
    }
}

struct FakeCatalog;

impl Catalog for FakeCatalog {
    /// League's folder has the skill `release`.
    fn skills(&self, project: &Path) -> Vec<crate::ports::SkillFile> {
        (project == Path::new("/docs/league"))
            .then(|| crate::ports::SkillFile {
                name: "release".into(),
                file: PathBuf::from("/docs/league/.agents/skills/release/SKILL.md"),
                folder: Some(PathBuf::from("/docs/league/.agents/skills/release")),
                from_source: false,
            })
            .into_iter()
            .collect()
    }
    fn folders(&self) -> Vec<crate::ports::AgentFolder> {
        Vec::new()
    }
    fn instructions(&self) -> Option<crate::ports::SharedInstructions> {
        Some(crate::ports::SharedInstructions {
            file: PathBuf::from("/home/u/.agents/AGENTS.md"),
            text: "Be brief.".into(),
        })
    }
    fn commands(&self, _project: &Path) -> Vec<crate::ports::SlashCommand> {
        Vec::new()
    }
    fn sources(&self) -> Vec<crate::ports::Source> {
        Vec::new()
    }
    fn doctor(&self) -> Vec<leon_domain::DoctorCheck> {
        Vec::new()
    }
    fn agents(&self, _project: &Path) -> Vec<AgentDefinition> {
        vec![
            AgentDefinition {
                name: "planner".into(),
                description: "Plans".into(),
                instructions: "Plan carefully.".into(),
                ..Default::default()
            },
            AgentDefinition {
                name: "coder".into(),
                description: "Codes".into(),
                instructions: "Code carefully.".into(),
                ..Default::default()
            },
        ]
    }
}

/// Ports with fake catalog, git and GitHub around the given storage and CLIs.
fn ports(storage: Arc<dyn Storage>, backends: Arc<dyn Backends>) -> Ports {
    Ports {
        storage,
        backends,
        catalog: Arc::new(FakeCatalog),
        git: Arc::new(repo::FakeGit::default()),
        github: Arc::new(repo::FakeGitHub::default()),
        gitlab: Arc::new(hosts::MissingHost(leon_domain::Host::GitLab)),
        app_tools: Some(Arc::new(agents::FakeTools)),
        shared_tools: Arc::new(tools::FakeShared::default()),
        config: Arc::new(tools::FakeConfig::default()),
        clock: || 1_000,
        reread_path: cli_update::reread_path,
        about: Arc::new(|| {
            vec![leon_domain::DoctorCheck::new(
                leon_domain::Health::Info,
                "Version",
                "Leon 0.1.0",
            )]
        }),
        updater: Arc::new(update::FakeUpdater::default()),
        editors: Arc::new(editor::FakeEditors::default()),
        workspace_files: Arc::new(workspaces::FakeFiles::default()),
    }
}

struct Harness {
    core: CoreHandle,
    storage: Arc<FakeStorage>,
    backends: Arc<FakeBackends>,
    git: Arc<repo::FakeGit>,
}

fn settings(backend: BackendKind) -> ConversationSettings {
    ConversationSettings {
        backend,
        agent: Some("planner".into()),
        model: None,
        effort: None,
        permission: "auto".into(),
    }
}

fn harness() -> Harness {
    harness_with_config(Arc::new(tools::FakeConfig::default()))
}

fn harness_with_config(config: Arc<dyn crate::ports::ConfigFile>) -> Harness {
    let storage = Arc::new(FakeStorage::default());
    storage
        .add_project("api", Path::new("/code/api"), 0)
        .unwrap();
    let backends = Arc::new(FakeBackends::default());
    let git = Arc::new(repo::FakeGit::default());
    let core = start(
        &tokio::runtime::Handle::current(),
        Ports {
            config,
            git: Arc::clone(&git) as Arc<dyn crate::ports::Git>,
            ..ports(
                Arc::clone(&storage) as Arc<dyn Storage>,
                Arc::clone(&backends) as Arc<dyn Backends>,
            )
        },
        Settings::default(),
    );
    Harness {
        core,
        storage,
        backends,
        git,
    }
}

async fn until(core: &CoreHandle, what: &str, check: impl Fn(&Snapshot) -> bool) -> Arc<Snapshot> {
    let mut rx = core.subscribe();
    match tokio::time::timeout(Duration::from_secs(2), rx.wait_for(|s| check(s))).await {
        Ok(Ok(s)) => Arc::clone(&s),
        _ => panic!("timed out waiting for: {what}"),
    }
}

async fn started(h: &Harness, count: usize) {
    for _ in 0..200 {
        if h.backends.started.lock().unwrap().len() >= count {
            return;
        }
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    panic!("the CLI was not started");
}

fn emit(h: &Harness, index: usize, event: BackendEvent) {
    h.backends.started.lock().unwrap()[index]
        .events
        .send(event)
        .unwrap();
}

async fn next_command(h: &Harness, index: usize) -> BackendCommand {
    for _ in 0..200 {
        if let Ok(c) = h.backends.started.lock().unwrap()[index]
            .commands
            .try_recv()
        {
            return c;
        }
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    panic!("no command reached the CLI");
}

fn entries(s: &Snapshot, conversation: ConversationId) -> Vec<Entry> {
    s.transcripts
        .get(&conversation)
        .map_or_default(|t| t.entries.iter().map(|e| e.entry.clone()).collect())
}

async fn new_flow(h: &Harness, backend: BackendKind) -> ConversationId {
    until(&h.core, "loaded", |s| s.loaded).await;
    h.core.send(Intent::NewFlow {
        project: ProjectId(1),
        settings: settings(backend),
        text: "Fix the retry bug".into(),
        images: Vec::new(),
        issue: Some(leon_domain::GhRef::issue("acme/api", 12)),
    });
    let s = until(&h.core, "conversation", |s| !s.flows.is_empty()).await;
    // The issue it was started for is kept with it (GH-2).
    assert_eq!(
        s.flows[0].flow.links,
        [leon_domain::GhRef::issue("acme/api", 12)]
    );
    started(h, 1).await;
    s.flows[0].conversations[0]
}
