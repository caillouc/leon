//! Talks to GitLab with the user's own `glab` login (HOST-1, I47), on any
//! GitLab `glab` is logged in to (gitlab.com or a company's own): a
//! branch's merge request or latest pipeline, the user's open issues and
//! merge requests, one merge request or issue by number, its changes, an
//! approval, a comment, draft or ready, a thread answered or resolved.
//!
//! Every call runs the GitLab CLI (`glab`, checked on 1.131.0, 2026-12-05)
//! with an argument list, never through a shell; reads are GitLab's GraphQL
//! or REST through `glab api --hostname <host>`. Leon passes the
//! repository's host, nothing more. Calls block: the core runs them off its
//! async workers.
//!
//! Must not: read, store or log a token (authentication stays inside
//! `glab`; `glab auth status` is read without `--show-token`, and its own
//! login in the browser keeps the token it gets); change anything on
//! GitLab beyond the port's approval, comment, draft state and thread
//! answer or resolution; depend on another adapter or on the UI.

mod hosts;
mod lists;
mod parse;
mod query;
mod run;

use std::fmt::Display;
use std::path::Path;
use std::sync::Mutex;
use std::time::Instant;

use leon_core::ports::{GitHub, PortError, SearchPath, inherited_path};
use leon_core::programs::run_login;
use leon_domain::{
    Account, Check, FileDiff, GhKind, GhRef, Issue, LoginSaid, Logins, PullRequest, Repository,
    parse_diff,
};

use crate::hosts::HostCache;
use crate::lists::{Kept, on_each};
use crate::query::host_and_path;
use crate::run::{GlabError, glab, glab_json, glab_on, spawn_error};

/// [`GitHub`] for GitLab, through the `glab` command line and the login the
/// user gave it.
#[derive(Debug)]
pub struct GlabCli {
    path: SearchPath,
    /// The logins `glab` has, kept a few minutes, read again each time
    /// Doctor runs or the Repositories page shows.
    hosts: Mutex<HostCache>,
    /// Each server's last good issues, merge requests and repositories,
    /// given again while it fails (`lists::on_each`).
    kept: (Kept<Issue>, Kept<PullRequest>, Kept<Repository>),
}

impl GlabCli {
    /// Runs `glab` with the `PATH` that `path` gives.
    pub fn new(path: SearchPath) -> Self {
        Self {
            path,
            hosts: Mutex::new(HostCache::default()),
            kept: Default::default(),
        }
    }

    /// The cache of logins.
    fn cache(&self) -> std::sync::MutexGuard<'_, HostCache> {
        self.hosts
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    fn run(&self, args: &[String]) -> Result<String, GlabError> {
        glab((self.path)().as_deref(), args)
    }

    /// The logins `glab` has; none when it cannot tell.
    fn hosts(&self) -> Vec<Account> {
        self.cache().get(Instant::now(), || self.read_hosts())
    }

    /// Asks `glab` for its logins.
    fn read_hosts(&self) -> Result<Vec<Account>, GlabError> {
        let json = glab_json((self.path)().as_deref(), &query::auth_status())?;
        parse::accounts(&json).map_err(|e| GlabError::Failed(e.to_string()))
    }

    /// The hosts to list the user's items on: those logged in.
    fn logged_in(&self) -> Result<Vec<String>, PortError> {
        let hosts: Vec<String> = self
            .hosts()
            .into_iter()
            .filter(|h| h.refused.is_none())
            .map(|h| h.server)
            .collect();
        if hosts.is_empty() {
            return Err(PortError::new(
                "reading GitLab",
                "glab is not logged in: run `glab auth login`",
            ));
        }
        Ok(hosts)
    }

    /// Runs a read of `repo` (`host/path`) and parses it; an error says
    /// `context` and which item.
    fn read<T>(
        &self,
        context: &'static str,
        item: &str,
        args: impl FnOnce(&str, &str) -> Vec<String>,
        parse: impl FnOnce(&str) -> Result<T, serde_json::Error>,
        repo: &str,
    ) -> Result<T, PortError> {
        let error = |cause: &dyn Display| PortError::new(context, format!("{item}: {cause}"));
        let (host, path) = self.on_host(repo).map_err(|e| error(&e))?;
        let out = self.run(&args(host, path)).map_err(|e| error(&e))?;
        parse(&out).map_err(|e| error(&e))
    }

    /// Runs a change of `repo`'s item `number`; an error says `context`.
    fn change(
        &self,
        context: &'static str,
        repo: &str,
        number: u64,
        args: impl FnOnce(&str, &str) -> Vec<String>,
    ) -> Result<(), PortError> {
        let error =
            |cause: &dyn Display| PortError::new(context, format!("{repo}!{number}: {cause}"));
        let (host, path) = self.on_host(repo).map_err(|e| error(&e))?;
        self.run(&args(host, path)).map(drop).map_err(|e| error(&e))
    }

    /// `repo`'s host and path, when `glab` has a login for that host,
    /// working or refused (a refused one's read fails with `glab`'s own
    /// words): it is never run for another (HOST-1).
    fn on_host<'a>(&self, repo: &'a str) -> Result<(&'a str, &'a str), String> {
        let (host, path) = host_and_path(repo).ok_or(NOT_GITLAB)?;
        if self.is_host(host) {
            Ok((host, path))
        } else {
            Err(format!("glab is not logged in to {host}"))
        }
    }

    /// A merge request read whole: with the issues it closes.
    fn with_closes(&self, repo: &str, mut mr: PullRequest) -> Result<PullRequest, PortError> {
        let number = mr.number;
        mr.closes = self.read(
            "reading the issues a merge request closes",
            &format!("{repo}!{number}"),
            |host, path| query::closes_issues(host, path, number),
            parse::closes_issues,
            repo,
        )?;
        Ok(mr)
    }
}

/// Why a repository cannot be read on GitLab.
const NOT_GITLAB: &str = "not a GitLab repository written `host/group/name`";

impl Default for GlabCli {
    /// Runs `glab` with the inherited `PATH`.
    fn default() -> Self {
        Self::new(inherited_path)
    }
}

impl GitHub for GlabCli {
    /// Any server `glab` keeps a login for, refused or not: a folder on a
    /// GitLab whose login expired stays GitLab's, so Doctor says its login
    /// is refused rather than its merge request vanishing (I64). The lists
    /// read only those whose login works (`logged_in`).
    fn is_host(&self, host: &str) -> bool {
        self.hosts()
            .iter()
            .any(|h| h.server.eq_ignore_ascii_case(host))
    }

    fn doctor(&self, needed: bool) -> leon_domain::DoctorSection {
        use leon_domain::{DoctorCheck, Health, Host, version_check};
        let check = match self.run(&["--version".to_owned()]) {
            Err(GlabError::Missing) => Host::GitLab.not_installed(needed),
            Err(error) => DoctorCheck::new(Health::Problem, "Installed", error.to_string()),
            Ok(out) => {
                let found = out.lines().next().unwrap_or_default().trim();
                version_check("Version", found, "1.131.0")
            }
        };
        leon_domain::DoctorSection {
            title: Host::GitLab.doctor_title().to_owned(),
            checks: vec![check],
        }
    }

    fn accounts(&self) -> Logins {
        match self.cache().refresh(Instant::now(), || self.read_hosts()) {
            Ok(accounts) => Logins::Read(accounts),
            Err(GlabError::Missing) => Logins::Missing,
            Err(GlabError::Failed(why)) => Logins::Unknown(why),
        }
    }

    fn log_in(
        &self,
        server: &str,
        cancel: &std::sync::atomic::AtomicBool,
        said: &mut dyn FnMut(LoginSaid),
    ) -> Result<(), PortError> {
        let error = |cause: &dyn Display| PortError::new("logging in to GitLab", cause);
        let command = run::login_command((self.path)().as_deref(), &query::log_in(server));
        match run_login(command, cancel, parse::login_said, said) {
            Ok(Ok(())) => {
                // Its new server is read again at the next call.
                self.cache().clear();
                Ok(())
            }
            Ok(Err(why)) => Err(error(&why)),
            Err(e) => Err(error(&spawn_error(&e))),
        }
    }

    fn pull_request(
        &self,
        _dir: &Path,
        repo: Option<&str>,
        branch: &str,
    ) -> Result<Option<PullRequest>, PortError> {
        let Some(repo) = repo else { return Ok(None) };
        let mr = self.read(
            "reading the merge request",
            &format!("branch {branch} of {repo}"),
            |host, path| query::merge_request(host, path, branch),
            |json| parse::merge_request(json, branch),
            repo,
        )?;
        mr.map(|mr| self.with_closes(repo, mr)).transpose()
    }

    fn branch_checks(
        &self,
        _dir: &Path,
        repo: Option<&str>,
        branch: &str,
    ) -> Result<Vec<Check>, PortError> {
        let Some(repo) = repo else {
            return Ok(Vec::new());
        };
        let host = host_and_path(repo).map_or("", |(host, _)| host);
        self.read(
            "reading the branch's pipeline",
            &format!("branch {branch} of {repo}"),
            |host, path| query::branch_pipeline(host, path, branch),
            |json| parse::branch_pipeline(json, host),
            repo,
        )
    }

    fn my_issues(&self) -> Result<Vec<Issue>, PortError> {
        let hosts = self.logged_in()?;
        on_each("listing my GitLab issues", &hosts, &self.kept.0, |host| {
            let out = self
                .run(&query::my_issues(host))
                .map_err(|e| e.to_string())?;
            parse::my_issues(&out).map_err(|e| e.to_string())
        })
    }

    fn my_pull_requests(&self) -> Result<Vec<PullRequest>, PortError> {
        let hosts = self.logged_in()?;
        on_each("listing my merge requests", &hosts, &self.kept.1, |host| {
            let out = self
                .run(&query::my_merge_requests(host))
                .map_err(|e| e.to_string())?;
            parse::my_merge_requests(&out).map_err(|e| e.to_string())
        })
    }

    fn pull_request_by_number(&self, repo: &str, number: u64) -> Result<PullRequest, PortError> {
        let item = format!("{repo}!{number}");
        let mr = self
            .read(
                "reading the merge request",
                &item,
                |host, path| query::merge_request_number(host, path, number),
                parse::merge_request_number,
                repo,
            )?
            .ok_or_else(|| {
                PortError::new(
                    "reading the merge request",
                    format!("{item}: GitLab sent none"),
                )
            })?;
        self.with_closes(repo, mr)
    }

    fn pull_request_diff(&self, repo: &str, number: u64) -> Result<Vec<FileDiff>, PortError> {
        self.read(
            "reading the merge request's changes",
            &format!("{repo}!{number}"),
            |host, path| query::merge_request_diff(host, path, number),
            |text| Ok(parse_diff(text)),
            repo,
        )
    }

    fn issue(&self, repo: &str, number: u64) -> Result<Issue, PortError> {
        let item = format!("{repo}#{number}");
        self.read(
            "reading the issue",
            &item,
            |host, path| query::issue(host, path, number),
            parse::issue,
            repo,
        )?
        .ok_or_else(|| PortError::new("reading the issue", format!("{item}: GitLab sent none")))
    }

    fn my_repositories(&self) -> Result<Vec<Repository>, PortError> {
        on_each(
            "listing my GitLab repositories",
            &self.logged_in()?,
            &self.kept.2,
            |host| {
                let mut repos = Vec::new();
                for page in 1.. {
                    let out = glab_on(
                        (self.path)().as_deref(),
                        host,
                        &query::my_repositories(page),
                    )
                    .map_err(|e| e.to_string())?;
                    let found = parse::repositories(&out).map_err(|e| e.to_string())?;
                    let last = found.len() < query::PER_PAGE;
                    repos.extend(found);
                    if last {
                        break;
                    }
                }
                Ok(repos)
            },
        )
    }

    fn clone_repository(&self, repo: &str, into: &Path) -> Result<std::path::PathBuf, PortError> {
        let (host, path) = self
            .on_host(repo)
            .map_err(|e| PortError::new("cloning", format!("{repo}: {e}")))?;
        glab_on((self.path)().as_deref(), host, &query::clone(path, into))
            .map_err(|e| PortError::new("cloning", format!("{repo}: {e}")))?;
        Ok(into.to_owned())
    }

    fn approve(&self, repo: &str, number: u64) -> Result<(), PortError> {
        self.change("approving the merge request", repo, number, |host, path| {
            query::approve(host, path, number)
        })
    }

    fn comment(&self, item: &GhRef, body: &str) -> Result<(), PortError> {
        let mr = item.kind == GhKind::PullRequest;
        self.change(
            "posting a comment",
            &item.repo,
            item.number,
            |host, path| query::comment(host, path, item.number, mr, body),
        )
    }

    fn set_draft(&self, repo: &str, number: u64, draft: bool) -> Result<(), PortError> {
        let context = if draft {
            "marking the merge request as a draft"
        } else {
            "marking the merge request ready"
        };
        self.change(context, repo, number, |host, path| {
            query::set_draft(host, path, number, draft)
        })
    }

    fn reply_to_thread(
        &self,
        repo: &str,
        number: u64,
        thread: &str,
        body: &str,
    ) -> Result<(), PortError> {
        self.change("answering a thread", repo, number, |host, path| {
            query::reply(host, path, number, thread, body)
        })
    }

    fn resolve_thread(&self, repo: &str, number: u64, thread: &str) -> Result<(), PortError> {
        self.change("resolving a thread", repo, number, |host, path| {
            query::resolve(host, path, number, thread)
        })
    }
}

// Windows starts a program found on Leon's own `PATH` too, whatever `PATH`
// the child gets: glab cannot be hidden this way there.
#[cfg(all(test, unix))]
mod tests {
    use std::ffi::OsString;
    use std::path::Path;
    use std::sync::Arc;

    use leon_core::ports::GitHub;
    use leon_domain::Health;

    use super::GlabCli;

    #[allow(clippy::unnecessary_wraps, reason = "a `SearchPath`")]
    fn nowhere() -> Option<Arc<OsString>> {
        Some(Arc::new(OsString::from("/nonexistent-leon-test")))
    }

    /// With `glab` missing: Doctor says whether it is needed (DOCTOR-1);
    /// no host is GitLab's but by its name, and GitLab shows nothing
    /// (HOST-1).
    #[test]
    fn without_glab_gitlab_shows_nothing_and_doctor_says_why() {
        let glab = GlabCli::new(nowhere);
        assert_eq!(glab.doctor(true).health(), Health::Problem);
        let optional = glab.doctor(false);
        assert_eq!(optional.health(), Health::Info);
        assert_eq!(optional.checks[0].name, "Not installed");
        assert!(!glab.is_host("git.example.org"));
        // The Repositories page says it is not installed, with how to.
        assert_eq!(glab.accounts(), leon_domain::Logins::Missing);
        assert!(glab.my_issues().is_err());
        assert!(glab.my_pull_requests().is_err());
        let dir = Path::new("/nonexistent-leon-test");
        assert!(
            glab.pull_request(dir, None, "main")
                .is_ok_and(|mr| mr.is_none())
        );
        assert!(
            glab.branch_checks(dir, None, "main")
                .is_ok_and(|c| c.is_empty())
        );
        // Leon's own releases are GitHub's: never asked of GitLab.
        assert!(glab.latest_release("acme/leon").is_err());
    }
}

#[cfg(test)]
mod host_tests {
    use std::time::Instant;

    use leon_core::ports::{GitHub, PortError, inherited_path};
    use leon_domain::{Account, GhRef};

    use super::GlabCli;
    use crate::hosts::HostCache;

    /// `glab` logged in to gitlab.com only: never run for another host.
    #[test]
    fn glab_is_never_run_for_a_host_it_is_not_logged_in_to() {
        let glab = GlabCli::new(inherited_path);
        *glab.cache() = HostCache::with(
            Instant::now(),
            vec![Account {
                server: "gitlab.com".into(),
                user: "dev-a".into(),
                source: None,
                refused: None,
                active: true,
            }],
        );
        let other = "gitlab.example.com/acme/api";
        let refused = |e: PortError| {
            assert!(
                e.message
                    .contains("glab is not logged in to gitlab.example.com"),
                "{e}"
            );
        };
        refused(glab.issue(other, 1).unwrap_err());
        refused(glab.approve(other, 1).unwrap_err());
        refused(
            glab.comment(&GhRef::pull_request(other, 1), "x")
                .unwrap_err(),
        );
        refused(
            glab.clone_repository(other, std::path::Path::new("/nowhere"))
                .unwrap_err(),
        );
        assert!(!glab.is_host("gitlab.example.com"));
        assert_eq!(glab.logged_in().unwrap(), ["gitlab.com"]);
    }

    /// A refused login keeps its server GitLab's, for a folder's origin
    /// (HOST-1, DOCTOR-1); its items are never listed (I64).
    #[test]
    fn a_server_whose_login_is_refused_stays_gitlab_s() {
        let glab = GlabCli::new(inherited_path);
        *glab.cache() = HostCache::with(
            Instant::now(),
            vec![Account {
                server: "git.example.org".into(),
                user: "dev-a".into(),
                source: None,
                refused: Some("401 Unauthorized".into()),
                active: true,
            }],
        );
        assert!(glab.is_host("Git.Example.org"));
        assert!(glab.logged_in().is_err());
    }
}
