//! The doctor report: what works, what is missing, what to do about it, like
//! `flutter doctor`.

/// How a check went.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Health {
    /// Works.
    Ok,
    /// Works, with something to know (an older version, a skipped check).
    Warning,
    /// Does not work until the user does something.
    Problem,
    /// A fact, nothing to judge (a version, a folder).
    Info,
}

/// One line of the report.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DoctorCheck {
    /// How it went.
    pub health: Health,
    /// What was checked, e.g. "Logged in".
    pub name: String,
    /// What was found, e.g. a version or a path.
    pub detail: String,
    /// What to do about it, e.g. a command to run.
    pub fix: Option<String>,
    /// What Leon can do for the coding CLI it is about, as a button
    /// (DOCTOR-4).
    pub action: Option<(crate::BackendKind, crate::CliAction)>,
    /// That action runs: its button shows it under way.
    pub running: bool,
    /// What a command printed, shown as printed under `fix` (DOCTOR-4).
    pub output: Option<String>,
    /// That action failed: `fix` says so, in red (DOCTOR-4).
    pub failed: bool,
}

impl DoctorCheck {
    /// A check without a fix.
    pub fn new(health: Health, name: impl Into<String>, detail: impl Into<String>) -> Self {
        Self {
            health,
            name: name.into(),
            detail: detail.into(),
            fix: None,
            action: None,
            running: false,
            output: None,
            failed: false,
        }
    }

    /// The same check, with what to do about it.
    #[must_use]
    pub fn fix(mut self, fix: impl Into<String>) -> Self {
        self.fix = Some(fix.into());
        self
    }

    /// The same check, with a button doing `action` for `backend`.
    #[must_use]
    pub fn action(mut self, backend: crate::BackendKind, action: crate::CliAction) -> Self {
        self.action = Some((backend, action));
        self
    }
}

/// A group of checks: Leon itself, one CLI, git, GitHub…
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DoctorSection {
    /// Title, e.g. "Claude Code".
    pub title: String,
    /// Its checks, in order.
    pub checks: Vec<DoctorCheck>,
}

impl DoctorSection {
    /// The worst health of its checks: `Info` beside an `Ok` counts as one;
    /// a section of facts only is `Info`.
    pub fn health(&self) -> Health {
        let has = |h| self.checks.iter().any(|c| c.health == h);
        if has(Health::Problem) {
            Health::Problem
        } else if has(Health::Warning) {
            Health::Warning
        } else if has(Health::Ok) || self.checks.is_empty() {
            Health::Ok
        } else {
            // Only facts, e.g. an optional CLI not installed: not green.
            Health::Info
        }
    }

    /// Adds a coding CLI's install or update row (DOCTOR-4) after its
    /// first check.
    pub fn insert_cli_row(&mut self, check: DoctorCheck) {
        self.checks.insert(1.min(self.checks.len()), check);
    }
}

/// The first `x.y.z` (or `x.y`) in a CLI's `--version` output, e.g.
/// `"2.1.288 (Claude Code)"` → `[2, 1, 288]`.
pub fn version_in(text: &str) -> Option<Vec<u64>> {
    let word = version_word(text)?;
    let numbers = word.split('-').next()?;
    numbers.split('.').map(|p| p.parse().ok()).collect()
}

/// That version as written, with its pre-release: `"codex-cli
/// 0.175.0-alpha.1"` → `"0.175.0-alpha.1"`.
pub fn version_word(text: &str) -> Option<&str> {
    let is_part = |c: char| c.is_ascii_digit() || c == '.';
    let mut at = 0;
    while let Some(start) = text[at..].find(is_part).map(|s| s + at) {
        let end = text[start..]
            .find(|c| !is_part(c))
            .map_or(text.len(), |e| e + start);
        let numbers = text[start..end].trim_matches('.');
        let parts = numbers.split('.');
        if parts.clone().count() >= 2 && parts.into_iter().all(|p| p.parse::<u64>().is_ok()) {
            let from = start + text[start..end].find(numbers).unwrap_or_default();
            let to = from + numbers.len();
            let pre = text[to..].strip_prefix('-').map_or(0, |rest| {
                let len = rest
                    .find(|c: char| !(c.is_ascii_alphanumeric() || c == '.' || c == '-'))
                    .unwrap_or(rest.len());
                match rest[..len].trim_end_matches('.').len() {
                    0 => 0,
                    len => len + 1,
                }
            });
            return Some(&text[from..to + pre]);
        }
        at = end;
    }
    None
}

/// Version check of an installed tool against the one Leon was checked with.
pub fn version_check(name: &str, found: &str, checked_with: &str) -> DoctorCheck {
    let detail = format!("{found} (Leon was checked with {checked_with})");
    match (version_in(found), version_in(checked_with)) {
        (Some(have), Some(want)) if have < want => DoctorCheck::new(Health::Warning, name, detail)
            .fix(format!(
                "Update {name}: an older version may lack options Leon uses"
            )),
        (Some(_), Some(_)) => DoctorCheck::new(Health::Ok, name, detail),
        _ => DoctorCheck::new(
            Health::Warning,
            name,
            format!("{found}: version not recognised"),
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::{DoctorCheck, DoctorSection, Health, version_check, version_in, version_word};

    #[test]
    fn versions_are_read_from_cli_output() {
        let cases = [
            ("2.1.288 (Claude Code)", Some(vec![2, 1, 288])),
            ("codex-cli 0.160.0", Some(vec![0, 160, 0])),
            ("gh version 2.101.0 (2026-09-15)", Some(vec![2, 101, 0])),
            ("git version 2.54.0 (Apple Git-157)", Some(vec![2, 54, 0])),
            ("no version here", None),
        ];
        for (text, expected) in cases {
            assert_eq!(version_in(text), expected, "{text}");
        }
    }

    /// The version as written: its pre-release kept, a sentence's full
    /// stop left out.
    #[test]
    fn a_version_keeps_its_pre_release() {
        let cases = [
            ("codex-cli 0.175.0-alpha.1", Some("0.175.0-alpha.1")),
            ("rust-v0.174.0", Some("0.174.0")),
            ("v0.4.3-rc1", Some("0.4.3-rc1")),
            ("GitHub Copilot CLI 1.0.114.", Some("1.0.114")),
            ("2.1.288 (Claude Code)", Some("2.1.288")),
            ("build 7 of 1.2- now", Some("1.2")),
            ("1. and 2", None),
        ];
        for (text, expected) in cases {
            assert_eq!(version_word(text), expected, "{text}");
        }
    }

    #[test]
    fn older_versions_warn() {
        assert_eq!(
            version_check("Codex", "codex-cli 0.150.2", "0.160.0").health,
            Health::Warning
        );
        assert_eq!(
            version_check("Codex", "codex-cli 0.161.0", "0.160.0").health,
            Health::Ok
        );
        assert_eq!(
            version_check("Codex", "codex-cli 0.160.0", "0.160.0").health,
            Health::Ok
        );
        assert_eq!(
            version_check("Codex", "weird", "0.160.0").health,
            Health::Warning
        );
    }

    #[test]
    fn a_section_is_as_bad_as_its_worst_check() {
        let section = |healths: &[Health]| DoctorSection {
            title: "t".into(),
            checks: healths
                .iter()
                .map(|h| DoctorCheck::new(*h, "n", "d"))
                .collect(),
        };
        assert_eq!(section(&[Health::Info, Health::Ok]).health(), Health::Ok);
        // Only facts (a CLI not installed, say): neither green nor wrong.
        assert_eq!(section(&[Health::Info]).health(), Health::Info);
        assert_eq!(
            section(&[Health::Ok, Health::Warning]).health(),
            Health::Warning
        );
        assert_eq!(
            section(&[Health::Warning, Health::Problem]).health(),
            Health::Problem
        );
    }
}
