//! Logging a host's CLI in from Leon (I51), with a fake CLI: what it says
//! shows; logged in, Doctor, the logins and the host lists are read again
//! at once; a failure says why until a login made elsewhere works; Cancel
//! ends the CLI.

use std::sync::atomic::Ordering;

use leon_domain::{Host, Logins};

use super::*;
use crate::ports::GitHub;

/// A core whose GitHub CLI is `github`, `glab` missing.
fn core_with(github: &Arc<repo::FakeGitHub>) -> CoreHandle {
    start(
        &tokio::runtime::Handle::current(),
        Ports {
            github: Arc::clone(github) as Arc<dyn GitHub>,
            ..ports(
                Arc::new(FakeStorage::default()) as Arc<dyn Storage>,
                Arc::new(FakeBackends::default()) as Arc<dyn Backends>,
            )
        },
        Settings::default(),
    )
}

fn log_in(core: &CoreHandle, host: Host, server: &str) {
    core.send(Intent::LogIn {
        host,
        server: server.into(),
    });
}

/// The code and page the CLI says show; once logged in, Doctor runs, and
/// the logins, my lists and my repositories are read again.
#[tokio::test(flavor = "multi_thread")]
async fn a_login_shows_its_code_then_reads_everything_again() {
    let github = Arc::new(repo::FakeGitHub::default());
    let core = core_with(&github);
    until(&core, "loaded", |s| s.loaded).await;
    log_in(&core, Host::GitHub, " GitHub.com ");
    let s = until(&core, "the code", |s| {
        s.login
            .as_ref()
            .is_some_and(|l| l.code.is_some() && l.page.is_some())
    })
    .await;
    let login = s.login.clone().unwrap();
    assert_eq!(
        (login.host, login.server.as_str(), login.failed),
        (Host::GitHub, "github.com", None)
    );
    assert_eq!(login.code.as_deref(), Some("ABCD-1234"));
    assert_eq!(
        login.page.as_deref(),
        Some("https://github.com/login/device")
    );
    assert!(s.doctor.is_none() && s.repositories.is_none());

    // The logins read before: GitHub's logged in, as `gh` says. Right
    // after the login, its line waits for the new reading, never the old
    // one (finding 2).
    github.logged_out.store(true, Ordering::SeqCst);
    core.send(Intent::ReadAccounts);
    until(&core, "logged out", |s| {
        s.accounts.contains(&(Host::GitHub, Logins::Read(vec![])))
    })
    .await;
    github.logged_out.store(false, Ordering::SeqCst);
    github.hold_accounts.store(true, Ordering::SeqCst);
    github.login_ends.lock().unwrap().push_back(Ok(()));
    let s = until(&core, "logged in", |s| s.login.is_none()).await;
    assert!(!s.accounts.iter().any(|(host, _)| *host == Host::GitHub));
    github.hold_accounts.store(false, Ordering::SeqCst);
    let s = until(&core, "read again", |s| {
        s.login.is_none() && s.doctor.is_some() && s.repositories.is_some()
    })
    .await;
    assert_eq!(
        s.accounts[0],
        (Host::GitHub, Logins::Read(vec![repo::github_account()]))
    );
    // Doctor and the Repositories page each asked who is logged in; the
    // page asks beside its list, so maybe a moment after it.
    for _ in 0..200 {
        if github.account_reads.load(Ordering::SeqCst) >= 2 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    assert!(github.account_reads.load(Ordering::SeqCst) >= 2);
    let (_, sections) = s.doctor.clone().unwrap();
    let section = sections.iter().find(|s| s.title == "GitHub CLI").unwrap();
    assert_eq!(
        section.checks.last().unwrap().detail,
        "@dev-a on github.com · kept in the system keyring"
    );
}

/// A failed login says why, and is forgotten once a login to its server
/// works, made in a terminal (the fallback); Cancel ends the CLI at once.
#[tokio::test(flavor = "multi_thread")]
async fn a_failed_login_says_why_and_cancel_ends_it() {
    let github = Arc::new(repo::FakeGitHub::default());
    let core = core_with(&github);
    until(&core, "loaded", |s| s.loaded).await;
    log_in(&core, Host::GitHub, "github.com");
    until(&core, "the code", |s| {
        s.login.as_ref().is_some_and(|l| l.code.is_some())
    })
    .await;
    github.login_ends.lock().unwrap().push_back(Err(
        "the code expired gho_16C7e42F292c6912E7710c838347Ae178B4a".into(),
    ));
    let s = until(&core, "failed", |s| {
        s.login.as_ref().is_some_and(|l| l.failed.is_some())
    })
    .await;
    // What the CLI said, never a token (finding 6).
    assert_eq!(
        s.login.as_ref().unwrap().failed.as_deref(),
        Some("the code expired [hidden]")
    );
    assert!(s.doctor.is_none());
    // Logged in meanwhile: the next reading of the logins clears it.
    core.send(Intent::RefreshRepositories);
    until(&core, "forgotten", |s| s.login.is_none()).await;

    log_in(&core, Host::GitHub, "github.com");
    until(&core, "the code", |s| {
        s.login.as_ref().is_some_and(|l| l.code.is_some())
    })
    .await;
    core.send(Intent::CancelLogIn);
    until(&core, "cancelled", |s| s.login.is_none()).await;
    for _ in 0..200 {
        if github.login_cancelled.load(Ordering::SeqCst) {
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    assert!(github.login_cancelled.load(Ordering::SeqCst));
    // Its end, after the cancel, changes nothing.
    tokio::time::sleep(Duration::from_millis(50)).await;
    assert!(core.snapshot().login.is_none());
}

/// Whether the fake's login was ended, waiting for it up to 2 s.
async fn cancelled(github: &repo::FakeGitHub) -> bool {
    for _ in 0..200 {
        if github.login_cancelled.load(Ordering::SeqCst) {
            return true;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    false
}

/// Leon quitting or restarting for an update drops the core: the login's
/// CLI is ended, never left running nor waited for (finding 1).
#[tokio::test(flavor = "multi_thread")]
async fn a_login_ends_with_leon() {
    let github = Arc::new(repo::FakeGitHub::default());
    let core = core_with(&github);
    until(&core, "loaded", |s| s.loaded).await;
    log_in(&core, Host::GitHub, "github.com");
    until(&core, "the code", |s| {
        s.login.as_ref().is_some_and(|l| l.code.is_some())
    })
    .await;
    drop(core);
    assert!(cancelled(&github).await);
}

/// One login at a time: another host's "Log in" meanwhile is refused,
/// never ending the one running (finding 4).
#[tokio::test(flavor = "multi_thread")]
async fn a_second_login_never_ends_the_first() {
    let github = Arc::new(repo::FakeGitHub::default());
    let core = core_with(&github);
    until(&core, "loaded", |s| s.loaded).await;
    log_in(&core, Host::GitHub, "github.com");
    until(&core, "the code", |s| {
        s.login.as_ref().is_some_and(|l| l.code.is_some())
    })
    .await;
    log_in(&core, Host::GitLab, "gitlab.com");
    core.send(Intent::RefreshGitHub);
    tokio::time::sleep(Duration::from_millis(100)).await;
    let s = core.snapshot();
    let login = s.login.as_ref().unwrap();
    assert_eq!((login.host, login.failed.as_deref()), (Host::GitHub, None));
    assert!(!github.login_cancelled.load(Ordering::SeqCst));
}

/// Logged in just as Cancel was clicked: its end reaches Leon after the
/// Cancel, and everything is read again all the same (finding 10).
#[tokio::test(flavor = "multi_thread")]
async fn a_login_done_as_it_was_cancelled_reads_everything_again() {
    let github = Arc::new(repo::FakeGitHub::default());
    github
        .ends_well_when_cancelled
        .store(true, Ordering::SeqCst);
    let core = core_with(&github);
    until(&core, "loaded", |s| s.loaded).await;
    log_in(&core, Host::GitHub, "github.com");
    let s = until(&core, "the code", |s| {
        s.login.as_ref().is_some_and(|l| l.code.is_some())
    })
    .await;
    assert!(s.doctor.is_none() && s.repositories.is_none());
    core.send(Intent::CancelLogIn);
    until(&core, "read again", |s| {
        s.login.is_none() && s.doctor.is_some() && s.repositories.is_some()
    })
    .await;
}

/// Logged in in a terminal (the fallback): the logins read when Leon is
/// back in front find it, and everything is read again by itself (I51,
/// finding 8).
#[tokio::test(flavor = "multi_thread")]
async fn a_login_made_in_a_terminal_shows_by_itself() {
    let github = Arc::new(repo::FakeGitHub::default());
    github.logged_out.store(true, Ordering::SeqCst);
    let core = core_with(&github);
    until(&core, "loaded", |s| s.loaded).await;
    core.send(Intent::ReadAccounts);
    until(&core, "logged out", |s| {
        s.accounts.contains(&(Host::GitHub, Logins::Read(vec![])))
    })
    .await;
    assert!(core.snapshot().doctor.is_none());
    github.logged_out.store(false, Ordering::SeqCst);
    core.send(Intent::ReadAccounts);
    let s = until(&core, "read again", |s| {
        s.doctor.is_some() && s.repositories.is_some()
    })
    .await;
    assert!(
        s.accounts
            .contains(&(Host::GitHub, Logins::Read(vec![repo::github_account()])))
    );
}

/// A server that is none, or would read as a flag, never reaches the CLI;
/// none typed is the CLI's own; a host whose CLI is missing says why.
#[tokio::test(flavor = "multi_thread")]
async fn a_login_the_cli_cannot_run_says_why() {
    let github = Arc::new(repo::FakeGitHub::default());
    let core = core_with(&github);
    until(&core, "loaded", |s| s.loaded).await;
    log_in(&core, Host::GitLab, "--token=x");
    let s = until(&core, "refused", |s| {
        s.login.as_ref().is_some_and(|l| l.failed.is_some())
    })
    .await;
    let login = s.login.as_ref().unwrap();
    assert!(
        login
            .failed
            .as_deref()
            .unwrap()
            .contains("not a server's name")
    );
    // No server kept: no terminal command that cannot work (finding 9).
    assert_eq!(login.server, "");
    log_in(&core, Host::GitLab, " ");
    let s = until(&core, "missing", |s| {
        s.login
            .as_ref()
            .is_some_and(|l| l.server == "gitlab.com" && l.failed.is_some())
    })
    .await;
    assert!(
        s.login
            .as_ref()
            .unwrap()
            .failed
            .as_deref()
            .unwrap()
            .contains("not installed")
    );
}
