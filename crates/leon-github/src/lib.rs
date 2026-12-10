//! Talks to GitHub with the user's own `gh` login (P7): the pull request of
//! a branch, the user's open issues and pull requests, one pull request or
//! issue by number, a Copilot review request, a comment, a pull request
//! marked draft or ready for review; Leon's own latest release and its
//! download (DOCTOR-3).
//!
//! Every call runs the GitHub CLI (`gh`, checked on 2.101.0, 2026-11-17;
//! by-number reads, board fields and review threads on 2026-11-18) with an
//! argument list, never through a shell; reads are one `gh api graphql`
//! query each. Calls block: the core runs them off its async workers.
//!
//! Must not: read, store or log a token (authentication stays inside `gh`,
//! its own login in the browser keeping the token it gets); change
//! anything on GitHub beyond the port's review request, comment and draft
//! state; depend on another adapter or on the UI.

mod auth;
mod board;
mod checks;
mod parse;
mod query;
mod release;
mod run;
mod threads;

use std::fmt::Display;
use std::path::Path;

use leon_core::ports::{GitHub, PortError, SearchPath, inherited_path};
use leon_core::programs::run_login;
use leon_domain::{Check, FileDiff, Issue, LoginSaid, Logins, PullRequest, parse_diff};

use crate::run::{GhError, gh};

/// [`GitHub`] through the `gh` command line and the login the user gave it.
#[derive(Debug, Clone)]
pub struct GhCli {
    path: SearchPath,
}

impl GhCli {
    /// Runs `gh` with the `PATH` that `path` gives.
    pub fn new(path: SearchPath) -> Self {
        Self { path }
    }

    /// Runs `gh args…`, which changes pull request or issue `number` of
    /// `repo`; an error says `context` and which one.
    fn change(
        &self,
        context: &'static str,
        repo: &str,
        number: u64,
        args: &[String],
    ) -> Result<(), PortError> {
        gh((self.path)().as_deref(), args, None)
            .map(drop)
            .map_err(|e| numbered(context, repo, number)(&e))
    }

    /// Runs a query with the issues' board fields. Those need the token's
    /// `read:project` scope; without it, runs it again without them.
    fn with_board(&self, args: impl Fn(bool) -> Vec<String>) -> Result<String, GhError> {
        match gh((self.path)().as_deref(), &args(true), None) {
            Err(GhError::Failed(message)) if message.contains("scope") => {
                gh((self.path)().as_deref(), &args(false), None)
            }
            other => other,
        }
    }
}

/// Why a repository given as text cannot be read.
const NOT_OWNER_NAME: &str = "the repository is not written `owner/name`";

/// An error about pull request or issue `number` of `repo`.
fn numbered<'a>(
    context: &'static str,
    repo: &'a str,
    number: u64,
) -> impl Fn(&dyn Display) -> PortError + 'a {
    move |cause| PortError::new(context, format!("{repo}#{number}: {cause}"))
}

impl Default for GhCli {
    /// Runs `gh` with the inherited `PATH`.
    fn default() -> Self {
        Self::new(inherited_path)
    }
}

impl GitHub for GhCli {
    fn latest_release(&self, repo: &str) -> Result<leon_domain::Release, PortError> {
        let error = |cause: &dyn Display| {
            PortError::new("reading the latest release", format!("{repo}: {cause}"))
        };
        query::owner_and_name(repo).ok_or_else(|| error(&NOT_OWNER_NAME))?;
        let out =
            gh((self.path)().as_deref(), &release::latest(repo), None).map_err(|e| error(&e))?;
        release::parse(&out).map_err(|e| error(&e))
    }

    fn download_release(
        &self,
        repo: &str,
        version: &str,
        name: &str,
        dir: &Path,
    ) -> Result<std::path::PathBuf, PortError> {
        const CONTEXT: &str = "downloading Leon";
        gh(
            (self.path)().as_deref(),
            &release::download(repo, version, name, dir),
            None,
        )
        .map_err(|e| PortError::new(CONTEXT, format!("{name}: {e}")))?;
        let file = dir.join(name);
        if file.is_file() {
            Ok(file)
        } else {
            Err(PortError::new(CONTEXT, format!("{name}: gh saved no file")))
        }
    }

    fn doctor(&self, needed: bool) -> leon_domain::DoctorSection {
        use leon_domain::{DoctorCheck, Health, Host, version_check};
        let check = match gh((self.path)().as_deref(), &["--version".to_owned()], None) {
            Err(GhError::Missing) => Host::GitHub.not_installed(needed),
            Err(error) => DoctorCheck::new(Health::Problem, "Installed", error.to_string()),
            Ok(out) => {
                let found = out.lines().next().unwrap_or_default().trim();
                version_check("Version", found, "2.101.0")
            }
        };
        leon_domain::DoctorSection {
            title: Host::GitHub.doctor_title().to_owned(),
            checks: vec![check],
        }
    }

    fn accounts(&self) -> Logins {
        auth::logins(gh((self.path)().as_deref(), &auth::status(), None))
    }

    fn log_in(
        &self,
        server: &str,
        cancel: &std::sync::atomic::AtomicBool,
        said: &mut dyn FnMut(LoginSaid),
    ) -> Result<(), PortError> {
        let error = |cause: &dyn Display| PortError::new("logging in to GitHub", cause);
        let command = run::login_command((self.path)().as_deref(), &auth::log_in(server));
        match run_login(command, cancel, auth::login_said, said) {
            Ok(Ok(())) => Ok(()),
            Ok(Err(why)) => Err(error(&why)),
            Err(e) => Err(error(&run::spawn_error(&e, None))),
        }
    }

    fn pull_request(
        &self,
        dir: &Path,
        _repo: Option<&str>,
        branch: &str,
    ) -> Result<Option<PullRequest>, PortError> {
        let error = |cause: &dyn Display| {
            PortError::new(
                "reading the pull request",
                format!("branch {branch} in {}: {cause}", dir.display()),
            )
        };
        match gh(
            (self.path)().as_deref(),
            &query::pull_request(branch),
            Some(dir),
        ) {
            Ok(json) => parse::pull_request(&json, branch).map_err(|e| error(&e)),
            Err(GhError::NoGitHubRepo) => Ok(None),
            Err(e) => Err(error(&e)),
        }
    }

    /// ⚠️ not verified: `gh` was not installed to run this query
    /// (2026-12-05); its fields are those of the pull request's checks.
    fn branch_checks(
        &self,
        dir: &Path,
        _repo: Option<&str>,
        branch: &str,
    ) -> Result<Vec<Check>, PortError> {
        let error = |cause: &dyn Display| {
            PortError::new(
                "reading the branch's checks",
                format!("branch {branch} in {}: {cause}", dir.display()),
            )
        };
        match gh(
            (self.path)().as_deref(),
            &query::branch_checks(branch),
            Some(dir),
        ) {
            Ok(json) => parse::branch_checks(&json).map_err(|e| error(&e)),
            Err(GhError::NoGitHubRepo) => Ok(Vec::new()),
            Err(e) => Err(error(&e)),
        }
    }

    fn my_issues(&self) -> Result<Vec<Issue>, PortError> {
        let error = |cause: &dyn Display| PortError::new("listing my issues", cause);
        let json = self
            .with_board(|board| query::search(query::MY_ISSUES, board))
            .map_err(|e| error(&e))?;
        parse::search_issues(&json).map_err(|e| error(&e))
    }

    fn my_pull_requests(&self) -> Result<Vec<PullRequest>, PortError> {
        let error = |cause: &dyn Display| PortError::new("listing my pull requests", cause);
        let json = gh(
            (self.path)().as_deref(),
            &query::search(query::MY_PULL_REQUESTS, false),
            None,
        )
        .map_err(|e| error(&e))?;
        parse::search_pull_requests(&json).map_err(|e| error(&e))
    }

    fn pull_request_by_number(&self, repo: &str, number: u64) -> Result<PullRequest, PortError> {
        let error = numbered("reading the pull request", repo, number);
        let (owner, name) = query::owner_and_name(repo).ok_or_else(|| error(&NOT_OWNER_NAME))?;
        let args = query::pull_request_by_number(owner, name, number);
        let json = gh((self.path)().as_deref(), &args, None).map_err(|e| error(&e))?;
        parse::pull_request_by_number(&json)
            .map_err(|e| error(&e))?
            .ok_or_else(|| error(&"GitHub sent no pull request"))
    }

    fn issue(&self, repo: &str, number: u64) -> Result<Issue, PortError> {
        let error = numbered("reading the issue", repo, number);
        let (owner, name) = query::owner_and_name(repo).ok_or_else(|| error(&NOT_OWNER_NAME))?;
        let json = self
            .with_board(|board| query::issue(owner, name, number, board))
            .map_err(|e| error(&e))?;
        parse::issue(&json)
            .map_err(|e| error(&e))?
            .ok_or_else(|| error(&"GitHub sent no issue"))
    }

    fn pull_request_diff(&self, repo: &str, number: u64) -> Result<Vec<FileDiff>, PortError> {
        let args = query::pull_request_diff(repo, number);
        gh((self.path)().as_deref(), &args, None)
            .map(|text| parse_diff(&text))
            .map_err(|e| numbered("reading the pull request's changes", repo, number)(&e))
    }

    fn my_repositories(&self) -> Result<Vec<leon_domain::Repository>, PortError> {
        let error = |cause: &dyn Display| PortError::new("listing my GitHub repositories", cause);
        let text =
            gh((self.path)().as_deref(), &query::my_repositories(), None).map_err(|e| error(&e))?;
        parse::repositories(&text).map_err(|e| error(&e))
    }

    fn clone_repository(&self, repo: &str, into: &Path) -> Result<std::path::PathBuf, PortError> {
        query::owner_and_name(repo)
            .ok_or_else(|| PortError::new("cloning", format!("{repo}: {NOT_OWNER_NAME}")))?;
        gh((self.path)().as_deref(), &query::clone(repo, into), None)
            .map_err(|e| PortError::new("cloning", format!("{repo}: {e}")))?;
        Ok(into.to_owned())
    }

    fn request_copilot_review(&self, repo: &str, number: u64) -> Result<(), PortError> {
        let args = query::copilot_review(repo, number);
        self.change("requesting a Copilot review", repo, number, &args)
    }

    fn comment(&self, item: &leon_domain::GhRef, body: &str) -> Result<(), PortError> {
        let args = query::comment(&item.repo, item.number, body);
        self.change("posting a comment", &item.repo, item.number, &args)
    }

    fn reply_to_thread(
        &self,
        _repo: &str,
        _number: u64,
        thread: &str,
        body: &str,
    ) -> Result<(), PortError> {
        gh(
            (self.path)().as_deref(),
            &query::reply_to_thread(thread, body),
            None,
        )
        .map(drop)
        .map_err(|e| PortError::new("answering a review thread", e))
    }

    fn resolve_thread(&self, _repo: &str, _number: u64, thread: &str) -> Result<(), PortError> {
        gh(
            (self.path)().as_deref(),
            &query::resolve_thread(thread),
            None,
        )
        .map(drop)
        .map_err(|e| PortError::new("resolving a review thread", e))
    }

    fn set_draft(&self, repo: &str, number: u64, draft: bool) -> Result<(), PortError> {
        let context = if draft {
            "converting the pull request to a draft"
        } else {
            "marking the pull request ready for review"
        };
        let args = query::set_draft(repo, number, draft);
        self.change(context, repo, number, &args)
    }
}

#[cfg(test)]
mod tests {
    use std::ffi::OsString;
    use std::fs;
    use std::path::Path;
    use std::process::Command;
    use std::sync::{Arc, OnceLock};

    use leon_core::ports::GitHub;
    use leon_domain::{Health, PrState};
    use tempfile::TempDir;

    use super::GhCli;

    static FAKE_PATH: OnceLock<Arc<OsString>> = OnceLock::new();

    fn fake_search_path() -> Option<Arc<OsString>> {
        FAKE_PATH.get().cloned()
    }

    /// Builds a local `gh` executable that only serves the recorded fixtures.
    fn fake_cli(temp: &TempDir) -> GhCli {
        let source_file = Path::new(env!("CARGO_MANIFEST_DIR")).join("fixtures/gh/fake.rs");
        let executable = temp
            .path()
            .join(if cfg!(windows) { "gh.exe" } else { "gh" });
        let status = Command::new("rustc")
            .args(["--edition", "2024"])
            .arg(&source_file)
            .args(["-o"])
            .arg(&executable)
            .status()
            .unwrap();
        assert!(status.success(), "could not build fake gh");
        let path = std::env::join_paths([temp.path()]).unwrap();
        let found = leon_core::programs::find(&path, "gh").unwrap();
        assert_eq!(
            found.canonicalize().unwrap(),
            executable.canonicalize().unwrap()
        );
        assert!(
            FAKE_PATH.set(Arc::new(path)).is_ok(),
            "fake gh path already initialized"
        );
        GhCli::new(fake_search_path)
    }

    // Windows starts a program found on Leon's own `PATH` too, whatever
    // `PATH` the child gets: gh cannot be hidden this way there.
    /// The GitHub CLI missing is a problem only while a project is on
    /// GitHub (DOCTOR-1).
    #[cfg(unix)]
    #[test]
    fn without_gh_doctor_says_whether_it_is_needed() {
        #[allow(clippy::unnecessary_wraps, reason = "a `SearchPath`")]
        fn nowhere() -> Option<Arc<OsString>> {
            Some(Arc::new(OsString::from("/nonexistent-leon-test")))
        }
        let section = GhCli::new(nowhere).doctor(true);
        assert_eq!(section.health(), Health::Problem);
        assert_eq!(section.checks[0].name, "Not installed");
        let section = GhCli::new(nowhere).doctor(false);
        assert_eq!(section.health(), Health::Info);
        assert_eq!(
            section.checks[0].detail,
            "optional: needed only for projects on GitHub"
        );
    }

    #[test]
    fn numbered_errors_identify_the_repository_and_number() {
        let error =
            super::numbered("reading the pull request", "acme/api", 42)(&"permission denied");
        assert_eq!(error.context, "reading the pull request");
        assert_eq!(error.message, "acme/api#42: permission denied");
    }

    #[test]
    fn cli_routes_recorded_answers_and_errors() {
        let temp = tempfile::tempdir().unwrap();
        let gh = fake_cli(&temp);
        let folder = temp.path();

        assert_eq!(gh.doctor(true).health(), Health::Ok);
        assert_eq!(gh.latest_release("acme/leon").unwrap().version, "0.4.2");
        assert_eq!(
            gh.latest_release("codex").unwrap_err().to_string(),
            "reading the latest release: codex: the repository is not written `owner/name`"
        );
        assert_eq!(
            gh.pull_request(folder, None, "feature")
                .unwrap()
                .unwrap()
                .state,
            PrState::Open
        );
        assert_eq!(gh.my_issues().unwrap().len(), 4);
        assert_eq!(gh.my_pull_requests().unwrap().len(), 3);
        assert_eq!(
            gh.pull_request_by_number("cli/cli", 15083).unwrap().number,
            15083
        );
        assert_eq!(gh.issue("acme/api", 101).unwrap().number, 101);
        assert_eq!(gh.pull_request_diff("acme/api", 12).unwrap().len(), 1);
        let error = gh.pull_request_diff("big/repo", 12).unwrap_err();
        assert!(error.message.contains("too large to show"), "{error}");

        gh.request_copilot_review("acme/api", 12).unwrap();
        let pr = leon_domain::GhRef::pull_request("acme/api", 12);
        gh.comment(&pr, "Looks good").unwrap();
        gh.reply_to_thread("acme/api", 12, "PRRT_1", "Fixed")
            .unwrap();
        gh.resolve_thread("acme/api", 12, "PRRT_1").unwrap();
        gh.set_draft("acme/api", 12, true).unwrap();
        gh.set_draft("acme/api", 12, false).unwrap();

        fs::write(temp.path().join("present.dmg"), "fixture").unwrap();
        assert_eq!(
            gh.download_release("acme/leon", "0.4.2", "present.dmg", temp.path())
                .unwrap(),
            temp.path().join("present.dmg")
        );
        let error = gh
            .download_release("acme/leon", "0.4.2", "missing.dmg", temp.path())
            .unwrap_err();
        assert_eq!(error.context, "downloading Leon");
        assert!(error.message.contains("missing.dmg"), "{error}");

        assert_eq!(gh.pull_request(folder, None, "no-repo").unwrap(), None);
        let invalid = gh.pull_request(folder, None, "bad-json").unwrap_err();
        assert_eq!(invalid.context, "reading the pull request");
        assert!(invalid.message.contains("expected"), "{invalid}");

        let error = gh.request_copilot_review("fail/repo", 12).unwrap_err();
        assert_eq!(error.context, "requesting a Copilot review");
        assert!(error.message.contains("fail/repo#12"), "{error}");
        let error = gh.pull_request_by_number("fail/repo", 12).unwrap_err();
        assert_eq!(error.context, "reading the pull request");
        assert!(error.message.contains("fail/repo#12"), "{error}");
    }
}
