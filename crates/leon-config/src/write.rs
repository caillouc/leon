//! Writes the user's settings into the config file (SETTINGS-1), editing the
//! file in place: comments, order and keys Leon does not know stay. A key
//! whose value is the default is removed, so the file only holds choices.

use std::path::{Path, PathBuf};

use leon_core::ports::{ConfigFile, PortError};
use leon_domain::{BackendKind, ConversationDefaults, OpenOn, Settings, Shortcut, Zoom};
use toml_edit::{Array, DocumentMut, Item, Table, value};

use crate::CURRENT_VERSION;

/// Why the file could not be written.
#[derive(Debug, thiserror::Error)]
pub enum SaveError {
    /// The file exists but could not be read.
    #[error("cannot read {}", .path.display())]
    Read {
        /// The file.
        path: PathBuf,
        /// Why.
        source: std::io::Error,
    },
    /// The file is not valid TOML, so Leon will not touch it.
    #[error("{} is not valid TOML; fix it first: {message}", .path.display())]
    Invalid {
        /// The file.
        path: PathBuf,
        /// The parser's message.
        message: String,
    },
    /// The new file could not be written.
    #[error("cannot write {}", .path.display())]
    Write {
        /// The file.
        path: PathBuf,
        /// Why.
        source: std::io::Error,
    },
}

/// The [`ConfigFile`] port on the user's config file.
#[derive(Debug, Clone)]
pub struct UserConfig {
    path: Option<PathBuf>,
}

impl UserConfig {
    /// `path`: the config file; `None` without a home folder.
    pub fn new(path: Option<PathBuf>) -> Self {
        Self { path }
    }
}

impl ConfigFile for UserConfig {
    fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }

    fn save(&self, settings: &Settings) -> Result<(), PortError> {
        let context = "saving the settings";
        let path = self
            .path
            .as_deref()
            .ok_or_else(|| PortError::new(context, "no home folder"))?;
        save(path, settings).map_err(|e| PortError::new(context, error_text(&e)))
    }
}

/// The error and its cause, on one line.
fn error_text(error: &SaveError) -> String {
    match error {
        SaveError::Read { source, .. } | SaveError::Write { source, .. } => {
            format!("{error}: {source}")
        }
        SaveError::Invalid { .. } => error.to_string(),
    }
}

/// Writes `settings` into the file at `path`, creating it and its folder if
/// needed. The new file replaces the old one in one step.
pub fn save(path: &Path, settings: &Settings) -> Result<(), SaveError> {
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(source) => {
            return Err(SaveError::Read {
                path: path.to_owned(),
                source,
            });
        }
    };
    let text = update(&text, settings).map_err(|message| SaveError::Invalid {
        path: path.to_owned(),
        message,
    })?;
    let write = |source| SaveError::Write {
        path: path.to_owned(),
        source,
    };
    leon_core::files::write_atomic(path, text.as_bytes()).map_err(write)
}

/// The config text with `settings` written into it.
pub fn update(text: &str, settings: &Settings) -> Result<String, String> {
    let mut doc: DocumentMut = text
        .parse()
        .map_err(|e: toml_edit::TomlError| e.message().to_owned())?;
    if !doc.contains_key("version") {
        doc.insert("version", value(CURRENT_VERSION));
    }
    let defaults = ConversationDefaults::default();
    let d = &settings.defaults;
    let changed = |is_default: bool, item: Item| (!is_default).then_some(item);
    set(
        &mut doc,
        "defaults",
        "backend",
        changed(d.backend == defaults.backend, value(d.backend.id())),
    );
    set(&mut doc, "defaults", "agent", d.agent.as_deref().map(value));
    set(&mut doc, "defaults", "model", d.model.as_deref().map(value));
    set(
        &mut doc,
        "defaults",
        "effort",
        d.effort.as_deref().map(value),
    );
    set(
        &mut doc,
        "defaults",
        "permission",
        changed(d.permission == defaults.permission, value(&d.permission)),
    );
    set(&mut doc, "diff", "fold", list(&settings.diff_fold));
    set(&mut doc, "sources", "folders", list(&settings.sources));
    let order = leon_domain::full_cli_order(&settings.cli_order);
    let ids: Vec<String> = order.iter().map(|b| b.id().to_owned()).collect();
    set(
        &mut doc,
        "agents",
        "cli_order",
        changed(
            order == BackendKind::ALL,
            value(ids.iter().collect::<Array>()),
        ),
    );
    set(
        &mut doc,
        "ui",
        "zoom",
        changed(
            settings.zoom == Zoom::default(),
            value(i64::from(settings.zoom.0)),
        ),
    );
    set(
        &mut doc,
        "ui",
        "open_flows_on",
        changed(
            settings.open_on == OpenOn::default(),
            value(settings.open_on.id()),
        ),
    );
    set(
        &mut doc,
        "ui",
        "editor",
        settings.editor.map(|e| value(e.id())),
    );
    for action in Shortcut::ALL {
        let key = settings.shortcuts.get(&action).map(value);
        set(&mut doc, "shortcuts", action.id(), key);
    }
    let powers: Vec<String> = settings
        .companion_powers
        .iter()
        .map(|p| p.id().to_owned())
        .collect();
    set(&mut doc, "companion", "powers", list(&powers));
    set(
        &mut doc,
        "debug",
        "enabled",
        settings.debug.then(|| value(true)),
    );
    let managed: Vec<String> = settings
        .managed_clis
        .iter()
        .map(|b| b.id().to_owned())
        .collect();
    set(&mut doc, "clis", "managed", list(&managed));
    Ok(doc.to_string())
}

fn list(items: &[String]) -> Option<Item> {
    (!items.is_empty()).then(|| value(items.iter().collect::<Array>()))
}

/// Sets `section.key`, or removes it (and the section, once empty).
fn set(doc: &mut DocumentMut, section: &str, key: &str, item: Option<Item>) {
    if let Some(item) = item {
        let table = doc
            .entry(section)
            .or_insert_with(|| Item::Table(Table::new()));
        if !table.is_table() {
            *table = Item::Table(Table::new());
        }
        table[key] = item;
    } else if let Some(table) = doc.get_mut(section).and_then(Item::as_table_mut) {
        table.remove(key);
        if table.is_empty() {
            doc.remove(section);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use leon_core::ports::ConfigFile;
    use leon_domain::{BackendKind, Settings};

    use super::{save, update};
    use crate::parse;

    #[test]
    fn writes_choices_and_keeps_the_rest_of_the_file() {
        let original = "# My Leon config.\nversion = 1\n\n[defaults]\n# Codex for everything.\nbackend = \"codex\"\nmodel = \"gpt-5.5\"\n\n[extra]\nkept = true\n";
        let mut settings = parse(original).settings;
        settings.defaults.model = None;
        settings.defaults.effort = Some("high".into());
        settings.diff_fold = vec!["glob:**/*.lock".into()];
        settings
            .shortcuts
            .insert(leon_domain::Shortcut::Send, "cmd-enter".into());
        let text = update(original, &settings).unwrap();
        assert_eq!(
            text,
            "# My Leon config.\nversion = 1\n\n[defaults]\n# Codex for everything.\nbackend = \"codex\"\neffort = \"high\"\n\n[extra]\nkept = true\n\n[diff]\nfold = [\"glob:**/*.lock\"]\n\n[shortcuts]\nsend = \"cmd-enter\"\n"
        );
        // What was written reads back as what was saved.
        assert_eq!(parse(&text).settings, settings);
    }

    #[test]
    fn writes_debug_mode_only_when_on() {
        let on = Settings {
            debug: true,
            ..Settings::default()
        };
        let text = update("", &on).unwrap();
        assert_eq!(text, "version = 1\n\n[debug]\nenabled = true\n");
        assert_eq!(parse(&text).settings, on);
        assert_eq!(
            update(&text, &Settings::default()).unwrap(),
            "version = 1\n"
        );
    }

    #[test]
    fn writes_leon_s_powers_when_alone() {
        let settings = Settings {
            companion_powers: vec![
                leon_domain::CompanionPower::Glide,
                leon_domain::CompanionPower::WallJump,
            ],
            ..Settings::default()
        };
        let text = update("", &settings).unwrap();
        assert_eq!(
            text,
            "version = 1\n\n[companion]\npowers = [\"glide\", \"wall_jump\"]\n"
        );
        assert_eq!(parse(&text).settings, settings);
        // None: the section goes.
        assert_eq!(
            update(&text, &Settings::default()).unwrap(),
            "version = 1\n"
        );
    }

    #[test]
    fn defaults_are_left_out() {
        let cases = [
            ("", Settings::default(), "version = 1\n"),
            (
                "version = 1\n\n[defaults]\nbackend = \"codex\"\n",
                Settings::default(),
                "version = 1\n",
            ),
            (
                "",
                Settings {
                    defaults: leon_domain::ConversationDefaults {
                        backend: BackendKind::CopilotCli,
                        ..Default::default()
                    },
                    sources: vec!["~/kit".into()],
                    ..Settings::default()
                },
                "version = 1\n\n[defaults]\nbackend = \"copilot\"\n\n[sources]\nfolders = [\"~/kit\"]\n",
            ),
            (
                "",
                Settings {
                    cli_order: vec![BackendKind::Codex],
                    ..Settings::default()
                },
                "version = 1\n\n[agents]\ncli_order = [\"codex\", \"claude\", \"copilot\"]\n",
            ),
            (
                "version = 1\n\n[agents]\ncli_order = [\"codex\"]\n",
                Settings {
                    cli_order: BackendKind::ALL.to_vec(),
                    ..Settings::default()
                },
                "version = 1\n",
            ),
            (
                "version = 1\n\n[agents]\ncli_order = [\"codex\"]\n",
                Settings {
                    cli_order: vec![BackendKind::Codex],
                    managed_clis: vec![BackendKind::Codex, BackendKind::ClaudeCode],
                    ..Settings::default()
                },
                "version = 1\n\n[agents]\ncli_order = [\"codex\", \"claude\", \"copilot\"]\n\n[clis]\nmanaged = [\"codex\", \"claude\"]\n",
            ),
            (
                "",
                Settings {
                    zoom: leon_domain::Zoom(125),
                    open_on: leon_domain::OpenOn::Conversation,
                    editor: Some(leon_domain::Editor::Zed),
                    ..Settings::default()
                },
                "version = 1\n\n[ui]\nzoom = 125\nopen_flows_on = \"conversation\"\neditor = \"zed\"\n",
            ),
            (
                "version = 1\n\n[ui]\nzoom = 125\n",
                Settings::default(),
                "version = 1\n",
            ),
        ];
        for (original, settings, expected) in cases {
            assert_eq!(update(original, &settings).unwrap(), expected, "{original}");
        }
    }

    #[test]
    fn an_invalid_file_is_not_touched() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        std::fs::write(&path, "this = = not toml").unwrap();
        let error = save(&path, &Settings::default()).unwrap_err();
        assert!(error.to_string().contains("is not valid TOML"), "{error}");
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "this = = not toml");
    }

    #[test]
    fn creates_the_file_and_its_folder() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("leon").join("config.toml");
        let settings = Settings {
            sources: vec!["~/kit".into()],
            ..Settings::default()
        };
        save(&path, &settings).unwrap();
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            "version = 1\n\n[sources]\nfolders = [\"~/kit\"]\n"
        );
    }

    #[test]
    fn user_config_reports_its_path_and_missing_home() {
        let no_path = super::UserConfig::new(None);
        assert_eq!(no_path.path(), None);
        assert!(no_path.save(&Settings::default()).is_err());

        let path = Path::new("/tmp/leon-test-config.toml");
        let with_path = super::UserConfig::new(Some(path.to_owned()));
        assert_eq!(with_path.path(), Some(path));
    }

    #[test]
    fn user_config_preserves_invalid_file_and_reports_read_error() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        std::fs::write(&path, "this = = not toml").unwrap();
        let error = super::UserConfig::new(Some(path))
            .save(&Settings::default())
            .unwrap_err();
        assert!(error.to_string().contains("not valid TOML"), "{error}");

        let error = super::UserConfig::new(Some(dir.path().to_owned()))
            .save(&Settings::default())
            .unwrap_err();
        assert!(error.to_string().contains("cannot read"), "{error}");
    }

    #[test]
    fn user_config_reports_a_write_error() {
        let dir = tempfile::tempdir().unwrap();
        // A folder that reads as missing but cannot be made: on Unix a link
        // to nowhere, on Windows a file (a path under a file is "not found"
        // there, "not a directory" on Unix).
        let parent = dir.path().join("settings");
        #[cfg(unix)]
        std::os::unix::fs::symlink(dir.path().join("nowhere"), &parent).unwrap();
        #[cfg(windows)]
        std::fs::write(&parent, "").unwrap();
        let error = super::UserConfig::new(Some(parent.join("config.toml")))
            .save(&Settings::default())
            .unwrap_err();

        assert!(error.to_string().contains("cannot write"), "{error}");
    }

    #[test]
    fn update_replaces_a_non_table_section() {
        let text = super::update(
            "version = 1\ndefaults = \"old\"\n",
            &Settings {
                defaults: leon_domain::ConversationDefaults {
                    backend: BackendKind::Codex,
                    agent: Some("planner".into()),
                    ..Default::default()
                },
                ..Settings::default()
            },
        )
        .unwrap();

        assert!(text.contains("[defaults"));
        assert!(text.contains("agent = \"planner\""));
    }
}
