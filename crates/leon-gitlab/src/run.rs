//! Runs `glab` (never through a shell) and sorts its failures.

use std::ffi::OsString;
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
    output(command(path, args))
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
    output(cmd)
}

fn output(mut cmd: Command) -> Result<String, GlabError> {
    let out = cmd.output().map_err(|e| spawn_error(&e))?;
    if out.status.success() {
        return String::from_utf8(out.stdout).map_err(|e| GlabError::Failed(e.to_string()));
    }
    let message = String::from_utf8_lossy(&out.stderr).trim().to_owned();
    Err(GlabError::Failed(if message.is_empty() {
        format!("exit code {:?}", out.status.code())
    } else {
        message
    }))
}

/// The `glab` command: no prompt, no colour, no update check, and never a
/// host from the environment, which would win over the one Leon names
/// (`glab config --help`, 1.131.0, 2026-12-05).
fn command(path: Option<&OsString>, args: &[String]) -> Command {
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

/// `glab` could not be started.
fn spawn_error(error: &io::Error) -> GlabError {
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

    use super::{GlabError, command, spawn_error};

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
