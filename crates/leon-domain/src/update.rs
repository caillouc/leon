//! Updates (DOCTOR-3, DOCTOR-4): Leon's and the coding CLIs' latest
//! releases on GitHub and where an update stands.

/// A release of Leon on GitHub.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Release {
    /// Its version, without what precedes the tag's numbers: "0.4.3".
    pub version: String,
    /// Its GitHub page, with the release notes.
    pub page: String,
    /// The macOS disk image's file name, when the release has one.
    pub dmg: Option<String>,
    /// That file's SHA-256 in hex, as GitHub gives it, when it does.
    pub sha256: Option<String>,
}

/// Where Leon's update stands.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum Update {
    /// Not checked yet.
    #[default]
    Unchecked,
    /// The check failed, and why (e.g. `gh` not logged in).
    Unknown(String),
    /// This Leon is the latest.
    UpToDate,
    /// A newer release.
    Available(Release),
    /// Being downloaded, checked and put in place.
    Installing(Release),
    /// In place: Leon restarts to run it.
    Installed(Release),
    /// Leon quits; the new one starts once it has.
    Restarting(Release),
    /// Installing failed, and why.
    Failed(Release, String),
}

impl Update {
    /// The newer release it is about, if any.
    pub fn release(&self) -> Option<&Release> {
        match self {
            Self::Available(r)
            | Self::Installing(r)
            | Self::Installed(r)
            | Self::Restarting(r)
            | Self::Failed(r, _) => Some(r),
            Self::Unchecked | Self::Unknown(_) | Self::UpToDate => None,
        }
    }
}

/// Whether version `latest` (a tag, "v0.4.3" or "rust-v0.174.0", or a CLI's
/// `--version`) is newer than `current`: compared number by number, a
/// missing one counting as 0; with the same numbers, a release is newer
/// than a pre-release ("0.174.0-alpha.1").
pub fn is_newer(latest: &str, current: &str) -> bool {
    key(latest) > key(current)
}

/// "rust-v0.4.12" → ([0, 4, 12], released), without trailing zeros;
/// released is false for a pre-release ("-rc1").
fn key(version: &str) -> (Vec<u64>, bool) {
    let mut parts = crate::version_in(version).unwrap_or_default();
    while parts.last() == Some(&0) {
        parts.pop();
    }
    let released = !crate::version_word(version).is_some_and(|w| w.contains('-'));
    (parts, released)
}

#[cfg(test)]
mod tests {
    use super::is_newer;

    #[test]
    fn a_release_is_newer_number_by_number() {
        let cases = [
            ("v0.4.3", "0.4.2", true),
            ("0.5.0", "0.4.12", true),
            ("v0.4.10", "0.4.9", true),
            ("1.0", "0.9.9", true),
            ("v0.4.2", "0.4.2", false),
            ("0.4", "0.4.0", false),
            ("v0.4.1", "0.4.2", false),
            ("v0.3.9", "0.4.0", false),
            ("v0.4.3-rc1", "0.4.2", true),
            ("v0.4.3", "0.4.3-rc1", true),
            ("v0.4.3-rc1", "0.4.3", false),
        ];
        for (latest, current, newer) in cases {
            assert_eq!(is_newer(latest, current), newer, "{latest} vs {current}");
        }
    }

    /// Each CLI's release tag against its own `--version` (real formats,
    /// 2026-12-06): out of date only before the latest release, not on a
    /// newer pre-release.
    #[test]
    fn a_cli_is_out_of_date_only_before_its_latest_release() {
        let copilot = "GitHub Copilot CLI 1.0.114.\nRun 'copilot update' to check for updates.\n";
        let cases = [
            ("rust-v0.174.0", "codex-cli 0.160.0", true),
            ("rust-v0.174.0", "codex-cli 0.174.0", false),
            ("rust-v0.174.0", "codex-cli 0.175.0-alpha.1", false),
            ("rust-v0.174.0", "codex-cli 0.174.0-alpha.1", true),
            ("v2.1.337", "2.1.288 (Claude Code)", true),
            ("v2.1.337", "2.1.337 (Claude Code)", false),
            ("v2.1.337", "2.1.340 (Claude Code)", false),
            ("v1.0.121", copilot, true),
            ("v1.0.121", "GitHub Copilot CLI 1.0.121.", false),
            ("v1.0.121", "GitHub Copilot CLI 1.1.0.", false),
        ];
        for (tag, version, outdated) in cases {
            assert_eq!(is_newer(tag, version), outdated, "{tag} vs {version}");
        }
    }
}
