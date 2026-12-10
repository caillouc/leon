//! Who `gh` is logged in as (HOST-1, DOCTOR-1) and its own login in the
//! browser (I51). The token never leaves `gh`: its status is read without
//! `--show-token`, and its login keeps what it gets.

use leon_domain::{Account, LoginSaid, Logins, TokenSource};
use serde_json::Value;

use crate::parse::text;
use crate::run::GhError;

/// The `gh` that added `gh auth status --json` (its release notes, "`gh
/// auth status` Supports JSON Output", read 2026-12-05).
const JSON_SINCE: &str = "2.81.0";

/// `gh`'s logins from its answer to [`status`]. An older `gh` refuses the
/// flag (cobra's "unknown flag: --json"; ⚠️ not seen in a run): it is told
/// to update, and offered no "Log in", as it may well be logged in.
pub(crate) fn logins(answer: Result<String, GhError>) -> Logins {
    match answer {
        Ok(json) => accounts(&json).map_or_else(
            |e| Logins::Unknown(format!("gh's answer could not be read: {e}")),
            Logins::Read,
        ),
        Err(GhError::Missing) => Logins::Missing,
        Err(GhError::Failed(said)) if said.contains("unknown flag") => Logins::Unknown(format!(
            "this gh cannot list its accounts: update the GitHub CLI to {JSON_SINCE} or later"
        )),
        Err(error) => Logins::Unknown(error.to_string()),
    }
}

/// Every account on every host `gh` keeps, without the token: `gh auth
/// status --json hosts`, which exits 0 whatever the logins (`gh auth status
/// --help`, 2.101.0, read 2026-12-05); logged out it prints `{"hosts":{}}`
/// (recorded 2026-12-05, `fixtures/`).
pub(crate) fn status() -> Vec<String> {
    ["auth", "status", "--json", "hosts"]
        .map(str::to_owned)
        .to_vec()
}

/// `gh`'s own login on `server` in the browser. Without a terminal it asks
/// nothing: it prints the one-time code ("! First copy your one-time code:
/// XXXX-XXXX") and "Open this URL to continue in your web browser: <url>"
/// on stderr, does not open the browser, and waits for the code to be
/// given there, then keeps the token itself (keyring, else its config
/// file). From cli/cli v2.101.0's `pkg/cmd/auth/login/login.go` and
/// `internal/authflow/flow.go` (read 2026-12-05) and `gh auth login --help`
/// (2.101.0, run 2026-12-05); ⚠️ not run: it logs in.
pub(crate) fn log_in(server: &str) -> Vec<String> {
    vec![
        "auth".to_owned(),
        "login".to_owned(),
        format!("--hostname={server}"),
        "--web".to_owned(),
    ]
}

/// The accounts of [`status`]: `{"hosts": {"<host>": [{"state", "error",
/// "active", "host", "login", "tokenSource", …}]}}`, the active account of
/// each host first (cli/cli v2.101.0's `pkg/cmd/auth/status/status.go`,
/// read 2026-12-05; ⚠️ only the logged-out answer was seen in a run).
pub(crate) fn accounts(json: &str) -> Result<Vec<Account>, serde_json::Error> {
    let root: Value = serde_json::from_str(json)?;
    Ok(root["hosts"]
        .as_object()
        .into_iter()
        .flatten()
        .flat_map(|(host, entries)| {
            entries
                .as_array()
                .into_iter()
                .flatten()
                .map(move |entry| account(host, entry))
        })
        .collect())
}

fn account(host: &str, entry: &Value) -> Account {
    let state = entry["state"].as_str().unwrap_or("no answer");
    Account {
        server: text(&entry["host"]).unwrap_or_else(|| host.to_owned()),
        user: text(&entry["login"]).unwrap_or_default(),
        source: text(&entry["tokenSource"]).map(|source| token_source(&source)),
        refused: (state != "success")
            .then(|| text(&entry["error"]).unwrap_or_else(|| state.to_owned())),
        active: entry["active"].as_bool().unwrap_or(true),
    }
}

/// `tokenSource`: an environment variable's name (`GH_TOKEN`,
/// `GITHUB_TOKEN`… `gh` tells them by their `_TOKEN` end), `keyring`, else
/// its config file (cli/cli v2.101.0's `internal/config/config.go` and
/// `authTokenWriteable`, read 2026-12-05).
fn token_source(source: &str) -> TokenSource {
    if source.ends_with("_TOKEN") {
        TokenSource::Environment(Some(source.to_owned()))
    } else if source == "keyring" {
        TokenSource::Keyring
    } else {
        TokenSource::ConfigFile
    }
}

/// What a line of [`log_in`] tells the user: the one-time code — or the
/// code `gh` copied itself, when its config asks it to ("! One-time code
/// (XXXX-XXXX) copied to clipboard") — and the page to open.
pub(crate) fn login_said(line: &str) -> Option<LoginSaid> {
    if let Some((_, code)) = line.split_once("one-time code: ") {
        return Some(LoginSaid::Code(code.trim().to_owned()));
    }
    if let Some((_, rest)) = line.split_once("One-time code (") {
        return Some(LoginSaid::Code(rest.split_once(')')?.0.to_owned()));
    }
    LoginSaid::page(
        line.split_once("Open this URL to continue in your web browser: ")?
            .1,
    )
}

#[cfg(test)]
mod tests {
    use leon_domain::{Account, LoginSaid, TokenSource};

    use super::{accounts, login_said, logins};
    use crate::run::GhError;

    /// A gh older than 2.81.0 refuses `--json`: told to update, no "Log
    /// in" offered (finding 13).
    #[test]
    fn an_old_gh_is_told_to_update_never_to_log_in() {
        let said = "unknown flag: --json\n\nUsage:  gh auth status [flags]";
        let old = logins(Err(GhError::Failed(said.into())));
        assert_eq!(
            old,
            leon_domain::Logins::Unknown(
                "this gh cannot list its accounts: update the GitHub CLI to 2.81.0 or later".into()
            )
        );
        assert!(!leon_domain::Host::GitHub.offers_login(&old));
        assert_eq!(
            logins(Ok(r#"{"hosts":{}}"#.into())),
            leon_domain::Logins::Read(vec![])
        );
        assert_eq!(logins(Err(GhError::Missing)), leon_domain::Logins::Missing);
    }

    macro_rules! fixture {
        ($name:literal) => {
            include_str!(concat!("../fixtures/gh/2.101.0/", $name))
        };
    }

    /// Logged out: recorded from gh 2.101.0 on 2026-12-05.
    #[test]
    fn logged_out_gh_has_no_account() {
        assert_eq!(
            accounts(fixture!("auth-status-logged-out.json")).unwrap(),
            []
        );
    }

    /// Several hosts and accounts, a token from `GH_TOKEN`, one refused:
    /// built from gh 2.101.0's source, ⚠️ not recorded.
    #[test]
    fn each_account_on_each_host_with_where_its_login_comes_from() {
        let found = accounts(fixture!("auth-status-accounts.unverified.json")).unwrap();
        let account = |server: &str, user: &str, source, active| Account {
            server: server.into(),
            user: user.into(),
            source: Some(source),
            refused: None,
            active,
        };
        assert_eq!(
            found,
            [
                account(
                    "github.com",
                    "dev-a",
                    TokenSource::Environment(Some("GH_TOKEN".into())),
                    true
                ),
                account("github.com", "dev-b", TokenSource::Keyring, false),
                Account {
                    refused: Some("HTTP 401: Bad credentials".into()),
                    ..account("github.example.com", "dev-c", TokenSource::ConfigFile, true)
                },
            ]
        );
    }

    #[test]
    fn a_login_tells_its_code_and_page() {
        let cases = [
            (
                "! First copy your one-time code: ABCD-1234",
                Some(LoginSaid::Code("ABCD-1234".into())),
            ),
            (
                "! One-time code (ABCD-1234) copied to clipboard",
                Some(LoginSaid::Code("ABCD-1234".into())),
            ),
            (
                "Open this URL to continue in your web browser: https://github.com/login/device",
                Some(LoginSaid::Page("https://github.com/login/device".into())),
            ),
            ("✓ Logged in as dev-a", None),
        ];
        for (line, expected) in cases {
            assert_eq!(login_said(line), expected, "{line}");
        }
    }
}
