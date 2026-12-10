//! Leon's own facts for the doctor: version, config, data folder, `PATH`,
//! notifications.

use std::path::PathBuf;
use std::sync::Arc;

use leon_core::About;
use leon_domain::{DoctorCheck, Health};

/// What the binary knows at start.
pub(crate) struct Facts {
    pub config: Option<PathBuf>,
    pub config_warnings: Vec<String>,
    pub data: PathBuf,
    pub exe: PathBuf,
    /// The log file, when it holds what stderr would (a Windows release).
    pub log: Option<PathBuf>,
    pub login_path: leon_core::ports::SearchPath,
}

pub(crate) fn about(facts: Facts) -> About {
    Arc::new(move || {
        let mut checks = vec![DoctorCheck::new(
            Health::Info,
            "Version",
            format!(
                "Leon {} ({}, {})",
                env!("CARGO_PKG_VERSION"),
                std::env::consts::OS,
                std::env::consts::ARCH
            ),
        )];
        checks.push(match &facts.config {
            None => DoctorCheck::new(Health::Warning, "Config", "no home folder: defaults used"),
            Some(path) if !path.exists() => DoctorCheck::new(
                Health::Info,
                "Config",
                format!("{} (not created: defaults used)", path.display()),
            ),
            Some(path) if facts.config_warnings.is_empty() => {
                DoctorCheck::new(Health::Ok, "Config", path.display().to_string())
            }
            Some(path) => DoctorCheck::new(
                Health::Warning,
                "Config",
                format!("{}: {}", path.display(), facts.config_warnings.join("; ")),
            )
            .fix("Fix these keys in the config file; Leon ignores them meanwhile"),
        });
        checks.push(DoctorCheck::new(
            Health::Info,
            "Data folder",
            facts.data.display().to_string(),
        ));
        if let Some(log) = &facts.log {
            checks.push(DoctorCheck::new(
                Health::Info,
                "Log",
                log.display().to_string(),
            ));
        }
        checks.push(match (facts.login_path)() {
            Some(_) if cfg!(windows) => DoctorCheck::new(
                Health::Ok,
                "PATH",
                "read from the registry after a CLI's install or update",
            ),
            Some(_) => DoctorCheck::new(Health::Ok, "PATH", "read from your login shell"),
            None if cfg!(windows) => DoctorCheck::new(Health::Ok, "PATH", "inherited at launch"),
            None => DoctorCheck::new(
                Health::Warning,
                "PATH",
                "your login shell's PATH could not be read",
            )
            .fix("If a CLI shows as not installed, start Leon from a terminal"),
        });
        checks.push(notifications(&facts.exe));
        checks
    })
}

/// macOS shows notifications only for apps: Leon must run from `Leon.app`
/// (gpui logs "system notifications disabled: not running from an app
/// bundle" otherwise; seen on 2026-11-17).
fn notifications(exe: &std::path::Path) -> DoctorCheck {
    let in_bundle = exe.to_string_lossy().contains(".app/Contents/MacOS/");
    if cfg!(target_os = "macos") && !in_bundle {
        DoctorCheck::new(
            Health::Warning,
            "Notifications",
            "off: Leon is not running as an app (Leon.app)",
        )
        .fix("Run Leon from its app bundle to get desktop notifications")
    } else {
        DoctorCheck::new(Health::Ok, "Notifications", "on")
    }
}

#[cfg(test)]
mod tests {
    use std::ffi::OsString;
    use std::sync::Arc;

    use super::{Facts, Health, about};

    #[allow(clippy::unnecessary_wraps)]
    fn login_path() -> Option<Arc<OsString>> {
        Some(Arc::new(OsString::from("/usr/local/bin")))
    }

    #[test]
    fn doctor_distinguishes_defaults_from_invalid_settings() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        let report = |config, config_warnings| {
            about(Facts {
                config,
                config_warnings,
                data: dir.path().to_owned(),
                exe: dir.path().join("leon"),
                log: None,
                login_path: || None,
            })()
            .into_iter()
            .find(|check| check.name == "Config")
            .unwrap()
        };
        let config = Some(path.clone());
        assert_eq!(report(None, vec![]).health, Health::Warning);
        assert_eq!(report(config.clone(), vec![]).health, Health::Info);
        assert!(!path.exists());
        std::fs::write(&path, "").unwrap();
        let valid = report(config.clone(), vec![]);
        assert_eq!(valid.health, Health::Ok);
        assert_eq!(valid.detail, path.display().to_string());
        let invalid = report(config, vec!["bad model".into(), "bad zoom".into()]);
        assert_eq!(invalid.health, Health::Warning);
        assert!(invalid.detail.contains("bad model; bad zoom"));
        assert!(invalid.fix.is_some());
    }

    #[test]
    fn doctor_reports_data_log_path_and_login_shell() {
        let dir = tempfile::tempdir().unwrap();
        let config = dir.path().join("config.toml");
        std::fs::write(&config, "").unwrap();
        let log = dir.path().join("leon.log");
        let checks = about(Facts {
            config: Some(config),
            config_warnings: Vec::new(),
            data: dir.path().join("data"),
            exe: dir.path().join("Leon.app/Contents/MacOS/leon"),
            log: Some(log.clone()),
            login_path,
        })();
        assert_eq!(checks.len(), 6);
        assert_eq!(checks[0].name, "Version");
        assert_eq!(checks[1].name, "Config");
        assert_eq!(
            checks[2].detail,
            dir.path().join("data").display().to_string()
        );
        assert_eq!(checks[3].detail, log.display().to_string());
        assert_eq!(checks[4].health, Health::Ok);
        let source = if cfg!(windows) {
            "read from the registry after a CLI's install or update"
        } else {
            "read from your login shell"
        };
        assert_eq!(checks[4].detail, source);
        assert_eq!(checks[5].detail, "on");
    }
}
