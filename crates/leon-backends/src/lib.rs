//! Drives the coding CLIs (P2) and turns their output into
//! [`leon_core::ports::BackendEvent`]s.
//!
//! - Claude Code: `claude -p` with stream-json in and out.
//! - Codex: `codex app-server`, JSON-RPC over stdio.
//! - Copilot CLI: ACP (`copilot --acp`).
//!
//! Must not: depend on another adapter or on the UI; let a CLI-specific
//! field leave this crate.

mod acp;
mod ask;
mod bridge;
mod claude;
mod claude_ask;
mod claude_subagents;
mod codex;
mod conn;
mod connectors;
mod doctor;
mod holder;
mod images;
mod install;
mod limits;
mod mcp;
mod models;
mod options;
mod plan;
mod process;
mod rpc;
mod sessions;
mod summary;
mod title;
mod told;

pub use holder::hold;
use leon_core::ports::{
    Attached, BackendChannel, BackendEvent, BackendOptions, Backends, PortError, SearchPath,
    SessionSpec, inherited_path,
};
use leon_domain::{BackendKind, CliConnectors, DoctorCheck, DoctorSection, Health};

/// The real CLIs on this machine.
#[derive(Debug, Clone)]
pub struct Clis {
    path: SearchPath,
    /// Where Leon copies its generic skills for the CLIs (EXT-5); none in
    /// tests.
    skills: Option<std::path::PathBuf>,
    /// The holders the CLIs run under, so they outlive Leon (I24); none in
    /// tests: the CLIs are Leon's own children there.
    holders: Option<conn::Holders>,
    /// The user's home, where the CLIs keep their sessions: a deleted
    /// conversation's goes with it (NAV-8); none in tests.
    home: Option<std::path::PathBuf>,
    /// Where the images of messages are kept, a folder per conversation
    /// (CONV-18, I27); none in tests.
    images: Option<std::path::PathBuf>,
}

impl Clis {
    /// Runs the CLIs with the `PATH` that `path` gives.
    pub fn new(path: SearchPath) -> Self {
        Self {
            path,
            skills: None,
            holders: None,
            home: None,
            images: None,
        }
    }

    /// Keeps the images of messages in a folder of `root` per conversation
    /// (CONV-18, I27).
    #[must_use]
    pub fn with_images(mut self, root: std::path::PathBuf) -> Self {
        self.images = Some(root);
        self
    }

    /// Hands Leon's generic skills to the CLIs through copies in `folder`,
    /// a folder of Leon's own (EXT-5).
    #[must_use]
    pub fn with_skills_folder(mut self, folder: std::path::PathBuf) -> Self {
        self.skills = Some(folder);
        self
    }

    /// Removes a deleted conversation's session from the CLI's files under
    /// `home`, where the CLI keeps them in files alone (NAV-8).
    #[must_use]
    pub fn with_home(mut self, home: std::path::PathBuf) -> Self {
        self.home = Some(home);
        self
    }

    /// Runs each CLI under a holder, `exe hold …`, with its files in a
    /// folder of `runs` (I24): the CLIs keep working when Leon quits.
    #[must_use]
    pub fn with_holders(mut self, exe: std::path::PathBuf, runs: std::path::PathBuf) -> Self {
        self.holders = Some(conn::Holders { exe, runs });
        self
    }

    /// Leon's skills folder for `spec`'s CLI, prepared.
    fn skills_for(&self, spec: &SessionSpec) -> Option<std::path::PathBuf> {
        self.skills
            .as_deref()
            .and_then(|root| bridge::prepare(root, spec.settings.backend, &spec.skills))
    }
}

/// `channel` with Leon's marks kept in its holder's folder `dir`: a turn
/// starts with a message, ends with its end (I24).
fn marked(channel: BackendChannel, dir: std::path::PathBuf) -> BackendChannel {
    use leon_core::ports::BackendCommand;
    let (commands, mut asked) = tokio::sync::mpsc::unbounded_channel();
    let (told, events) = tokio::sync::mpsc::unbounded_channel();
    let BackendChannel {
        commands: inner,
        events: mut heard,
    } = channel;
    let started = dir.clone();
    tokio::spawn(async move {
        while let Some(command) = asked.recv().await {
            if matches!(command, BackendCommand::Send(_)) {
                conn::turn_started(&started);
            }
            if inner.send(command).is_err() {
                return;
            }
        }
    });
    tokio::spawn(async move {
        while let Some(event) = heard.recv().await {
            if matches!(
                event,
                BackendEvent::TurnEnded { .. } | BackendEvent::Failed(_)
            ) {
                conn::turn_ended(&dir);
            }
            if told.send(event).is_err() {
                return;
            }
        }
    });
    BackendChannel { commands, events }
}

/// A turn the CLI never ran, `error` saying why: it ends here, as no end
/// will come from the CLI to release the messages waiting behind it.
fn failed_turn(error: String) -> Vec<BackendEvent> {
    vec![
        BackendEvent::Failed(error),
        BackendEvent::TurnEnded {
            stopped: false,
            usage: None,
        },
    ]
}

impl Default for Clis {
    /// Runs the CLIs with the inherited `PATH`.
    fn default() -> Self {
        Self::new(inherited_path)
    }
}

impl Backends for Clis {
    fn start(&self, spec: SessionSpec) -> Result<BackendChannel, PortError> {
        let skills = self.skills_for(&spec);
        let skills = skills.as_deref();
        let holders = self.holders.as_ref();
        let channel = match spec.settings.backend {
            BackendKind::ClaudeCode => {
                claude::start(&spec, (self.path)().as_deref(), skills, holders)
            }
            BackendKind::Codex => codex::start(&spec, (self.path)().as_deref(), skills, holders),
            BackendKind::CopilotCli => acp::start(
                &spec,
                &acp::copilot(&spec, skills),
                (self.path)().as_deref(),
                holders,
            ),
        }?;
        Ok(match holders {
            Some(holders) => marked(channel, holders.dir(&spec.conversation.0.to_string())),
            None => channel,
        })
    }

    fn held(&self) -> Vec<leon_domain::ConversationId> {
        let Some(holders) = self.holders.as_ref() else {
            return Vec::new();
        };
        std::fs::read_dir(&holders.runs).map_or_default(|dir| {
            dir.filter_map(|e| e.ok()?.file_name().to_str()?.parse().ok())
                .map(leon_domain::ConversationId)
                .collect()
        })
    }

    fn attach(&self, spec: SessionSpec) -> Option<Attached> {
        let holders = self.holders.as_ref()?;
        let key = spec.conversation.0.to_string();
        let (opening, busy) = conn::find(holders, &key)?;
        let skills = self.skills_for(&spec);
        let skills = skills.as_deref();
        let channel = match spec.settings.backend {
            BackendKind::ClaudeCode => claude::session(opening),
            BackendKind::Codex => codex::attach(opening, &spec, skills),
            BackendKind::CopilotCli => acp::attach(opening, &spec, &acp::copilot(&spec, skills)),
        };
        Some(Attached {
            channel: marked(channel, holders.dir(&key)),
            busy,
        })
    }

    fn options(&self, backend: BackendKind) -> BackendOptions {
        options::for_backend(backend)
    }

    fn discard(
        &self,
        id: leon_domain::ConversationId,
        session: Option<leon_core::ports::CliSession>,
    ) {
        if let Some(holders) = self.holders.as_ref() {
            conn::discard(holders, &id.0.to_string());
        }
        if let Some(root) = self.images.as_deref()
            && let Err(error) = std::fs::remove_dir_all(images::folder(root, id))
            && error.kind() != std::io::ErrorKind::NotFound
        {
            tracing::warn!(%error, conversation = id.0, "removing a conversation's images");
        }
        // Codex and Copilot CLI index their sessions in databases of their
        // own too: theirs stay (sessions.rs).
        if let (Some(home), Some((BackendKind::ClaudeCode, session))) =
            (self.home.as_deref(), session)
        {
            sessions::discard_claude(&home.join(".claude").join("projects"), &session);
        }
    }

    fn models(&self, backend: BackendKind) -> Option<Vec<leon_core::ports::ModelOption>> {
        models::read((self.path)().as_deref(), backend)
    }

    fn version(&self, backend: BackendKind) -> Result<Option<String>, PortError> {
        doctor::version((self.path)().as_deref(), backend)
            .map_err(|e| PortError::new("reading a CLI's version", e))
    }

    fn install(&self, backend: BackendKind) -> Result<String, PortError> {
        install::run((self.path)().as_deref(), backend, install::Job::Install)
            .map_err(|e| PortError::new("installing a CLI", e))
    }

    fn update(&self, backend: BackendKind) -> Result<String, PortError> {
        install::run((self.path)().as_deref(), backend, install::Job::Update)
            .map_err(|e| PortError::new("updating a CLI", e))
    }

    fn plan_usage(&self, backend: BackendKind) -> Option<leon_core::ports::PlanSaid> {
        match backend {
            BackendKind::ClaudeCode => plan::claude((self.path)().as_deref()),
            BackendKind::Codex => plan::codex((self.path)().as_deref()),
            BackendKind::CopilotCli => None,
        }
    }

    fn save_image(
        &self,
        id: leon_domain::ConversationId,
        image: &leon_core::ports::Image,
    ) -> Result<std::path::PathBuf, PortError> {
        let root = self
            .images
            .as_deref()
            .ok_or_else(|| PortError::new("saving an image", "no folder for images"))?;
        images::save(root, id, image)
    }

    fn title(&self, backend: BackendKind, message: &str) -> Result<String, PortError> {
        title::title((self.path)().as_deref(), backend, message)
    }

    fn connectors(&self, backend: BackendKind) -> CliConnectors {
        connectors::read((self.path)().as_deref(), backend)
    }

    /// The CLIs are checked at the same time.
    fn doctor(&self) -> Vec<DoctorSection> {
        let mut sections = std::thread::scope(|scope| {
            let checking: Vec<_> = BackendKind::ALL
                .into_iter()
                .map(|b| {
                    (
                        b,
                        scope.spawn(move || doctor::section((self.path)().as_deref(), b)),
                    )
                })
                .collect();
            checking
                .into_iter()
                .map(|(b, thread)| {
                    thread.join().unwrap_or_else(|_| DoctorSection {
                        title: b.display_name().to_owned(),
                        checks: vec![DoctorCheck::new(
                            Health::Problem,
                            "Checked",
                            "the check stopped unexpectedly",
                        )],
                    })
                })
                .collect::<Vec<_>>()
        });
        doctor::require_one(&mut sections);
        sections
    }
}

#[cfg(test)]
mod tests {
    use std::ffi::OsString;
    use std::path::PathBuf;
    use std::sync::{Arc, OnceLock};

    use leon_core::ports::{
        AgentDefinition, BackendChannel, BackendCommand, BackendEvent, Backends, Image,
        SessionSpec, SkillFile,
    };
    use leon_domain::{BackendKind, ConversationId, ConversationSettings};

    use super::Clis;

    #[allow(clippy::unnecessary_wraps, reason = "matches the SearchPath port type")]
    fn no_cli_path() -> Option<Arc<OsString>> {
        static PATH: OnceLock<Arc<OsString>> = OnceLock::new();
        Some(Arc::clone(PATH.get_or_init(|| {
            Arc::new(
                std::env::temp_dir()
                    .join(format!("leon-test-no-cli-{}", std::process::id()))
                    .into_os_string(),
            )
        })))
    }

    fn spec(backend: BackendKind) -> SessionSpec {
        SessionSpec {
            conversation: ConversationId(12),
            settings: ConversationSettings {
                backend,
                agent: None,
                model: None,
                effort: None,
                permission: "auto".into(),
            },
            agent: Some(AgentDefinition::default()),
            working_dir: PathBuf::from("leon-test-project"),
            resume: None,
            mcp_servers: Vec::new(),
            sources: Vec::new(),
            skills: Vec::new(),
            instructions: None,
            app_instructions: None,
        }
    }

    #[test]
    fn a_missing_holder_identifies_which_backend_could_not_start() {
        let root = tempfile::tempdir().unwrap();
        let clis = Clis::new(no_cli_path)
            .with_holders(root.path().join("missing-holder"), root.path().join("runs"));
        for backend in BackendKind::ALL {
            let mut session = spec(backend);
            session.working_dir = root.path().to_owned();
            let Err(error) = clis.start(session) else {
                panic!("unexpectedly started {backend:?}");
            };
            assert!(
                error.to_string().contains(backend.display_name()),
                "{error}"
            );
        }
    }

    #[test]
    fn exposes_backend_options_without_starting_a_real_cli() {
        let clis = Clis::new(no_cli_path);
        for backend in BackendKind::ALL {
            let options = clis.options(backend);
            assert_ne!(options.models, Vec::<leon_core::ports::ModelOption>::new());
            assert_ne!(options.permissions, Vec::<String>::new());
            assert!(options.default_effort.is_some());
        }
        assert!(clis.plan_usage(BackendKind::CopilotCli).is_none());
    }

    #[test]
    fn skills_are_prepared_and_conversation_artifacts_are_discarded() {
        let root = tempfile::tempdir().unwrap();
        let skill_file = root.path().join("review.md");
        std::fs::write(&skill_file, "---\nname: review\n---\nReview.").unwrap();
        let skill_root = root.path().join("skills");
        let mut session = spec(BackendKind::Codex);
        session.skills.push(SkillFile {
            name: "review".into(),
            file: skill_file,
            folder: None,
            from_source: false,
        });
        let images = root.path().join("images");
        let runs = root.path().join("runs");
        let home = root.path().join("home");
        let clis = Clis::new(no_cli_path)
            .with_skills_folder(skill_root)
            .with_images(images.clone())
            .with_holders(root.path().join("holder.exe"), runs.clone())
            .with_home(home.clone());

        let prepared = clis.skills_for(&session).unwrap();
        assert!(prepared.join("review/SKILL.md").is_file());
        assert!(clis.skills_for(&spec(BackendKind::Codex)).is_none());

        std::fs::create_dir_all(runs.join("12")).unwrap();
        std::fs::create_dir_all(runs.join("not-a-conversation")).unwrap();
        assert_eq!(clis.held(), vec![ConversationId(12)]);
        assert!(clis.attach(spec(BackendKind::Codex)).is_none());

        let image = Image::Pasted {
            bytes: std::sync::Arc::from(&b"png"[..]),
            ext: "png",
        };
        let saved = clis.save_image(ConversationId(12), &image).unwrap();
        assert!(saved.is_file());

        let projects = home.join(".claude/projects/project");
        std::fs::create_dir_all(projects.join("claude-session")).unwrap();
        std::fs::write(projects.join("claude-session.jsonl"), "{}").unwrap();
        clis.discard(
            ConversationId(12),
            Some((BackendKind::ClaudeCode, "claude-session".into())),
        );
        assert!(!runs.join("12").exists());
        assert!(!images.join("12").exists());
        assert!(!projects.join("claude-session.jsonl").exists());
        assert!(!projects.join("claude-session").exists());
    }

    #[test]
    fn saving_without_an_image_folder_is_a_clear_error() {
        let image = Image::Pasted {
            bytes: std::sync::Arc::from(&b"png"[..]),
            ext: "png",
        };
        let error = Clis::new(no_cli_path)
            .save_image(ConversationId(1), &image)
            .unwrap_err();
        assert!(error.to_string().contains("no folder for images"));
    }

    #[tokio::test]
    async fn marked_channels_record_turn_boundaries() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join(super::holder::OUT), b"old\n").unwrap();
        let (inner_commands, mut received_commands) = tokio::sync::mpsc::unbounded_channel();
        let (sent_events, received_events) = tokio::sync::mpsc::unbounded_channel();
        let mut channel = super::marked(
            BackendChannel {
                commands: inner_commands,
                events: received_events,
            },
            dir.path().to_path_buf(),
        );

        channel
            .commands
            .send(BackendCommand::Send("hello".into()))
            .unwrap();
        assert_eq!(
            received_commands.recv().await,
            Some(BackendCommand::Send("hello".into()))
        );
        assert!(dir.path().join(super::holder::BUSY).exists());
        assert_eq!(
            std::fs::read_to_string(dir.path().join(super::holder::TURN)).unwrap(),
            "4"
        );

        sent_events
            .send(BackendEvent::TurnEnded {
                stopped: false,
                usage: None,
            })
            .unwrap();
        assert!(matches!(
            channel.events.recv().await,
            Some(BackendEvent::TurnEnded { stopped: false, .. })
        ));
        assert!(!dir.path().join(super::holder::BUSY).exists());

        sent_events
            .send(BackendEvent::Failed("failed".into()))
            .unwrap();
        assert_eq!(
            channel.events.recv().await,
            Some(BackendEvent::Failed("failed".into()))
        );
    }

    #[tokio::test]
    async fn a_failed_holder_is_reported_only_once_after_restart() {
        use crate::holder::{BUSY, ERR, EXIT, OUT};

        for backend in BackendKind::ALL {
            let root = tempfile::tempdir().unwrap();
            let run = root.path().join("12");
            std::fs::create_dir_all(&run).unwrap();
            std::fs::write(run.join(OUT), "").unwrap();
            std::fs::write(run.join(BUSY), "").unwrap();
            std::fs::write(run.join(ERR), "session lost\n").unwrap();
            std::fs::write(run.join(EXIT), "1").unwrap();
            let mut session = spec(backend);
            session.resume = Some("session".into());
            let clis = Clis::new(no_cli_path)
                .with_holders(root.path().join("holder"), root.path().to_path_buf());
            let mut attached = clis.attach(session).unwrap();
            assert!(attached.busy);
            assert_eq!(
                attached.channel.events.recv().await,
                Some(BackendEvent::Failed("session lost".into())),
                "{backend:?}"
            );
            assert_eq!(attached.channel.events.recv().await, None);
            assert!(!run.join(BUSY).exists());
            assert!(clis.attach(spec(backend)).is_none());
        }
    }
}
