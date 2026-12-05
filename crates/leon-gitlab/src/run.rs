//! Runs `glab` (never through a shell) and sorts its failures.

use std::ffi::{OsStr, OsString};
use std::fmt;
use std::io;
use std::process::{Command, Stdio};

/// Why a `glab` run failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum GlabError {
    /// `glab` is not installed or not on `PATH`.
    Missing,
    /// Anything else, with what `glab` said.
    Failed(String),
}

impl fmt::Display for GlabError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Missing => f.write_str(
                "the GitLab CLI `glab` was not found on PATH: install it \
                 (https://gitlab.com/gitlab-org/cli), then run `glab auth login`",
            ),
            Self::Failed(message) => write!(f, "glab failed: {message}"),
        }
    }
}

/// Runs `glab args…` and returns what it printed.
pub(crate) fn glab(path: Option<&OsString>, args: &[String]) -> Result<String, GlabError> {
    output(command(path, args), false)
}

/// Runs `glab args…` and returns what it printed on stdout, whether it
/// failed or not: `glab auth status --output json` exits 1 when a server
/// refuses its login, its JSON printed all the same (1.131.0, recorded
/// 2026-12-05).
pub(crate) fn glab_json(path: Option<&OsString>, args: &[String]) -> Result<String, GlabError> {
    output(command(path, args), true)
}

/// Runs `glab args…` on `host`, for a command that takes no host of its
/// own: `GITLAB_HOST`, as `glab repo clone --help` shows for a
/// self-managed GitLab (1.131.0, 2026-12-05).
pub(crate) fn glab_on(
    path: Option<&OsString>,
    host: &str,
    args: &[String],
) -> Result<String, GlabError> {
    let mut cmd = command(path, args);
    cmd.env("GITLAB_HOST", host);
    output(cmd, false)
}

/// What `cmd` printed: on stdout when it succeeded, or failed having
/// printed some and `any_exit`; else what it said on stderr. Run as git and
/// gh are (`leon_core::programs`): stopped with what it started past its
/// deadline or 8 MiB on either stream.
fn output(mut cmd: Command, any_exit: bool) -> Result<String, GlabError> {
    let out = match deadline(&cmd) {
        Some(timeout) => leon_core::programs::output_within(&mut cmd, timeout),
        None => leon_core::programs::output(&mut cmd),
    }
    .map_err(|e| match e.kind() {
        io::ErrorKind::InvalidData => {
            let name: Vec<_> = cmd.get_args().take(2).map(OsStr::to_string_lossy).collect();
            GlabError::Failed(format!(
                "the output of glab {} is too large to show",
                name.join(" ")
            ))
        }
        _ => spawn_error(&e),
    })?;
    if out.status.success() || (any_exit && !out.stdout.is_empty()) {
        return String::from_utf8(out.stdout).map_err(|e| GlabError::Failed(e.to_string()));
    }
    let message = String::from_utf8_lossy(&out.stderr).trim().to_owned();
    Err(GlabError::Failed(if message.is_empty() {
        format!("exit code {:?}", out.status.code())
    } else {
        message
    }))
}

/// A clone transfers a repository from the network: the long deadline.
/// Other commands read or change little: the one-off default (`None`).
fn deadline(cmd: &Command) -> Option<std::time::Duration> {
    let mut args = cmd.get_args();
    (args.next() == Some(OsStr::new("repo")) && args.next() == Some(OsStr::new("clone")))
        .then_some(leon_core::programs::TRANSFER_TIMEOUT)
}

/// The `glab` command: no prompt, no colour, no update check, and never a
/// host from the environment, which would win over the one Leon names
/// (`glab config --help`, 1.131.0, 2026-12-05).
pub(crate) fn command(path: Option<&OsString>, args: &[String]) -> Command {
    let mut cmd = leon_core::programs::command(path, "glab");
    cmd.args(args)
        .env("GLAB_NO_PROMPT", "1")
        .env("GLAB_COLOR", "never")
        .env("NO_COLOR", "1")
        .env("GLAB_CHECK_UPDATE", "false")
        .env_remove("GITLAB_HOST")
        .env_remove("GITLAB_URI")
        .env_remove("GL_HOST")
        .stdin(Stdio::null());
    cmd
}

/// The variables that make `glab` print what it sends and gets, which a
/// login's answer could carry a token in: `DEBUG`, `GLAB_DEBUG_HTTP`
/// (glab 1.131.0's `internal/api/client.go`, read 2026-12-05), and
/// `GLAB_DEBUG`.
const DEBUG_VARS: [&str; 3] = ["DEBUG", "GLAB_DEBUG_HTTP", "GLAB_DEBUG"];

/// [`command`] for `glab`'s own login (I51), never with debug output:
/// what it prints is shown when it fails.
pub(crate) fn login_command(path: Option<&OsString>, args: &[String]) -> Command {
    let mut cmd = command(path, args);
    for var in DEBUG_VARS {
        cmd.env_remove(var);
    }
    cmd
}

/// `glab` could not be started.
pub(crate) fn spawn_error(error: &io::Error) -> GlabError {
    if error.kind() == io::ErrorKind::NotFound {
        GlabError::Missing
    } else {
        GlabError::Failed(error.to_string())
    }
}

#[cfg(test)]
mod tests {
    use std::ffi::OsStr;
    use std::io;
    use std::path::Path;

    use leon_core::programs::TRANSFER_TIMEOUT;

    use super::{GlabError, command, deadline, spawn_error};

    /// A clone may take minutes; reads keep the short deadline.
    #[test]
    fn only_a_clone_gets_the_long_deadline() {
        let clone = command(None, &crate::query::clone("acme/api", Path::new("/x")));
        assert_eq!(deadline(&clone), Some(TRANSFER_TIMEOUT));
        let diff = crate::query::merge_request_diff("gitlab.com", "acme/api", 12);
        assert_eq!(deadline(&command(None, &diff)), None);
    }

    #[test]
    fn a_login_never_prints_what_glab_sends_and_gets() {
        let cmd = super::login_command(None, &["auth".into()]);
        let envs: Vec<_> = cmd.get_envs().collect();
        for var in ["DEBUG", "GLAB_DEBUG_HTTP", "GLAB_DEBUG", "GITLAB_HOST"] {
            assert!(envs.contains(&(OsStr::new(var), None)), "{var}");
        }
    }

    /// `glab auth status --output json` exits 1 when a server refuses its
    /// login, its JSON printed all the same: read whatever the exit; other
    /// commands' failures keep what they said on stderr.
    #[test]
    fn json_is_read_whatever_the_exit() {
        let shell = || {
            let (program, flag) = if cfg!(windows) {
                ("cmd", "/C")
            } else {
                ("sh", "-c")
            };
            let mut cmd = std::process::Command::new(program);
            cmd.args([flag, "echo listed && echo refused 1>&2 && exit 1"]);
            cmd
        };
        assert_eq!(
            super::output(shell(), true).map(|s| s.trim().to_owned()),
            Ok("listed".to_owned())
        );
        assert_eq!(
            super::output(shell(), false),
            Err(GlabError::Failed("refused".into()))
        );
    }

    #[test]
    fn command_never_prompts_nor_takes_a_host_from_the_environment() {
        let path = std::ffi::OsString::from("/login/bin");
        let cmd = command(Some(&path), &["api".into()]);
        let envs: Vec<_> = cmd.get_envs().collect();
        for (var, value) in [
            ("GLAB_NO_PROMPT", "1"),
            ("GLAB_COLOR", "never"),
            ("GLAB_CHECK_UPDATE", "false"),
        ] {
            assert!(envs.contains(&(OsStr::new(var), Some(OsStr::new(value)))));
        }
        for var in ["GITLAB_HOST", "GITLAB_URI", "GL_HOST"] {
            assert!(envs.contains(&(OsStr::new(var), None)));
        }
        assert_eq!(cmd.get_program(), "glab");
    }

    #[test]
    fn a_missing_glab_says_what_to_do() {
        let not_found = io::Error::from(io::ErrorKind::NotFound);
        assert_eq!(spawn_error(&not_found), GlabError::Missing);
        assert!(GlabError::Missing.to_string().contains("glab auth login"));
    }
}
