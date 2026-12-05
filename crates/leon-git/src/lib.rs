//! Reads a working directory's git state by running the `git` command with
//! its machine-readable output (P6): current branch, default base,
//! uncommitted changes and branch diff (GIT-1..3); fetches a branch diff's
//! base (I22).
//!
//! Must not: change a repository (D4) — read-only commands, with
//! `--no-optional-locks` so not even the index is refreshed; the one write
//! is a fetch, to a remote-tracking branch only. Nor prompt for credentials,
//! nor depend on another adapter.

mod run;
mod status;
mod untracked;

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use leon_core::ports::{Git, PortError, SearchPath, inherited_path};
use leon_domain::FileDiff;

use crate::run::{git, git_line};
use crate::untracked::untracked_diff;
use leon_domain::parse_diff;

/// The [`Git`] port, backed by the `git` command found on `PATH`.
#[derive(Debug, Clone)]
pub struct GitCli {
    path: SearchPath,
}

impl GitCli {
    /// Runs `git` with the `PATH` that `path` gives.
    pub fn new(path: SearchPath) -> Self {
        Self { path }
    }
}

impl Default for GitCli {
    /// Runs `git` with the inherited `PATH`.
    fn default() -> Self {
        Self::new(inherited_path)
    }
}

/// What to do without git.
const INSTALL_GIT: &str = "Install git so that `git` is on your PATH: Leon reads changes with it";

/// Bases tried, in order, when the remote has no default branch recorded.
const FALLBACK_BASES: [&str; 4] = ["origin/main", "origin/master", "main", "master"];

/// `git diff` options that make the output parseable whatever the user's
/// configuration: no colour, no external tool, standard prefixes, paths from
/// the repository root, renames detected.
const DIFF_ARGS: [&str; 8] = [
    "diff",
    "--no-color",
    "--no-ext-diff",
    "--no-relative",
    "--submodule=short",
    "-M",
    "--src-prefix=a/",
    "--dst-prefix=b/",
];

impl Git for GitCli {
    fn doctor(&self) -> leon_domain::DoctorSection {
        use leon_domain::{DoctorCheck, Health};
        let check = match git_line((self.path)(), &std::env::temp_dir(), &["--version"]) {
            Ok(version) => DoctorCheck::new(Health::Ok, "Installed", version),
            Err(error) if error.starts_with(run::NOT_STARTED) => {
                DoctorCheck::new(Health::Problem, "Not installed", "Leon needs git")
                    .fix(INSTALL_GIT)
            }
            Err(error) => DoctorCheck::new(Health::Problem, "Installed", error).fix(INSTALL_GIT),
        };
        leon_domain::DoctorSection {
            title: "git".to_owned(),
            checks: vec![check],
        }
    }

    fn branch(&self, dir: &Path) -> Option<String> {
        let name = git_line((self.path)(), dir, &["rev-parse", "--abbrev-ref", "HEAD"]).ok()?;
        (!name.is_empty() && name != "HEAD").then_some(name)
    }

    fn is_main_checkout(&self, dir: &Path) -> bool {
        // A linked worktree keeps its own git dir apart from the shared one.
        let args = [
            "rev-parse",
            "--path-format=absolute",
            "--git-dir",
            "--git-common-dir",
        ];
        git_line((self.path)(), dir, &args).is_ok_and(|out| {
            let mut lines = out.lines();
            matches!((lines.next(), lines.next()), (Some(own), Some(shared)) if own == shared)
        })
    }

    fn origin(&self, dir: &Path) -> Option<String> {
        git_line((self.path)(), dir, &["remote", "get-url", "origin"])
            .ok()
            .filter(|url| !url.is_empty())
    }

    fn github_repo(&self, dir: &Path) -> Option<String> {
        github_repo_of(&self.origin(dir)?)
    }

    fn default_base(&self, dir: &Path) -> Option<String> {
        let path = (self.path)();
        let remote_head = ["symbolic-ref", "--short", "-q", "refs/remotes/origin/HEAD"];
        if let Ok(base) = git_line(path, dir, &remote_head)
            && !base.is_empty()
        {
            return Some(base);
        }
        FALLBACK_BASES
            .into_iter()
            .find(|base| git(path, dir, &["rev-parse", "--verify", "--quiet", base]).is_ok())
            .map(str::to_owned)
    }

    fn working_tree(&self, path: &Path) -> Option<PathBuf> {
        let dir = path.ancestors().find(|p| p.is_dir())?;
        let root = git_line((self.path)(), dir, &["rev-parse", "--show-toplevel"]).ok()?;
        (!root.is_empty()).then(|| PathBuf::from(root))
    }

    fn commits_since(&self, dir: &Path, day: leon_domain::Day) -> Option<u32> {
        // A day alone would be read at the current time of day.
        let since = format!("--since={day}T23:59:59");
        let args = ["rev-list", "--count", &since, "HEAD", "--", "."];
        git_line((self.path)(), dir, &args).ok()?.parse().ok()
    }

    fn changed_since(&self, dir: &Path, since: i64) -> Option<bool> {
        // `@<seconds>` is a time to the second (git 2.55, run 2026-12-05).
        let since = format!("--since=@{}", since.div_euclid(1000));
        let args = ["rev-list", "--count", &since, "HEAD", "--", "."];
        // No commit yet: nothing committed since.
        let committed = git_line((self.path)(), dir, &args)
            .ok()
            .and_then(|n| n.parse::<u32>().ok())
            .is_some_and(|n| n > 0);
        let args = ["status", "--porcelain", "--untracked-files=all", "--", "."];
        let uncommitted = git((self.path)(), dir, &args).ok()?;
        Some(committed || !uncommitted.is_empty())
    }

    fn changes(&self, dir: &Path) -> Result<Vec<FileDiff>, PortError> {
        changes((self.path)(), dir).map_err(|e| PortError::new("reading git changes", e))
    }

    fn branch_diff(&self, dir: &Path, base: &str) -> Result<Vec<FileDiff>, PortError> {
        branch_diff((self.path)(), dir, base)
            .map_err(|e| PortError::new("reading the branch diff", e))
    }

    fn fetch(&self, dir: &Path, branch: &str) -> Result<(), PortError> {
        // No `FETCH_HEAD` written (an agent's own fetch may be reading it),
        // no maintenance started after.
        let args = [
            "fetch",
            "--quiet",
            "--no-write-fetch-head",
            "--no-auto-maintenance",
            "--end-of-options",
            "origin",
            branch,
        ];
        git((self.path)(), dir, &args)
            .map(drop)
            .map_err(|e| PortError::new("fetching the base branch", format!("{branch}: {e}")))
    }
}

/// `owner/name` from a GitHub remote URL: `git@github.com:o/n.git`,
/// `https://github.com/o/n(.git)`, `ssh://git@github.com/o/n.git`.
fn github_repo_of(url: &str) -> Option<String> {
    let rest = url
        .trim()
        .strip_prefix("git@github.com:")
        .or_else(|| url.trim().split_once("github.com/").map(|(_, r)| r))?;
    let repo = rest.trim_end_matches('/').trim_end_matches(".git");
    let (owner, name) = repo.split_once('/')?;
    (!owner.is_empty() && !name.is_empty() && !name.contains('/'))
        .then(|| format!("{owner}/{name}"))
}

/// Working tree against `HEAD` (staged and unstaged), plus untracked files
/// that `.gitignore` does not exclude, sorted by path.
fn changes(path: Option<&OsString>, dir: &Path) -> Result<Vec<FileDiff>, String> {
    let status = git(
        path,
        dir,
        &[
            "status",
            "--porcelain=v2",
            "-z",
            "--branch",
            "--untracked-files=all",
        ],
    )?;
    let status = status::parse(&status);
    let base = if status.unborn {
        // No commit yet: everything tracked is new.
        git_line(path, dir, &["hash-object", "-t", "tree", "--stdin"])?
    } else {
        "HEAD".to_owned()
    };
    let mut files = diff(path, dir, &[&base])?;
    if !status.untracked.is_empty() {
        let root = PathBuf::from(git_line(path, dir, &["rev-parse", "--show-toplevel"])?);
        for path in &status.untracked {
            if let Some(file) = untracked_diff(&root, path).map_err(|e| format!("{path}: {e}"))? {
                files.push(file);
            }
        }
    }
    files.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(files)
}

/// Committed changes since the branch left `base`: `merge-base(base, HEAD)..HEAD`.
fn branch_diff(path: Option<&OsString>, dir: &Path, base: &str) -> Result<Vec<FileDiff>, String> {
    let merge_base = git_line(path, dir, &["merge-base", "--end-of-options", base, "HEAD"])
        .map_err(|e| format!("finding the merge base of {base} and HEAD: {e}"))?;
    let mut files = diff(path, dir, &[&merge_base, "HEAD"])?;
    files.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(files)
}

/// Parsed `git diff <revs>`.
fn diff(path: Option<&OsString>, dir: &Path, revs: &[&str]) -> Result<Vec<FileDiff>, String> {
    let mut args = DIFF_ARGS.to_vec();
    args.extend_from_slice(revs);
    args.push("--");
    let output = git(path, dir, &args)?;
    Ok(parse_diff(&String::from_utf8_lossy(&output)))
}

#[cfg(test)]
mod remote_tests {
    use super::github_repo_of;

    #[test]
    fn github_remotes_give_owner_and_name() {
        let cases = [
            ("git@github.com:acme/api.git", Some("acme/api")),
            ("https://github.com/acme/api.git", Some("acme/api")),
            ("https://github.com/acme/api", Some("acme/api")),
            ("ssh://git@github.com/acme/api.git\n", Some("acme/api")),
            ("https://gitlab.com/acme/api.git", None),
            ("https://github.com/acme", None),
        ];
        for (url, expected) in cases {
            assert_eq!(github_repo_of(url).as_deref(), expected, "{url}");
        }
    }
}

#[cfg(test)]
mod commits_tests {
    use std::path::Path;
    use std::process::Command;

    use leon_core::ports::Git;
    use leon_domain::Day;

    use super::GitCli;

    /// Commits `file` in `repo`, dated `date` (committer's local time).
    fn commit(repo: &Path, file: &str, date: &str) {
        let path = repo.join(file);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, date).unwrap();
        for args in [
            vec!["add", "--all"],
            vec![
                "-c",
                "user.name=Test",
                "-c",
                "user.email=test@example.com",
                "commit",
                "--quiet",
                "--message",
                date,
            ],
        ] {
            let ok = Command::new("git")
                .args(&args)
                .current_dir(repo)
                .env("GIT_COMMITTER_DATE", date)
                .env("GIT_AUTHOR_DATE", date)
                .status()
                .unwrap()
                .success();
            assert!(ok, "git {args:?}");
        }
    }

    /// Counted from the end of the profile's day, in the member's folder
    /// only (git 2.55, run 2026-12-05).
    #[test]
    fn commits_since_a_day_count_in_the_folder() {
        let dir = tempfile::tempdir().unwrap();
        let repo = dir.path();
        assert!(
            Command::new("git")
                .args(["init", "--quiet"])
                .current_dir(repo)
                .status()
                .unwrap()
                .success()
        );
        let git = GitCli::default();
        let day = Day::parse("2026-12-04").unwrap();
        assert_eq!(git.commits_since(repo, day), None, "no commit yet");
        commit(repo, "worker/a", "2026-12-03T10:00:00");
        commit(repo, "worker/a", "2026-12-04T18:00:00");
        commit(repo, "worker/a", "2026-12-05T08:00:00");
        commit(repo, "api/b", "2026-12-06T08:00:00");
        assert_eq!(git.commits_since(&repo.join("worker"), day), Some(1));
        assert_eq!(git.commits_since(repo, day), Some(2));
        let outside = tempfile::tempdir().unwrap();
        assert_eq!(git.commits_since(outside.path(), day), None);
    }

    /// A commit after the time, or a file not committed, in the folder only
    /// (git 2.55, run 2026-12-05).
    #[test]
    fn changed_since_a_time_in_the_folder() {
        let dir = tempfile::tempdir().unwrap();
        let repo = dir.path();
        assert!(
            Command::new("git")
                .args(["init", "--quiet"])
                .current_dir(repo)
                .status()
                .unwrap()
                .success()
        );
        let git = GitCli::default();
        // 2026-12-04T00:00:00Z.
        let since = 1_796_342_400_000;
        assert_eq!(git.changed_since(repo, since), Some(false), "no commit yet");
        commit(repo, "worker/a", "2026-12-03T10:00:00+0000");
        commit(repo, "api/b", "2026-12-04T08:00:00+0000");
        assert_eq!(git.changed_since(&repo.join("worker"), since), Some(false));
        assert_eq!(git.changed_since(&repo.join("api"), since), Some(true));
        std::fs::write(repo.join("worker/new"), "x").unwrap();
        assert_eq!(git.changed_since(&repo.join("worker"), since), Some(true));
        let outside = tempfile::tempdir().unwrap();
        assert_eq!(git.changed_since(outside.path(), since), None);
    }
}

// Windows starts a program found on Leon's own `PATH` too, whatever `PATH`
// the child gets: git cannot be hidden this way there.
#[cfg(all(test, unix))]
mod doctor_tests {
    use std::ffi::OsString;
    use std::sync::OnceLock;

    use leon_core::ports::Git;
    use leon_domain::Health;

    use super::GitCli;

    /// Leon needs git: missing, it is a problem, said so.
    #[test]
    fn without_git_doctor_says_leon_needs_it() {
        #[allow(clippy::unnecessary_wraps, reason = "a `SearchPath`")]
        fn nowhere() -> Option<&'static OsString> {
            static EMPTY: OnceLock<OsString> = OnceLock::new();
            Some(EMPTY.get_or_init(|| OsString::from("/nonexistent-leon-test")))
        }
        let section = GitCli::new(nowhere).doctor();
        assert_eq!(section.health(), Health::Problem);
        assert_eq!(
            (
                section.checks[0].name.as_str(),
                section.checks[0].detail.as_str()
            ),
            ("Not installed", "Leon needs git")
        );
    }
}
