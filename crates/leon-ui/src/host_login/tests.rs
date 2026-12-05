use leon_core::Login;
use leon_domain::{Account, Host, Logins, TokenSource};

use super::{HostLine, LoginView, host_line, page_to_open, reads_on_focus};

fn account(server: &str, user: &str) -> Account {
    Account {
        server: server.into(),
        user: user.into(),
        source: Some(TokenSource::Keyring),
        refused: None,
        active: true,
    }
}

/// Each host says who, where and from where, or why not; "Log in"
/// where it is not logged in, and on GitLab for another server too.
#[test]
fn each_host_says_who_is_logged_in_or_offers_to_log_in() {
    let mut refused = account("gitlab.example.com", "");
    refused.refused = Some("401 Unauthorized".into());
    refused.source = Some(TokenSource::Environment(None));
    let accounts = [
        (
            Host::GitHub,
            Logins::Read(vec![account("github.com", "dev-a")]),
        ),
        (
            Host::GitLab,
            Logins::Read(vec![account("gitlab.com", "dev-a"), refused]),
        ),
    ];
    assert_eq!(
        host_line(Host::GitHub, &accounts, None),
        HostLine {
            accounts: vec![(
                "@dev-a on github.com · kept in the system keyring".into(),
                true
            )],
            note: None,
            log_in: None,
            login: None,
        }
    );
    let gitlab = host_line(Host::GitLab, &accounts, None);
    assert_eq!(
        gitlab.accounts[1],
        (
            "gitlab.example.com, refused: 401 Unauthorized · from an environment variable".into(),
            false
        )
    );
    assert_eq!(gitlab.log_in, Some(true));

    let cases = [
        (Logins::Read(vec![]), "Not logged in", Some(false)),
        (
            Logins::Missing,
            "Not installed. Install the GitHub CLI (`gh`, https://cli.github.com) so that \
             `gh` is on your PATH.",
            None,
        ),
        // Could not say (an old gh): no "Log in", it may be logged in.
        (
            Logins::Unknown("timed out".into()),
            "Could not ask gh: timed out",
            None,
        ),
    ];
    for (logins, note, log_in) in cases {
        let line = host_line(Host::GitHub, &[(Host::GitHub, logins)], None);
        assert_eq!(
            (line.note.as_deref(), line.log_in),
            (Some(note), log_in),
            "{note}"
        );
    }
    let unread = host_line(Host::GitLab, &[], None);
    assert_eq!(
        (unread.note.as_deref(), unread.log_in),
        (Some("Checking…"), None)
    );
}

/// A login running shows its code and page, and no "Log in" on either
/// host meanwhile (one would end the other); failed, why and the command
/// for a terminal (the fallback), and "Log in" again.
#[test]
fn a_login_shows_its_code_or_why_it_failed_with_the_command() {
    let accounts = [
        (Host::GitHub, Logins::Read(vec![])),
        (Host::GitLab, Logins::Read(vec![])),
    ];
    let mut login = Login {
        host: Host::GitLab,
        server: "gitlab.example.com".into(),
        code: None,
        page: Some("https://gitlab.example.com/oauth/authorize".into()),
        failed: None,
    };
    let line = host_line(Host::GitLab, &accounts, Some(&login));
    assert_eq!(line.log_in, None);
    assert_eq!(
        line.login,
        Some(LoginView::Waiting {
            server: "gitlab.example.com".into(),
            code: None,
            page: Some("https://gitlab.example.com/oauth/authorize".into()),
        })
    );
    assert_eq!(
        host_line(Host::GitHub, &accounts, Some(&login)).log_in,
        None
    );
    login.failed = Some("no OAuth application for glab there".into());
    let line = host_line(Host::GitLab, &accounts, Some(&login));
    assert_eq!(line.log_in, Some(true));
    assert_eq!(
        host_line(Host::GitHub, &accounts, Some(&login)).log_in,
        Some(false)
    );
    assert_eq!(
        line.login,
        Some(LoginView::Failed {
            server: "gitlab.example.com".into(),
            why: "no OAuth application for glab there".into(),
            command: Some("glab auth login --hostname gitlab.example.com".into()),
        })
    );
    // What was typed is no server: no command that cannot work.
    login.server = String::new();
    let line = host_line(Host::GitLab, &accounts, Some(&login));
    assert!(matches!(
        line.login,
        Some(LoginView::Failed { command: None, .. })
    ));
}

/// The page the CLI said opens once; a new one opens too.
#[test]
fn a_login_page_opens_once() {
    let page = Some("https://github.com/login/device");
    assert_eq!(page_to_open(None, page), page);
    assert_eq!(page_to_open(page, page), None);
    assert_eq!(page_to_open(page, None), None);
    assert_eq!(
        page_to_open(page, Some("https://gitlab.com/oauth")),
        Some("https://gitlab.com/oauth")
    );
}

/// Back in front, the logins are read again on Doctor and Repositories,
/// or while a failed login shows its terminal command (I51).
#[test]
fn the_logins_are_read_again_when_the_user_may_have_logged_in() {
    let failed = Login {
        host: Host::GitHub,
        server: "github.com".into(),
        code: None,
        page: None,
        failed: Some("cancelled".into()),
    };
    let waiting = Login {
        failed: None,
        ..failed.clone()
    };
    assert!(reads_on_focus(true, None));
    assert!(reads_on_focus(false, Some(&failed)));
    assert!(!reads_on_focus(false, Some(&waiting)));
    assert!(!reads_on_focus(false, None));
}
