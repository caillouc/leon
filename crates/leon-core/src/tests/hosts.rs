//! Two hosts (HOST-1, HOST-5, GL-1 to GL-4): each folder, item and action
//! goes to its own host; a host whose CLI is missing takes nothing from the
//! other.

use std::sync::Mutex;

use leon_domain::{Check, CheckState, GhRef, Health, Host, Issue, PrState, PullRequest};

use crate::Cloning;

use super::*;
use crate::ports::{GitHub, Storage};

/// A host whose CLI is not installed: every call fails.
pub(super) struct MissingHost(pub Host);

impl MissingHost {
    fn missing<T>(&self) -> Result<T, PortError> {
        Err(PortError::new(
            "reading the host",
            format!("{} CLI not installed", self.0.name()),
        ))
    }
}

impl GitHub for MissingHost {
    fn doctor(&self, needed: bool) -> leon_domain::DoctorSection {
        leon_domain::DoctorSection {
            title: self.0.doctor_title().to_owned(),
            checks: vec![self.0.not_installed(needed)],
        }
    }
    fn accounts(&self) -> leon_domain::Logins {
        leon_domain::Logins::Missing
    }
    fn log_in(
        &self,
        _server: &str,
        _cancel: &std::sync::atomic::AtomicBool,
        _said: &mut dyn FnMut(leon_domain::LoginSaid),
    ) -> Result<(), PortError> {
        self.missing()
    }
    fn pull_request(
        &self,
        _dir: &Path,
        _repo: Option<&str>,
        _branch: &str,
    ) -> Result<Option<PullRequest>, PortError> {
        self.missing()
    }
    fn branch_checks(
        &self,
        _dir: &Path,
        _repo: Option<&str>,
        _branch: &str,
    ) -> Result<Vec<Check>, PortError> {
        self.missing()
    }
    fn my_issues(&self) -> Result<Vec<Issue>, PortError> {
        self.missing()
    }
    fn my_pull_requests(&self) -> Result<Vec<PullRequest>, PortError> {
        self.missing()
    }
    fn pull_request_by_number(&self, _repo: &str, _number: u64) -> Result<PullRequest, PortError> {
        self.missing()
    }
    fn pull_request_diff(
        &self,
        _repo: &str,
        _number: u64,
    ) -> Result<Vec<leon_domain::FileDiff>, PortError> {
        self.missing()
    }
    fn issue(&self, _repo: &str, _number: u64) -> Result<Issue, PortError> {
        self.missing()
    }
    fn comment(&self, _item: &GhRef, _body: &str) -> Result<(), PortError> {
        self.missing()
    }
    fn set_draft(&self, _repo: &str, _number: u64, _draft: bool) -> Result<(), PortError> {
        self.missing()
    }
    fn reply_to_thread(
        &self,
        _repo: &str,
        _number: u64,
        _thread: &str,
        _body: &str,
    ) -> Result<(), PortError> {
        self.missing()
    }
    fn resolve_thread(&self, _repo: &str, _number: u64, _thread: &str) -> Result<(), PortError> {
        self.missing()
    }
    fn my_repositories(&self) -> Result<Vec<leon_domain::Repository>, PortError> {
        self.missing()
    }
    fn clone_repository(&self, _repo: &str, _into: &Path) -> Result<PathBuf, PortError> {
        self.missing()
    }
}

/// gitlab.com, where `/code/lab` is `acme/lab`: its branch `lab-fix` has
/// merge request `!3`, its branch `main` none but a running pipeline.
#[derive(Default)]
struct FakeGitLab {
    approved: Mutex<Vec<(String, u64)>>,
    /// `(repository, folder)` of each clone, in order.
    cloned: Mutex<Vec<(String, PathBuf)>>,
    /// The git a clone leaves its folder's `origin` in, when a test reads it.
    git: Option<Arc<repo::FakeGit>>,
    /// A branch's pipeline cannot be read.
    checks_fail: std::sync::atomic::AtomicBool,
    /// A clone that fails leaves the folder it started, as one stopped at
    /// its deadline does.
    leaves_a_folder: bool,
}

const LAB: &str = "gitlab.com/acme/lab";

fn merge_request() -> PullRequest {
    PullRequest {
        repo: LAB.into(),
        number: 3,
        title: "Retry the upload".into(),
        url: format!("https://{LAB}/-/merge_requests/3"),
        state: PrState::Draft,
        branch: "lab-fix".into(),
        base: "main".into(),
        labels: vec![],
        checks: vec![],
        rollup: Some(CheckState::Pass),
        reviewers: vec![],
        approved_by: vec![],
        comments: vec![],
        body: String::new(),
        threads: vec![],
        author: "dev-a".into(),
        closes: vec![],
        lines: None,
        conflicts: false,
    }
}

impl GitHub for FakeGitLab {
    fn doctor(&self, _needed: bool) -> leon_domain::DoctorSection {
        leon_domain::DoctorSection {
            title: "GitLab CLI".into(),
            checks: vec![],
        }
    }
    fn accounts(&self) -> leon_domain::Logins {
        leon_domain::Logins::Read(vec![leon_domain::Account {
            server: "gitlab.com".into(),
            ..repo::github_account()
        }])
    }
    fn log_in(
        &self,
        _server: &str,
        _cancel: &std::sync::atomic::AtomicBool,
        _said: &mut dyn FnMut(leon_domain::LoginSaid),
    ) -> Result<(), PortError> {
        Err(PortError::new("logging in", "not in this test"))
    }
    fn pull_request(
        &self,
        _dir: &Path,
        repo: Option<&str>,
        branch: &str,
    ) -> Result<Option<PullRequest>, PortError> {
        assert_eq!(repo, Some(LAB));
        Ok((branch == "lab-fix").then(merge_request))
    }
    fn branch_checks(
        &self,
        _dir: &Path,
        repo: Option<&str>,
        branch: &str,
    ) -> Result<Vec<Check>, PortError> {
        assert_eq!((repo, branch), (Some(LAB), "main"));
        if self.checks_fail.load(std::sync::atomic::Ordering::SeqCst) {
            return Err(PortError::new("reading the branch's pipeline", "offline"));
        }
        Ok(vec![Check {
            name: "test".into(),
            state: CheckState::Pending,
            url: None,
        }])
    }
    fn my_issues(&self) -> Result<Vec<Issue>, PortError> {
        Ok(vec![Issue {
            repo: LAB.into(),
            number: 8,
            title: "Uploads time out".into(),
            url: String::new(),
            closed: false,
            labels: vec![],
            updated_at: 0,
            status: None,
            priority: None,
            milestone: Some("v2".into()),
            iterations: vec![],
            assignees: vec![],
            body: String::new(),
            comments: vec![],
        }])
    }
    fn my_pull_requests(&self) -> Result<Vec<PullRequest>, PortError> {
        Ok(vec![merge_request()])
    }
    fn pull_request_by_number(&self, repo: &str, number: u64) -> Result<PullRequest, PortError> {
        assert_eq!((repo, number), (LAB, 3));
        Ok(merge_request())
    }
    fn pull_request_diff(
        &self,
        _repo: &str,
        _number: u64,
    ) -> Result<Vec<leon_domain::FileDiff>, PortError> {
        Ok(vec![])
    }
    fn issue(&self, _repo: &str, _number: u64) -> Result<Issue, PortError> {
        Ok(self.my_issues()?.remove(0))
    }
    fn approve(&self, repo: &str, number: u64) -> Result<(), PortError> {
        self.approved.lock().unwrap().push((repo.into(), number));
        Ok(())
    }
    fn comment(&self, _item: &GhRef, _body: &str) -> Result<(), PortError> {
        Ok(())
    }
    fn set_draft(&self, _repo: &str, _number: u64, _draft: bool) -> Result<(), PortError> {
        Ok(())
    }
    fn reply_to_thread(
        &self,
        _repo: &str,
        _number: u64,
        _thread: &str,
        _body: &str,
    ) -> Result<(), PortError> {
        Ok(())
    }
    fn resolve_thread(&self, _repo: &str, _number: u64, _thread: &str) -> Result<(), PortError> {
        Ok(())
    }
    fn my_repositories(&self) -> Result<Vec<leon_domain::Repository>, PortError> {
        Ok([LAB, NEW, BROKEN]
            .map(|repo| leon_domain::Repository {
                repo: repo.into(),
                description: String::new(),
            })
            .to_vec())
    }
    /// `gitlab.com/acme/broken` fails, as a clone into a folder taken would.
    fn clone_repository(&self, repo: &str, into: &Path) -> Result<PathBuf, PortError> {
        if repo == BROKEN {
            if self.leaves_a_folder {
                std::fs::create_dir_all(into.join(".git")).unwrap();
            }
            return Err(PortError::new("cloning", "destination path already exists"));
        }
        self.cloned
            .lock()
            .unwrap()
            .push((repo.into(), into.to_owned()));
        if let Some(git) = &self.git {
            let origin = format!("git@gitlab.com:{}.git", leon_domain::repo_path(repo));
            git.origins
                .lock()
                .unwrap()
                .insert(into.to_owned(), Some(origin));
        }
        Ok(into.to_owned())
    }
}

const NEW: &str = "gitlab.com/acme/new";
const BROKEN: &str = "gitlab.com/acme/broken";

/// A core whose projects, `/code/lab` and `/code/lab-main`, are on GitLab,
/// the GitHub CLI missing.
fn lab() -> (Harness, Arc<FakeGitLab>) {
    let storage = Arc::new(FakeStorage::default());
    for (name, path) in [("lab", "/code/lab"), ("lab-main", "/code/lab-main")] {
        storage.add_project(name, Path::new(path), 0).unwrap();
    }
    let (backends, gitlab, git) = (
        Arc::new(FakeBackends::default()),
        Arc::new(FakeGitLab::default()),
        Arc::new(repo::FakeGit::default()),
    );
    let core = start(
        &tokio::runtime::Handle::current(),
        Ports {
            github: Arc::new(MissingHost(Host::GitHub)),
            gitlab: Arc::clone(&gitlab) as Arc<dyn GitHub>,
            ..ports(
                Arc::clone(&storage) as Arc<dyn Storage>,
                Arc::clone(&backends) as Arc<dyn Backends>,
            )
        },
        Settings::default(),
    );
    let h = Harness {
        core,
        storage,
        backends,
        git,
    };
    (h, gitlab)
}

/// A flow started in project `project`, looked at.
async fn flow_in(h: &Harness, project: i64) -> ConversationId {
    until(&h.core, "loaded", |s| s.loaded).await;
    h.core.send(Intent::NewFlow {
        project: ProjectId(project),
        settings: settings(BackendKind::Codex),
        text: "Fix the upload".into(),
        images: Vec::new(),
        issue: None,
    });
    let s = until(&h.core, "flow", |s| !s.flows.is_empty()).await;
    h.core.send(Intent::View(Some(s.flows[0].flow.id)));
    started(h, 1).await;
    s.flows[0].conversations[0]
}

/// GitLab works with `gh` missing: my lists, an approval; GitHub's failure
/// says nothing, no project being on it (HOST-1, GL-2, GL-3).
#[tokio::test(flavor = "multi_thread")]
async fn gitlab_works_without_the_github_cli() {
    let (h, gitlab) = lab();
    let core = &h.core;
    let s = until(core, "my lists", |s| !s.my_prs.is_empty()).await;
    assert_eq!(s.my_issues[0].milestone.as_deref(), Some("v2"));
    assert_eq!(s.my_prs[0].item().text(), "gitlab.com/acme/lab!3");
    assert_eq!(s.github_error, None);
    assert_eq!(
        s.project_repos.get(&ProjectId(1)).map(String::as_str),
        Some(LAB)
    );

    let item = GhRef::pull_request(LAB, 3);
    core.send(Intent::Approve(item.clone()));
    until(core, "approved", |s| {
        s.flash.as_ref().is_some_and(|(_, m)| m == "!3 approved")
    })
    .await;
    assert_eq!(*gitlab.approved.lock().unwrap(), [(LAB.to_owned(), 3)]);
    // Shown approved at once, not at GitLab's next read (GL-2).
    assert!(core.snapshot().approved.contains(&item));

    // A Copilot review is GitHub's alone: GitLab is never asked.
    core.send(Intent::RequestCopilotReview(item));
    let s = until(core, "refused", |s| {
        s.flash
            .as_ref()
            .is_some_and(|(_, m)| m.starts_with("Could not request a Copilot review"))
    })
    .await;
    assert!(s.flash.as_ref().unwrap().1.contains("only on GitHub"));
}

/// Doctor: the missing GitHub CLI is optional, no project being on GitHub
/// (DOCTOR-1).
#[tokio::test(flavor = "multi_thread")]
async fn a_host_cli_no_project_needs_is_optional() {
    let (h, _gitlab) = lab();
    until(&h.core, "loaded", |s| s.loaded).await;
    h.core.send(Intent::RunDoctor);
    let s = until(&h.core, "doctor", |s| s.doctor.is_some()).await;
    let (_, sections) = s.doctor.clone().unwrap();
    let github = sections.iter().find(|s| s.title == "GitHub CLI").unwrap();
    assert_eq!(github.health(), Health::Info);
    assert!(sections.iter().any(|s| s.title == "GitLab CLI"));
}

/// With `glab` missing, GitHub works as before: my lists, a folder's pull
/// request, an action; the GitLab CLI stays optional (DOCTOR-1).
#[tokio::test(flavor = "multi_thread")]
async fn github_works_without_the_gitlab_cli() {
    let github = Arc::new(repo::FakeGitHub::default());
    github
        .lists
        .store(true, std::sync::atomic::Ordering::SeqCst);
    let storage = Arc::new(FakeStorage::default());
    storage
        .add_project("api", Path::new("/code/api"), 0)
        .unwrap();
    let backends = Arc::new(FakeBackends::default());
    let core = start(
        &tokio::runtime::Handle::current(),
        Ports {
            github: Arc::clone(&github) as Arc<dyn GitHub>,
            ..ports(
                Arc::clone(&storage) as Arc<dyn Storage>,
                Arc::clone(&backends) as Arc<dyn Backends>,
            )
        },
        Settings::default(),
    );
    let s = until(&core, "my issues", |s| !s.my_issues.is_empty()).await;
    assert_eq!(s.my_issues[0].repo, "acme/api");
    assert_eq!(s.github_error, None);
    let h = Harness {
        core: core.clone(),
        storage,
        backends,
        git: Arc::new(repo::FakeGit::default()),
    };
    new_flow(&h, BackendKind::Codex).await;
    let id = core.snapshot().flows[0].flow.id;
    core.send(Intent::View(Some(id)));
    let api = Path::new("/code/api");
    let s = until(&core, "pull request", |s| s.prs.contains_key(api)).await;
    core.send(Intent::SetDraft(s.prs[api].item(), false));
    until(&core, "ready", |s| {
        s.flash
            .as_ref()
            .is_some_and(|(_, m)| m == "#7 is ready for review")
    })
    .await;
    core.send(Intent::RunDoctor);
    let s = until(&core, "doctor", |s| s.doctor.is_some()).await;
    let (_, sections) = s.doctor.clone().unwrap();
    let gitlab = sections.iter().find(|s| s.title == "GitLab CLI").unwrap();
    assert_eq!(gitlab.health(), Health::Info);
}

/// One host failing keeps its items and says why; the other's are read
/// (HOST-1).
#[tokio::test(flavor = "multi_thread")]
async fn a_host_that_fails_keeps_its_items_and_the_other_is_read() {
    let github = Arc::new(repo::FakeGitHub::default());
    github
        .lists
        .store(true, std::sync::atomic::Ordering::SeqCst);
    let storage = Arc::new(FakeStorage::default());
    for (name, path) in [("api", "/code/api"), ("lab", "/code/lab")] {
        storage.add_project(name, Path::new(path), 0).unwrap();
    }
    let core = start(
        &tokio::runtime::Handle::current(),
        Ports {
            github: Arc::clone(&github) as Arc<dyn GitHub>,
            gitlab: Arc::new(FakeGitLab::default()),
            ..ports(
                Arc::clone(&storage) as Arc<dyn Storage>,
                Arc::new(FakeBackends::default()),
            )
        },
        Settings::default(),
    );
    let both = |s: &Snapshot| s.my_issues.len() == 2;
    until(&core, "both hosts", both).await;
    github
        .lists
        .store(false, std::sync::atomic::Ordering::SeqCst);
    core.send(Intent::RefreshGitHub);
    let s = until(&core, "github failed", |s| s.github_error.is_some()).await;
    let repos: Vec<&str> = s.my_issues.iter().map(|i| i.repo.as_str()).collect();
    assert_eq!(repos, ["acme/api", LAB]);
    assert!(
        s.github_error
            .as_deref()
            .unwrap()
            .contains("gh is not logged in")
    );
}

/// A GitLab item on a host `glab` is not logged in to is never linked:
/// the agent is told why (HOST-1).
#[tokio::test(flavor = "multi_thread")]
async fn an_item_on_a_host_glab_is_not_logged_in_to_is_not_linked() {
    let (h, _gitlab) = lab();
    let agent = flow_in(&h, 1).await;
    until(&h.core, "glab's hosts", |s| !s.gitlab_hosts.is_empty()).await;
    let linked = super::agents::call(
        &h,
        agent,
        crate::ports::AppToolCall::LinkGithub {
            url: "https://gitlab.example.com/team/api/-/merge_requests/3".into(),
            after: None,
        },
    )
    .await
    .unwrap_err();
    assert!(
        linked.contains("glab auth login --hostname gitlab.example.com"),
        "{linked}"
    );
}

/// A folder's branch on GitLab brings its merge request (GL-1); an agent
/// links it by GitLab's own reference (GL-4).
#[tokio::test(flavor = "multi_thread")]
async fn a_gitlab_folder_shows_its_merge_request() {
    let (h, _gitlab) = lab();
    let agent = flow_in(&h, 1).await;
    let lab = Path::new("/code/lab");
    let s = until(&h.core, "merge request", |s| s.prs.contains_key(lab)).await;
    assert_eq!(s.prs[lab].item(), GhRef::pull_request(LAB, 3));
    assert_eq!(s.git[lab].repo.as_deref(), Some(LAB));
    assert!(s.branch_checks.is_empty());
    let linked = super::agents::call(
        &h,
        agent,
        crate::ports::AppToolCall::LinkGithub {
            url: "acme/lab!3".into(),
            after: None,
        },
    )
    .await;
    assert_eq!(
        linked,
        Ok("Linked gitlab.com/acme/lab!3 to the flow: Leon shows it in Info.".to_owned())
    );
}

/// A branch with no merge request shows its latest pipeline (HOST-5).
#[tokio::test(flavor = "multi_thread")]
async fn a_branch_without_a_request_shows_its_pipeline() {
    let (h, _gitlab) = lab();
    flow_in(&h, 2).await;
    let dir = Path::new("/code/lab-main");
    let s = until(&h.core, "pipeline", |s| s.branch_checks.contains_key(dir)).await;
    assert_eq!(s.branch_checks[dir][0].state, CheckState::Pending);
    assert!(!s.prs.contains_key(dir));
}

/// A project added mid-run is on its host at once, and removed, no longer
/// (HOST-1): its host's lists and Doctor follow.
#[tokio::test(flavor = "multi_thread")]
async fn a_project_added_or_removed_mid_run_changes_the_hosts_in_use() {
    let h = harness();
    until(&h.core, "github's repo", |s| s.project_repos.len() == 1).await;
    h.core.send(Intent::AddProject(PathBuf::from("/code/lab")));
    let s = until(&h.core, "gitlab's repo", |s| s.project_repos.len() == 2).await;
    let lab = s
        .projects
        .iter()
        .find(|p| p.path == Path::new("/code/lab"))
        .unwrap()
        .id;
    assert_eq!(s.project_repos[&lab], LAB);
    h.core.send(Intent::RemoveProject(lab));
    let s = until(&h.core, "removed", |s| s.project_repos.len() == 1).await;
    assert!(!s.project_repos.contains_key(&lab));
}

/// HOST-2, HOST-3: my repositories on GitLab, `gh` missing; one picked not
/// here is cloned then added, one whose folder already has it as `origin`
/// is only added, a clone that fails says why.
#[tokio::test(flavor = "multi_thread")]
async fn picked_repositories_are_cloned_when_not_here_then_added() {
    let storage = Arc::new(FakeStorage::default());
    let (backends, gitlab) = (
        Arc::new(FakeBackends::default()),
        Arc::new(FakeGitLab::default()),
    );
    let core = start(
        &tokio::runtime::Handle::current(),
        Ports {
            github: Arc::new(MissingHost(Host::GitHub)),
            gitlab: Arc::clone(&gitlab) as Arc<dyn GitHub>,
            ..ports(
                Arc::clone(&storage) as Arc<dyn Storage>,
                Arc::clone(&backends) as Arc<dyn Backends>,
            )
        },
        Settings::default(),
    );
    until(&core, "loaded", |s| s.loaded).await;
    core.send(Intent::RefreshRepositories);
    let s = until(&core, "repositories", |s| s.repositories.is_some()).await;
    assert_eq!(s.repositories.as_ref().unwrap().len(), 3);
    assert_eq!(s.repositories_error, None);

    core.send(Intent::AddRepositories {
        repos: vec![LAB.into(), NEW.into(), BROKEN.into()],
        parent: PathBuf::from("/code"),
    });
    let s = until(&core, "added", |s| {
        s.projects.len() == 2
            && s.cloning
                .get(BROKEN)
                .is_some_and(|c| c != &Cloning::Running)
    })
    .await;
    let mut paths: Vec<&Path> = s.projects.iter().map(|p| p.path.as_path()).collect();
    paths.sort();
    assert_eq!(paths, [Path::new("/code/lab"), Path::new("/code/new")]);
    // `/code/lab` already has it as `origin`: added, not cloned.
    assert_eq!(
        *gitlab.cloned.lock().unwrap(),
        [(NEW.to_owned(), PathBuf::from("/code/new"))]
    );
    assert_eq!(
        s.cloning.get(BROKEN),
        Some(&Cloning::Failed(
            "cloning: destination path already exists".to_owned()
        ))
    );
    assert!(!s.cloning.contains_key(NEW));
}

/// `BROKEN` picked into `parent`, its clone leaving a folder as it fails.
async fn clone_broken_into(parent: &Path) {
    let core = start(
        &tokio::runtime::Handle::current(),
        Ports {
            github: Arc::new(MissingHost(Host::GitHub)),
            gitlab: Arc::new(FakeGitLab {
                leaves_a_folder: true,
                ..FakeGitLab::default()
            }),
            ..ports(
                Arc::new(FakeStorage::default()) as Arc<dyn Storage>,
                Arc::new(FakeBackends::default()),
            )
        },
        Settings::default(),
    );
    until(&core, "loaded", |s| s.loaded).await;
    core.send(Intent::AddRepositories {
        repos: vec![BROKEN.into()],
        parent: parent.to_owned(),
    });
    until(&core, "failed", |s| {
        matches!(s.cloning.get(BROKEN), Some(Cloning::Failed(_)))
    })
    .await;
}

/// HOST-3: a clone that fails removes the folder it made, never one that
/// was there before (finding 3).
#[tokio::test(flavor = "multi_thread")]
async fn a_failed_clone_removes_only_the_folder_it_made() {
    let made = tempfile::tempdir().unwrap();
    clone_broken_into(made.path()).await;
    assert!(!made.path().join("broken").exists());
    let there = tempfile::tempdir().unwrap();
    let mine = there.path().join("broken").join("notes.txt");
    std::fs::create_dir(there.path().join("broken")).unwrap();
    std::fs::write(&mine, "mine").unwrap();
    clone_broken_into(there.path()).await;
    assert!(mine.exists());
}

/// A core with GitLab cloning into `git`'s folders, the GitHub CLI missing,
/// over `storage` and Project workspace League at `/docs/league` whose
/// members `new` (the root of `gitlab.com/acme/new`), `worker` (its folder
/// `services/worker`) and `broken` are not on this machine.
async fn league_core(
    storage: &Arc<FakeStorage>,
    gitlab: &Arc<FakeGitLab>,
    git: &Arc<repo::FakeGit>,
) -> CoreHandle {
    use leon_domain::{Member, ProjectWorkspace};
    let files = Arc::new(super::workspaces::FakeFiles::default());
    let member = |name: &str, repository: &str, folder: Option<&str>| Member {
        name: name.into(),
        repository: Some(repository.into()),
        folder: folder.map(str::to_owned),
        ..Member::default()
    };
    files.put(
        "/docs/league",
        ProjectWorkspace {
            name: "League".into(),
            members: vec![
                member("new", NEW, None),
                member("worker", NEW, Some("services/worker")),
                member("broken", BROKEN, None),
            ],
            ..ProjectWorkspace::default()
        },
    );
    let core = start(
        &tokio::runtime::Handle::current(),
        Ports {
            github: Arc::new(MissingHost(Host::GitHub)),
            gitlab: Arc::clone(gitlab) as Arc<dyn GitHub>,
            git: Arc::clone(git) as Arc<dyn crate::ports::Git>,
            workspace_files: files,
            ..ports(
                Arc::clone(storage) as Arc<dyn Storage>,
                Arc::new(FakeBackends::default()),
            )
        },
        Settings::default(),
    );
    until(&core, "loaded", |s| s.loaded && s.workspaces.len() == 1).await;
    core
}

fn new_gitlab(git: &Arc<repo::FakeGit>) -> Arc<FakeGitLab> {
    Arc::new(FakeGitLab {
        git: Some(Arc::clone(git)),
        ..FakeGitLab::default()
    })
}

/// PW-3, HOST-3: "Clone" on a member not on this machine clones its
/// repository; the clone, a project, binds every member of that repository
/// without asking, at its root or its folder inside; a clone that fails
/// says why and binds nothing. The folder cloned into is kept and offered
/// again after a restart.
#[tokio::test(flavor = "multi_thread")]
async fn a_members_clone_binds_it_and_the_folder_is_offered_again() {
    let storage = Arc::new(FakeStorage::default());
    storage
        .add_project("league", Path::new("/docs/league"), 0)
        .unwrap();
    let git = Arc::new(repo::FakeGit::on_gitlab());
    let gitlab = new_gitlab(&git);
    let core = league_core(&storage, &gitlab, &git).await;
    assert_eq!(core.snapshot().clone_parent, None);
    core.send(Intent::AddRepositories {
        repos: [NEW, BROKEN].map(leon_domain::repo_of_address).to_vec(),
        parent: PathBuf::from("/code"),
    });
    let s = until(&core, "bound", |s| {
        s.bindings.len() == 2
            && s.cloning
                .get(BROKEN)
                .is_some_and(|c| c != &Cloning::Running)
    })
    .await;
    let mut bound: Vec<(&str, &Path)> = s
        .bindings
        .iter()
        .map(|b| (b.member.as_str(), b.folder.as_path()))
        .collect();
    bound.sort();
    let worker = Path::new("/code/new").join("services").join("worker");
    assert_eq!(
        bound,
        [
            ("new", Path::new("/code/new")),
            ("worker", worker.as_path())
        ]
    );
    assert!(matches!(s.cloning.get(BROKEN), Some(Cloning::Failed(_))));
    assert_eq!(s.clone_parent.as_deref(), Some(Path::new("/code")));
    drop(core);

    // Started again over the same store: the folder is offered again.
    let core = league_core(&storage, &new_gitlab(&git), &git).await;
    assert_eq!(
        core.snapshot().clone_parent.as_deref(),
        Some(Path::new("/code"))
    );
}

/// HOST-2: a repository added from Repositories by cloning binds the
/// members whose repository it is, as any project added does.
#[tokio::test(flavor = "multi_thread")]
async fn a_repository_cloned_from_repositories_binds_its_members() {
    let storage = Arc::new(FakeStorage::default());
    storage
        .add_project("league", Path::new("/docs/league"), 0)
        .unwrap();
    let git = Arc::new(repo::FakeGit::on_gitlab());
    let gitlab = new_gitlab(&git);
    let core = league_core(&storage, &gitlab, &git).await;
    core.send(Intent::RefreshRepositories);
    until(&core, "listed", |s| s.repositories.is_some()).await;
    core.send(Intent::AddRepositories {
        repos: vec![NEW.into()],
        parent: PathBuf::from("/code"),
    });
    let s = until(&core, "bound", |s| s.bindings.len() == 2).await;
    assert!(s.projects.iter().any(|p| p.path == Path::new("/code/new")));
    assert_eq!(gitlab.cloned.lock().unwrap().len(), 1);
}

/// HOST-3: two picked repositories of one name would clone into one
/// folder, whatever its case (macOS and Windows ignore it): the second
/// fails before anything runs, saying why, and never touches the first's.
#[tokio::test(flavor = "multi_thread")]
async fn two_repositories_into_one_folder_are_refused_before_cloning() {
    for other in ["gitlab.com/team/new", "gitlab.com/team/New"] {
        let (h, gitlab) = lab();
        until(&h.core, "loaded", |s| s.loaded).await;
        h.core.send(Intent::AddRepositories {
            repos: vec![NEW.into(), other.into()],
            parent: PathBuf::from("/code"),
        });
        let s = until(&h.core, "refused", |s| {
            matches!(s.cloning.get(other), Some(Cloning::Failed(_)))
        })
        .await;
        let Some(Cloning::Failed(why)) = s.cloning.get(other) else {
            unreachable!()
        };
        assert!(
            why.starts_with("gitlab.com/acme/new is cloned into"),
            "{why}"
        );
        until(&h.core, "cloned", |s| !s.cloning.contains_key(NEW)).await;
        let cloned: Vec<String> = gitlab
            .cloned
            .lock()
            .unwrap()
            .iter()
            .map(|(r, _)| r.clone())
            .collect();
        assert_eq!(cloned, [NEW], "{other}");
    }
}

/// A branch's checks that cannot be read again are forgotten, never shown
/// under a branch they are not of (HOST-5).
#[tokio::test(flavor = "multi_thread")]
async fn branch_checks_that_cannot_be_read_again_are_forgotten() {
    let (h, gitlab) = lab();
    flow_in(&h, 2).await;
    let dir = Path::new("/code/lab-main");
    until(&h.core, "pipeline", |s| s.branch_checks.contains_key(dir)).await;
    gitlab
        .checks_fail
        .store(true, std::sync::atomic::Ordering::SeqCst);
    let id = h.core.snapshot().flows[0].flow.id;
    h.core.send(Intent::View(Some(id)));
    until(&h.core, "forgotten", |s| !s.branch_checks.contains_key(dir)).await;
}
