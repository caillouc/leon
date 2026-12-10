//! Who a host's CLI is logged in as, on which server, and where that login
//! comes from (HOST-1, DOCTOR-1); what Doctor says of it; what a CLI's own
//! login in the browser tells the user (I51). The CLI keeps the login:
//! Leon reads who, never a token (I47).

use crate::{DoctorCheck, Health, Host};

/// Where a CLI's login comes from, as the CLI says it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TokenSource {
    /// An environment variable, by name when the CLI says it (`GH_TOKEN`):
    /// it wins over any login the CLI keeps.
    Environment(Option<String>),
    /// The system's keyring, where the CLI put it when it logged in.
    Keyring,
    /// The CLI's own configuration file.
    ConfigFile,
}

impl TokenSource {
    fn describe(&self, host: Host) -> String {
        match self {
            Self::Environment(Some(var)) => format!("from the environment variable {var}"),
            Self::Environment(None) => "from an environment variable".to_owned(),
            Self::Keyring => "kept in the system keyring".to_owned(),
            Self::ConfigFile => format!("kept in {}'s config file", host.program()),
        }
    }
}

/// One login of a host's CLI.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Account {
    /// The server: `github.com`, `gitlab.com`, a company's GitLab.
    pub server: String,
    /// The user's name there; empty when the CLI could not tell.
    pub user: String,
    /// Where the login comes from, when the CLI says it.
    pub source: Option<TokenSource>,
    /// Why the server refused it; `None` when it works.
    pub refused: Option<String>,
    /// The account the CLI uses on its server, when it keeps several (gh).
    pub active: bool,
}

impl Account {
    /// How it reads: "@dev on github.com · kept in the system keyring".
    pub fn describe(&self, host: Host) -> String {
        let who = if self.user.is_empty() {
            self.server.clone()
        } else {
            format!("@{} on {}", self.user, self.server)
        };
        let mut parts = vec![match &self.refused {
            Some(why) => format!("{who}, refused: {why}"),
            None => who,
        }];
        if !self.active {
            parts.push("not the account in use".to_owned());
        }
        parts.extend(self.source.as_ref().map(|s| s.describe(host)));
        parts.join(" · ")
    }

    /// What to do about a refused login: an environment variable wins over
    /// any login, so logging in again would not help; "below" only when
    /// Leon offers "Log in" for its server (`offered`).
    fn fix(&self, host: Host, offered: bool) -> String {
        let command = host.login_command(&self.server);
        match &self.source {
            Some(TokenSource::Environment(var)) => format!(
                "{} is used before any login {} keeps: give it a working token, or unset it",
                var.as_deref().unwrap_or("The environment variable"),
                host.program()
            ),
            _ if offered && host.reads(&self.server) => {
                format!("Log in again below, or run `{command}` in a terminal")
            }
            _ => format!("Run `{command}` in a terminal"),
        }
    }
}

/// What a host's CLI says of its logins.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Logins {
    /// Its CLI is not installed.
    Missing,
    /// It could not be asked, with why.
    Unknown(String),
    /// Its logins; none when it is logged out.
    Read(Vec<Account>),
}

impl Logins {
    /// Whether a login on `server` works.
    pub fn works_on(&self, server: &str) -> bool {
        match self {
            Self::Read(accounts) => accounts
                .iter()
                .any(|a| a.refused.is_none() && a.server.eq_ignore_ascii_case(server)),
            Self::Missing | Self::Unknown(_) => false,
        }
    }
}

/// What a CLI's login in the browser tells the user, as it says it (I51).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LoginSaid {
    /// The one-time code to give the page.
    Code(String),
    /// The page to log in on.
    Page(String),
}

impl LoginSaid {
    /// A page to open, only an `http(s)` address.
    pub fn page(url: &str) -> Option<Self> {
        let url = url.trim();
        (url.starts_with("https://") || url.starts_with("http://"))
            .then(|| Self::Page(url.to_owned()))
    }
}

/// A server's name as the user typed it — `gitlab.example.com`, or an
/// address on it such as `https://gitlab.example.com/acme/api` — in lower
/// case; `None` when empty, holding a space, or starting with `-`, which
/// its CLI would read as a flag.
pub fn server_name(text: &str) -> Option<String> {
    let text = text.trim();
    let text = text
        .strip_prefix("https://")
        .or_else(|| text.strip_prefix("http://"))
        .unwrap_or(text);
    let text = text.split('/').next().unwrap_or_default();
    let valid = !text.is_empty()
        && !text.starts_with('-')
        && text
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | ':' | '_'));
    valid.then(|| text.to_ascii_lowercase())
}

/// The prefixes of GitHub's and GitLab's tokens (GitHub's "About
/// authentication" and GitLab's "Token prefixes" documentation, read
/// 2026-12-05).
const TOKEN_PREFIXES: [&str; 12] = [
    "ghp_",
    "gho_",
    "ghu_",
    "ghs_",
    "ghr_",
    "github_pat_",
    "glpat-",
    "gloas-",
    "glrt-",
    "glptt-",
    "gldt-",
    "glcbt-",
];

/// `text` with whatever may be a token hidden, before a CLI's words are
/// kept or shown: a word starting as a GitHub or GitLab token does, or any
/// long run of letters and digits (an OAuth token has no prefix).
pub fn hide_secrets(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut word = String::new();
    let flush = |word: &mut String, out: &mut String| {
        let secret = TOKEN_PREFIXES.iter().any(|p| word.starts_with(p))
            || (word.len() >= 24
                && word.chars().any(|c| c.is_ascii_digit())
                && word.chars().any(|c| c.is_ascii_alphabetic()));
        out.push_str(if secret { "[hidden]" } else { word });
        word.clear();
    };
    for c in text.chars() {
        if c.is_ascii_alphanumeric() || matches!(c, '_' | '-') {
            word.push(c);
        } else {
            flush(&mut word, &mut out);
            out.push(c);
        }
    }
    flush(&mut word, &mut out);
    out
}

/// What Doctor says of a check of a host CLI's login.
const LOGGED_IN: &str = "Logged in";

impl Host {
    /// The program it runs.
    pub fn program(self) -> &'static str {
        match self {
            Self::GitHub => "gh",
            Self::GitLab => "glab",
        }
    }

    /// Its CLI, as said in a sentence.
    fn cli(self) -> &'static str {
        match self {
            Self::GitHub => "the GitHub CLI",
            Self::GitLab => "the GitLab CLI",
        }
    }

    /// Its CLI's section in Doctor.
    pub fn doctor_title(self) -> &'static str {
        match self {
            Self::GitHub => "GitHub CLI",
            Self::GitLab => "GitLab CLI",
        }
    }

    /// The server its CLI logs in to unless told another.
    pub fn default_server(self) -> &'static str {
        match self {
            Self::GitHub => "github.com",
            Self::GitLab => "gitlab.com",
        }
    }

    /// How to install its CLI; Leon never installs it.
    pub fn install(self) -> &'static str {
        match self {
            Self::GitHub => {
                "Install the GitHub CLI (`gh`, https://cli.github.com) so that `gh` is on your PATH"
            }
            Self::GitLab => {
                "Install the GitLab CLI (`glab`, https://gitlab.com/gitlab-org/cli) so that \
                 `glab` is on your PATH"
            }
        }
    }

    /// The command that logs its CLI in to `server` from a terminal.
    pub fn login_command(self, server: &str) -> String {
        format!("{} auth login --hostname {server}", self.program())
    }

    /// Doctor's check for its CLI not installed (DOCTOR-1): a problem while
    /// one of the user's projects is on this host (`needed`), else only
    /// optional.
    pub fn not_installed(self, needed: bool) -> DoctorCheck {
        if needed {
            DoctorCheck::new(
                Health::Problem,
                "Not installed",
                format!(
                    "a project's origin is on {}: Leon reads it with {}",
                    self.name(),
                    self.cli()
                ),
            )
        } else {
            DoctorCheck::new(
                Health::Info,
                "Not installed",
                format!("optional: needed only for projects on {}", self.name()),
            )
        }
        .fix(self.install())
    }

    /// Whether Leon offers "Log in" for this host, given what its CLI said:
    /// GitLab while its CLI answers (another server can always be added);
    /// GitHub while github.com has no working login. Never when its CLI is
    /// missing or could not say its logins (an old `gh` may be logged in).
    pub fn offers_login(self, logins: &Logins) -> bool {
        match (logins, self) {
            (Logins::Missing | Logins::Unknown(_), _) => false,
            (Logins::Read(_), Self::GitLab) => true,
            (Logins::Read(_), Self::GitHub) => !logins.works_on(self.default_server()),
        }
    }

    /// Whether Leon reads `server` on this host, and "Log in" in Leon logs
    /// in to it: on GitLab any server (it is typed), on GitHub only
    /// github.com (`known_repo`).
    fn reads(self, server: &str) -> bool {
        self == Self::GitLab || server.eq_ignore_ascii_case(self.default_server())
    }

    /// Doctor's checks of its CLI's logins (DOCTOR-1): each account and
    /// server, and where its login comes from. None working on a server
    /// Leon reads is a problem while a project is on this host (`needed`),
    /// else only said; one refused beside one working is a warning; one
    /// refused on a server Leon never reads (GitHub Enterprise) is only
    /// said. Nothing when the CLI is missing: its version's check says it.
    pub fn login_checks(self, logins: &Logins, needed: bool) -> Vec<DoctorCheck> {
        let accounts = match logins {
            Logins::Missing => return Vec::new(),
            Logins::Unknown(why) => {
                return vec![DoctorCheck::new(
                    Health::Warning,
                    LOGGED_IN,
                    format!("could not ask {}: {why}", self.program()),
                )];
            }
            Logins::Read(accounts) => accounts,
        };
        let lacking = if needed {
            Health::Problem
        } else {
            Health::Info
        };
        let read = |a: &Account| self.reads(&a.server);
        let none = (!accounts.iter().any(read)).then(|| {
            DoctorCheck::new(lacking, LOGGED_IN, "no").fix(format!(
                "Log in below, or run `{}` in a terminal",
                self.login_command(self.default_server())
            ))
        });
        let works = accounts.iter().any(|a| read(a) && a.refused.is_none());
        let offered = self.offers_login(logins);
        let checks = accounts.iter().map(|a| {
            let detail = a.describe(self);
            match (&a.refused, a.active) {
                (None, true) => DoctorCheck::new(Health::Ok, LOGGED_IN, detail),
                (None, false) => DoctorCheck::new(Health::Info, LOGGED_IN, detail),
                (Some(_), _) => {
                    let health = match (read(a), works) {
                        (false, _) => Health::Info,
                        (true, true) => Health::Warning,
                        (true, false) => lacking,
                    };
                    DoctorCheck::new(health, "Login refused", detail).fix(a.fix(self, offered))
                }
            }
        });
        none.into_iter().chain(checks).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::{Account, LoginSaid, Logins, TokenSource, hide_secrets, server_name};
    use crate::{Health, Host};

    fn account(server: &str, user: &str, source: TokenSource) -> Account {
        Account {
            server: server.into(),
            user: user.into(),
            source: Some(source),
            refused: None,
            active: true,
        }
    }

    #[test]
    fn a_host_cli_is_a_problem_only_while_a_project_is_on_its_host() {
        let none = Logins::Read(Vec::new());
        for host in Host::ALL {
            let used = host.not_installed(true);
            let unused = host.not_installed(false);
            assert_eq!(
                (used.health, unused.health),
                (Health::Problem, Health::Info)
            );
            assert_eq!(unused.name, "Not installed");
            assert!(unused.detail.starts_with("optional"));
            assert_eq!(host.login_checks(&none, true)[0].health, Health::Problem);
            assert_eq!(host.login_checks(&none, false)[0].health, Health::Info);
            assert_eq!(host.login_checks(&Logins::Missing, true), []);
        }
        assert_eq!(
            Host::GitLab.login_checks(&none, true)[0].fix.as_deref(),
            Some("Log in below, or run `glab auth login --hostname gitlab.com` in a terminal")
        );
    }

    /// Each account and server, where its login comes from: the "magic
    /// token" of an environment variable is named (DOCTOR-1).
    #[test]
    fn doctor_names_each_account_its_server_and_where_its_login_comes_from() {
        let mut other = account("github.com", "alt", TokenSource::Keyring);
        other.active = false;
        let github = Logins::Read(vec![
            account(
                "github.com",
                "dev",
                TokenSource::Environment(Some("GH_TOKEN".into())),
            ),
            other,
        ]);
        let checks = Host::GitHub.login_checks(&github, true);
        let lines: Vec<(Health, &str)> = checks
            .iter()
            .map(|c| (c.health, c.detail.as_str()))
            .collect();
        assert_eq!(
            lines,
            [
                (
                    Health::Ok,
                    "@dev on github.com · from the environment variable GH_TOKEN"
                ),
                (
                    Health::Info,
                    "@alt on github.com · not the account in use · kept in the system keyring"
                ),
            ]
        );
        let mut refused = account("gitlab.example.com", "", TokenSource::Environment(None));
        refused.refused = Some("401 Unauthorized".into());
        let cases = [
            // Beside a working login: a warning; alone: a problem while a
            // project is on GitLab.
            (
                vec![
                    account("gitlab.com", "dev", TokenSource::ConfigFile),
                    refused.clone(),
                ],
                Health::Warning,
            ),
            (vec![refused.clone()], Health::Problem),
        ];
        for (accounts, health) in cases {
            let checks = Host::GitLab.login_checks(&Logins::Read(accounts), true);
            let last = checks.last().unwrap();
            assert_eq!((last.name.as_str(), last.health), ("Login refused", health));
            assert_eq!(
                last.detail,
                "gitlab.example.com, refused: 401 Unauthorized · from an environment variable"
            );
            assert!(last.fix.as_deref().unwrap().contains("unset it"));
        }
        assert_eq!(
            Host::GitLab.login_checks(
                &Logins::Read(vec![account("gitlab.com", "dev", TokenSource::ConfigFile)]),
                false
            )[0]
            .detail,
            "@dev on gitlab.com · kept in glab's config file"
        );
        let unknown = Host::GitHub.login_checks(&Logins::Unknown("timed out".into()), true);
        assert_eq!(unknown[0].health, Health::Warning);
    }

    /// "Log in again below" only where Leon offers "Log in" for that
    /// server; elsewhere only the command (finding 7).
    #[test]
    fn doctor_points_below_only_to_a_login_leon_offers() {
        let refused = |server: &str| Account {
            refused: Some("401".into()),
            ..account(server, "c", TokenSource::ConfigFile)
        };
        let fix = |host: Host, accounts: Vec<Account>| {
            let checks = host.login_checks(&Logins::Read(accounts), true);
            checks.last().unwrap().fix.clone().unwrap()
        };
        let working = account("github.com", "a", TokenSource::Keyring);
        let cases = [
            (
                fix(
                    Host::GitHub,
                    vec![working.clone(), refused("github.example.com")],
                ),
                "Run `gh auth login --hostname github.example.com` in a terminal",
            ),
            (
                fix(Host::GitHub, vec![refused("github.example.com")]),
                "Run `gh auth login --hostname github.example.com` in a terminal",
            ),
            (
                fix(Host::GitHub, vec![working, refused("github.com")]),
                "Run `gh auth login --hostname github.com` in a terminal",
            ),
            (
                fix(Host::GitHub, vec![refused("github.com")]),
                "Log in again below, or run `gh auth login --hostname github.com` in a terminal",
            ),
            (
                fix(Host::GitLab, vec![refused("gitlab.example.com")]),
                "Log in again below, or run `glab auth login --hostname gitlab.example.com` in \
                 a terminal",
            ),
        ];
        for (got, expected) in cases {
            assert_eq!(got, expected);
        }
    }

    /// A refused login on a GitHub server other than github.com, which
    /// Leon never reads, lights nothing; github.com without one is still
    /// a problem while a project is on GitHub.
    #[test]
    fn a_github_server_leon_never_reads_only_says_its_login() {
        let enterprise = Account {
            refused: Some("401".into()),
            ..account("github.example.com", "c", TokenSource::Keyring)
        };
        let working = account("github.com", "a", TokenSource::Keyring);
        let health = |accounts: Vec<Account>| -> Vec<(String, Health)> {
            Host::GitHub
                .login_checks(&Logins::Read(accounts), true)
                .into_iter()
                .map(|c| (c.name, c.health))
                .collect()
        };
        let line = |name: &str, health| (name.to_owned(), health);
        assert_eq!(
            health(vec![working, enterprise.clone()]),
            [
                line("Logged in", Health::Ok),
                line("Login refused", Health::Info)
            ]
        );
        assert_eq!(
            health(vec![enterprise]),
            [
                line("Logged in", Health::Problem),
                line("Login refused", Health::Info)
            ]
        );
    }

    /// "Log in" is offered for a host whose CLI said it is not logged in,
    /// never when it could not say (an old `gh`, finding 13) or is missing.
    #[test]
    fn log_in_is_offered_only_where_it_can_help() {
        let github = Logins::Read(vec![account("github.com", "a", TokenSource::Keyring)]);
        let none = Logins::Read(Vec::new());
        let unknown = Logins::Unknown("update gh".into());
        let cases = [
            (Host::GitHub, &github, false),
            (Host::GitHub, &none, true),
            (Host::GitHub, &unknown, false),
            (Host::GitHub, &Logins::Missing, false),
            (Host::GitLab, &none, true),
            (Host::GitLab, &unknown, false),
        ];
        for (host, logins, offered) in cases {
            assert_eq!(host.offers_login(logins), offered, "{host:?} {logins:?}");
        }
    }

    /// A CLI's words are kept and shown with every token hidden
    /// (finding 6).
    #[test]
    fn tokens_never_reach_what_is_shown() {
        let cases = [
            (
                "token gho_16C7e42F292c6912E7710c838347Ae178B4a saved",
                "token [hidden] saved",
            ),
            (
                r#"{"access_token":"glpat-xxxxxxxxxxxxxxxxxxxx"}"#,
                r#"{"access_token":"[hidden]"}"#,
            ),
            (
                "Bearer 3f2a9c1b7e4d5a6f8b0c1d2e3f4a5b6c7d8e9f0a",
                "Bearer [hidden]",
            ),
            (
                "could not save to the keyring: access denied (code ABCD-1234)",
                "could not save to the keyring: access denied (code ABCD-1234)",
            ),
        ];
        for (text, shown) in cases {
            assert_eq!(hide_secrets(text), shown);
        }
    }

    #[test]
    fn a_server_is_read_as_typed_never_as_a_flag() {
        let cases = [
            ("gitlab.com", Some("gitlab.com")),
            ("  GitLab.Example.com ", Some("gitlab.example.com")),
            ("https://gitlab.example.com/", Some("gitlab.example.com")),
            ("gitlab.example.com:8443", Some("gitlab.example.com:8443")),
            (
                "https://gitlab.example.com/acme/api",
                Some("gitlab.example.com"),
            ),
            ("", None),
            ("https://", None),
            ("--token=x", None),
            ("gitlab .com", None),
        ];
        for (typed, expected) in cases {
            assert_eq!(server_name(typed).as_deref(), expected, "{typed}");
        }
        assert_eq!(
            LoginSaid::page("https://github.com/login/device"),
            Some(LoginSaid::Page("https://github.com/login/device".into()))
        );
        assert_eq!(LoginSaid::page("file:///etc/passwd"), None);
        let logins = Logins::Read(vec![account("GitLab.com", "dev", TokenSource::Keyring)]);
        assert!(logins.works_on("gitlab.com") && !logins.works_on("gitlab.example.com"));
    }
}
