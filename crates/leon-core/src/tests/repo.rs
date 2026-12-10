//! Git and GitHub state of a flow.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use leon_domain::{FileDiff, FileStatus, GhRef, Issue, PrState, PullRequest};

use crate::Detail;

use super::*;
use crate::ports::{Git, GitHub};

#[derive(Default)]
pub(super) struct FakeGit {
    /// `(folder, branch)` of each fetch, in order.
    pub fetches: Mutex<Vec<(PathBuf, String)>>,
    /// Folders' `origin` set by a test, `None` for none.
    pub origins: Mutex<HashMap<PathBuf, Option<String>>>,
    /// How many times each folder's `origin` was read.
    pub origin_reads: Mutex<HashMap<PathBuf, usize>>,
    /// How many profiles' ages were read.
    pub age_reads: Mutex<usize>,
}

impl FakeGit {
    /// `/code/api` and its worktrees cloned from gitlab.com over ssh,
    /// `/code/web` over https, no other folder with an `origin`: the Project
    /// workspace's tests.
    pub(super) fn on_gitlab() -> Self {
        let origins = [
            ("/code/api", Some("git@gitlab.com:acme/api.git")),
            (
                "/code/api/.worktrees/fix",
                Some("git@gitlab.com:acme/api.git"),
            ),
            (
                "/elsewhere/.worktrees/api-fix",
                Some("git@gitlab.com:acme/api.git"),
            ),
            ("/code/web", Some("https://gitlab.com/acme/web")),
            ("/docs/league", None),
        ];
        Self {
            origins: Mutex::new(
                origins
                    .into_iter()
                    .map(|(dir, origin)| (PathBuf::from(dir), origin.map(str::to_owned)))
                    .collect(),
            ),
            ..Self::default()
        }
    }
}

impl Git for FakeGit {
    fn fetch(&self, dir: &Path, branch: &str) -> Result<(), PortError> {
        self.fetches
            .lock()
            .unwrap()
            .push((dir.to_owned(), branch.to_owned()));
        Ok(())
    }
    /// The folder's own `origin` when a test gave one; else `/code/lab` and
    /// `/code/lab-main` are on gitlab.com, every other folder on GitHub.
    fn origin(&self, dir: &Path) -> Option<String> {
        *self
            .origin_reads
            .lock()
            .unwrap()
            .entry(dir.to_owned())
            .or_default() += 1;
        if let Some(origin) = self.origins.lock().unwrap().get(dir) {
            return origin.clone();
        }
        Some(
            if dir.starts_with("/code/lab") || dir.starts_with("/code/lab-main") {
                "git@gitlab.com:acme/lab.git".into()
            } else {
                "git@github.com:acme/api.git".into()
            },
        )
    }
    fn doctor(&self) -> leon_domain::DoctorSection {
        leon_domain::DoctorSection {
            title: "git".into(),
            checks: vec![],
        }
    }
    /// `/code/docs` sits on its default branch, `main`.
    fn branch(&self, dir: &Path) -> Option<String> {
        Some(
            if dir.starts_with("/code/web") {
                "web-fix"
            } else if dir.starts_with("/code/lab-main") {
                "main"
            } else if dir.starts_with("/code/lab") {
                "lab-fix"
            } else if dir.starts_with("/code/docs") {
                "main"
            } else {
                "fix-retry"
            }
            .into(),
        )
    }
    /// Every folder but a worktree under `.worktrees` is a repository's own.
    fn is_main_checkout(&self, dir: &Path) -> bool {
        !dir.components().any(|c| c.as_os_str() == ".worktrees")
    }
    /// `/code/api`, `/code/web`, `/code/docs` and [`real_repo`] are
    /// repositories, `/code/api/.worktrees/fix` and
    /// `/elsewhere/.worktrees/api-fix` worktrees of the first.
    fn working_tree(&self, path: &Path) -> Option<PathBuf> {
        let real = real_repo();
        if path.starts_with(&real) {
            return Some(real);
        }
        [
            "/code/api/.worktrees/fix",
            "/elsewhere/.worktrees/api-fix",
            "/code/api",
            "/code/web",
            "/code/docs",
        ]
        .into_iter()
        .find(|root| path.starts_with(root))
        .map(PathBuf::from)
    }
    fn default_base(&self, _dir: &Path) -> Option<String> {
        Some("origin/main".into())
    }
    /// `/code/api` got 3 commits since any day; elsewhere is no repository.
    fn commits_since(&self, dir: &Path, _day: leon_domain::Day) -> Option<u32> {
        *self.age_reads.lock().unwrap() += 1;
        (dir == Path::new("/code/api")).then_some(3)
    }
    /// From the fake working tree's root.
    fn folder_in_tree(&self, dir: &Path) -> Option<String> {
        let inside = dir.strip_prefix(self.working_tree(dir)?).ok()?;
        let parts: Vec<_> = inside
            .components()
            .map(|c| c.as_os_str().to_string_lossy())
            .collect();
        (!parts.is_empty()).then(|| parts.join("/"))
    }
    /// Only worktrees have changes while any flow ran: a file not
    /// committed and 2 commits, one after the flow's last activity, so
    /// counted only while it runs (no end).
    fn changed_during(&self, dir: &Path, during: (i64, Option<i64>)) -> Option<(u32, bool)> {
        self.working_tree(dir)?;
        let worktree = !self.is_main_checkout(dir);
        let commits = if during.1.is_some() { 1 } else { 2 };
        Some((if worktree { commits } else { 0 }, worktree))
    }
    fn changes(&self, _dir: &Path) -> Result<Vec<FileDiff>, PortError> {
        Ok(vec![file("src/retry.rs")])
    }
    /// `origin/main` is behind `origin/master`: since `main`, the branch
    /// diff holds one more file.
    fn branch_diff(&self, _dir: &Path, base: &str) -> Result<Vec<FileDiff>, PortError> {
        match base {
            "origin/main" => Ok(vec![file("src/retry.rs"), file("Cargo.lock")]),
            "origin/master" => Ok(vec![file("src/app.ts")]),
            _ => Err(PortError::new(
                "reading the branch diff",
                "unknown revision",
            )),
        }
    }
}

fn file(path: &str) -> FileDiff {
    FileDiff {
        path: path.into(),
        status: FileStatus::Modified,
        added: 1,
        removed: 0,
        binary: false,
        hunks: vec![],
    }
}

#[derive(Default)]
struct Gate {
    calls: AtomicUsize,
    released: AtomicBool,
}

impl Gate {
    fn wait(&self) {
        self.calls.fetch_add(1, Ordering::SeqCst);
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while !self.released.load(Ordering::SeqCst) {
            assert!(
                std::time::Instant::now() < deadline,
                "refresh gate never released"
            );
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
    }
}

#[derive(Default)]
pub(super) struct FakeGitHub {
    reviews: Mutex<Vec<u64>>,
    /// My issues are read: `acme/api#12`; else `gh` is not logged in.
    pub lists: std::sync::atomic::AtomicBool,
    /// How many times its logins were read.
    pub account_reads: std::sync::atomic::AtomicUsize,
    /// How each login ends, in order, once the test gives it; a login
    /// waits for its own meanwhile.
    pub login_ends: Mutex<std::collections::VecDeque<Result<(), String>>>,
    /// A login was cancelled.
    pub login_cancelled: std::sync::atomic::AtomicBool,
    /// `gh` logged out: no account.
    pub logged_out: std::sync::atomic::AtomicBool,
    /// Its logins are not answered while set.
    pub hold_accounts: std::sync::atomic::AtomicBool,
    /// A cancelled login ends well all the same: the CLI was done as the
    /// Cancel came.
    pub ends_well_when_cancelled: std::sync::atomic::AtomicBool,
    list_gate: Option<Arc<Gate>>,
    link_gate: Option<Arc<Gate>>,
}

/// `@dev-a`, logged in to github.com from the keyring.
pub(super) fn github_account() -> leon_domain::Account {
    leon_domain::Account {
        server: "github.com".into(),
        user: "dev-a".into(),
        source: Some(leon_domain::TokenSource::Keyring),
        refused: None,
        active: true,
    }
}

impl GitHub for FakeGitHub {
    fn doctor(&self, _needed: bool) -> leon_domain::DoctorSection {
        leon_domain::DoctorSection {
            title: "GitHub CLI".into(),
            checks: vec![],
        }
    }
    fn branch_checks(
        &self,
        _dir: &Path,
        _repo: Option<&str>,
        _branch: &str,
    ) -> Result<Vec<leon_domain::Check>, PortError> {
        Ok(vec![])
    }
    fn pull_request(
        &self,
        _dir: &Path,
        _repo: Option<&str>,
        branch: &str,
    ) -> Result<Option<PullRequest>, PortError> {
        // The web pull request goes straight to `master`.
        let (repo, number, closes, base) = match branch {
            "fix-retry" => ("acme/api", 7, GhRef::issue("acme/api", 12), "main"),
            "web-fix" => ("acme/web", 3, GhRef::issue("acme/web", 5), "master"),
            _ => return Ok(None),
        };
        Ok(Some(PullRequest {
            repo: repo.into(),
            number,
            title: "Fix retry".into(),
            url: String::new(),
            state: PrState::Open,
            branch: branch.into(),
            base: base.into(),
            labels: vec![],
            checks: vec![],
            rollup: None,
            reviewers: vec![],
            approved_by: vec![],
            comments: vec![],
            body: String::new(),
            threads: vec![],
            author: String::new(),
            closes: vec![closes],
            lines: None,
            conflicts: false,
        }))
    }
    fn my_issues(&self) -> Result<Vec<Issue>, PortError> {
        if let Some(gate) = &self.list_gate {
            gate.wait();
        }
        if self.lists.load(std::sync::atomic::Ordering::SeqCst) {
            return Ok(vec![self.issue("acme/api", 12)?]);
        }
        Err(PortError::new("listing my issues", "gh is not logged in"))
    }
    fn my_pull_requests(&self) -> Result<Vec<PullRequest>, PortError> {
        Ok(vec![])
    }
    /// Read by its number, the pull request is newer than by its branch:
    /// its checks have run since.
    fn pull_request_by_number(&self, repo: &str, number: u64) -> Result<PullRequest, PortError> {
        if let Some(gate) = &self.link_gate {
            gate.wait();
        }
        let pr = self.pull_request(Path::new("/code/api"), None, "fix-retry")?;
        pr.filter(|pr| pr.repo == repo && pr.number == number)
            .map(|pr| PullRequest {
                checks: vec![leon_domain::Check {
                    name: "test".into(),
                    state: leon_domain::CheckState::Pass,
                    url: None,
                }],
                ..pr
            })
            .ok_or_else(|| PortError::new("reading a pull request", "not found"))
    }
    fn pull_request_diff(&self, _repo: &str, number: u64) -> Result<Vec<FileDiff>, PortError> {
        if number == 404 {
            return Err(PortError::new(
                "reading the pull request's changes",
                "not found",
            ));
        }
        Ok(vec![file("src/retry.rs")])
    }
    fn issue(&self, repo: &str, number: u64) -> Result<Issue, PortError> {
        if let Some(gate) = &self.link_gate {
            gate.wait();
        }
        Ok(Issue {
            repo: repo.into(),
            number,
            title: "Retries give up".into(),
            url: String::new(),
            closed: false,
            labels: vec![],
            updated_at: 0,
            status: None,
            milestone: None,
            priority: None,
            iterations: vec![],
            assignees: vec!["octocat".into()],
            body: "They stop after 30 s.".into(),
            comments: vec![],
        })
    }
    fn request_copilot_review(&self, _repo: &str, number: u64) -> Result<(), PortError> {
        self.reviews.lock().unwrap().push(number);
        Ok(())
    }
    fn comment(&self, _item: &GhRef, _body: &str) -> Result<(), PortError> {
        Ok(())
    }
    /// `#99` answers slowly, as GitHub may.
    fn set_draft(&self, _repo: &str, number: u64, _draft: bool) -> Result<(), PortError> {
        if number == 99 {
            std::thread::sleep(std::time::Duration::from_millis(300));
        }
        self.reviews.lock().unwrap().push(number);
        Ok(())
    }
    /// `PRRT_2` is gone; the other threads take answers.
    fn reply_to_thread(
        &self,
        _repo: &str,
        _number: u64,
        thread: &str,
        _body: &str,
    ) -> Result<(), PortError> {
        if thread == "PRRT_2" {
            return Err(PortError::new(
                "answering a review thread",
                format!("{thread} is gone"),
            ));
        }
        Ok(())
    }
    fn resolve_thread(&self, _repo: &str, _number: u64, _thread: &str) -> Result<(), PortError> {
        Ok(())
    }
    fn my_repositories(&self) -> Result<Vec<leon_domain::Repository>, PortError> {
        Ok(vec![])
    }
    fn clone_repository(&self, repo: &str, _into: &Path) -> Result<PathBuf, PortError> {
        Err(PortError::new("cloning", format!("{repo}: not here")))
    }
    fn accounts(&self) -> leon_domain::Logins {
        use std::sync::atomic::Ordering::SeqCst;
        while self.hold_accounts.load(SeqCst) {
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        self.account_reads.fetch_add(1, SeqCst);
        if self.logged_out.load(SeqCst) {
            return leon_domain::Logins::Read(Vec::new());
        }
        leon_domain::Logins::Read(vec![github_account()])
    }
    /// Says a code and the page as `gh` does, then waits for the test to
    /// end it, or for a cancel.
    fn log_in(
        &self,
        server: &str,
        cancel: &std::sync::atomic::AtomicBool,
        said: &mut dyn FnMut(leon_domain::LoginSaid),
    ) -> Result<(), PortError> {
        use std::sync::atomic::Ordering::SeqCst;
        assert_eq!(server, "github.com");
        said(leon_domain::LoginSaid::Code("ABCD-1234".into()));
        said(leon_domain::LoginSaid::Page(
            "https://github.com/login/device".into(),
        ));
        loop {
            if let Some(end) = self.login_ends.lock().unwrap().pop_front() {
                return end.map_err(|why| PortError::new("logging in", why));
            }
            if cancel.load(SeqCst) {
                self.login_cancelled.store(true, SeqCst);
                if self.ends_well_when_cancelled.load(SeqCst) {
                    return Ok(());
                }
                return Err(PortError::new("logging in", "cancelled"));
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
    }
    fn latest_release(&self, repo: &str) -> Result<leon_domain::Release, PortError> {
        match repo {
            "acme/leon" => Ok(super::update::release()),
            "openai/codex" => Ok(leon_domain::Release {
                version: "0.174.0".into(),
                page: "https://github.com/openai/codex/releases/tag/rust-v0.174.0".into(),
                dmg: None,
                sha256: None,
            }),
            _ => panic!("no release of {repo} in this test"),
        }
    }
    fn download_release(
        &self,
        repo: &str,
        version: &str,
        name: &str,
        dir: &Path,
    ) -> Result<PathBuf, PortError> {
        assert_eq!((repo, version), ("acme/leon", "0.5.0"));
        Ok(dir.join(name))
    }
}

/// A Refresh while my lists are read adds no reading, neither then nor once
/// it ends: one reading at a time (GH-2).
#[tokio::test(flavor = "multi_thread")]
async fn a_list_refresh_while_one_runs_adds_none() {
    let storage = Arc::new(FakeStorage::default());
    storage
        .add_project("api", Path::new("/code/api"), 0)
        .unwrap();
    let backends = Arc::new(FakeBackends::default());
    let gate = Arc::new(Gate::default());
    let github = Arc::new(FakeGitHub {
        list_gate: Some(Arc::clone(&gate)),
        ..FakeGitHub::default()
    });
    let mut configured = ports(
        Arc::clone(&storage) as Arc<dyn Storage>,
        Arc::clone(&backends) as Arc<dyn Backends>,
    );
    configured.github = Arc::clone(&github) as Arc<dyn GitHub>;
    let core = start(
        &tokio::runtime::Handle::current(),
        configured,
        Settings::default(),
    );

    for _ in 0..200 {
        if gate.calls.load(Ordering::SeqCst) == 1 {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(5)).await;
    }
    assert_eq!(gate.calls.load(Ordering::SeqCst), 1);
    core.send(Intent::RefreshGitHub);
    tokio::time::sleep(std::time::Duration::from_millis(25)).await;
    assert_eq!(gate.calls.load(Ordering::SeqCst), 1);

    gate.released.store(true, Ordering::SeqCst);
    until(&core, "read", |s| !s.github_loading).await;
    tokio::time::sleep(std::time::Duration::from_millis(25)).await;
    assert_eq!(gate.calls.load(Ordering::SeqCst), 1);
}

/// A login that ends while my lists are read, logged out, reads them once
/// more when that reading lands: its answer is the old one (HOST-1).
#[tokio::test(flavor = "multi_thread")]
async fn a_login_ended_while_my_lists_are_read_reads_them_again() {
    let gate = Arc::new(Gate::default());
    let github = Arc::new(FakeGitHub {
        list_gate: Some(Arc::clone(&gate)),
        ..FakeGitHub::default()
    });
    let mut configured = ports(
        Arc::new(FakeStorage::default()) as Arc<dyn Storage>,
        Arc::new(FakeBackends::default()) as Arc<dyn Backends>,
    );
    configured.github = Arc::clone(&github) as Arc<dyn GitHub>;
    let core = start(
        &tokio::runtime::Handle::current(),
        configured,
        Settings::default(),
    );
    let calls = || gate.calls.load(Ordering::SeqCst);
    for _ in 0..200 {
        if calls() == 1 {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(5)).await;
    }
    assert_eq!(calls(), 1);
    core.send(Intent::LogIn {
        host: leon_domain::Host::GitHub,
        server: "github.com".into(),
    });
    github.login_ends.lock().unwrap().push_back(Ok(()));
    until(&core, "logged in", |s| {
        s.login.is_none() && s.doctor.is_some()
    })
    .await;
    // The origins read again meanwhile asked for a reading: none added.
    tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    assert_eq!(calls(), 1);

    gate.released.store(true, Ordering::SeqCst);
    for _ in 0..200 {
        if calls() >= 2 {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(5)).await;
    }
    assert!(calls() >= 2, "read again once the old reading landed");
}

#[tokio::test(flavor = "multi_thread")]
async fn overlapping_link_refreshes_coalesce_and_run_again_after_viewing_the_flow() {
    let storage = Arc::new(FakeStorage::default());
    storage
        .add_project("api", Path::new("/code/api"), 0)
        .unwrap();
    let mut flow = storage
        .create_flow(ProjectId(1), "Fix the retry bug", 0)
        .unwrap();
    let item = GhRef::issue("acme/api", 12);
    flow.links.push(item);
    storage.update_flow(&flow).unwrap();
    let backends = Arc::new(FakeBackends::default());
    let gate = Arc::new(Gate::default());
    let github = Arc::new(FakeGitHub {
        link_gate: Some(Arc::clone(&gate)),
        ..FakeGitHub::default()
    });
    let mut configured = ports(
        Arc::clone(&storage) as Arc<dyn Storage>,
        Arc::clone(&backends) as Arc<dyn Backends>,
    );
    configured.github = Arc::clone(&github) as Arc<dyn GitHub>;
    let core = start(
        &tokio::runtime::Handle::current(),
        configured,
        Settings::default(),
    );

    for _ in 0..200 {
        if gate.calls.load(Ordering::SeqCst) == 1 {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(5)).await;
    }
    assert_eq!(gate.calls.load(Ordering::SeqCst), 1);
    core.send(Intent::View(Some(flow.id)));
    tokio::time::sleep(std::time::Duration::from_millis(25)).await;
    assert_eq!(gate.calls.load(Ordering::SeqCst), 1);

    gate.released.store(true, Ordering::SeqCst);
    for _ in 0..200 {
        if gate.calls.load(Ordering::SeqCst) == 2 {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(5)).await;
    }
    assert_eq!(gate.calls.load(Ordering::SeqCst), 2);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_flow_shows_its_branch_changes_and_pull_request() {
    let h = harness();
    new_flow(&h, BackendKind::Codex).await;
    let id = until(&h.core, "conversation", |s| !s.flows.is_empty())
        .await
        .flows[0]
        .flow
        .id;
    h.core.send(Intent::View(Some(id)));
    let api = Path::new("/code/api");
    let s = until(&h.core, "pull request", |s| s.prs.contains_key(api)).await;
    let git = &s.git[api];
    assert_eq!(git.branch.as_deref(), Some("fix-retry"));
    assert_eq!(git.changes.len(), 1);
    assert_eq!(git.branch_diff.len(), 2);
    assert_eq!(s.prs[api].number, 7);
}

/// A pull request opened in its details replaces every copy Leon shows of
/// it: the flow's Info no longer lags behind the details (CTX-1, GH-3).
#[tokio::test(flavor = "multi_thread")]
async fn an_opened_pull_request_refreshes_every_copy_of_it() {
    let h = harness();
    new_flow(&h, BackendKind::Codex).await;
    let id = until(&h.core, "conversation", |s| !s.flows.is_empty())
        .await
        .flows[0]
        .flow
        .id;
    h.core.send(Intent::View(Some(id)));
    let api = Path::new("/code/api");
    let s = until(&h.core, "pull request", |s| s.prs.contains_key(api)).await;
    assert_eq!(s.prs[api].checks, vec![]);
    h.core
        .send(Intent::ShowDetail(Some(GhRef::pull_request("acme/api", 7))));
    let s = until(&h.core, "fresh checks", |s| {
        s.prs.get(api).is_some_and(|pr| !pr.checks.is_empty())
    })
    .await;
    assert_eq!(s.prs[api].checks[0].state, leon_domain::CheckState::Pass);
}

/// Looking at a flow fetches the base of its pull request once, not again
/// within five minutes (GIT-3, I22).
#[tokio::test(flavor = "multi_thread")]
async fn a_flows_base_is_fetched_when_looked_at() {
    let h = harness();
    new_flow(&h, BackendKind::Codex).await;
    let id = until(&h.core, "conversation", |s| !s.flows.is_empty())
        .await
        .flows[0]
        .flow
        .id;
    let api = Path::new("/code/api");
    h.core.send(Intent::View(Some(id)));
    until(&h.core, "pull request", |s| s.prs.contains_key(api)).await;
    h.core.send(Intent::RefreshGit(id));
    let fetched = || h.git.fetches.lock().unwrap().clone();
    for _ in 0..200 {
        if !fetched().is_empty() {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(5)).await;
    }
    // Again: once both are handled, and a fetch would have had time, none.
    h.core.send(Intent::RefreshGit(id));
    h.core.send(Intent::View(Some(id)));
    h.core.send(Intent::MarkUnread(id));
    until(&h.core, "handled", |s| s.flows[0].flow.unread).await;
    tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    assert_eq!(fetched(), [(api.to_owned(), "main".to_owned())]);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_github_failure_is_shown_not_fatal() {
    let h = harness();
    let s = until(&h.core, "github error", |s| s.github_error.is_some()).await;
    assert!(
        s.github_error
            .as_deref()
            .is_some_and(|e| e.contains("not logged in"))
    );
    // A reading that fails ends too: Refresh does not stay "Refreshing…".
    assert!(!s.github_loading);
    h.core.send(Intent::RefreshGitHub);
    until(&h.core, "read again", |s| !s.github_loading).await;
}

/// A pull request's changes are read from GitHub for the diff drawer, and
/// a failure says why (GH-3).
#[tokio::test(flavor = "multi_thread")]
async fn a_pull_requests_changes_come_from_github() {
    let h = harness();
    until(&h.core, "loaded", |s| s.loaded).await;
    h.core
        .send(Intent::ShowPrDiff(Some(GhRef::pull_request("acme/api", 7))));
    let s = until(&h.core, "the changes", |s| {
        s.pr_diff.as_ref().is_some_and(|d| d.files.is_some())
    })
    .await;
    let diff = s.pr_diff.clone().unwrap();
    let files = diff.files.unwrap().unwrap();
    assert_eq!(
        files.iter().map(|f| f.path.as_str()).collect::<Vec<_>>(),
        ["src/retry.rs"]
    );
    h.core.send(Intent::ShowPrDiff(Some(GhRef::pull_request(
        "acme/api", 404,
    ))));
    let s = until(&h.core, "the failure", |s| {
        s.pr_diff
            .as_ref()
            .is_some_and(|d| matches!(&d.files, Some(Err(e)) if e.contains("not found")))
    })
    .await;
    assert_eq!(s.pr_diff.as_ref().map(|d| d.pr.number), Some(404));
    h.core.send(Intent::ShowPrDiff(None));
    until(&h.core, "closed", |s| s.pr_diff.is_none()).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn requesting_a_copilot_review_says_so() {
    let h = harness();
    new_flow(&h, BackendKind::Codex).await;
    let id = until(&h.core, "conversation", |s| !s.flows.is_empty())
        .await
        .flows[0]
        .flow
        .id;
    h.core.send(Intent::View(Some(id)));
    until(&h.core, "pull request", |s| {
        s.prs.contains_key(Path::new("/code/api"))
    })
    .await;
    let pr = GhRef::pull_request("acme/api", 7);
    // Each action says how it went, failures included (GH-5, GH-8).
    let cases = [
        (
            Intent::RequestCopilotReview(pr.clone()),
            "Copilot review requested on #7",
        ),
        // Resolving answers "Fixed" first; an answer that fails resolves
        // nothing.
        (
            Intent::ResolveThread {
                pr: pr.clone(),
                thread: "PRRT_1".into(),
            },
            "Resolved as fixed",
        ),
        (
            Intent::ResolveThread {
                pr: pr.clone(),
                thread: "PRRT_2".into(),
            },
            "Could not resolve the thread: answering a review thread: PRRT_2 is gone",
        ),
        (
            Intent::ReplyToThread {
                pr: pr.clone(),
                thread: "PRRT_2".into(),
                body: "Done.".into(),
                resolve: true,
            },
            "Could not answer the thread: answering a review thread: PRRT_2 is gone",
        ),
        (
            Intent::ReplyToThread {
                pr: pr.clone(),
                thread: "PRRT_3".into(),
                body: "Done.".into(),
                resolve: false,
            },
            "Answer posted",
        ),
        (
            Intent::ReplyToThread {
                pr: pr.clone(),
                thread: "PRRT_4".into(),
                body: "Fixed.".into(),
                resolve: true,
            },
            "Answered and resolved",
        ),
    ];
    for (intent, said) in cases {
        h.core.send(intent);
        until(&h.core, said, |s| {
            s.flash.as_ref().is_some_and(|f| f.1 == said)
        })
        .await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn the_doctor_runs_when_asked_with_every_section() {
    let h = harness();
    until(&h.core, "loaded", |s| s.loaded).await;
    assert!(h.core.snapshot().doctor.is_none());
    h.core.send(Intent::RunDoctor);
    let s = until(&h.core, "doctor", |s| s.doctor.is_some()).await;
    let (_, sections) = s.doctor.clone().unwrap();
    let titles: Vec<&str> = sections.iter().map(|x| x.title.as_str()).collect();
    assert_eq!(titles, ["Leon", "Codex", "git", "GitHub CLI", "GitLab CLI"]);
    let leon: Vec<&str> = sections[0].checks.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(leon, ["Version", "Tools for agents"]);
    assert_eq!(sections[1].health(), leon_domain::Health::Problem);
    assert!(!s.doctor_running);
}

#[tokio::test(flavor = "multi_thread")]
async fn details_load_in_the_background_and_close() {
    let h = harness();
    until(&h.core, "loaded", |s| s.loaded).await;
    let item = GhRef::issue("acme/api", 12);
    h.core.send(Intent::ShowDetail(Some(item.clone())));
    let s = until(&h.core, "issue", |s| {
        matches!(&s.detail, Some(Detail::Issue(_)))
    })
    .await;
    let Some(Detail::Issue(issue)) = &s.detail else {
        unreachable!()
    };
    assert_eq!(
        (issue.number, issue.body.as_str()),
        (12, "They stop after 30 s.")
    );

    h.core.send(Intent::ShowDetail(Some(GhRef::pull_request(
        "acme/api", 99,
    ))));
    let s = until(&h.core, "failure", |s| {
        matches!(&s.detail, Some(Detail::Failed(..)))
    })
    .await;
    assert_eq!(
        s.detail.as_ref().map(Detail::item),
        Some(GhRef::pull_request("acme/api", 99))
    );
    h.core.send(Intent::ShowDetail(None));
    until(&h.core, "closed", |s| s.detail.is_none()).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_pull_request_goes_ready_or_back_to_draft() {
    let h = harness();
    until(&h.core, "loaded", |s| s.loaded).await;
    h.core
        .send(Intent::SetDraft(GhRef::pull_request("acme/api", 7), false));
    let s = until(&h.core, "flash", |s| s.flash.is_some()).await;
    assert_eq!(
        s.flash.as_ref().map(|f| f.1.as_str()),
        Some("#7 is ready for review")
    );
}

/// A GitHub action shows under way from its click until GitHub answers,
/// then its notice says how it went (GH-7).
#[tokio::test(flavor = "multi_thread")]
async fn an_action_shows_under_way_until_github_answers() {
    let h = harness();
    until(&h.core, "loaded", |s| s.loaded).await;
    let pr = GhRef::pull_request("acme/api", 99);
    h.core.send(Intent::SetDraft(pr.clone(), true));
    until(&h.core, "under way", |s| {
        s.acting.contains(&crate::Acting::Draft(pr.clone()))
    })
    .await;
    let s = until(&h.core, "done", |s| s.acting.is_empty()).await;
    assert_eq!(
        s.flash.as_ref().map(|(_, text)| text.as_str()),
        Some("#99 is a draft again")
    );
}

/// A repository's own checkout that exists on disk, for what needs a real
/// folder (`start_agent`): a folder of its own in the temporary one, not the
/// temporary folder itself, which is `/tmp` on Linux where other tests write.
pub(super) fn real_repo() -> PathBuf {
    let dir = std::env::temp_dir().join("leon-test-repo");
    std::fs::create_dir_all(&dir).unwrap();
    dir
}
