//! Starting CLI processes the way a terminal would.

use std::ffi::OsString;
use std::path::Path;
use std::process::Stdio;

use leon_domain::BackendKind;
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::{Child, ChildStderr, Command};
use tokio::task::JoinHandle;

/// The program that runs `backend`'s CLI.
pub(crate) fn program(backend: BackendKind) -> &'static str {
    match backend {
        BackendKind::ClaudeCode => "claude",
        BackendKind::Codex => "codex",
        BackendKind::CopilotCli => "copilot",
    }
}

/// `items` as owned arguments for [`run`].
pub(crate) fn strings(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| (*s).to_owned()).collect()
}

/// Why a CLI installed with npm (a `.cmd`) cannot run Leon's conversations
/// on Windows: Claude Code's are started with multi-line instructions.
pub(crate) const NPM_CMD: &str = "installed with npm, it can't start conversations on Windows: \
                                  Windows can't pass Leon's multi-line instructions to a .cmd";
/// What to do about [`NPM_CMD`].
pub(crate) const NPM_CMD_FIX: &str = "Install it with its native installer";

/// Variables a host coding app sets for its own child sessions. Inherited by
/// a CLI started from Leon, they would make it behave as a child of that app
/// (e.g. skip the user's login), so they are removed.
const HOST_SESSION_VARS: &[&str] = &[
    "CLAUDECODE",
    "CLAUDE_CODE_ENTRYPOINT",
    "CLAUDE_CODE_SESSION_ID",
    "CLAUDE_CODE_SIMPLE",
    "CLAUDE_CODE_CHILD_SESSION",
    "CLAUDE_CODE_HOST_SESSION_ID",
    "CLAUDE_CODE_MESSAGING_SOCKET",
    "CLAUDE_CODE_MESSAGING_TOKEN",
    "CLAUDE_CODE_SDK_HAS_HOST_AUTH_REFRESH",
    "CLAUDE_AGENT_SDK_VERSION",
    "CLAUDE_AGENT_SDK_MCP_NO_PREFIX",
    "CLAUDE_PID",
    "CLAUDE_EFFORT",
];

/// `program` with `args` in `cwd`, as a terminal would start it: found on
/// `path` (as `PATH` if given; `PATHEXT` on Windows), without a host app's
/// session variables.
pub(crate) fn command(
    path: Option<&OsString>,
    program: &str,
    args: &[String],
    cwd: &Path,
) -> std::process::Command {
    let mut cmd = leon_core::programs::command(path, program);
    cmd.args(args).current_dir(cwd);
    for var in HOST_SESSION_VARS {
        cmd.env_remove(var);
    }
    cmd
}

/// Starts `program` in `cwd` with piped stdio and `env` added (see
/// [`command`]). The process is killed when the returned [`Child`] is
/// dropped.
pub(crate) fn spawn(
    path: Option<&OsString>,
    program: &str,
    args: &[String],
    env: &[(String, String)],
    cwd: &Path,
) -> std::io::Result<Child> {
    let mut cmd = Command::from(command(path, program, args, cwd));
    cmd.envs(env.iter().map(|(k, v)| (k, v)));
    cmd.stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    cmd.spawn()
}

/// Why a one-off command gave no output.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum RunError {
    /// The program is not installed (not on `PATH`).
    NotFound,
    /// It took longer than allowed and was stopped.
    TimedOut,
    /// Anything else, as the system said it.
    Other(String),
}

/// What a one-off command printed.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(crate) struct Output {
    /// It exited with success.
    pub ok: bool,
    pub stdout: String,
    pub stderr: String,
}

/// Runs a one-off command in the temp folder with no input, and stops it,
/// with what it started, after `timeout` (`programs::output_within`).
pub(crate) fn run(
    path: Option<&OsString>,
    program: &str,
    args: &[String],
    timeout: std::time::Duration,
) -> Result<Output, RunError> {
    let mut command = command(path, program, args, &std::env::temp_dir());
    command.stdin(Stdio::null());
    let output =
        leon_core::programs::output_within(&mut command, timeout).map_err(|e| match e.kind() {
            std::io::ErrorKind::NotFound => RunError::NotFound,
            std::io::ErrorKind::TimedOut => RunError::TimedOut,
            _ => RunError::Other(e.to_string()),
        })?;
    Ok(Output {
        ok: output.status.success(),
        stdout: String::from_utf8_lossy(&output.stdout).into_owned(),
        stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
    })
}

/// Keeps the last lines the CLI wrote on stderr, for error messages.
pub(crate) fn stderr_tail(stderr: ChildStderr) -> JoinHandle<String> {
    tokio::spawn(async move {
        let mut lines = BufReader::new(stderr).lines();
        let mut tail: Vec<String> = Vec::new();
        while let Ok(Some(line)) = lines.next_line().await {
            tracing::debug!(target: "leon_backends::stderr", "{line}");
            tail.push(line);
            if tail.len() > 12 {
                tail.remove(0);
            }
        }
        tail.join("\n")
    })
}

/// Cuts `text` to at most `max` bytes on a character boundary.
pub(crate) fn clip(text: &str, max: usize) -> String {
    if text.len() <= max {
        return text.to_owned();
    }
    let mut end = max;
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}…", &text[..end])
}

#[cfg(test)]
mod tests {
    use std::ffi::OsString;
    use std::process::Stdio;
    use std::time::Duration;

    use tokio::process::Command;

    use super::{NPM_CMD, NPM_CMD_FIX, RunError, clip, program, run, spawn, stderr_tail, strings};

    #[test]
    fn clip_respects_char_boundaries() {
        assert_eq!(clip("abc", 5), "abc");
        assert_eq!(clip("abcdef", 3), "abc…");
        assert_eq!(clip("ééé", 3), "é…");
    }

    #[test]
    fn programs_and_arguments_keep_their_cli_names() {
        assert_eq!(program(leon_domain::BackendKind::ClaudeCode), "claude");
        assert_eq!(program(leon_domain::BackendKind::Codex), "codex");
        assert_eq!(program(leon_domain::BackendKind::CopilotCli), "copilot");
        assert_eq!(strings(&["--model", "test"]), ["--model", "test"]);
        assert!(NPM_CMD.contains("installed with npm"));
        assert!(NPM_CMD_FIX.contains("native installer"));
    }

    #[test]
    fn run_reports_missing_and_nonzero_commands() {
        let missing = run(
            None,
            "leon-test-program-that-does-not-exist",
            &[],
            Duration::from_millis(100),
        );
        assert_eq!(missing, Err(RunError::NotFound));

        let exe = std::env::current_exe().unwrap();
        let failed = run(
            None,
            &exe.to_string_lossy(),
            &["--leon-invalid-test-option".into()],
            Duration::from_secs(2),
        )
        .unwrap();
        assert!(!failed.ok);
    }

    #[test]
    fn run_stops_a_command_that_exceeds_its_deadline() {
        let exe = std::env::current_exe().unwrap();
        assert_eq!(
            run(
                None,
                &exe.to_string_lossy(),
                &[
                    "--exact".into(),
                    "process::tests::child_sleep_for_timeout".into(),
                    "--ignored".into(),
                ],
                Duration::from_millis(20),
            ),
            Err(RunError::TimedOut)
        );
    }

    #[tokio::test]
    async fn spawned_stderr_keeps_only_the_last_twelve_lines() {
        let exe = std::env::current_exe().unwrap();
        let mut child = Command::new(exe)
            .args([
                "--exact",
                "process::tests::child_stderr_lines",
                "--ignored",
                "--nocapture",
            ])
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let stderr = child.stderr.take().unwrap();
        let tail = stderr_tail(stderr);
        child.wait().await.unwrap();
        let text = tail.await.unwrap();
        assert_eq!(
            text.lines().collect::<Vec<_>>(),
            (2..=13).map(|i| format!("line {i}")).collect::<Vec<_>>()
        );
    }

    #[tokio::test]
    async fn spawn_starts_a_child_with_piped_stdio() {
        let exe = std::env::current_exe().unwrap();
        let mut child = spawn(
            None,
            &exe.to_string_lossy(),
            &["--list".into()],
            &[("LEON_TEST_VALUE".into(), "ok".into())],
            &std::env::temp_dir(),
        )
        .unwrap();
        assert!(child.stdin.take().is_some());
        assert!(child.stdout.take().is_some());
        assert!(child.stderr.take().is_some());
        child.start_kill().unwrap();
        child.wait().await.unwrap();
    }

    #[test]
    #[ignore = "subprocess for run_stops_a_command_that_exceeds_its_deadline"]
    fn child_sleep_for_timeout() {
        std::thread::sleep(Duration::from_secs(1));
    }

    #[test]
    #[ignore = "subprocess for spawned_stderr_keeps_only_the_last_twelve_lines"]
    fn child_stderr_lines() {
        for i in 1..=13 {
            eprintln!("line {i}");
        }
    }

    #[test]
    fn command_clears_host_session_variables() {
        let cmd = super::command(
            Some(&OsString::from("leon-test-no-cli")),
            "claude",
            &[],
            &std::env::temp_dir(),
        );
        for name in super::HOST_SESSION_VARS {
            assert!(
                cmd.get_envs()
                    .any(|(key, value)| key == *name && value.is_none()),
                "{name}"
            );
        }
    }
}
