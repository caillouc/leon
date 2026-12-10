//! A coding CLI's install and updates in Doctor (DOCTOR-4, I54): whether a
//! newer version is out, and what Leon can do about it, for a CLI it
//! manages or not.

use crate::{BackendKind, DoctorCheck, Health, is_newer};

/// What Leon can do for a coding CLI, on the user's word.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CliAction {
    /// Run its vendor's installer, then manage it.
    Install,
    /// Run its update, for a CLI Leon manages.
    Update,
    /// Manage a CLI the user installed: nothing runs.
    Manage,
}

impl CliAction {
    /// Its button's label.
    pub fn label(self) -> &'static str {
        match self {
            Self::Install => "Install with Leon",
            Self::Update => "Update",
            Self::Manage => "Let Leon update it",
        }
    }

    /// Its button's label while it runs.
    pub fn running_label(self) -> &'static str {
        match self {
            Self::Install => "Installing…",
            Self::Update | Self::Manage => "Updating…",
        }
    }
}

/// Where a coding CLI stands.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct CliUpdate {
    /// The version installed ("0.160.0"); `None`: not installed.
    pub installed: Option<String>,
    /// Its latest release's version; `None` when GitHub could not tell
    /// (Leon's own update line says why, DOCTOR-3).
    pub latest: Option<String>,
    /// Its installer or update runs.
    pub running: Option<CliAction>,
    /// What the last one printed; `Err` when it failed.
    pub said: Option<(CliAction, Result<String, String>)>,
    /// The last update left the version as it was: another install of the
    /// CLI may come first on `PATH`, or its updater may not offer the
    /// latest release yet.
    pub unchanged: bool,
}

impl CliUpdate {
    /// Its row in `backend`'s Doctor section; `managed`: Leon manages it. A
    /// newer version is a warning; only a managed CLI offers "Update".
    pub fn check(&self, backend: BackendKind, managed: bool) -> DoctorCheck {
        let who = if managed {
            "Leon updates it"
        } else {
            "you update it"
        };
        let mut check = match (&self.installed, &self.latest) {
            (None, _) => DoctorCheck::new(
                Health::Info,
                "Install",
                "runs its official installer, then Leon updates it",
            )
            .action(backend, CliAction::Install),
            (Some(installed), Some(latest)) if is_newer(latest, installed) => DoctorCheck::new(
                Health::Warning,
                "Updates",
                format!("{latest} is out, {who}"),
            ),
            (Some(_), Some(_)) => {
                DoctorCheck::new(Health::Ok, "Updates", format!("up to date, {who}"))
            }
            (Some(_), None) => DoctorCheck::new(Health::Info, "Updates", who),
        };
        if self.installed.is_some() {
            check.action = match (managed, check.health) {
                (false, _) => Some((backend, CliAction::Manage)),
                (true, Health::Warning) => Some((backend, CliAction::Update)),
                (true, _) => None,
            };
        }
        if let Some(running) = self.running {
            check.action = Some((backend, running));
            check.running = true;
            "this can take a few minutes".clone_into(&mut check.detail);
        }
        if let Some((action, said)) = &self.said {
            let (out, heading) = match (action, said) {
                (CliAction::Install, Ok(out)) => (out, "The installer said"),
                (CliAction::Install, Err(out)) => (out, "The install failed"),
                (CliAction::Update | CliAction::Manage, Ok(out)) => (out, "The update said"),
                (CliAction::Update | CliAction::Manage, Err(out)) => (out, "The update failed"),
            };
            check.output = (!out.trim().is_empty()).then(|| out.clone());
            check.failed = said.is_err();
            if let (true, Some(installed)) = (self.unchanged && said.is_ok(), &self.installed) {
                let latest = self.latest.as_deref().unwrap_or("a newer version");
                check.fix = Some(format!(
                    "Still {installed} after the update: another install of {} may come \
                     first on your PATH, or its updater does not offer {latest} yet",
                    backend.display_name()
                ));
            } else if check.failed || check.output.is_some() {
                check.fix = Some(heading.to_owned());
            }
        }
        check
    }
}

#[cfg(test)]
mod tests {
    use super::{CliAction, CliUpdate};
    use crate::{BackendKind, Health};

    fn cli(installed: Option<&str>, latest: Option<&str>) -> CliUpdate {
        CliUpdate {
            installed: installed.map(str::to_owned),
            latest: latest.map(str::to_owned),
            ..CliUpdate::default()
        }
    }

    /// Doctor's row in each state → (health, detail, button, under way,
    /// what is shown under it: heading and output). A failure's heading is
    /// marked failed, so it shows in red.
    #[allow(clippy::too_many_lines, reason = "one table of cases")]
    #[test]
    fn a_cli_row_says_where_it_stands_and_what_leon_can_do() {
        type Row = (
            Health,
            &'static str,
            Option<CliAction>,
            bool,
            Option<&'static str>,
            Option<&'static str>,
        );
        let newer = || cli(Some("0.160.0"), Some("0.174.0"));
        let latest = || cli(Some("0.174.0"), Some("0.174.0"));
        let unknown = || cli(Some("0.160.0"), None);
        let installing = CliUpdate {
            running: Some(CliAction::Install),
            ..cli(None, None)
        };
        let updating = CliUpdate {
            running: Some(CliAction::Update),
            ..newer()
        };
        let failed = CliUpdate {
            said: Some((CliAction::Update, Err("Access is denied.".into()))),
            ..newer()
        };
        let failed_silently = CliUpdate {
            said: Some((CliAction::Install, Err(String::new()))),
            ..cli(None, None)
        };
        let installed = CliUpdate {
            said: Some((CliAction::Install, Ok("Installed 0.174.0".into()))),
            ..latest()
        };
        let silent = CliUpdate {
            said: Some((CliAction::Update, Ok(String::new()))),
            ..latest()
        };
        let unchanged = CliUpdate {
            said: Some((CliAction::Update, Ok("Already up to date".into()))),
            unchanged: true,
            ..newer()
        };
        let missing = "runs its official installer, then Leon updates it";
        let wait = "this can take a few minutes";
        let (warn, ok, info) = (Health::Warning, Health::Ok, Health::Info);
        let (install, update, manage) = (
            Some(CliAction::Install),
            Some(CliAction::Update),
            Some(CliAction::Manage),
        );
        let cases: [(&str, CliUpdate, bool, Row); 15] = [
            (
                "not managed, newer: the notice, no Update",
                newer(),
                false,
                (
                    warn,
                    "0.174.0 is out, you update it",
                    manage,
                    false,
                    None,
                    None,
                ),
            ),
            (
                "managed, newer: Update",
                newer(),
                true,
                (
                    warn,
                    "0.174.0 is out, Leon updates it",
                    update,
                    false,
                    None,
                    None,
                ),
            ),
            (
                "missing: Install with Leon",
                cli(None, None),
                false,
                (info, missing, install, false, None, None),
            ),
            (
                "installed, not managed: Let Leon update it",
                latest(),
                false,
                (ok, "up to date, you update it", manage, false, None, None),
            ),
            (
                "managed, up to date: nothing to do",
                latest(),
                true,
                (ok, "up to date, Leon updates it", None, false, None, None),
            ),
            (
                "a newer pre-release installed is not out of date",
                cli(Some("0.175.0"), Some("0.174.0")),
                true,
                (ok, "up to date, Leon updates it", None, false, None, None),
            ),
            (
                "GitHub could not tell, managed",
                unknown(),
                true,
                (info, "Leon updates it", None, false, None, None),
            ),
            (
                "GitHub could not tell, not managed",
                unknown(),
                false,
                (info, "you update it", manage, false, None, None),
            ),
            (
                "installing: its button under way",
                installing,
                false,
                (info, wait, install, true, None, None),
            ),
            (
                "updating: its button under way",
                updating,
                true,
                (warn, wait, update, true, None, None),
            ),
            (
                "the update failed: it can be tried again",
                failed,
                true,
                (
                    warn,
                    "0.174.0 is out, Leon updates it",
                    update,
                    false,
                    Some("The update failed"),
                    Some("Access is denied."),
                ),
            ),
            (
                "a failure that printed nothing still says so",
                failed_silently,
                false,
                (
                    info,
                    missing,
                    install,
                    false,
                    Some("The install failed"),
                    None,
                ),
            ),
            (
                "installed: what the installer said",
                installed,
                true,
                (
                    ok,
                    "up to date, Leon updates it",
                    None,
                    false,
                    Some("The installer said"),
                    Some("Installed 0.174.0"),
                ),
            ),
            (
                "an update that printed nothing shows nothing under it",
                silent,
                true,
                (ok, "up to date, Leon updates it", None, false, None, None),
            ),
            (
                "an update that left the version as it was says why it may have",
                unchanged,
                true,
                (
                    warn,
                    "0.174.0 is out, Leon updates it",
                    update,
                    false,
                    Some(
                        "Still 0.160.0 after the update: another install of Codex may come \
                         first on your PATH, or its updater does not offer 0.174.0 yet",
                    ),
                    Some("Already up to date"),
                ),
            ),
        ];
        for (what, update, managed, (health, detail, action, running, fix, output)) in cases {
            let check = update.check(BackendKind::Codex, managed);
            assert_eq!(check.health, health, "{what}");
            assert_eq!(check.detail, detail, "{what}");
            assert_eq!(
                check.action,
                action.map(|a| (BackendKind::Codex, a)),
                "{what}"
            );
            assert_eq!(check.running, running, "{what}");
            assert_eq!(check.fix.as_deref(), fix, "{what}");
            assert_eq!(check.output.as_deref(), output, "{what}");
            let failed = fix.is_some_and(|f| f.ends_with("failed"));
            assert_eq!(check.failed, failed, "{what}");
        }
    }
}
