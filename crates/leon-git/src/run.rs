//! Runs the `git` command and returns its output.

use std::ffi::OsString;
use std::path::Path;
use std::process::Stdio;

/// Options set on every call: paths printed as they are (not octal-escaped),
/// no index refresh written to the repository (D4), and no bare repository
/// found by looking around `dir`: one inside a checkout comes with its own
/// `config`, whose commands (`core.fsmonitor`) git would run.
const GLOBAL_ARGS: [&str; 5] = [
    "--no-optional-locks",
    "-c",
    "core.quotepath=off",
    "-c",
    "safe.bareRepository=explicit",
];

/// Inherited variables that would make git read another repository than the
/// one at `dir`.
const REPO_ENV: [&str; 5] = [
    "GIT_DIR",
    "GIT_WORK_TREE",
    "GIT_INDEX_FILE",
    "GIT_COMMON_DIR",
    "GIT_OBJECT_DIRECTORY",
];

/// How a failure to start git (not on `PATH`) begins.
pub(crate) const NOT_STARTED: &str = "could not start git";

/// Runs `git <args>` in `dir`, with `path` as `PATH` if given: its standard output on success, git's own
/// message on failure.
pub(crate) fn git(path: Option<&OsString>, dir: &Path, args: &[&str]) -> Result<Vec<u8>, String> {
    let mut command = leon_core::programs::command(path, "git");
    command
        .current_dir(dir)
        .args(GLOBAL_ARGS)
        .args(args)
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("LC_ALL", "C")
        .stdin(Stdio::null());
    for name in REPO_ENV {
        command.env_remove(name);
    }
    let output = match deadline(args) {
        Some(timeout) => leon_core::programs::output_within(&mut command, timeout),
        None => leon_core::programs::output(&mut command),
    };
    let output = output.map_err(|error| match error.kind() {
        std::io::ErrorKind::TimedOut => error.to_string(),
        std::io::ErrorKind::InvalidData => {
            let command = args.first().copied().unwrap_or_default();
            format!("the output of git {command} is too large to show")
        }
        _ => format!("{NOT_STARTED}: {error}"),
    })?;
    if output.status.success() {
        return Ok(output.stdout);
    }
    let message = String::from_utf8_lossy(&output.stderr).trim().to_owned();
    if message.is_empty() {
        let command = args.first().copied().unwrap_or_default();
        Err(format!("git {command} failed ({})", output.status))
    } else {
        Err(message)
    }
}

/// A fetch transfers from the network: the long deadline. Other commands
/// read the repository: the one-off default (`None`).
fn deadline(args: &[&str]) -> Option<std::time::Duration> {
    matches!(args, ["fetch", ..]).then_some(leon_core::programs::TRANSFER_TIMEOUT)
}

/// Runs `git <args>` in `dir` and returns its output as one trimmed line.
pub(crate) fn git_line(
    path: Option<&OsString>,
    dir: &Path,
    args: &[&str],
) -> Result<String, String> {
    let output = git(path, dir, args)?;
    Ok(String::from_utf8_lossy(&output).trim().to_owned())
}

#[cfg(test)]
mod tests {
    use leon_core::programs::TRANSFER_TIMEOUT;

    use super::deadline;

    #[cfg(unix)]
    #[test]
    fn a_missing_git_path_reports_a_start_error() {
        use super::{NOT_STARTED, git, git_line};
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().as_os_str().to_owned();
        let error = git(Some(&path), dir.path(), &["--version"]).unwrap_err();
        assert!(error.starts_with(NOT_STARTED), "{error}");
        assert!(git_line(Some(&path), dir.path(), &["--version"]).is_err());
    }

    /// A fetch of the base may take minutes; reads keep the short deadline.
    #[test]
    fn only_a_fetch_gets_the_long_deadline() {
        let cases: [(&[&str], _); 3] = [
            (
                &["fetch", "--quiet", "origin", "main"],
                Some(TRANSFER_TIMEOUT),
            ),
            (&["diff", "HEAD"], None),
            (&["status", "--porcelain=v2"], None),
        ];
        for (args, expected) in cases {
            assert_eq!(deadline(args), expected, "{args:?}");
        }
    }
}
